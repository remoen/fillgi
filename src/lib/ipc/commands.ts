import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import type {
	AppPaths,
	AudioSources,
	CatalogModel,
	ModelInfo,
	Note,
	NoteMeta,
	NotePatch,
	RecordingConfig,
	Settings
} from './types.ts';

// 모델
export const listModels = () => invoke<ModelInfo[]>('list_models');
/** 앱에서 받을 수 있는 모델 목록 */
export const listCatalog = () => invoke<CatalogModel[]>('list_catalog');
/** 모델을 받아 모델 폴더에 설치한다. 진행 상황은 `model:download` 이벤트. 취소하면 false. */
export const downloadModel = (id: string) => invoke<boolean>('download_model', { id });
export const cancelDownload = (id: string) => invoke<void>('cancel_download', { id });

// 오디오 소스
export const listAudioSources = () => invoke<AudioSources>('list_audio_sources');

// 필기
/** 최신순 */
export const listNotes = () => invoke<NoteMeta[]>('list_notes');
export const getNote = (id: string) => invoke<Note>('get_note', { id });
/** 빈 필기를 만든다 */
export const createNote = (title: string) => invoke<NoteMeta>('create_note', { title });
export const updateNote = (id: string, patch: NotePatch) =>
	invoke<NoteMeta>('update_note', { id, patch });
export const deleteNote = (id: string) => invoke<void>('delete_note', { id });
/** 음성 파일로 새 필기를 만든다 */
export const importAudio = (path: string, title?: string) =>
	invoke<NoteMeta>('import_audio', { path, title: title ?? null });
/** 전사 원본으로 요약 노트를 생성해 저장하고, 생성된 마크다운을 반환한다 */
export const generateSummary = (id: string) => invoke<string>('generate_summary', { id });

// 녹음
/** 필기에 녹음을 시작한다 (기존 음성 뒤에 이어 붙음). 진행 상황은 `recorder:status` 이벤트로 전달된다. */
export const startRecording = (noteId: string, config: RecordingConfig) =>
	invoke<NoteMeta>('start_recording', { noteId, config });
export const stopRecording = () => invoke<void>('stop_recording');

// 설정
export const getSettings = () => invoke<Settings>('get_settings');
export const updateSettings = (settings: Settings) =>
	invoke<Settings>('update_settings', { settings });
/** 테마 파일 (`.json`) 읽기/쓰기. 경로는 파일 대화상자에서 받는다 */
export const readThemeFile = (path: string) => invoke<string>('read_theme_file', { path });
export const writeThemeFile = (path: string, contents: string) =>
	invoke<void>('write_theme_file', { path, contents });
export const appPaths = () => invoke<AppPaths>('app_paths');
export const openDir = (kind: 'notes' | 'models') => invoke<void>('open_dir', { kind });
export const openPrivacySettings = (kind: 'microphone' | 'screen') =>
	invoke<void>('open_privacy_settings', { kind });

/** 음성 파일 경로 → <audio>에서 재생 가능한 URL (asset 프로토콜) */
export function audioUrl(path: string): string {
	// 개발용 mock은 blob: URL을 그대로 넘긴다
	return path.startsWith('blob:') ? path : convertFileSrc(path);
}
