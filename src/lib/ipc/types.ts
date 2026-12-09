// 프론트엔드 ↔ Rust 백엔드 IPC 계약.
// Rust 쪽 구조체는 `#[serde(rename_all = "camelCase")]` 로 이 타입과 일치시킨다.
// 변경 시 docs/ipc-contract.md 도 함께 갱신할 것.

// ── 모델 ──────────────────────────────────────────────

/** 엔진이 지원하는 모델 아키텍처 패밀리. 스킬은 모델을 이 중 하나로 변환한다. */
export type ModelFamily = 'ctc' | 'encoder-decoder' | 'transducer';

/** 설치된 모델 정보 (fillgi.model.toml 매니페스트에서 파생) */
export interface ModelInfo {
	id: string;
	name: string;
	family: ModelFamily;
	/** BCP-47 언어 코드. 빈 배열이면 다국어 자동 감지 */
	languages: string[];
	sampleRate: number;
	/** true면 partial 결과를 연속으로 내보내는 스트리밍 모델, false면 청크 단위 추론 */
	streaming: boolean;
	sizeBytes: number;
}

/** 앱에서 바로 받을 수 있는 모델 (설정 > 모델 > 모델 받기) */
export interface CatalogModel {
	id: string;
	name: string;
	description: string;
	family: ModelFamily;
	/** 빈 배열이면 다국어 */
	languages: string[];
	/** 받을 용량 (대략) */
	sizeBytes: number;
	/** 모델 폴더에 이미 있음 */
	installed: boolean;
}

/** `model:download` 진행 상황 */
export interface DownloadProgress {
	modelId: string;
	downloadedBytes: number;
	totalBytes: number;
}

// ── 오디오 소스 ───────────────────────────────────────

/** input: 마이크 등 입력 장치 · app: 특정 프로그램의 출력 · system: 컴퓨터 전체 출력 · file: 가져온 음성 파일 */
export type SourceKind = 'input' | 'app' | 'system' | 'file';

export interface InputDevice {
	id: string;
	name: string;
	isDefault: boolean;
}

/** 소리를 내고 있는 프로그램 (macOS: bundle id, Windows: 실행 파일 기준) */
export interface AudioApp {
	id: string;
	name: string;
}

export interface AudioSources {
	inputs: InputDevice[];
	apps: AudioApp[];
	/** 프로그램/시스템 오디오 캡처 가능 여부 (OS 권한/버전에 따라 다름) */
	systemAvailable: boolean;
	/** 캡처할 수 없는 이유 (권한 거부 등) */
	systemError: string | null;
}

/** 녹음 시 요청하는 소스 */
export type CaptureSource =
	{ kind: 'input'; deviceId: string | null } | { kind: 'app'; appId: string } | { kind: 'system' };

/** 필기에 기록된 소스. 전사 세그먼트는 `sourceId`로 이를 참조한다. */
export interface NoteSource {
	/** 필기 내에서 고유. 예: `input`, `app:com.google.Chrome`, `system` */
	id: string;
	kind: SourceKind;
	/** 표시 이름. 예: `MacBook Pro 마이크`, `Chrome` */
	label: string;
}

/** 녹음 한 번. 한 필기에서 여러 번 녹음하면 음성은 이어 붙는다. */
export interface Recording {
	startedAt: number;
	/** 필기 음성에서 이 녹음이 시작하는 위치 */
	offsetMs: number;
	durationMs: number;
	tracks: { sourceId: string; file: string }[];
}

// ── 필기 ──────────────────────────────────────────────

/** 필기 목록 항목 */
export interface NoteMeta {
	id: string;
	title: string;
	/** epoch ms */
	createdAt: number;
	durationMs: number;
	modelId: string | null;
	/** 지금까지 녹음에 쓰인 소스 (중복 없이) */
	sources: NoteSource[];
	recordings: Recording[];
}

/** 필기 전체: 음성 파일 + 전사 원본 + 요약 노트 */
export interface Note {
	meta: NoteMeta;
	/** 요약 노트 (summary.md) */
	summary: string;
	/** 전사 원본 (transcript.md 를 파싱한 결과) */
	transcript: TranscriptSegment[];
	/** 음성 파일의 절대 경로. 녹음 전이거나 없으면 null */
	audioPath: string | null;
}

export interface NotePatch {
	title?: string;
	summary?: string;
}

// ── 녹음 ──────────────────────────────────────────────

export interface RecordingConfig {
	/** null이면 전사하지 않고 녹음만 한다 */
	modelId: string | null;
	/** null이면 모델 기본값 / 자동 감지 */
	language: string | null;
	sources: CaptureSource[];
}

export type RecorderStatus =
	| { state: 'idle' }
	| { state: 'loading'; modelId: string | null }
	| {
			state: 'recording';
			noteId: string;
			startedAt: number;
			/** false면 녹음만 진행 중 (모델 없음 / 엔진 미구현) */
			transcribing: boolean;
	  }
	| { state: 'error'; message: string };

/** 아직 확정되지 않은 텍스트. 같은 소스의 다음 partial이 이전 값을 덮어쓴다. */
export interface PartialTranscript {
	noteId: string;
	sourceId: string;
	text: string;
	startMs: number;
}

/** 확정된 세그먼트. 수신 시 같은 소스의 partial은 비운다.
 * 녹음 중 이벤트의 시각도 필기 음성 기준(이전 녹음 길이만큼 offset)이다. */
export interface TranscriptSegment {
	/** 필기 내에서 단조 증가 */
	id: number;
	sourceId: string;
	text: string;
	/** 필기(녹음) 시작 기준 밀리초 */
	startMs: number;
	endMs: number;
}

export interface FinalTranscript extends TranscriptSegment {
	noteId: string;
}

/** 입력 레벨 (0.0 ~ 1.0) */
export interface AudioLevel {
	rms: number;
	peak: number;
}

/** sourceId → 레벨, 약 20Hz로 전송 */
export type AudioLevels = Record<string, AudioLevel>;

// ── 설정 ──────────────────────────────────────────────

/** 밝기 모드. 색 구성(팔레트)은 `themeId`로 따로 고른다 */
export type Theme = 'system' | 'light' | 'dark';

/**
 * 테마를 만드는 네 가지 색 (`#rrggbb`). 나머지 UI 색은 모두 여기서 계산된다.
 * - primary: 주 색. 버튼·강조 텍스트, 다크 모드 배경의 바탕이 된다 (진한 색 권장)
 * - secondary: 보조 색
 * - accent: 강조 색. 다크 모드에서는 primary와 역할을 바꿔 쓴다 (밝은 색 권장)
 * - base: 바탕 색. 라이트 모드 배경, 다크 모드 글자색 (아주 밝은 색 권장)
 */
export interface ThemeColors {
	primary: string;
	secondary: string;
	accent: string;
	base: string;
}

/** 사용자가 만든 테마 */
export interface CustomTheme {
	id: string;
	name: string;
	colors: ThemeColors;
}

/** 요약에 쓸 LLM. `local`은 로컬 서버, 나머지는 외부 API */
export type SummaryProvider = 'local' | 'claude' | 'gemini' | 'openrouter';

/** 외부 API provider 하나의 설정. 주소는 provider마다 고정. apiKey는 settings.json에 평문 저장 */
export interface RemoteProviderSettings {
	model: string;
	apiKey: string;
}

/**
 * provider별 설정을 따로 보관하므로 전환해도 값이 지워지지 않는다.
 * - `local`: OpenAI 호환 Chat Completions API (Ollama, LM Studio, llama.cpp server 등). `baseUrl`/`model`을 쓴다.
 * - `claude` | `gemini` | `openrouter`: 같은 이름의 필드를 쓴다.
 */
export interface SummarySettings {
	provider: SummaryProvider;
	baseUrl: string;
	model: string;
	prompt: string;
	claude: RemoteProviderSettings;
	gemini: RemoteProviderSettings;
	openrouter: RemoteProviderSettings;
}

export interface Settings {
	theme: Theme;
	/** 사용 중인 테마 id (기본 제공 또는 `customThemes`의 id) */
	themeId: string;
	customThemes: CustomTheme[];
	/** 전사 언어 (BCP-47). null이면 자동 감지 */
	language: string | null;
	summary: SummarySettings;
}

export interface AppPaths {
	notesDir: string;
	modelsDir: string;
}

/** 이벤트 이름 → 페이로드 타입 */
export interface EventMap {
	'recorder:status': RecorderStatus;
	'transcript:partial': PartialTranscript;
	'transcript:final': FinalTranscript;
	'audio:levels': AudioLevels;
	'model:download': DownloadProgress;
}
