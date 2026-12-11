# fillgi (필기)

다양한 로컬 STT 모델을 지원하는 실시간 전사 데스크톱 앱.

- **Frontend**: SvelteKit (SPA, Svelte 5 runes) · Tailwind CSS v4 · daisyUI v5
- **Shell**: Tauri 2
- **Inference**: Rust + [ort](https://ort.pyke.io) (ONNX Runtime)
- **Model adapter**: LLM Agent 스킬로 임의의 STT 모델을 fillgi 형식으로 변환

녹음 한 번이 **필기** 하나가 됩니다. 필기는 음성 파일, 전사 원본(md), 요약 노트(md)로 이루어집니다.
마이크, 특정 프로그램(Chrome, Zoom 등), 시스템 소리를 골라서 동시에 받아 적을 수 있습니다.

## 구조

```
src/                         SvelteKit 프론트엔드
  lib/ipc/                   Tauri command/event 래퍼와 타입 (백엔드와의 계약), dev용 mock
  lib/stores/                전역 상태 (*.svelte.ts): notes, recorder, player, errors
  lib/components/            UI 컴포넌트
  routes/                    /, /notes/[id]
src-tauri/                   Tauri 앱: 오디오 캡처(cpal, ScreenCaptureKit), 필기 저장, 가져오기, 요약
crates/fillgi-stt/           Tauri와 독립적인 STT 추론 엔진 (ort, Whisper, 모델 카탈로그/다운로드)
skills/fillgi-model-adapter/ Hugging Face STT 모델을 fillgi 형식으로 바꾸는 LLM Agent 스킬
docs/ipc-contract.md         프론트엔드 ↔ 백엔드 IPC 명세
docs/model-manifest.md       모델 매니페스트(fillgi.model.toml) 형식
```

## 개발

요구 사항: [bun](https://bun.sh), Rust (stable), [Tauri 사전 요구 사항](https://tauri.app/start/prerequisites/), macOS 13+

프로그램/시스템 소리를 받으려면 **시스템 설정 > 개인정보 보호 및 보안 > 화면 및 시스템 오디오 녹음**에서
권한을 줘야 합니다. `tauri dev`로 실행할 때는 터미널 앱(Terminal, iTerm, VS Code 등)에 권한을 주고 다시 시작하세요.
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

## 라이선스

[MIT](LICENSE)
