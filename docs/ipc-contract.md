# IPC 계약 (Frontend ↔ Rust)

프론트엔드 타입의 원본은 [`src/lib/ipc/types.ts`](../src/lib/ipc/types.ts)입니다.
Rust 구조체는 `#[serde(rename_all = "camelCase")]`로 필드 이름을 맞추고,
태그 유니온(`RecorderStatus`, `CaptureSource`)은 `#[serde(tag = "state" | "kind", rename_all = "camelCase")]` enum으로 표현합니다.

> 추후 `tauri-specta`로 Rust → TS 타입 생성을 도입하면 이 문서와 types.ts는 생성물로 대체합니다.
> Rust 백엔드 없이 UI를 개발할 때는 `bun run dev`로 브라우저에서 띄우면 [`mock.ts`](../src/lib/ipc/mock.ts)가 이 계약을 흉내냅니다.

## 필기

앱의 기본 단위는 **필기**(note)입니다. 필기는 빈 상태로 만들고(`create_note`), 그 안에서 녹음을 여러 번 할 수 있습니다.
녹음할 때마다 음성은 기존 음성 뒤에 이어 붙고, 기존 전사 원본과 요약 노트는 유지됩니다. 음성 파일을 가져와 필기를 만들 수도 있습니다. 디스크 구성
([`src-tauri/src/notes.rs`](../src-tauri/src/notes.rs)):

```
$APPDATA/notes/<note-id>/
├─ meta.json        # NoteMeta (제목, 생성 시각, 길이, 모델, 소스 목록, 녹음 목록과 각 녹음의 트랙 파일)
├─ audio.wav        # 재생용: 녹음마다 소스별 트랙을 믹스해 이어 붙인 것 (시스템 소리를 고르면 앱 트랙은 믹스에서 제외)
├─ tracks/*.wav     # `<녹음 번호>-<소스>.wav`. 16kHz mono, 각 녹음 시작 기준으로 시간축 정렬
├─ transcript.md    # 전사 원본
└─ summary.md       # 요약 노트
```

> 현재 WAV(16kHz/16bit, 약 1.9MB/분/트랙)로 저장합니다. 용량이 문제되면 Opus 인코딩으로 바꿉니다.

`transcript.md`는 사람이 읽을 수 있으면서 다시 파싱 가능한 형식으로 씁니다. 예:

```md
- [00:00:12.400–00:00:18.900] **Zoom**: 네, 그럼 오늘 회의 시작하겠습니다.
- [00:00:19.100–00:00:24.000] **MacBook Pro 마이크**: 모델 로딩 시간이 너무 길다는 피드백이…
```

`get_note`는 이를 `TranscriptSegment[]`로 파싱해서 돌려줍니다. 화면에서 타임스탬프를 클릭해 해당 위치부터 재생하는 데 필요합니다.

음성 재생은 `convertFileSrc(audioPath)`(asset 프로토콜, scope `$APPDATA/notes/**`)로 합니다.

## 오디오 소스

| kind     | 설명                           | `NoteSource.id` 규칙 |
| -------- | ------------------------------ | -------------------- |
| `input`  | 마이크 등 입력 장치 (1개)      | `input`              |
| `app`    | 특정 프로그램의 출력 (여러 개) | `app:<appId>`        |
| `system` | 컴퓨터 전체 출력               | `system`             |

`audio:levels`의 키와 `TranscriptSegment.sourceId`는 이 id를 씁니다.
macOS는 ScreenCaptureKit, Windows는 WASAPI 프로세스 루프백으로 구현합니다.
`appId`는 macOS에서 bundle id(`com.google.Chrome`), Windows에서 실행 파일 이름(`chrome.exe`)입니다.
Windows는 권한이 필요 없으므로 `systemError`가 항상 `null`입니다.

## Commands

| 이름                    | 인자                                        | 반환             | 설명                                                                                    |
| ----------------------- | ------------------------------------------- | ---------------- | --------------------------------------------------------------------------------------- |
| `list_models`           | -                                           | `ModelInfo[]`    | 모델 디렉터리의 `fillgi.model.toml`을 스캔                                              |
| `list_catalog`          | -                                           | `CatalogModel[]` | 앱에서 받을 수 있는 모델 목록과 설치 여부                                               |
| `download_model`        | `id: string`                                | `boolean`        | 모델을 받아 모델 폴더에 설치. 진행은 `model:download`. 취소하면 `false`                 |
| `cancel_download`       | `id: string`                                | `void`           | 받는 중인 다운로드 취소                                                                 |
| `list_audio_sources`    | -                                           | `AudioSources`   | 입력 장치, 소리를 내는 프로그램, 시스템 오디오 가능 여부                                |
| `list_notes`            | -                                           | `NoteMeta[]`     | 최신순                                                                                  |
| `get_note`              | `id: string`                                | `Note`           | 음성 파일이 아직 없으면 `audioPath`는 null                                              |
| `create_note`           | `title: string`                             | `NoteMeta`       | 빈 필기를 만든다                                                                        |
| `update_note`           | `id: string`, `patch: NotePatch`            | `NoteMeta`       | 제목/요약 노트 저장. 프론트엔드가 600ms 디바운스해서 호출                               |
| `delete_note`           | `id: string`                                | `void`           | 녹음 중인 필기는 삭제 불가                                                              |
| `import_audio`          | `path: string`, `title: string \| null`     | `NoteMeta`       | 음성 파일(wav, mp3, m4a 등)을 16kHz mono로 변환해 새 필기를 만든다                      |
| `generate_summary`      | `id: string`                                | `string`         | 전사 원본을 요약해 `summary.md`에 저장하고 마크다운을 반환 (아래 "요약")                |
| `start_recording`       | `noteId: string`, `config: RecordingConfig` | `NoteMeta`       | 열린 필기에 녹음 시작 (모델 로드 + 캡처). 이미 녹음 중이면 에러                         |
| `stop_recording`        | -                                           | `void`           | 남은 오디오를 flush해 마지막 `transcript:final`을 보낸 뒤 `idle`로 전환                 |
| `get_settings`          | -                                           | `Settings`       | 설정 파일이 없으면 기본값                                                               |
| `update_settings`       | `settings: Settings`                        | `Settings`       | 설정 전체를 저장                                                                        |
| `read_theme_file`       | `path: string`                              | `string`         | 테마 파일(`.json`, 64KB 이하) 내용. 검증은 프론트엔드 `src/lib/theme/file.ts`           |
| `write_theme_file`      | `path: string`, `contents: string`          | `void`           | 테마 파일 내보내기. 경로는 저장 대화상자에서 받은 것                                    |
| `app_paths`             | -                                           | `AppPaths`       | 필기/모델 폴더 경로                                                                     |
| `open_dir`              | `kind: "notes" \| "models"`                 | `void`           | 폴더를 Finder에서 연다                                                                  |
| `open_privacy_settings` | `kind: "microphone" \| "screen"`            | `void`           | 개인정보 보호 설정(마이크, 화면 및 시스템 오디오 녹음)을 연다. Windows는 `microphone`만 |

명령 실패는 `Err(String)`으로 반환합니다. 프론트엔드는 이를 토스트로 그대로 보여줍니다.

## 요약 (LLM)

`generate_summary(id)`는 필기의 전사 원본을 설정의 LLM으로 요약해 `summary.md`에 저장하고 마크다운을 반환합니다. 설정(`get_settings`/`update_settings`)의 `summary`로 LLM을 고릅니다 (`SummarySettings`, [`types.ts`](../src/lib/ipc/types.ts)).

- `local`: OpenAI 호환 Chat Completions (Ollama 등). `baseUrl`, `model`을 씁니다.
- `claude`: Anthropic Messages API. `claude.model`, `claude.apiKey`를 씁니다.
- `gemini`: Gemini `generateContent` API. `gemini.model`, `gemini.apiKey`를 씁니다.
- `openrouter`: OpenRouter (OpenAI 호환). `openrouter.model`, `openrouter.apiKey`를 씁니다.

공통 사항:

- 외부 API의 주소는 provider마다 고정이고, `local`만 `baseUrl`을 바꿀 수 있습니다.
- provider별 설정을 따로 보관하므로 전환해도 다른 provider의 값이 지워지지 않습니다. `provider` 도입 전 설정 파일은 `local`로 읽힙니다.
- `apiKey`는 `settings.json`에 평문으로 저장됩니다. 외부 provider를 쓰면 전사 내용이 해당 서비스로 전송됩니다.
- 전사가 6000자를 넘으면 구간별로 요약한 뒤 합쳐서 다시 요약합니다 (여러 번 호출하므로 오래 걸립니다).

## Events

| 이름                 | 페이로드            | 빈도             |
| -------------------- | ------------------- | ---------------- |
| `recorder:status`    | `RecorderStatus`    | 상태 전이 시     |
| `transcript:partial` | `PartialTranscript` | 모델 출력마다    |
| `transcript:final`   | `FinalTranscript`   | 세그먼트 확정 시 |
| `audio:levels`       | `AudioLevels`       | 약 20Hz          |
| `model:download`     | `DownloadProgress`  | 받는 중 약 10Hz  |

## 모델 받기

설정 > 모델의 **모델 받기**는 엔진의 카탈로그([`crates/fillgi-stt/src/catalog.rs`](../crates/fillgi-stt/src/catalog.rs))에 있는 모델을
HuggingFace에서 받아 `$APPDATA/models/<id>/`에 설치합니다 (매니페스트는 [model-manifest.md](model-manifest.md)).

- 받는 동안은 `$APPDATA/models/.download-<id>/`에 쓰고, 다 받은 뒤 폴더 이름을 바꿔 넣습니다. 매니페스트는 맨 마지막에 생기므로 받다 만 모델은 `list_models`에 나오지 않습니다.
- 실패하거나 취소하면 임시 폴더를 지웁니다. 같은 모델을 동시에 두 번 받을 수 없습니다.
- `download_model`이 끝나면 프론트엔드는 `list_catalog`와 `list_models`를 다시 읽습니다.

## 순서 보장

1. `start_recording` → `loading` → `recording { noteId, transcribing }` → transcript 이벤트들 → `idle` 또는 `error`
   (`modelId`를 주면 소스마다 모델을 로드해 전사 워커를 띄우고 `transcribing: true`. 구현: `src-tauri/src/transcribe.rs`)
2. **`recording` 상태는 해당 필기의 어떤 transcript 이벤트보다 먼저** 보내야 합니다.
   프론트엔드는 `recording`을 받을 때 실시간 전사를 초기화하고, `noteId`가 다른 이벤트는 무시합니다.
3. partial은 소스별로 하나씩 유지됩니다. `transcript:final`은 **같은 소스**의 partial을 대체합니다.
4. 타임스탬프(`startMs`, `endMs`)는 **필기 음성(audio.wav) 기준** 밀리초입니다. 두 번째 녹음부터는 이전 길이(`Recording.offsetMs`)만큼 더해서 보냅니다.
5. `idle`로 전환되면 프론트엔드는 `list_notes`와 `get_note`로 다시 읽으므로, 그 전에 파일 쓰기를 끝내야 합니다.
6. 녹음 중 전사 세그먼트는 기존 `transcript.md` 뒤에 추가해야 합니다 (덮어쓰기 금지).
