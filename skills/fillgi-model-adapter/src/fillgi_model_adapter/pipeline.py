"""Convert, verify and publish Fillgi packages without an Agent runtime."""

import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import tomllib
import unicodedata
from contextlib import contextmanager
from datetime import UTC, datetime
from importlib.metadata import version
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
import tomli_w
from huggingface_hub import hf_hub_download
from huggingface_hub.errors import HfHubHTTPError
from requests import RequestException
from tokenizers import Tokenizer

from . import __version__, whisper
from .hub import (HUB, TOKENIZER_FILES, AdapterError, hub_error, inspect, plan,
                  read_json, relative_path, safe_weights)

MANIFEST = "fillgi.model.toml"
PROVENANCE = "provenance.json"
DEFAULT_BUDGET = 512 * 1024**2


def quiet(_event):
    pass


def emit(callback, stage, **details):
    callback({"stage": stage, **details})


class Downloads:
    def __init__(self, info, root, budget, progress):
        self.info = info
        self.root = root
        self.budget = budget
        self.progress = progress
        self.sizes = {}
        self.paths = set()

    def get(self, name):
        path = relative_path(name)
        target = self.root / path
        if name in self.sizes:
            return target
        if path.as_posix().casefold() in self.paths:
            raise AdapterError("UNSAFE_PATH", "Repository paths collide on a case-insensitive filesystem.")
        size = self.info["files"].get(name)
        if type(size) is not int or size <= 0:
            raise AdapterError("ARTIFACT_SIZE_UNKNOWN", f"No positive file size for {name}.")
        if sum(self.sizes.values()) + size > self.budget:
            raise AdapterError("DOWNLOAD_BUDGET", f"{name} exceeds the remaining download budget.",
                               budget_bytes=self.budget, selected_bytes=sum(self.sizes.values()), file_bytes=size)
        emit(self.progress, "download", file=name, bytes=size, budget_bytes=self.budget,
             selected_bytes=sum(self.sizes.values()) + size)
        try:
            cached = hf_hub_download(self.info["repo_id"], filename=name,
                                     revision=self.info["revision"], endpoint=HUB)
        except (HfHubHTTPError, RequestException) as error:
            raise hub_error(error) from error
        if Path(cached).stat().st_size != size:
            raise AdapterError("ARTIFACT_SIZE_MISMATCH", f"Downloaded size differs from Hub metadata for {name}.")
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(cached, target)
        self.sizes[name] = size
        self.paths.add(path.as_posix().casefold())
        return target

    def weights(self):
        files = safe_weights(self.info)
        entry = self.get(files[0])
        if entry.suffix == ".json":
            weight_map = read_json(entry).get("weight_map")
            if not isinstance(weight_map, dict) or not weight_map:
                raise AdapterError("INVALID_METADATA", "The safetensors index has no weight map.")
            shards = [relative_path(name).as_posix() for name in weight_map.values()]
            if any(name not in files[1:] for name in shards):
                raise AdapterError("INVALID_METADATA", "The safetensors index refers to an unsupported shard.")
            for name in sorted(set(shards)):
                self.get(name)


def external_paths(path, root, download=None, model=None):
    model = whisper.read_graph(path) if model is None else model
    paths = set()
    for location, offset, length in whisper.external_files(model):
        name = path.parent.joinpath(relative_path(location)).relative_to(root).as_posix()
        if download is not None:
            download(name)
        data = whisper.existing_file(root, name)
        size = data.stat().st_size
        if offset >= size or (length and offset + length > size):
            raise AdapterError("INVALID_ONNX", f"External tensor range exceeds {name}.")
        paths.add(data)
    return paths


def open_graph(path):
    try:
        onnx.checker.check_model(str(path))
        options = ort.SessionOptions()
        options.intra_op_num_threads = min(os.cpu_count() or 1, 4)
        options.inter_op_num_threads = 1
        return ort.InferenceSession(str(path), sess_options=options, providers=["CPUExecutionProvider"])
    except Exception as error:
        raise AdapterError("ONNX_LOAD_FAILED", f"{path.name}: {error}") from error


def reuse_graphs(downloads, output, n_mels, frames, vocab):
    info = downloads.info
    encoders, decoders, failures = [], [], []
    paired = set()
    # Size is used to limit bytes before a compatible pair is found. Roles come from graph signatures.
    candidates = sorted(info["onnx_files"], key=lambda name: (info["files"][name] or float("inf"), name))
    for name in candidates:
        try:
            path = downloads.get(name)
            model = whisper.read_graph(path)
            graph = whisper.signature(model)
            if len(graph[0]) == 1:
                whisper.encoder_tensors(graph, n_mels, frames)
                encoders.append((path, graph))
            else:
                ids, conditioning, _ = whisper.decoder_tensors(graph, vocab)
                whisper.cache_contract([t for t in graph[0] if t not in (ids, conditioning)], graph[1])
                decoders.append((path, graph))
            for encoder, enc_graph in encoders:
                for decoder, dec_graph in decoders:
                    if (encoder, decoder) in paired:
                        continue
                    paired.add((encoder, decoder))
                    try:
                        bindings = whisper.graph_contract(enc_graph, dec_graph, n_mels, frames, vocab)
                        files = {encoder, decoder}
                        for candidate in (encoder, decoder):
                            files.update(external_paths(candidate, downloads.root, downloads.get))
                        enc_session, dec_session = open_graph(encoder), open_graph(decoder)
                        smoke_test(enc_session, dec_session, bindings, n_mels, frames, vocab)
                        for file in files:
                            target = output / file.relative_to(downloads.root)
                            target.parent.mkdir(parents=True, exist_ok=True)
                            shutil.copyfile(file, target)
                        return tuple(output / path.relative_to(downloads.root) for path in (encoder, decoder))
                    except AdapterError as error:
                        failures.append(f"{encoder.name} / {decoder.name}: {error}")
        except AdapterError as error:
            failures.append(f"{name}: {error}")
    raise AdapterError("NO_COMPATIBLE_ONNX", "No existing ONNX pair satisfies the Fillgi engine contract.",
                       attempts=failures)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def artifact_hashes(root):
    hashes = {}
    for path in sorted(root.rglob("*")):
        name = path.relative_to(root).as_posix()
        if path.is_symlink() or (hasattr(path, "is_junction") and path.is_junction()):
            raise AdapterError("UNSAFE_PATH", f"Package cannot contain links: {name}")
        if path.is_file() and name != PROVENANCE:
            relative_path(name)
            hashes[name] = sha256(path)
    return hashes


def write_json(path, data):
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def read_manifest(root):
    try:
        path = whisper.existing_file(root, MANIFEST)
        with path.open("rb") as file:
            m = tomllib.load(file)
        if (set(m) != {"id", "name", "family", "languages", "sample_rate", "streaming",
                      "files", "preprocess", "decoder", "tensors"}
                or m["family"] != "encoder-decoder" or m["streaming"] is not False
                or not isinstance(m["name"], str) or not m["name"]
                or not isinstance(m["languages"], list)
                or not all(isinstance(language, str) for language in m["languages"])
                or relative_path(m["id"]).name != m["id"]):
            raise ValueError("unexpected model fields")
        if (set(m["files"]) != {"encoder", "decoder", "tokenizer"}
                or set(m["preprocess"]) != {"type", "n_mels", "n_fft", "hop_length", "chunk_seconds"}
                or m["preprocess"]["type"] != "whisper-mel"
                or set(m["decoder"]) != {"start_token", "eos_token", "task_token", "language_token",
                                         "no_timestamps_token", "max_new_tokens"}
                or any(not isinstance(v, str) for k, v in m["decoder"].items() if k != "max_new_tokens")):
            raise ValueError("unexpected Whisper fields")
        if whisper.positive(m["decoder"]["max_new_tokens"], "max_new_tokens") > 224:
            raise ValueError("decoder token limit exceeds the adapter cap")
        prep = m["preprocess"]
        frames = whisper.preprocess_frames(m["sample_rate"], prep)
        return m, frames
    except (ValueError, TypeError, KeyError, OSError) as error:
        raise AdapterError("INVALID_MANIFEST", f"Invalid {MANIFEST}: {error}") from error


def sessions(root, manifest, frames, vocab):
    files = manifest["files"]
    paths = [whisper.existing_file(root, files[role]) for role in ("encoder", "decoder")]
    graphs = []
    for path in paths:
        model = whisper.read_graph(path)
        external_paths(path, root, model=model)
        graphs.append(whisper.signature(model))
    bindings = whisper.graph_contract(*graphs, manifest["preprocess"]["n_mels"], frames, vocab)
    if bindings != manifest["tensors"]:
        raise AdapterError("MANIFEST_TENSOR_MISMATCH", "Manifest tensor names do not match the ONNX graphs.")
    return tuple(open_graph(path) for path in paths)


def decoder_step(session, names, hidden, tokens, state):
    past = names.get("past_prefix")
    present = names.get("present_prefix")
    feed = {names["encoder_hidden_states"]: hidden, names["input_ids"]: np.array([tokens], dtype=np.int64)}
    outputs = [names["logits"]]
    first = not state
    if past:
        feed[names["use_cache_branch"]] = np.array([not first], dtype=np.bool_)
        for node in session.get_inputs():
            if node.name.startswith(past):
                if first:
                    state[node.name] = np.empty((1, node.shape[1], 0, node.shape[3]), dtype=np.float32)
                feed[node.name] = state[node.name]
                if first or ".encoder." not in node.name:
                    outputs.append(present + node.name[len(past):])
    logits, *caches = session.run(outputs, feed)
    for key, value in zip(outputs[1:], caches):
        state[past + key[len(present):]] = value
    return logits[0, -1].copy()


def smoke_test(encoder, decoder, names, mel_bins, frames, vocab):
    try:
        features = np.zeros((1, mel_bins, frames), dtype=np.float32)
        hidden = encoder.run([names["encoder_output"]], {names["input_features"]: features})[0]
        state = {}
        prefix = [0, 0]
        first = decoder_step(decoder, names, hidden, prefix, state)
        next_ids = [0] if names.get("past_prefix") else prefix + [0]
        second = decoder_step(decoder, names, hidden, next_ids, state)
        if any(x.shape != (vocab,) or not np.isfinite(x).all() for x in (first, second)):
            raise ValueError("missing or non-finite vocabulary logits")
    except Exception as error:
        raise AdapterError("ONNX_SMOKE_FAILED", f"Encoder/decoder smoke inference failed: {error}") from error


def check_tokenizer(root, manifest, vocab):
    path = whisper.existing_file(root, manifest["files"]["tokenizer"])
    tokenizer = Tokenizer.from_file(str(path))
    token_ids = tokenizer.get_vocab().values()
    cfg = manifest["decoder"]
    special = [cfg[key] for key in ("start_token", "eos_token", "task_token", "no_timestamps_token") if cfg[key]]
    if (not token_ids or max(token_ids) >= vocab or min(token_ids) < 0
            or not cfg["start_token"] or not cfg["eos_token"]
            or any(tokenizer.token_to_id(token) is None for token in special)):
        raise AdapterError("TOKENIZER_MISMATCH", "Tokenizer and decoder vocabulary or prompt tokens disagree.")
    return tokenizer


def validate(root, *, sample=None, expected=None, language=None, engine=None, progress=quiet):
    root = Path(root)
    emit(progress, "validate-artifacts")
    manifest, frames = read_manifest(root)
    provenance = read_json(whisper.existing_file(root, PROVENANCE))
    if artifact_hashes(root) != provenance.get("sha256"):
        raise AdapterError("INTEGRITY_FAILED", "Package artifacts do not match provenance SHA-256 checksums.")
    vocab = whisper.positive(provenance.get("vocab_size"), "vocab_size")
    check_tokenizer(root, manifest, vocab)
    emit(progress, "validate-onnx")
    encoder, decoder = sessions(root, manifest, frames, vocab)
    smoke_test(encoder, decoder, manifest["tensors"], manifest["preprocess"]["n_mels"], frames, vocab)
    report = {"id": manifest["id"], "artifacts": "pass", "onnx": "pass", "onnx_smoke_inference": "pass",
              "fillgi_engine": {"status": "skipped", "reason": "A WAV and expected transcript are required."}}
    if sample is not None:
        emit(progress, "validate-fillgi")
        report["fillgi_engine"] = validate_engine(root, sample, expected, language, engine)
    return report


def matches_transcript(text, expected):
    def normalize(value):
        value = unicodedata.normalize("NFKC", value).casefold()
        value = re.sub(r"['’]", "", value)
        return " ".join(re.findall(r"[^\W_]+", value))

    observed, wanted = normalize(text), normalize(expected)
    return bool(wanted and f" {wanted} " in f" {observed} ")


def validate_engine(root, sample, expected, language, engine):
    if not expected or not matches_transcript(expected, expected):
        raise AdapterError("EXPECTED_TRANSCRIPT_REQUIRED", "Provide an expected phrase from a real spoken WAV.")
    sample = Path(sample).resolve()
    if not sample.is_file():
        raise AdapterError("INVALID_SAMPLE", "The validation WAV is missing.")
    if engine is not None:
        command = [str(Path(engine).resolve())]
        workdir = None
    else:
        cargo = shutil.which("cargo")
        workdir = next((p for p in (Path.cwd(), *Path.cwd().parents)
                        if (p / "crates/fillgi-stt/examples/transcribe.rs").is_file()), None)
        if not cargo or workdir is None:
            raise AdapterError("ENGINE_REQUIRED", "Run from a Fillgi checkout with Cargo available or pass --engine.")
        command = [cargo, "run", "-p", "fillgi-stt", "--release", "--example", "transcribe", "--"]
    command.extend([str(root.resolve()), str(sample), "--threads", "4"])
    if language:
        command.extend(["--lang", language])
    try:
        proc = subprocess.run(command, cwd=workdir, capture_output=True, encoding="utf-8",
                              errors="replace", timeout=900, check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise AdapterError("ENGINE_RUN_FAILED", f"Unable to run Fillgi transcribe: {error}") from error
    if proc.returncode:
        raise AdapterError("ENGINE_RUN_FAILED", "Fillgi transcribe exited unsuccessfully.",
                           stderr=proc.stderr[-4000:], exit_code=proc.returncode)
    header, separator, transcript = proc.stdout.partition("\n\n")
    text = transcript.strip()
    if not separator or not any(line.startswith("전사:") for line in header.splitlines()):
        raise AdapterError("ENGINE_RUN_FAILED", "Fillgi did not emit a recognized transcription result.")
    if not matches_transcript(text, expected):
        raise AdapterError("TRANSCRIPT_MISMATCH", "Fillgi transcript does not contain the expected phrase.",
                           transcript=text, expected=expected)
    return {"status": "pass", "transcript": text, "expected_phrase": expected, "language": language,
            "sample_sha256": sha256(sample), "registry_open": "pass"}


@contextmanager
def publication_lock(parent):
    parent.mkdir(parents=True, exist_ok=True)
    lock = parent / ".fillgi-adapt.lock"
    created = False
    try:
        lock.mkdir()
        created = True
        yield
    except FileExistsError as error:
        if not created:
            raise AdapterError("OUTPUT_BUSY", f"Another adapter is publishing into {parent}.") from error
        raise
    finally:
        if created:
            lock.rmdir()


def publish(stage, destination):
    if os.path.lexists(destination):
        raise AdapterError("OUTPUT_EXISTS", f"Output already exists: {destination}")
    stage.rename(destination)


def convert(source, output, *, revision=None, budget=DEFAULT_BUDGET, strategy=None, sample=None,
            expected=None, language=None, engine=None, progress=quiet):
    emit(progress, "inspect")
    info = inspect(source, revision)
    proposal = plan(info)
    compatibility = info["compatibility"]
    if compatibility["status"] != "COMPATIBLE":
        raise AdapterError(compatibility["status"], " ".join(compatibility["reasons"]), compatibility=compatibility)
    strategies = proposal["strategies"]
    if strategy:
        strategies = [strategy] if strategy in strategies else []
    if not strategies:
        raise AdapterError("NO_CONVERSION_STRATEGY", "Repository has neither an eligible ONNX export nor safe source weights.")
    rate, mel, frames, vocab = whisper.settings(info)
    output = Path(output).absolute()
    with publication_lock(output.parent):
        return convert_locked(info, output, strategies, budget, rate, mel, frames, vocab,
                              sample, expected, language, engine, progress)


def convert_locked(info, output, strategies, budget, rate, mel, frames, vocab,
                   sample, expected, language, engine, progress):
    if os.path.lexists(output):
        raise AdapterError("OUTPUT_EXISTS", f"Output already exists: {output}")
    with tempfile.TemporaryDirectory(prefix=".fillgi-adapt-", dir=output.parent) as folder:
        stage = Path(folder) / "package"
        stage.mkdir()
        downloads = Downloads(info, Path(folder) / "source", budget, progress)
        for filename in ("config.json", *TOKENIZER_FILES):
            if filename in info["files"]:
                downloads.get(filename)
        tokenizer_path = stage / "tokenizer.json"
        try:
            tokenizer = whisper.build_tokenizer(downloads.root, tokenizer_path)
        except Exception as error:
            raise AdapterError("TOKENIZER_FAILED", f"Cannot build the Whisper tokenizer: {error}") from error
        decoder, languages = whisper.decoder_config(info, tokenizer, tokenizer_path, vocab)
        paths, original, fallback = None, None, None
        if "reuse-onnx" in strategies:
            emit(progress, "reuse-onnx")
            try:
                paths = reuse_graphs(downloads, stage / "graphs", mel["n_mels"], frames, vocab)
            except AdapterError as error:
                if "export-safetensors" not in strategies:
                    raise
                fallback = {"code": error.code, "message": str(error), **error.details}
                emit(progress, "fallback", **fallback)
        chosen = "reuse-onnx" if paths is not None else "export-safetensors"
        if paths is None:
            emit(progress, "export-safetensors")
            downloads.weights()
            graphs = stage / "onnx"
            graphs.mkdir()
            start_id = tokenizer.token_to_id(decoder["start_token"])
            encoder, decoder_path, original = whisper.export_onnx(
                downloads.root, graphs, mel["n_mels"], frames, start_id)
            paths = (encoder, decoder_path)
        bindings = whisper.graph_contract(
            *(whisper.signature(whisper.read_graph(path)) for path in paths), mel["n_mels"], frames, vocab)
        repo = info["repo_id"]
        # Encode the separator and hash the ID to avoid collisions across namespaces and Windows case folding.
        slug = re.sub(r"[^a-z0-9.-]", "-", repo.casefold())
        model_id = f"{slug[:70]}-{hashlib.sha256(repo.encode()).hexdigest()[:10]}"
        manifest = {"id": model_id, "name": repo, "family": "encoder-decoder", "languages": languages,
                    "sample_rate": rate, "streaming": False,
                    "files": {role: path.relative_to(stage).as_posix()
                              for role, path in zip(("encoder", "decoder", "tokenizer"), (*paths, tokenizer_path))},
                    "preprocess": mel, "decoder": decoder, "tensors": bindings}
        with (stage / MANIFEST).open("wb") as file:
            tomli_w.dump(manifest, file)
        tools = {name: version(name) for name in ("transformers", "onnx", "onnxruntime", "huggingface-hub")}
        if original is not None:
            tools["torch"] = version("torch")
        provenance = {"source": {key: info[key] for key in ("repo_id", "url", "revision", "license", "gated", "private")},
                      "converted_at": datetime.now(UTC).isoformat(), "strategy": chosen,
                      "adapter_version": __version__, "tools": tools, "vocab_size": vocab,
                      "source_files": downloads.sizes, "fallback": fallback, "sha256": artifact_hashes(stage)}
        write_json(stage / PROVENANCE, provenance)
        report = validate(stage, sample=sample, expected=expected, language=language, engine=engine, progress=progress)
        if sample is not None:
            from .speech import validate_speech

            emit(progress, "validate-onnx-speech")
            report.update(validate_speech(stage, manifest, frames, original, sample, expected, language))
        else:
            skipped = {"status": "skipped", "reason": "No validation WAV was supplied."}
            report.update(onnx_speech=skipped, original_comparison=skipped)
        provenance["validation"] = report
        write_json(stage / PROVENANCE, provenance)
        publish(stage, output)
    return {"output": str(output), "strategy": chosen, "revision": info["revision"], "validation": report}


def models_root():
    if os.name == "nt" and os.environ.get("APPDATA"):
        return Path(os.environ["APPDATA"]) / "io.github.remoen.fillgi" / "models"
    import sys

    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "io.github.remoen.fillgi" / "models"
    return Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share")) / "io.github.remoen.fillgi" / "models"


def install(package, *, sample, expected, language=None, engine=None, root=None, progress=quiet):
    package = Path(package).resolve()
    manifest, _ = read_manifest(package)
    root = Path(root).resolve() if root is not None else models_root().resolve()
    destination = root / manifest["id"]
    if root == package or package in root.parents:
        raise AdapterError("INVALID_INSTALL_ROOT", "The installation root must be outside the source package.")
    with publication_lock(root):
        if destination.exists():
            raise AdapterError("MODEL_ALREADY_INSTALLED", f"Model already installed: {manifest['id']}")
        for item in root.iterdir():
            if item.name.startswith(".") or not (item / MANIFEST).is_file():
                continue
            try:
                with (item / MANIFEST).open("rb") as file:
                    existing_id = tomllib.load(file).get("id")
            except (OSError, ValueError):
                continue
            if existing_id == manifest["id"]:
                raise AdapterError("MODEL_ALREADY_INSTALLED", f"Model ID already installed in {item.name}.")
        artifact_hashes(package)  # Reject links before copying.
        with tempfile.TemporaryDirectory(prefix=".fillgi-adapt-", dir=root) as folder:
            stage = Path(folder) / "model"
            shutil.copytree(package, stage, symlinks=True)
            report = validate(stage, sample=sample, expected=expected, language=language, engine=engine,
                              progress=progress)
            if report["fillgi_engine"]["status"] != "pass":
                raise AdapterError("ENGINE_VALIDATION_REQUIRED", "Fillgi inference must pass before installation.")
            provenance = read_json(stage / PROVENANCE)
            provenance["installation_validation"] = report
            write_json(stage / PROVENANCE, provenance)
            publish(stage, destination)
    return {"installed": str(destination), "validation": report}
