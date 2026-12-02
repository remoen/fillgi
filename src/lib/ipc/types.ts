// 프론트엔드 ↔ Rust 백엔드 IPC 계약.
// Rust 쪽 구조체는 `#[serde(rename_all = "camelCase")]` 로 이 타입과 일치시킨다.
// 변경 시 docs/ipc-contract.md 도 함께 갱신할 것.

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

export interface InputDevice {
	id: string;
	name: string;
	isDefault: boolean;
}

export interface SessionConfig {
	modelId: string;
	/** null이면 시스템 기본 입력 장치 */
	deviceId: string | null;
	/** null이면 모델 기본값 / 자동 감지 */
	language: string | null;
}

export type SessionStatus =
	| { state: 'idle' }
	| { state: 'loading'; modelId: string }
	| { state: 'running'; sessionId: string; startedAt: number }
	| { state: 'error'; message: string };

/** 아직 확정되지 않은 텍스트. 같은 세션의 다음 partial이 이전 값을 덮어쓴다. */
export interface PartialTranscript {
	sessionId: string;
	text: string;
	startMs: number;
}

/** 확정된 세그먼트. 한번 받으면 바뀌지 않으며, 수신 시 현재 partial은 비운다. */
export interface TranscriptSegment {
	sessionId: string;
	/** 세션 내에서 단조 증가 */
	id: number;
	text: string;
	startMs: number;
	endMs: number;
}

/** 입력 레벨 (0.0 ~ 1.0), 약 20Hz로 전송 */
export interface AudioLevel {
	rms: number;
	peak: number;
}

/** 이벤트 이름 → 페이로드 타입 */
export interface EventMap {
	'session:status': SessionStatus;
	'transcript:partial': PartialTranscript;
	'transcript:final': TranscriptSegment;
	'audio:level': AudioLevel;
}
