import json
from types import SimpleNamespace

import onnx
import pytest
from onnx import TensorProto, helper
from tokenizers import Tokenizer, models

from fillgi_model_adapter import pipeline, whisper
from fillgi_model_adapter.hub import AdapterError, assess, inspect, parse_source, relative_path
from fillgi_model_adapter.pipeline import matches_transcript, publish
from fillgi_model_adapter.whisper import Tensor, graph_contract


@pytest.mark.parametrize("source", ["org/whisper-tiny", "https://huggingface.co/org/whisper-tiny/"])
def test_source_and_revision(source):
    assert parse_source(source, "refs/pr/1") == ("org/whisper-tiny", "refs/pr/1")


@pytest.mark.parametrize("source", [
    "http://huggingface.co/org/model", "https://huggingface.co.evil/org/model",
    "https://user@huggingface.co/org/model", "https://huggingface.co/org/model/tree/main",
    "https://huggingface.co/org%2fmodel", "https://huggingface.co/org/model?x=1", "org/../model",
])
def test_rejects_bad_source(source):
    with pytest.raises(AdapterError, match="Hugging Face"):
        parse_source(source)


@pytest.mark.parametrize("path", ["../model.onnx", "sub/../model", "/etc/passwd", "a\\b", "C:/model", "CON.txt", "a//b"])
def test_rejects_unsafe_path(path):
    with pytest.raises(AdapterError):
        relative_path(path)


@pytest.mark.parametrize(("cfg", "tag", "status"), [
    ({"model_type": "whisper"}, "automatic-speech-recognition", "COMPATIBLE"),
    ({"model_type": "whisper", "auto_map": {"AutoModel": "custom.Model"}}, None, "ADAPTER_REQUIRED"),
    ({"model_type": "wav2vec2", "architectures": ["Wav2Vec2ForCTC"]}, None, "ENGINE_UNSUPPORTED"),
    ({"model_type": "parakeet"}, "automatic-speech-recognition", "ENGINE_UNSUPPORTED"),
    ({"model_type": "whisper"}, "audio-classification", "INVALID_MODEL"),
    ({"model_type": "wav2vec2", "architectures": ["Wav2Vec2ForSequenceClassification"]}, None, "INVALID_MODEL"),
    ({}, None, "UNKNOWN"),
])
def test_assesses_metadata(cfg, tag, status):
    assert assess(cfg, tag)["status"] == status


def test_classifies_tagged_asr_repository_without_transformers_config():
    result = assess({}, "automatic-speech-recognition", tags=["NeMo", "Transducer", "TDT"])
    assert result["status"] == "ENGINE_UNSUPPORTED"
    assert result["model_type"] is None
    assert result["family"] == "transducer"
    assert result["required_engine_changes"]


def test_inspection_pins_downloads_and_reports_missing(tmp_path):
    config = tmp_path / "config.json"
    config.write_text(json.dumps({"model_type": "whisper"}))
    sha = "a" * 40
    info = SimpleNamespace(
        sha=sha, pipeline_tag="automatic-speech-recognition", card_data=None, gated=False,
        private=False, siblings=[SimpleNamespace(rfilename="config.json", size=20)],
    )

    def download(repo, *, filename, revision, **kwargs):
        assert (repo, filename, revision) == ("owner/model", "config.json", sha)
        return str(config)

    result = inspect("owner/model", "feature", api=SimpleNamespace(model_info=lambda *a, **kw: info),
                     download=download)
    assert result["revision"] == sha
    assert "preprocessor_config.json" in result["missing_metadata"]


def test_graph_contract_uses_metadata_and_actual_tensor_names():
    encoder = (
        [Tensor("audio", 1, (None, 128, 3000))],
        [Tensor("encoded", 1, (None, 1500, 384))],
    )
    decoder = (
        [Tensor("ids", 7, (None, None)), Tensor("conditioning", 1, (None, 1500, 384))],
        [Tensor("scores", 1, (None, None, 51866))],
    )
    assert graph_contract(encoder, decoder, 128, 3000, 51866)["encoder_hidden_states"] == "conditioning"
    with pytest.raises(AdapterError):
        graph_contract(encoder, decoder, 80, 3000, 51866)
    with pytest.raises(AdapterError):
        graph_contract(encoder, ([*decoder[0], Tensor("mask", 7, (None, None))], decoder[1]), 128, 3000, 51866)


def test_publish_never_overwrites_existing_output(tmp_path):
    stage = tmp_path / "stage"
    stage.mkdir()
    (stage / "new").touch()
    target = tmp_path / "model"
    target.mkdir()
    (target / "old").touch()
    with pytest.raises(AdapterError):
        publish(stage, target)
    assert (target / "old").is_file()
    assert (stage / "new").is_file()


def test_transcript_match_requires_speech_content():
    assert matches_transcript("Mister Quilter, the apostle!", "Mister Quilter the apostle")
    assert not matches_transcript("unrelated words", "Mister Quilter the apostle")
    assert not matches_transcript("", "Mister Quilter the apostle")


def test_cache_contract_does_not_depend_on_standard_prefixes():
    cache = ("0.encoder.key", "0.encoder.value", "0.decoder.key", "0.decoder.value")
    inputs = [Tensor("flag", 9, (1,)), *[Tensor("before/" + k, 1, (1, 2, None, 4)) for k in cache]]
    outputs = [Tensor("after/" + k, 1, (1, 2, None, 4)) for k in cache]
    assert whisper.cache_contract(inputs, outputs) == {
        "use_cache_branch": "flag", "past_prefix": "before/", "present_prefix": "after/",
    }
    with pytest.raises(AdapterError, match="cache output"):
        whisper.cache_contract(inputs, outputs[:-1])


def test_onnx_external_location_is_validated_before_loading():
    tensor = TensorProto()
    tensor.data_location = TensorProto.EXTERNAL
    entry = tensor.external_data.add()
    entry.key, entry.value = "location", "../outside.bin"
    with pytest.raises(AdapterError, match="Unsafe relative path"):
        list(whisper.external_files(tensor))


@pytest.fixture
def package_source(tmp_path, monkeypatch):
    root = tmp_path / "hub"
    root.mkdir()
    config = {"model_type": "whisper", "num_mel_bins": 2, "vocab_size": 4, "max_source_positions": 2,
              "max_target_positions": 16, "decoder_start_token_id": 0, "eos_token_id": 1}
    prep = {"sampling_rate": 2, "feature_size": 2, "n_fft": 2, "hop_length": 1, "chunk_length": 2}
    (root / "config.json").write_text(json.dumps(config), encoding="utf-8")
    Tokenizer(models.WordLevel({"<|startoftranscript|>": 0, "<|endoftext|>": 1,
                                "<|notimestamps|>": 2, "speech": 3})).save(str(root / "tokenizer.json"))

    def save(graph, name):
        model = helper.make_model(graph, ir_version=9, opset_imports=[helper.make_opsetid("", 17)])
        onnx.save(model, root / name)

    value = helper.make_tensor_value_info
    save(helper.make_graph([helper.make_node("Identity", ["waveform"], ["context"])], "encoder",
                           [value("waveform", 1, (1, 2, 4))], [value("context", 1, (1, 2, 4))]),
         "first.onnx")
    scores = helper.make_tensor("table", 1, (4, 4), [0] * 16)
    save(helper.make_graph([helper.make_node("Gather", ["table", "sequence"], ["scores"])], "decoder",
                           [value("sequence", 7, (1, "length")), value("conditioning", 1, (1, 2, 4))],
                           [value("scores", 1, (1, "length", 4))], initializer=[scores]),
         "second.onnx")
    info = {"repo_id": "test/whisper", "revision": "b" * 40, "url": "https://huggingface.co/test/whisper",
            "license": None, "gated": False, "private": False, "languages": [], "missing_metadata": [],
            "compatibility": assess(config, None),
            "metadata": {"config.json": config, "preprocessor_config.json": prep},
            "onnx_files": ["first.onnx", "second.onnx"],
            "files": {p.name: p.stat().st_size for p in root.iterdir()}}
    monkeypatch.setattr(pipeline, "inspect", lambda *args: info)
    monkeypatch.setattr(pipeline, "hf_hub_download", lambda repo, filename, **kwargs: str(root / filename))
    return tmp_path / "package"


def test_onnx_reuse_builds_a_valid_package_and_detects_tampering(package_source):
    result = pipeline.convert("test/whisper", package_source)
    assert result["strategy"] == "reuse-onnx"
    assert result["validation"]["onnx_smoke_inference"] == "pass"
    assert result["validation"]["fillgi_engine"]["status"] == "skipped"
    manifest, _ = pipeline.read_manifest(package_source)
    assert manifest["tensors"]["input_features"] == "waveform"
    assert manifest["preprocess"]["n_mels"] == 2
    (package_source / "tokenizer.json").write_text("{}", encoding="utf-8")
    with pytest.raises(AdapterError, match="SHA-256"):
        pipeline.validate(package_source)


def test_conversion_failure_does_not_publish(package_source):
    with pytest.raises(AdapterError) as error:
        pipeline.convert("test/whisper", package_source, budget=1)
    assert error.value.code == "DOWNLOAD_BUDGET"
    assert not package_source.exists()
    assert not list(package_source.parent.glob(".fillgi-adapt*"))


def test_install_checks_speech_and_duplicate_ids(package_source, monkeypatch):
    pipeline.convert("test/whisper", package_source)
    root = package_source.parent / "models"
    sample = package_source.parent / "sample.wav"
    sample.write_bytes(b"placeholder")
    monkeypatch.setattr(pipeline.subprocess, "run", lambda *a, **kw:
                        SimpleNamespace(returncode=0, stdout="전사: 1.0초\n\nunrelated", stderr=""))
    with pytest.raises(AdapterError, match="expected phrase"):
        pipeline.install(package_source, sample=sample, expected="actual speech", engine="test-engine", root=root)
    assert not list(root.iterdir())
    monkeypatch.setattr(pipeline.subprocess, "run", lambda *a, **kw:
                        SimpleNamespace(returncode=0, stdout="전사: 1.0초\n\nactual speech", stderr=""))
    result = pipeline.install(package_source, sample=sample, expected="actual speech", engine="test-engine", root=root)
    assert result["validation"]["fillgi_engine"]["status"] == "pass"
    next(root.iterdir()).rename(root / "different-folder")
    with pytest.raises(AdapterError) as error:
        pipeline.install(package_source, sample=sample, expected="actual speech", engine="test-engine", root=root)
    assert error.value.code == "MODEL_ALREADY_INSTALLED"


def test_export_accepts_dynamic_decoder_sequences(tmp_path):
    torch = pytest.importorskip("torch")
    from transformers import WhisperConfig, WhisperForConditionalGeneration

    config = WhisperConfig(vocab_size=8, num_mel_bins=4, d_model=8, encoder_layers=1,
                           decoder_layers=1, encoder_attention_heads=2, decoder_attention_heads=2,
                           encoder_ffn_dim=16, decoder_ffn_dim=16, max_source_positions=4,
                           max_target_positions=16, pad_token_id=0, bos_token_id=1,
                           eos_token_id=2, decoder_start_token_id=1)
    source = tmp_path / "source"
    WhisperForConditionalGeneration(config).save_pretrained(source, safe_serialization=True)
    enc, dec, model = whisper.export_onnx(source, tmp_path, 4, 8, 1)
    encoder, decoder = pipeline.open_graph(enc), pipeline.open_graph(dec)
    names = whisper.graph_contract(whisper.signature(whisper.read_graph(enc)),
                                   whisper.signature(whisper.read_graph(dec)), 4, 8, 8)
    pipeline.smoke_test(encoder, decoder, names, 4, 8, 8)
    features = torch.zeros((1, 4, 8))
    with torch.no_grad():
        hidden = model.model.encoder(features, return_dict=False)[0]
        for length in (1, 3, 6):
            sequence = torch.ones((1, length), dtype=torch.long)
            expected = model.proj_out(model.model.decoder(
                input_ids=sequence, encoder_hidden_states=hidden, use_cache=False, return_dict=False)[0])
            actual = decoder.run([names["logits"]], {names["input_ids"]: sequence.numpy(),
                                                     names["encoder_hidden_states"]: hidden.numpy()})[0]
            torch.testing.assert_close(torch.from_numpy(actual), expected, atol=1e-5, rtol=1e-4)
