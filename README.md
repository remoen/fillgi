# fillgi (필기)

다양한 로컬 STT 모델을 지원하는 실시간 전사 데스크톱 앱.

- **Frontend**: SvelteKit (SPA, Svelte 5 runes) · Tailwind CSS v4 · daisyUI v5
- **Shell**: Tauri 2
- **Inference**: Rust + [ort](https://ort.pyke.io) (ONNX Runtime)
- **Model adapter**: LLM Agent 스킬로 임의의 STT 모델을 fillgi 형식으로 변환

## 구조

```
src/                         SvelteKit 프론트엔드
  lib/ipc/                   Tauri command/event 래퍼와 타입 (백엔드와의 계약)
  lib/stores/                전역 상태 (*.svelte.ts)
  lib/components/            UI 컴포넌트
  routes/                    / (전사), /models
src-tauri/                   Tauri 앱 셸
crates/                      Tauri와 독립적인 Rust crate (추론 엔진 예정)
skills/fillgi-model-adapter/ 모델 변환 LLM Agent 스킬 (예정)
docs/ipc-contract.md         프론트엔드 ↔ 백엔드 IPC 명세
```

## 개발

요구 사항: [bun](https://bun.sh), Rust (stable), [Tauri 사전 요구 사항](https://tauri.app/start/prerequisites/)

```sh
bun install
bun run tauri dev     # 앱 실행
bun run check         # 타입 체크
bun run lint          # prettier + eslint
```

`bun run dev`로 브라우저에서도 UI를 띄울 수 있지만, IPC 호출은 Tauri 환경에서만 동작합니다.

## 규칙

- `#lib/*` import에는 확장자를 명시합니다 (`#lib/ipc/index.ts`, `#lib/stores/session.svelte.ts`).
- IPC를 바꿀 때는 `src/lib/ipc/types.ts`와 `docs/ipc-contract.md`를 함께 갱신합니다.
