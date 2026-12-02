# IPC 계약 (Frontend ↔ Rust)

프론트엔드 타입의 원본은 [`src/lib/ipc/types.ts`](../src/lib/ipc/types.ts)입니다.
Rust 구조체는 `#[serde(rename_all = "camelCase")]`로 필드 이름을 맞추고,
`SessionStatus`는 `#[serde(tag = "state", rename_all = "camelCase")]` enum으로 표현합니다.

> 추후 `tauri-specta`로 Rust → TS 타입 생성을 도입하면 이 문서와 types.ts는 생성물로 대체합니다.

## Commands

| 이름                 | 인자                    | 반환            | 설명                                                                    |
| -------------------- | ----------------------- | --------------- | ----------------------------------------------------------------------- |
| `list_models`        | -                       | `ModelInfo[]`   | 모델 디렉터리의 `fillgi.model.toml`을 스캔                              |
| `list_input_devices` | -                       | `InputDevice[]` | 사용 가능한 오디오 입력 장치                                            |
| `start_session`      | `config: SessionConfig` | `string` (id)   | 모델 로드 + 캡처 시작. 이미 실행 중이면 에러                            |
| `stop_session`       | -                       | `void`          | 남은 오디오를 flush해 마지막 `transcript:final`을 보낸 뒤 `idle`로 전환 |

명령 실패는 `Err(String)`으로 반환합니다. 프론트엔드는 이를 사용자에게 그대로 보여줍니다.

## Events

| 이름                 | 페이로드            | 빈도             |
| -------------------- | ------------------- | ---------------- |
| `session:status`     | `SessionStatus`     | 상태 전이 시     |
| `transcript:partial` | `PartialTranscript` | 모델 출력마다    |
| `transcript:final`   | `TranscriptSegment` | 세그먼트 확정 시 |
| `audio:level`        | `AudioLevel`        | 약 20Hz          |

## 순서 보장

1. `start_session` → `loading` → `running { sessionId }` → transcript 이벤트들 → `idle` 또는 `error`
2. **`running` 상태는 해당 세션의 어떤 transcript 이벤트보다 먼저** 보내야 합니다.
   프론트엔드는 `running`을 받을 때 전사 화면을 초기화하고, `sessionId`가 다른 이벤트는 무시합니다.
3. `transcript:final`은 현재 partial을 대체합니다. 다음 partial은 새 세그먼트의 시작입니다.
4. 타임스탬프(`startMs`, `endMs`)는 세션 시작 기준 밀리초입니다.
