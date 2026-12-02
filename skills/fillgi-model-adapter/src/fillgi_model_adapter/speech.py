"""Run identical greedy decoding on ONNX and the original Whisper checkpoint."""

import wave

import numpy as np
from transformers import WhisperFeatureExtractor

from . import whisper
from .hub import AdapterError
from .pipeline import check_tokenizer, decoder_step, matches_transcript, read_json, sessions


def features_from_wav(sample, manifest):
    with wave.open(str(sample), "rb") as wav:
        if wav.getnchannels() != 1 or wav.getsampwidth() != 2 or wav.getframerate() != manifest["sample_rate"]:
            return None
        mel = manifest["preprocess"]
        samples = mel["chunk_seconds"] * manifest["sample_rate"]
        if not 0 < wav.getnframes() <= samples:
            return None
        audio = np.frombuffer(wav.readframes(samples), dtype="<i2").astype(np.float32) / 32768
    extractor = WhisperFeatureExtractor(feature_size=mel["n_mels"], sampling_rate=manifest["sample_rate"],
                                        hop_length=mel["hop_length"], chunk_length=mel["chunk_seconds"],
                                        n_fft=mel["n_fft"])
    return extractor(audio, sampling_rate=manifest["sample_rate"], return_tensors="np").input_features


def tokens_for_speech(step, tokenizer, added, config, language):
    token_id = tokenizer.token_to_id
    eos = token_id(config["eos_token"])
    prompt = [token_id(config["start_token"])]
    language_tokens = {match.group(1): entry["id"] for entry in added
                       if (match := whisper.LANGUAGE.fullmatch(entry["content"]))}
    if config["language_token"] and language_tokens:
        if language:
            lang = language.replace("_", "-").split("-")[0].lower()
            if lang not in language_tokens:
                raise AdapterError("INVALID_LANGUAGE", f"Tokenizer does not provide language {lang}.")
            prompt.append(language_tokens[lang])
        else:
            scores = step(prompt, {})
            prompt.append(max(language_tokens.values(), key=lambda i: scores[i]))
        if config["task_token"]:
            prompt.append(token_id(config["task_token"]))
    if config["no_timestamps_token"]:
        prompt.append(token_id(config["no_timestamps_token"]))
    suppress = [entry["id"] for entry in added if entry["id"] != eos]
    state, tokens = {}, []
    for _ in range(config["max_new_tokens"]):
        logits = step(prompt + tokens, state)
        logits[suppress] = -np.inf
        token = int(np.argmax(logits))
        if token == eos:
            break
        tokens.append(token)
        # Keep the same loop cut as the Fillgi recognizer.
        for period in range(1, 9):
            span = period * (10 if period == 1 else 4)
            if len(tokens) >= span and tokens[-span:] == tokens[-span:-span + period] * (span // period):
                return tokens[:len(tokens) - span + period]
    return tokens


def validate_speech(root, manifest, frames, original, sample, expected, language):
    skipped = {"status": "skipped", "reason": "No PCM16 mono validation WAV at the model sample rate and within one chunk."}
    report = {"onnx_speech": skipped, "original_comparison": skipped}
    if sample is None:
        return report
    try:
        features = features_from_wav(sample, manifest)
    except (EOFError, wave.Error):
        return report
    if features is None:
        return report
    provenance = read_json(root / "provenance.json")
    vocab = provenance["vocab_size"]
    tokenizer = check_tokenizer(root, manifest, vocab)
    added = read_json(root / manifest["files"]["tokenizer"]).get("added_tokens", [])
    encoder, decoder = sessions(root, manifest, frames, vocab)
    names = manifest["tensors"]
    hidden = encoder.run([names["encoder_output"]], {names["input_features"]: features})[0]

    def onnx_step(ids, state):
        if state and names.get("past_prefix"):
            ids = ids[-1:]
        return decoder_step(decoder, names, hidden, ids, state)

    cfg = manifest["decoder"]
    ids = tokens_for_speech(onnx_step, tokenizer, added, cfg, language)
    transcript = tokenizer.decode(ids, skip_special_tokens=True).strip()
    if not matches_transcript(transcript, expected):
        raise AdapterError("ONNX_TRANSCRIPT_MISMATCH", "ONNX transcript does not contain the expected phrase.",
                           transcript=transcript, expected=expected)
    report["onnx_speech"] = {"status": "pass", "transcript": transcript, "token_count": len(ids)}
    if original is None:
        report["original_comparison"] = {"status": "skipped", "reason": "No source checkpoint was loaded for ONNX reuse."}
        return report
    import torch

    with torch.no_grad():
        hidden = original.model.encoder(torch.from_numpy(features), return_dict=False)[0]

        def torch_step(ids, _state):
            output = original.model.decoder(input_ids=torch.tensor([ids]), encoder_hidden_states=hidden,
                                            use_cache=False, return_dict=False)[0]
            return original.proj_out(output)[0, -1].numpy().copy()

        original_ids = tokens_for_speech(torch_step, tokenizer, added, cfg, language)
    if original_ids != ids:
        raise AdapterError("ORIGINAL_TRANSCRIPT_MISMATCH", "ONNX and PyTorch greedy token sequences differ.",
                           onnx_transcript=transcript, original_transcript=tokenizer.decode(original_ids, True))
    report["original_comparison"] = {"status": "pass", "identical_token_ids": True, "token_count": len(ids)}
    return report
