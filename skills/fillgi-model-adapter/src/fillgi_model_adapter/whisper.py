"""Translate Whisper metadata and graph signatures into the Rust engine contract."""

import re
from dataclasses import dataclass
from pathlib import Path

import onnx
from onnx import TensorProto
from tokenizers import Tokenizer

from .hub import AdapterError, read_json, relative_path

FLOAT = TensorProto.FLOAT
INT64 = TensorProto.INT64
BOOL = TensorProto.BOOL
LANGUAGE = re.compile(r"<\|([a-z]{2,3})\|>")
CACHE_SUFFIX = re.compile(r"(\d+\.(?:encoder|decoder)\.(?:key|value))$")


@dataclass(frozen=True)
class Tensor:
    name: str
    kind: int
    shape: tuple


def positive(value, label):
    if type(value) is not int or not 0 < value <= 2**32 - 1:
        raise AdapterError("INVALID_METADATA", f"{label} must be a positive integer.")
    return value


def settings(info):
    config = info["metadata"]["config.json"]
    prep = info["metadata"].get("preprocessor_config.json")
    if not prep:
        raise AdapterError("MISSING_PREPROCESSOR", "A Whisper preprocessor_config.json is required.")
    if (prep.get("feature_extractor_type") not in (None, "WhisperFeatureExtractor") or prep.get("do_normalize")
            or prep.get("padding_value", 0) != 0 or prep.get("padding_side", "right") != "right"
            or prep.get("dither", 0) != 0):
        raise AdapterError("ENGINE_PREPROCESS_UNSUPPORTED", "Fillgi requires zero-padded Whisper log-mel without normalization or dither.")
    rate = positive(prep.get("sampling_rate"), "sampling_rate")
    mel = {
        "type": "whisper-mel",
        "n_mels": positive(prep.get("feature_size", config.get("num_mel_bins")), "feature_size"),
        "n_fft": positive(prep.get("n_fft"), "n_fft"),
        "hop_length": positive(prep.get("hop_length"), "hop_length"),
        "chunk_seconds": positive(prep.get("chunk_length"), "chunk_length"),
    }
    samples = rate * mel["chunk_seconds"]
    frames = preprocess_frames(rate, mel)
    if (prep.get("n_samples", samples) != samples or prep.get("nb_max_frames", frames) != frames
            or config.get("num_mel_bins", mel["n_mels"]) != mel["n_mels"]
            or config.get("max_source_positions", frames // 2) * 2 != frames):
        raise AdapterError("METADATA_MISMATCH", "Whisper model and preprocessor disagree on mel bins or audio length.")
    return rate, mel, frames, positive(config.get("vocab_size"), "vocab_size")


def preprocess_frames(rate, mel):
    samples = positive(rate, "sample_rate") * positive(mel["chunk_seconds"], "chunk_seconds")
    fft = positive(mel["n_fft"], "n_fft")
    hop = positive(mel["hop_length"], "hop_length")
    bins = positive(mel["n_mels"], "n_mels")
    frames = samples // hop
    if (samples <= fft // 2 or hop > fft or samples % hop or not frames
            or samples > 10_000_000 or max(bins, fft) * frames > 10_000_000
            or bins * fft > 10_000_000):
        raise AdapterError("ENGINE_PREPROCESS_UNSUPPORTED", "Preprocessor parameters exceed the adapter's safe Whisper input range.")
    return frames


def existing_file(root, value):
    rel = relative_path(value)
    candidate = root / rel
    try:
        candidate.resolve(strict=True).relative_to(root.resolve(strict=True))
    except PermissionError as error:
        raise AdapterError("ARTIFACT_ACCESS_DENIED", f"Cannot access package artifact: {value}") from error
    except (ValueError, OSError) as error:
        raise AdapterError("INVALID_ARTIFACT", f"Artifact is missing or outside the package: {value}") from error
    if not candidate.is_file() or candidate.stat().st_size == 0:
        raise AdapterError("INVALID_ARTIFACT", f"Missing or empty artifact: {value}")
    return candidate


def external_files(model):
    """Find every external tensor, including tensors in If branches and attributes."""
    if isinstance(model, TensorProto):
        if model.external_data or model.data_location == TensorProto.EXTERNAL:
            data = {entry.key: entry.value for entry in model.external_data}
            if len(data) != len(model.external_data) or "location" not in data:
                raise AdapterError("INVALID_ONNX", "Invalid ONNX external tensor data.")
            location = data["location"]
            relative_path(location)
            if data.keys() - {"location", "offset", "length", "checksum"}:
                raise AdapterError("INVALID_ONNX", "Unsupported ONNX external data fields.")
            for key in ("offset", "length"):
                if key in data and not re.fullmatch(r"[0-9]{1,19}", data[key]):
                    raise AdapterError("INVALID_ONNX", f"Invalid ONNX external data {key}.")
            yield location, int(data.get("offset", 0)), int(data.get("length", 0))
        return
    for field, value in model.ListFields():
        if field.message_type:
            repeated = field.is_repeated if hasattr(field, "is_repeated") else field.label == field.LABEL_REPEATED
            for child in value if repeated else (value,):
                yield from external_files(child)


def read_graph(path):
    try:
        return onnx.load(path, load_external_data=False)
    except Exception as error:
        raise AdapterError("INVALID_ONNX", f"Unable to parse {path.name}: {error}") from error


def signature(model):
    def tensor(value):
        kind = value.type.tensor_type
        return Tensor(value.name, kind.elem_type, tuple(
            dim.dim_value if dim.HasField("dim_value") else None for dim in kind.shape.dim))

    graph = model.graph
    initializers = {value.name for value in graph.initializer}
    initializers.update(value.values.name for value in graph.sparse_initializer)
    return ([tensor(value) for value in graph.input if value.name not in initializers],
            [tensor(value) for value in graph.output])


def compatible_dim(left, right):
    return left is None or right is None or left == right


def candidates(tensors, kind, rank):
    return [t for t in tensors if t.kind == kind and len(t.shape) == rank
            and compatible_dim(t.shape[0], 1)]


def one(items, role):
    if len(items) != 1:
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", f"Expected one {role} tensor, found {len(items)}.")
    return items[0]


def encoder_tensors(graph, n_mels, frames):
    inputs, outputs = graph
    features = one(candidates(inputs, FLOAT, 3), "float32 encoder input")
    if (len(inputs) != 1 or not compatible_dim(features.shape[1], n_mels)
            or not compatible_dim(features.shape[2], frames)):
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", "Encoder input does not match Whisper mel metadata.")
    hidden = one(candidates(outputs, FLOAT, 3), "float32 encoder output")
    return features, hidden


def decoder_tensors(graph, vocab):
    inputs, outputs = graph
    ids = one([t for t in candidates(inputs, INT64, 2) if t.shape[1] is None], "dynamic int64 decoder IDs")
    conditioning = one(candidates(inputs, FLOAT, 3), "float32 encoder-state input")
    logits = one([t for t in candidates(outputs, FLOAT, 3)
                  if compatible_dim(t.shape[2], vocab)], "float32 logits")
    return ids, conditioning, logits


def cache_contract(inputs, outputs):
    if not inputs:
        return {}
    branch = [t.name for t in inputs if t.kind == BOOL and t.shape == (1,)]
    past = [t for t in inputs if t.name not in branch]
    output_map = {t.name: t for t in outputs}
    if len(branch) > 1 or not past:
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", "Invalid cache branch inputs.")
    prefixes = set()
    layers = {}
    for tensor in past:
        match = CACHE_SUFFIX.search(tensor.name)
        if not match or len(tensor.shape) != 4 or tensor.kind != FLOAT:
            raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", f"Unsupported extra decoder input {tensor.name}.")
        batch, heads, sequence, width = tensor.shape
        if not compatible_dim(batch, 1) or not heads or sequence is not None or not width:
            raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", f"Invalid empty-cache shape for {tensor.name}.")
        suffix = match.group()
        present = one([t for t in output_map.values() if t.name.endswith(suffix)
                       and CACHE_SUFFIX.search(t.name) and CACHE_SUFFIX.search(t.name).group() == suffix],
                      f"cache output for {tensor.name}")
        if (present.kind != FLOAT or len(present.shape) != 4
                or not all(compatible_dim(present.shape[i], tensor.shape[i]) for i in (0, 1, 3))):
            raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", f"Incompatible cache output {present.name}.")
        prefixes.add((tensor.name[:-len(suffix)], present.name[:-len(suffix)]))
        layer, role = suffix.split(".", 1)
        layers.setdefault(int(layer), set()).add(role)
    if (len(prefixes) != 1 or not branch or set(layers) != set(range(len(layers)))
            or any(roles != {"decoder.key", "decoder.value", "encoder.key", "encoder.value"}
                   for roles in layers.values())):
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", "Expected a merged decoder with complete per-layer key/value pairs.")
    past_prefix, present_prefix = prefixes.pop()
    if not past_prefix or not present_prefix:
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", "Cache tensor prefixes must be nonempty.")
    return {"use_cache_branch": branch[0], "past_prefix": past_prefix, "present_prefix": present_prefix}


def graph_contract(encoder, decoder, n_mels, frames, vocab):
    features, hidden = encoder_tensors(encoder, n_mels, frames)
    ids, conditioning, logits = decoder_tensors(decoder, vocab)
    if not all(compatible_dim(a, b) for a, b in zip(hidden.shape, conditioning.shape)):
        raise AdapterError("ENGINE_GRAPH_UNSUPPORTED", "Encoder output and decoder conditioning shapes disagree.")
    cache = cache_contract([t for t in decoder[0] if t not in (ids, conditioning)], decoder[1])
    return {"input_features": features.name, "encoder_output": hidden.name, "input_ids": ids.name,
            "encoder_hidden_states": conditioning.name, "logits": logits.name, **cache}


def build_tokenizer(source, target):
    existing = source / "tokenizer.json"
    if existing.is_file():
        tokenizer = Tokenizer.from_file(str(existing))
    else:
        from transformers import WhisperTokenizerFast

        tokenizer = WhisperTokenizerFast.from_pretrained(str(source), local_files_only=True).backend_tokenizer
    tokenizer.save(str(target))
    return tokenizer


def decoder_config(info, tokenizer, target, vocab):
    configs = info["metadata"]
    config = configs["config.json"]
    gen = configs.get("generation_config.json", {})

    def token(key):
        index = gen.get(key, config.get(key))
        if isinstance(index, list) and len(index) == 1:
            index = index[0]
        value = tokenizer.id_to_token(index) if type(index) is int and 0 <= index < vocab else None
        if not value:
            raise AdapterError("TOKENIZER_MISMATCH", f"Missing or unsupported {key} in model and tokenizer.")
        return value

    vocab_ids = set(tokenizer.get_vocab().values())
    if not vocab_ids or min(vocab_ids) < 0 or max(vocab_ids) >= vocab:
        raise AdapterError("TOKENIZER_MISMATCH", "Tokenizer IDs are outside the model vocabulary.")
    tokens = read_json(target).get("added_tokens", [])
    langs = {m.group(1): entry["id"] for entry in tokens
             if (m := LANGUAGE.fullmatch(entry["content"]))}
    multilingual = gen.get("is_multilingual", bool(gen.get("lang_to_id") or langs))
    task = "<|transcribe|>" if multilingual else ""
    notimestamps_id = gen.get("no_timestamps_token_id")
    notimestamps = (token("no_timestamps_token_id") if notimestamps_id is not None
                    else "<|notimestamps|>")
    if ((multilingual and not langs) or (task and tokenizer.token_to_id(task) is None)
            or tokenizer.token_to_id(notimestamps) is None):
        raise AdapterError("TOKENIZER_MISMATCH", "Whisper language/task/no-timestamps prompt is incomplete.")
    languages = sorted(langs) if multilingual else ["en"]
    declared = info["languages"]
    if multilingual and isinstance(declared, list):
        known = sorted({x for x in declared if isinstance(x, str) and x in langs})
        if known:
            languages = known
    limit = positive(config.get("max_target_positions"), "max_target_positions")
    if limit <= 4:
        raise AdapterError("INVALID_METADATA", "Decoder cannot hold the Whisper prompt.")
    return {
        "max_new_tokens": min(224, limit - 4),
        "start_token": token("decoder_start_token_id"), "eos_token": token("eos_token_id"),
        "language_token": "<|{lang}|>" if multilingual else "", "task_token": task,
        "no_timestamps_token": notimestamps,
    }, languages


def export_onnx(source, output, n_mels, frames, start_id):
    if read_json(source / "config.json").get("quantization_config"):
        raise AdapterError("SOURCE_QUANTIZATION_UNSUPPORTED", "ONNX export requires ordinary Whisper safetensors weights.")
    try:
        import torch
        from transformers import WhisperForConditionalGeneration
    except ImportError as error:
        raise AdapterError("EXPORT_DEPENDENCY", "Install fillgi-model-adapter[export] with a CPU PyTorch build.") from error

    class Decoder(torch.nn.Module):
        def __init__(self, model):
            super().__init__()
            self.decoder = model.model.decoder
            self.projection = model.proj_out

        def forward(self, ids, hidden):
            # Transformers' default vmap mask cannot be traced by the TorchScript exporter.
            positions = torch.arange(ids.shape[-1], device=ids.device)
            future = positions[None, :] > positions[:, None]
            mask = (future.to(hidden.dtype) * torch.finfo(hidden.dtype).min)[None, None]
            return self.projection(self.decoder(input_ids=ids, attention_mask=mask, encoder_hidden_states=hidden,
                                                use_cache=False, return_dict=False)[0])

    try:
        torch.set_num_threads(min(torch.get_num_threads(), 4))
        model = WhisperForConditionalGeneration.from_pretrained(
            str(source), local_files_only=True, use_safetensors=True, attn_implementation="eager").float().eval()
        encoder, decoder = model.model.encoder, Decoder(model).eval()
        mel = torch.zeros((1, n_mels, frames))
        ids = torch.full((1, 4), start_id, dtype=torch.long)
        enc_path, dec_path = output / "encoder.onnx", output / "decoder.onnx"
        with torch.no_grad():
            hidden = encoder(mel, return_dict=False)[0]
            torch.onnx.export(encoder, (mel,), str(enc_path), input_names=["input_features"],
                              output_names=["last_hidden_state"], opset_version=17, dynamo=False)
            torch.onnx.export(decoder, (ids, hidden), str(dec_path), input_names=["input_ids", "encoder_hidden_states"],
                              output_names=["logits"], dynamic_axes={"input_ids": {1: "sequence"},
                                                                     "logits": {1: "sequence"}},
                              opset_version=17, dynamo=False)
        return enc_path, dec_path, model
    except Exception as error:
        raise AdapterError("EXPORT_FAILED", f"Whisper ONNX export failed: {error}") from error
