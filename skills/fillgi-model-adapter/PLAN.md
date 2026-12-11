# 모델 어댑터 구현 계획

기준 브랜치는 `feature/model-adapter-skill`이며, 출발점은 `4e936d8`이다. 변경은 이 디렉터리에 둔다.

- [x] Phase 1. Hub 리비전 고정, 메타데이터 분석, Whisper 호환성 판정, CLI 오류 및 오프라인 테스트.
- [x] Phase 2. 그래프 기반 ONNX 재사용, safetensors에서 ONNX 내보내기, 매니페스트와 검증 기록 생성.
- [x] Phase 3. 실제 Rust 전사, 기대 문구 확인, 검증된 패키지의 설치 및 레지스트리 확인.
- [x] Phase 4. CLI/Agent 사용법, JSON 프로세스 연동, 지원 범위와 실제 검증 결과 문서화.

Rust 엔진은 Whisper log-mel과 greedy decoder를 사용한다. 문서에 열거된 CTC와 Transducer는 매니페스트에 표현할 수 있지만 `recognizer::load`에서 실행을 거부한다. Whisper 디코더는 캐시 없이도 실행되며, 캐시를 사용하는 그래프에는 엔진이 요구하는 대응 출력과 초기 입력 형식이 필요하다.

Hub 모듈은 모델 메타데이터와 선택한 파일을 고정 SHA에서 읽는다. Whisper 모듈은 그래프 및 토크나이저를 엔진 계약에 대조한다. 파이프라인은 임시 디렉터리에서 패키지를 만들고 검증하며, CLI는 JSON 결과와 stderr 진행 이벤트를 제공한다. 설치 시에는 설치할 사본을 대상으로 Fillgi 전사를 다시 확인한다.

검증 순서는 오프라인 단위 테스트, 공식 Whisper Tiny 내보내기, 제3자 Tiny 파인튜닝 모델 내보내기, ONNX 재사용, 미지원 모델 거부 순이다. 가능한 범위에서 실제 음성과 Rust 엔진으로 각 산출물을 실행한다.

## Windows 통합 검증

2026년 12월 2일 Windows에서 Python 3.12.14, Transformers 4.57.6, PyTorch 2.9.1 CPU, ONNX 1.23.2, Python ONNX Runtime 1.32.0으로 실행했다. Fillgi 전사 예제는 Rust 1.100.1에서 `cargo build --locked -p fillgi-stt --release --example transcribe`로 빌드했다.

영어 발화가 들어 있는 [LibriSpeech WAV 샘플](https://huggingface.co/datasets/hf-internal-testing/dummy-audio-samples/blob/main/librispeech_mr_quilter.wav)의 기대 문구는 `we are glad to welcome his gospel`로 설정했다. WAV의 SHA-256은 `799f78ed4beb4de7ceae3a809262d4ce242394342ccd1d58cef7d49dbc2def46`이다.

| Hugging Face 모델                                                                                         | 고정 리비전                                | 변환 경로            | ONNX 및 Fillgi 전사 | 원본 비교                     |
| --------------------------------------------------------------------------------------------------------- | ------------------------------------------ | -------------------- | ------------------- | ----------------------------- |
| [openai/whisper-tiny](https://huggingface.co/openai/whisper-tiny)                                         | `169d4a4341b33bc18d8881c4b69c2e104e1cc0af` | safetensors 내보내기 | 기대 문구 일치      | PyTorch와 ONNX 토큰 21개 일치 |
| [FrancescoBonzi/whisper-tiny-librispeech](https://huggingface.co/FrancescoBonzi/whisper-tiny-librispeech) | `c0c3b75bd72369e4f0885d384c43b073a54de4b2` | safetensors 내보내기 | 기대 문구 일치      | PyTorch와 ONNX 토큰 19개 일치 |
| [onnx-community/whisper-tiny](https://huggingface.co/onnx-community/whisper-tiny)                         | `ff4177021cc41f7db950912b73ea4fdf7d01d8e7` | 기존 ONNX 재사용     | 기대 문구 일치      | 원본 체크포인트 비교 생략     |

공식 Tiny의 Fillgi 전사 결과는 “Mr. Quilter is the apostle of the middle classes and we are glad to welcome his gospel.”이었다. 파인튜닝 모델은 같은 문장을 소문자로 전사했다. 재사용 경로는 `encoder_model_bnb4.onnx`와 `decoder_model_int8.onnx`를 그래프 검사와 실행으로 선택했다.

파인튜닝 모델의 저장소에는 `tokenizer.json`이 없었다. Whisper fast tokenizer를 다른 토크나이저 파일에서 복원하는 공통 경로가 이 모델에서 실행됐다. 내보내기는 모든 소스 모델에서 길이가 동적인 4차원 causal mask를 생성한다. Transformers 4.57의 기본 vmap 마스크를 TorchScript의 ONNX 내보내기가 추적할 수 없어서 적용한 처리다.

세 모델을 `--models-dir`로 지정한 테스트 모델 저장소에 설치했다. 설치할 사본으로 세 모델의 음성 추론을 다시 통과했다. 앱이 사용하는 `fillgi_stt::registry::scan`은 세 모델을 발견했고 오류가 없었다. 동일 ID 재설치는 `MODEL_ALREADY_INSTALLED`를 반환했다.

- `facebook/wav2vec2-base-960h`는 CTC, `nvidia/parakeet-tdt-0.6b-v2`는 Transducer로 판정했고 양쪽 모두 `ENGINE_UNSUPPORTED`를 반환했다. Parakeet은 Transformers 설정 파일 대신 ASR Hub 태그에서 패밀리를 확인했다.
- `openai/clip-vit-base-patch32`는 `INVALID_MODEL`로 판정했다. Whisper Small과 Large V3 Turbo는 메타데이터에서 각각 80, 128 Mel을 확인했다. 두 모델의 변환과 실음성 추론은 실행하지 않았다.
- `python -m pytest -q skills/fillgi-model-adapter/tests`의 테스트 34개가 통과했다. PyTorch의 TorchScript ONNX 내보내기와 고정 길이 인코더 검사의 경고가 5건 있었다.
- `cargo test --locked -p fillgi-stt`는 단위 테스트 31개와 문서 테스트 1개가 통과했다.

모델 변환을 재현하려면 위 표의 모델 ID와 리비전을 `fillgi-adapt convert`에 전달한다. 출력을 지정하고 같은 WAV와 `--expected "we are glad to welcome his gospel" --lang en`을 사용한다. 설치 검증에는 같은 WAV와 기대 문구, 별도의 `--models-dir`을 사용한다.

macOS, 실제 공개 모델의 merged KV-cache, 2GB를 넘는 가중치는 검증하지 않았다. merged KV-cache 구조와 비표준 텐서명은 오프라인 테스트로 검사했다. 후속 앱 연동은 CLI의 종료 코드와 JSON 진행 이벤트를 받는 Tauri 작업으로 연결할 수 있다.

## 후속 앱·플랫폼·한국어 검증

- **Windows 앱 UI.** 별도 앱 식별자로 빌드한 Tauri 앱에서 `설정 → 모델`에 공식 Tiny와 ONNX Community Tiny가 모두 표시됐다. 한국어 WAV를 필기로 가져온 후 녹음 패널의 STT 모델 선택을 공식 Tiny로 변경했다. 파일 가져오기는 WAV를 열고 재생할 수 있는 필기를 만들며 전사 항목은 생성하지 않았다. 모델을 URL로 가져오는 UI는 미구현 상태다. 다국어 모델은 지원 언어 목록 전체를 표시해 설치 목록의 행이 길어졌다.
- **Linux 어댑터·엔진.** x86_64 Ubuntu 24.04.3 LTS를 WSL2에서 실행했다. Python 테스트 34개와 Rust 단위·문서 테스트 32개가 통과했다. Ubuntu에서 공식 Tiny의 safetensors를 내보내고 기존 ONNX Tiny를 재사용하는 두 경로를 실행했다. 새로 내보낸 모델은 한국어 WAV 기대 문구를 전사했고 원본 PyTorch와 ONNX 토큰 31개가 일치했다. Windows에서 만든 공식 Tiny 패키지와 Ubuntu에서 재사용으로 만든 패키지는 Linux Rust 엔진으로 한국어 기대 문구를 확인한 뒤 Linux 앱 테스트용 모델 디렉터리에 설치했다.
- **Linux 앱 UI.** 같은 소스를 Linux WebKitGTK용으로 빌드해 WSLg에서 실행했다. X11 경로로 설정의 모델 탭을 열었고 Linux 테스트 디렉터리와 설치된 두 모델을 실제 화면에서 확인했다. 초기 WSLg Wayland 실행에서는 창이 표시됐고 설정 클릭이 반영되지 않았다. Linux 배포 패키지와 실시간 녹음은 검증하지 않았다.
- **한국어 전사.** [FLEURS 한국어 WAV 미러](https://huggingface.co/datasets/FluidInference/fleurs-full/tree/1cca811bb8ea4d370345f108f00518167040282c/ko_kr)의 첫 8개를 Windows Rust 엔진에서 `--lang ko`로 실행했다. 두 모델 모두 8개를 전사했다. 구두점과 공백을 제거한 기준의 문자 오류율은 공식 Tiny 23.1%, ONNX Community Tiny 20.2%였고, 완전 일치 문장은 두 모델 모두 0개였다. 공식 Tiny의 `ko_kr_0002.wav`에서는 기대 문구 `시작한 것으로 보입니다`를 확인했으며 ONNX와 원본 PyTorch 토큰 31개가 일치했다.
- **macOS.** 실행 가능한 Mac 또는 연결된 macOS 러너가 없어 실제 검증은 진행하지 못했다.
