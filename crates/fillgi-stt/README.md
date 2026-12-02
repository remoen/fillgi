# fillgi-stt

ort(ONNX Runtime) 기반 로컬 STT 엔진. Tauri에 의존하지 않음.
모델 폴더의 `fillgi.model.toml`을 읽고, 아키텍처 패밀리별 파이프라인으로 오디오를 텍스트로 바꾼다.

| 패밀리          | 상태    | 모델 예                         |
| --------------- | ------- | ------------------------------- |
| encoder-decoder | ✅      | Whisper (tiny ~ large-v3-turbo) |
| ctc             | 🔜 예정 | wav2vec2, SenseVoice            |
| transducer      | 🔜 예정 | Zipformer, Parakeet             |

## 구조

```
src/
├─ manifest.rs    fillgi.model.toml 파싱 (docs/model-manifest.md)
├─ registry.rs    모델 폴더 스캔 -> ModelInfo (list_models)
├─ recognizer.rs  Recognizer trait, family별 로드, ONNX 세션 생성
├─ whisper.rs     encoder-decoder: mel -> encoder -> decoder(KV캐시) 반복 -> 토크나이저
├─ mel.rs         Whisper log-mel (HuggingFace WhisperFeatureExtractor와 같은 계산)
├─ audio.rs       모노 변환, 리샘플(48k -> 16k), 입력 레벨
└─ stream.rs      실시간: 마이크 조각 -> partial / final 이벤트
```

## src-tauri에서 쓰는 법

```rust
use fillgi_stt::{registry, recognizer, LoadOptions, StreamConfig, StreamEvent, StreamingTranscriber};

// list_models
let (models, _broken) = registry::scan(&models_dir)?;
let infos: Vec<_> = models.iter().map(|m| m.info.clone()).collect(); // Serialize = 프론트 ModelInfo

// start_session (모델 로드는 무거우니 별도 스레드에서)
let model = models.iter().find(|m| m.info.id == config.model_id).unwrap();
let recognizer = recognizer::load(model, &LoadOptions::default())?;
let mut st = StreamingTranscriber::new(recognizer, StreamConfig {
    input_sample_rate: device_rate,  // 마이크 샘플레이트
    language: config.language,       // None = 자동 감지
    ..Default::default()
});

// 마이크 콜백에서 받은 모노 f32 (멀티채널이면 audio::downmix 먼저)
let (level, events) = st.push(&samples)?;   // level -> audio:level 이벤트
for e in events {
    match e {
        StreamEvent::Partial { text, start_ms } => { /* transcript:partial + sessionId */ }
        StreamEvent::Final { id, text, start_ms, end_ms } => { /* transcript:final + sessionId */ }
    }
}

// stop_session
let events = st.flush()?;  // 남은 오디오 확정
```

- `push`는 전사가 끝날 때까지 막히므로 마이크 콜백 스레드가 아니라 채널로 받은 작업 스레드에서 부를 것
- `ModelInfo`, `AudioLevel`은 `#[serde(rename_all = "camelCase")]`라 프론트 타입과 바로 맞음

실시간 처리 방식 (Whisper는 원래 30초 단위 모델이라서):
말소리가 시작되면 모으고, 1.5초마다 지금까지 모인 걸 다시 전사해서 partial,
0.7초 조용하거나 20초가 넘으면 final. 무음 구간은 전사하지 않아서 Whisper가 무음에서 헛소리하는 걸 막음.
값은 `StreamConfig`에서 조절.

## 모델 받기

```powershell
# 레포 루트에서 (models/whisper-small 에 저장, 약 250MB)
.\crates\fillgi-stt\scripts\get-whisper.ps1
.\crates\fillgi-stt\scripts\get-whisper.ps1 large-v3-turbo   # 한국어 정확도 높음, 약 1.1GB
```

macOS/Linux: `sh crates/fillgi-stt/scripts/get-whisper.sh small`

## 엔진만 따로 돌려보기

```sh
cargo run -p fillgi-stt --release --example transcribe -- models/whisper-small 녹음.wav --lang ko
cargo run -p fillgi-stt --release --example transcribe -- models/whisper-small 녹음.wav --stream
```

WAV만 읽음. mp3 등은 `ffmpeg -i 녹음.mp3 -ar 16000 -ac 1 녹음.wav`로 변환.

## 빌드 옵션 (features)

| feature                        | 설명                                                                |
| ------------------------------ | ------------------------------------------------------------------- |
| `download-binaries` (기본)     | 빌드할 때 ONNX Runtime을 자동으로 받음                              |
| `load-dynamic`                 | 설치된 onnxruntime 라이브러리를 실행 중에 불러옴 (`ORT_DYLIB_PATH`) |
| `cuda` / `directml` / `coreml` | GPU. `LoadOptions { device: Device::DirectMl, .. }`                 |

## 테스트

```sh
cargo test -p fillgi-stt
```

단위 테스트 25개: 매니페스트 기본값·오타·경로 거부, 모델 스캔(용량, 중복 id, 망가진 매니페스트),
리샘플(조각 입력 = 한 번 입력, 주파수 유지), mel 모양, 반복 루프 감지, 실시간 세그먼트 나누기(무음, 두 문장, 긴 발화, 짧은 잡음, 48kHz 입력).

추가로 HuggingFace transformers와 직접 비교해서 확인함:

- mel: `WhisperFeatureExtractor`와 최대 오차 1.4e-5
- 디코딩: 작은 랜덤 Whisper를 optimum으로 export해서 PyTorch 결과와 토큰 단위 비교 → 4개 모델 × (한국어 지정 / 자동 감지) 전부 일치 (최대 224토큰, 언어 감지 포함), 캐시 없는 디코더 경로도 일치
