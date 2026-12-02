# 모델 매니페스트 (`fillgi.model.toml`)

모델 폴더마다 하나. 엔진(`crates/fillgi-stt`)은 이 파일만 보고 모델을 어떻게 돌릴지 정한다.
모델 변환 스킬(`skills/fillgi-model-adapter`)의 산출물도 이 형식을 따른다.

```
models/
└─ whisper-small/
   ├─ fillgi.model.toml
   ├─ onnx/encoder_model_quantized.onnx
   ├─ onnx/decoder_model_merged_quantized.onnx
   └─ tokenizer.json
```

## 예시 (Whisper)

```toml
id = "whisper-small"              # 폴더 안에서 유일. 경로 구분자(/ \) 불가
name = "Whisper small (int8)"     # 화면에 보이는 이름
family = "encoder-decoder"        # ctc | encoder-decoder | transducer
languages = []                    # BCP-47. 비우면 다국어(자동 감지)
sample_rate = 16000
streaming = false

[files]                           # 모델 폴더 기준 상대 경로
encoder = "onnx/encoder_model_quantized.onnx"
decoder = "onnx/decoder_model_merged_quantized.onnx"
tokenizer = "tokenizer.json"      # HuggingFace tokenizers 형식

[preprocess]
type = "whisper-mel"
n_mels = 80                       # large-v3 계열은 128
```

`[preprocess]`, `[decoder]`, `[tensors]`는 생략하면 아래 기본값(Whisper / HuggingFace optimum export 기준)을 쓴다.
모르는 키가 있으면 오타로 보고 로드를 거부한다.

## 필드

### 최상위

| 키            | 필수 | 기본값  | 설명                                      |
| ------------- | ---- | ------- | ----------------------------------------- |
| `id`          | O    |         | 모델 식별자 (`SessionConfig.modelId`)     |
| `name`        | O    |         | 표시 이름                                 |
| `family`      | O    |         | 파이프라인 종류                           |
| `languages`   |      | `[]`    | 지원 언어. 비우면 다국어                  |
| `sample_rate` |      | `16000` | 모델 입력 샘플레이트                      |
| `streaming`   |      | `false` | `true`면 스트리밍 모델 (아직 엔진 미지원) |

### `[files]`

| 키          | 쓰는 패밀리     | 설명                                                                                                        |
| ----------- | --------------- | ----------------------------------------------------------------------------------------------------------- |
| `encoder`   | encoder-decoder | 인코더 그래프                                                                                               |
| `decoder`   | encoder-decoder | 디코더 그래프. KV캐시가 합쳐진 `decoder_model_merged*.onnx` 권장. 캐시 입력이 없는 디코더도 동작하지만 느림 |
| `model`     | ctc             | 단일 그래프 (지원 예정)                                                                                     |
| `tokenizer` | 전부            | `tokenizer.json`                                                                                            |

가중치가 2GB를 넘는 그래프는 옆에 `*.onnx_data` 파일이 같이 있어야 한다 (ONNX Runtime이 자동으로 읽음).

### `[preprocess]`

| `type`        | 키 (기본값)                                                            | 설명                                                      |
| ------------- | ---------------------------------------------------------------------- | --------------------------------------------------------- |
| `whisper-mel` | `n_mels` (80), `n_fft` (400), `hop_length` (160), `chunk_seconds` (30) | Whisper log-mel. 입력 `[1, n_mels, chunk_seconds*sr/hop]` |
| `raw`         | `normalize` (false)                                                    | 파형 그대로 (wav2vec2 등, 지원 예정)                      |

### `[decoder]` (encoder-decoder)

| 키                    | 기본값                                                               |
| --------------------- | -------------------------------------------------------------------- |
| `max_new_tokens`      | `224`                                                                |
| `start_token`         | `<\|startoftranscript\|>`                                            |
| `eos_token`           | `<\|endoftext\|>`                                                    |
| `language_token`      | `<\|{lang}\|>` (토크나이저에 없으면 언어 토큰 생략 → 영어 전용 모델) |
| `task_token`          | `<\|transcribe\|>` (빈 문자열이면 생략)                              |
| `no_timestamps_token` | `<\|notimestamps\|>` (빈 문자열이면 생략)                            |

### `[tensors]` (그래프 입출력 이름)

| 키                      | 기본값                  |
| ----------------------- | ----------------------- |
| `input_features`        | `input_features`        |
| `encoder_output`        | `last_hidden_state`     |
| `input_ids`             | `input_ids`             |
| `encoder_hidden_states` | `encoder_hidden_states` |
| `logits`                | `logits`                |
| `use_cache_branch`      | `use_cache_branch`      |
| `past_prefix`           | `past_key_values.`      |
| `present_prefix`        | `present.`              |

KV캐시 입력(`past_prefix`로 시작하는 입력)은 엔진이 그래프에서 자동으로 찾는다.
`past_key_values.N.decoder.key` ↔ `present.N.decoder.key` 처럼 접두사만 바꾼 출력이 있어야 한다.

## 그래프 조건 (encoder-decoder)

- 입력과 KV캐시는 float32 (가중치는 int8/q4 양자화돼도 됨. `*_fp16.onnx`는 안 됨)
- 인코더: `input_features [batch, n_mels, frames]` → `last_hidden_state`
- 디코더: `input_ids [batch, seq]`, `encoder_hidden_states`, (선택) KV캐시 `[batch, heads, seq, head_dim]`, (선택) `use_cache_branch [1]` bool → `logits [batch, seq, vocab]`
- HuggingFace `optimum-cli export onnx --task automatic-speech-recognition-with-past` 결과물이 그대로 맞음
