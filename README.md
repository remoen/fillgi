# fillgi (필기)

다양한 로컬 STT 모델을 지원하는 실시간 전사 데스크톱 앱.

- **Frontend**: SvelteKit (SPA, Svelte 5 runes) · Tailwind CSS v4 · daisyUI v5
- **Shell**: Tauri 2
- **Inference**: Rust + [ort](https://ort.pyke.io) (ONNX Runtime)
- **Model adapter**: LLM Agent 스킬로 임의의 STT 모델을 fillgi 형식으로 변환

녹음 한 번이 **필기** 하나가 됩니다. 필기는 음성 파일, 전사 원본(md), 요약 노트(md)로 이루어집니다.
마이크, 특정 프로그램(Chrome, Zoom 등), 시스템 소리를 골라서 동시에 받아 적을 수 있습니다.

## 데모

![녹음하면 전사가 실시간으로 올라오는 모습](docs/images/demo.gif)

|         필기 (요약 노트 + 전사 원본)          |                   녹음 중                    |
| :-------------------------------------------: | :------------------------------------------: |
|      ![필기 화면](docs/images/note.png)       |  ![녹음 중 화면](docs/images/recording.png)  |
|         **받아 적을 프로그램 고르기**         |                **다크 모드**                 |
|     ![소스 선택](docs/images/sources.png)     |   ![다크 모드](docs/images/note-dark.png)    |
|               **STT 모델 관리**               |                   **테마**                   |
| ![모델 설정](docs/images/settings-models.png) | ![테마 설정](docs/images/settings-theme.png) |

> 스크린샷은 `bun run dev`의 mock 백엔드로 찍은 것이라 샘플 데이터가 들어 있습니다.

## 설치

[Releases](https://github.com/remoen/fillgi/releases)에서 운영체제에 맞는 파일을 받아 설치합니다.

| 운영체제 | 파일                     | 요구 사항                     |
| -------- | ------------------------ | ----------------------------- |
| macOS    | `.dmg`                   | macOS 13 이상 (Apple Silicon) |
| Windows  | `-setup.exe` 또는 `.msi` | Windows 10 2004 이상 (64비트) |

> 앱은 코드 서명 없이 배포합니다.
> macOS에서 처음 열 때 막히면 Finder에서 앱을 우클릭해 **열기**를 고르거나, **시스템 설정 > 개인정보 보호 및 보안**에서 **그래도 열기**를 누르세요.
> Windows에서 SmartScreen 경고가 뜨면 **추가 정보 > 실행**을 누르세요.

처음 실행하면 **설정 > 모델**에서 STT 모델(Whisper small 권장)을 받은 뒤, **새 필기**를 만들고 받아 적을 소리를 골라 **녹음**합니다.

## 사용한 패키지

`package.json`, `Cargo.toml`, `skills/fillgi-model-adapter/pyproject.toml`에 전체 목록이 있습니다. 아래는 주요 패키지와 lock 파일 기준 버전입니다.
아래 도구 말고는 따로 설치할 것이 없습니다. `bun install`과 `cargo build`가 나머지 의존성을 받습니다.

| 도구                      | 버전                     |
| ------------------------- | ------------------------ |
| [bun](https://bun.sh)     | 1.x                      |
| Rust                      | 1.92 이상 (edition 2024) |
| Python (모델 변환 스킬만) | 3.11 이상                |

**프론트엔드 (JavaScript)**

| 패키지                                  | 버전   | 용도                      |
| --------------------------------------- | ------ | ------------------------- |
| svelte                                  | 5.59.2 | UI 프레임워크 (runes)     |
| @sveltejs/kit, @sveltejs/adapter-static | 3.4.1  | SPA 라우팅, 정적 빌드     |
| vite                                    | 8.4.1  | 개발 서버, 번들러         |
| typescript                              | 6.0.3  | 타입 체크                 |
| tailwindcss                             | 4.3.5  | 스타일                    |
| daisyui                                 | 5.8.3  | UI 컴포넌트, 테마 토큰    |
| @tauri-apps/api, @tauri-apps/cli        | 2.13.0 | 백엔드 호출, 앱 빌드      |
| @tauri-apps/plugin-dialog               | 2.9.0  | 파일 열기/저장 대화상자   |
| @codemirror/*                           | 6.x    | 요약 노트 마크다운 편집기 |
| katex                                   | 0.19.1 | 수식 렌더링               |
| @lucide/svelte                          | 1.86.0 | 아이콘                    |

**백엔드 (Rust)**

| 크레이트         | 버전           | 용도                                     |
| ---------------- | -------------- | ---------------------------------------- |
| tauri            | 2.13.0         | 데스크톱 앱 셸                           |
| ort              | 2.0.0-rc.15    | ONNX Runtime 바인딩 (STT 추론)           |
| tokenizers       | 0.22.2         | Whisper 토크나이저                       |
| ndarray, rustfft | 0.17.2, 6.4.1  | 텐서, 멜 스펙트로그램 계산               |
| cpal             | 0.18.2         | 마이크 입력                              |
| screencapturekit | 12.0.0         | macOS 프로그램/시스템 소리 캡처          |
| wasapi, windows  | 0.28.0, 0.62.2 | Windows 프로그램/시스템 소리 캡처        |
| hound, symphonia | 3.5.1, 0.5.5   | WAV 저장, 음성 파일 디코딩 (mp3, m4a 등) |
| reqwest, ureq    | 0.13.5, 3.5.2  | LLM API 호출, 모델 다운로드              |

**모델 변환 스킬 (Python)**: huggingface-hub, transformers 4.57, onnx, onnxruntime, torch 2.9 (변환할 때만)

## 구조

```
src/                         SvelteKit 프론트엔드
  lib/ipc/                   Tauri command/event 래퍼와 타입 (백엔드와의 계약), dev용 mock
  lib/stores/                전역 상태 (*.svelte.ts): notes, recorder, player, errors
  lib/components/            UI 컴포넌트
  routes/                    /, /notes/[id]
src-tauri/                   Tauri 앱: 오디오 캡처(cpal, ScreenCaptureKit, WASAPI), 필기 저장, 가져오기, 요약
crates/fillgi-stt/           Tauri와 독립적인 STT 추론 엔진 (ort, Whisper, 모델 카탈로그/다운로드)
skills/fillgi-model-adapter/ Hugging Face STT 모델을 fillgi 형식으로 바꾸는 LLM Agent 스킬
docs/ipc-contract.md         프론트엔드 ↔ 백엔드 IPC 명세
docs/model-manifest.md       모델 매니페스트(fillgi.model.toml) 형식
```

## 실행 방법 (개발)

요구 사항: [bun](https://bun.sh), Rust (stable), [Tauri 사전 요구 사항](https://tauri.app/start/prerequisites/), macOS 13+ 또는 Windows 10 2004+

macOS에서 프로그램/시스템 소리를 받으려면 **시스템 설정 > 개인정보 보호 및 보안 > 화면 및 시스템 오디오 녹음**에서
권한을 줘야 합니다. `tauri dev`로 실행할 때는 터미널 앱(Terminal, iTerm, VS Code 등)에 권한을 주고 다시 시작하세요.
Windows는 WASAPI 프로세스 루프백을 써서 따로 권한이 필요 없습니다.
요약 생성에는 LLM이 필요합니다. 설정 > 요약에서 로컬 서버(Ollama 등 OpenAI 호환)나 Claude, Gemini, OpenRouter API를 고릅니다.
외부 API를 쓰면 전사 내용이 해당 서비스로 전송되고, API 키는 설정 파일에 평문으로 저장됩니다.

```sh
bun install
bun run tauri dev     # 앱 실행
bun run check         # 타입 체크
bun run lint          # prettier + eslint
cargo test            # Rust 단위 테스트 (src-tauri, crates/fillgi-stt)
bun run tauri build   # 배포용 앱 번들 (.app, .dmg)
```

`bun run dev`로 브라우저에서 띄우면 Rust 없이 mock 백엔드(`src/lib/ipc/mock.ts`)로 동작합니다.
샘플 필기 3개가 들어 있고, 녹음 시작 시 가짜 전사가 실시간으로 흘러나옵니다.

## 규칙

- `#lib/*` import에는 확장자를 명시합니다 (`#lib/ipc/index.ts`, `#lib/stores/session.svelte.ts`).
- IPC를 바꿀 때는 `src/lib/ipc/types.ts`, `docs/ipc-contract.md`, `src/lib/ipc/mock.ts`를 함께 갱신합니다.
- 색은 daisyUI 테마 토큰(`primary`, `base-200` 등)만 씁니다. 기본 팔레트는 `src/routes/layout.css`, 테마 프리셋과 사용자 테마 계산은 `src/lib/theme/`에 있습니다.

## 참고 자료

- [Tauri 2 문서](https://tauri.app/): 앱 구조, IPC, 번들링
- [Svelte 5](https://svelte.dev/docs/svelte), [SvelteKit](https://svelte.dev/docs/kit) 문서
- [Tailwind CSS v4](https://tailwindcss.com/docs), [daisyUI v5](https://daisyui.com/) 문서: 테마 토큰 구조
- [ort (ONNX Runtime for Rust)](https://ort.pyke.io/) 문서와 [ONNX Runtime](https://onnxruntime.ai/)
- [OpenAI Whisper](https://github.com/openai/whisper) 논문 [Robust Speech Recognition via Large-Scale Weak Supervision](https://arxiv.org/abs/2212.04356): 멜 스펙트로그램 전처리, 디코딩 방식
- [Hugging Face onnx-community](https://huggingface.co/onnx-community): 앱에서 받는 Whisper ONNX(int8) 모델 (whisper-base, whisper-small, whisper-large-v3-turbo)
- [Hugging Face Transformers](https://huggingface.co/docs/transformers), [PyTorch ONNX 내보내기](https://docs.pytorch.org/docs/stable/onnx.html): 모델 변환 스킬
- [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit) (Apple), [screencapturekit-rs](https://github.com/doom-fish/screencapturekit-rs): 프로그램/시스템 소리 캡처
- [Application loopback audio capture](https://learn.microsoft.com/windows/win32/coreaudio/application-loopback-audio-capture) (Microsoft), [wasapi-rs](https://github.com/HEnquist/wasapi-rs): Windows 프로그램/시스템 소리 캡처
- [cpal](https://github.com/RustAudio/cpal): 마이크 입력
- [CodeMirror 6](https://codemirror.net/docs/): 요약 노트 편집기
- [Claude Code 스킬 문서](https://code.claude.com/docs/en/skills), [Codex 스킬 문서](https://developers.openai.com/codex/skills): LLM Agent 스킬 형식
- 테스트 음성: [FLEURS 한국어](https://huggingface.co/datasets/FluidInference/fleurs-full), [LibriSpeech 샘플](https://huggingface.co/datasets/hf-internal-testing/dummy-audio-samples)

## 라이선스

[MIT](LICENSE)
