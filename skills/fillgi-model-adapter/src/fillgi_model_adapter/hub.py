"""Parse Hub sources, pin downloads, and classify model metadata."""

import json
import re
from pathlib import Path, PureWindowsPath
from urllib.parse import urlsplit

from huggingface_hub import HfApi, hf_hub_download
from huggingface_hub.errors import GatedRepoError, HfHubHTTPError, RepositoryNotFoundError, RevisionNotFoundError
from huggingface_hub.utils import HFValidationError, validate_repo_id
from requests import RequestException

HUB = "https://huggingface.co"
METADATA = ("config.json", "preprocessor_config.json", "processor_config.json",
            "tokenizer_config.json", "generation_config.json")
TOKENIZER_FILES = ("tokenizer.json", "vocab.json", "merges.txt", "normalizer.json",
                   "special_tokens_map.json", "added_tokens.json", "tokenizer_config.json")
METADATA_LIMIT = 8 * 1024 * 1024


class AdapterError(Exception):
    def __init__(self, code, message, **details):
        super().__init__(message)
        self.code = code
        self.details = details


def parse_source(source, revision=None):
    source = source.strip()
    try:
        url = urlsplit(source)
        if url.scheme or url.netloc:
            if (url.scheme != "https" or url.netloc.casefold() != "huggingface.co"
                    or "?" in source or "#" in source):
                raise ValueError
            source = url.path.removeprefix("/").removesuffix("/")
        if not re.fullmatch(r"[\w.-]+/[\w.-]+", source, re.ASCII):
            raise ValueError
        validate_repo_id(source)
        if revision is not None and (not revision or len(revision) > 200
                                     or re.search(r"[\x00-\x20\\]", revision)):
            raise ValueError
    except (ValueError, HFValidationError) as error:
        raise AdapterError("INVALID_SOURCE", "Enter a Hugging Face model URL or namespace/model and an optional revision.") from error
    return source, revision


def relative_path(value):
    """Accept only portable, unambiguous relative paths."""
    if not isinstance(value, str):
        raise AdapterError("UNSAFE_PATH", "Expected a relative file path.")
    parts = value.split("/")
    if any(part in ("", ".", "..") or part.endswith((".", " "))
           or re.search(r'[<>:"\\|?*\x00-\x1f]', part)
           or PureWindowsPath(part).is_reserved() for part in parts):
        raise AdapterError("UNSAFE_PATH", f"Unsafe relative path: {value!r}")
    return Path(*parts)


def read_json(path):
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        if not isinstance(data, dict):
            raise ValueError("expected an object")
        return data
    except (OSError, UnicodeError, ValueError) as error:
        raise AdapterError("INVALID_METADATA", f"Cannot read JSON object {path.name}: {error}") from error


def assess(config, pipeline_tag, *, tags=()):
    kind = config.get("model_type")
    architectures = config.get("architectures") or []
    if not isinstance(architectures, list) or not all(isinstance(x, str) for x in architectures):
        raise AdapterError("INVALID_METADATA", "config.json architectures must be a list of names.")
    architecture = " ".join(architectures).lower()
    tags = {tag.casefold() for tag in tags}
    result = {"model_type": kind, "family": None, "status": "UNKNOWN",
              "reasons": [], "required_engine_changes": []}
    if pipeline_tag and pipeline_tag != "automatic-speech-recognition":
        return dict(result, status="INVALID_MODEL", reasons=[f"Pipeline is {pipeline_tag}, not ASR."])
    if kind == "whisper":
        result["family"] = "encoder-decoder"
        if config.get("auto_map"):
            return dict(result, status="ADAPTER_REQUIRED",
                        reasons=["Custom Hub code is declared. A supported local implementation is required."])
        if config.get("is_encoder_decoder") is False or (architectures and
                                                        "WhisperForConditionalGeneration" not in architectures):
            return dict(result, status="INVALID_MODEL", reasons=["The configuration does not describe Whisper ASR generation."])
        return dict(result, status="COMPATIBLE", reasons=["Whisper ASR candidate. Graph and inference checks are pending."])
    if any(hint in architecture for hint in ("classification", "embedding", "featureextraction")):
        return dict(result, status="INVALID_MODEL", reasons=["The model architecture does not provide ASR decoding."])
    if ("forctc" in architecture or (not architectures and kind in ("wav2vec2", "hubert", "unispeech"))
            or (not kind and pipeline_tag == "automatic-speech-recognition" and "ctc" in tags)):
        family, changes = "ctc", ["CTC recognizer, waveform preprocessing and blank/token collapse"]
    elif (kind in ("parakeet", "rnnt") or any(x in architecture for x in ("transducer", "parakeet", "rnnt"))
          or (not kind and pipeline_tag == "automatic-speech-recognition" and tags & {"transducer", "rnnt", "tdt"})):
        family, changes = "transducer", ["Transducer encoder, prediction/joint network and search"]
    elif kind and (pipeline_tag or architecture):
        family, changes = ("encoder-decoder" if config.get("is_encoder_decoder") else None,
                           ["Architecture-specific preprocessing, recognizer and decoding"])
    else:
        return dict(result, reasons=["Insufficient architecture or task metadata."])
    return dict(result, status="ENGINE_UNSUPPORTED", family=family,
                reasons=[f"Fillgi implements only Whisper ASR. Detected {family or kind or architecture}."],
                required_engine_changes=changes)


def hub_error(error):
    if isinstance(error, GatedRepoError):
        return AdapterError("ACCESS_REQUIRED", "Accept the repository terms and authenticate with Hugging Face.")
    if isinstance(error, RevisionNotFoundError):
        return AdapterError("REVISION_NOT_FOUND", "The requested Hugging Face revision does not exist.")
    if isinstance(error, RepositoryNotFoundError):
        return AdapterError("MODEL_NOT_FOUND_OR_PRIVATE", "The repository is missing or your account cannot access it.")
    status = getattr(getattr(error, "response", None), "status_code", None)
    return AdapterError("HUB_REQUEST_FAILED", "Hugging Face request failed.", http_status=status)


def inspect(source, revision=None, *, api=None, download=hf_hub_download):
    repo, revision = parse_source(source, revision)
    api = api if api is not None else HfApi(endpoint=HUB)
    try:
        info = api.model_info(repo, revision=revision, files_metadata=True)
        if not isinstance(info.sha, str) or not re.fullmatch(r"[0-9a-f]{40}", info.sha):
            raise AdapterError("INVALID_METADATA", "Hub did not return a full commit SHA.")
        files = {entry.rfilename: entry.size for entry in info.siblings or []}
        metadata = {}
        for name in METADATA:
            if name in files:
                if not isinstance(files[name], int) or not 0 <= files[name] <= METADATA_LIMIT:
                    raise AdapterError("METADATA_SIZE", f"Missing or excessive size for {name}.")
                path = Path(download(repo, filename=name, revision=info.sha, endpoint=HUB))
                if path.stat().st_size > METADATA_LIMIT:
                    raise AdapterError("METADATA_SIZE", f"Downloaded metadata is too large: {name}.")
                metadata[name] = read_json(path)
    except (HfHubHTTPError, RequestException) as error:
        raise hub_error(error) from error

    config = metadata.get("config.json", {})
    tokenizer = metadata.get("tokenizer_config.json", {})
    preprocess = metadata.get("preprocessor_config.json", {})
    card = info.card_data
    license_name = getattr(card, "license", None)
    languages = getattr(card, "language", None) or []
    if isinstance(languages, str):
        languages = [languages]
    combined = dict(config)
    if any(data.get("auto_map") for data in metadata.values()):
        combined["auto_map"] = True
    tags = getattr(info, "tags", None) or []
    return {
        "repo_id": repo, "url": f"{HUB}/{repo}", "requested_revision": revision, "revision": info.sha,
        "pipeline_tag": info.pipeline_tag, "gated": info.gated, "private": info.private,
        "license": license_name, "languages": languages, "files": files, "tags": tags,
        "library": getattr(info, "library_name", None),
        "onnx_files": sorted(name for name in files if name.lower().endswith(".onnx")),
        "total_known_bytes": sum(size for size in files.values() if isinstance(size, int)),
        "tokenizer_type": tokenizer.get("tokenizer_class"), "sample_rate": preprocess.get("sampling_rate"),
        "missing_metadata": [name for name in METADATA if name not in metadata],
        "remote_code_declared": bool(combined.get("auto_map")), "metadata": metadata,
        "compatibility": assess(combined, info.pipeline_tag, tags=tags),
    }


def safe_weights(info):
    """Return the Transformers safetensors entry point and any candidate shards."""
    files = info["files"]
    if "model.safetensors" in files:
        return ["model.safetensors"]
    if "model.safetensors.index.json" in files:
        return ["model.safetensors.index.json", *sorted(
            name for name in files if "/" not in name and name.endswith(".safetensors"))]
    return []


def plan(info):
    strategies = []
    if info["compatibility"]["status"] == "COMPATIBLE":
        if info["onnx_files"]:
            strategies.append("reuse-onnx")
        if safe_weights(info):
            strategies.append("export-safetensors")
    return {"repo_id": info["repo_id"], "revision": info["revision"], "compatibility": info["compatibility"],
            "strategies": strategies, "onnx_candidates": {
                name: info["files"][name] for name in info["onnx_files"]},
            "safetensors_candidates": {name: info["files"][name] for name in safe_weights(info)},
            "missing_metadata": info["missing_metadata"], "license": info["license"], "gated": info["gated"]}
