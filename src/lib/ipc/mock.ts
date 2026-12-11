// 개발용 가짜 백엔드. `bun run dev`로 브라우저에서 띄울 때만 로드된다 (Tauri 환경/프로덕션 빌드에서는 미사용).
// IPC 계약(types.ts)을 그대로 흉내내므로 Rust 없이 UI를 개발할 수 있다.
import { mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import type {
	AudioLevels,
	AudioSources,
	CaptureSource,
	CatalogModel,
	EventMap,
	ModelInfo,
	Note,
	NoteSource,
	NotePatch,
	RecordingConfig,
	Settings,
	TranscriptSegment
} from './types.ts';

const MIN = 60_000;

const models: ModelInfo[] = [
	{
		id: 'whisper-large-v3-turbo',
		name: 'Whisper large-v3 turbo',
		family: 'encoder-decoder',
		languages: [],
		sampleRate: 16000,
		streaming: false,
		sizeBytes: 1_620_000_000
	},
	{
		id: 'sensevoice-small',
		name: 'SenseVoice Small',
		family: 'ctc',
		languages: ['ko', 'en', 'ja', 'zh'],
		sampleRate: 16000,
		streaming: true,
		sizeBytes: 234_000_000
	}
];

const catalog: CatalogModel[] = [
	{
		id: 'whisper-base',
		name: 'Whisper base',
		description: '가장 가벼움. 빠르지만 한국어 정확도는 낮음',
		family: 'encoder-decoder',
		languages: [],
		sizeBytes: 79_375_095,
		installed: false
	},
	{
		id: 'whisper-small',
		name: 'Whisper small',
		description: '추천. 속도와 한국어 정확도의 균형',
		family: 'encoder-decoder',
		languages: [],
		sizeBytes: 251_557_471,
		installed: false
	},
	{
		id: 'whisper-large-v3-turbo',
		name: 'Whisper large-v3 turbo',
		description: '한국어 정확도 가장 높음. 용량이 크고 CPU에서는 느림',
		family: 'encoder-decoder',
		languages: [],
		sizeBytes: 1_087_239_377,
		installed: false
	}
];

const listCatalog = () =>
	catalog.map((c) => ({ ...c, installed: models.some((m) => m.id === c.id) }));

const cancelled = new Set<string>();

/** 약 4초에 걸쳐 받는 척한다 */
async function downloadModel(id: string): Promise<boolean> {
	const entry = catalog.find((c) => c.id === id);
	if (!entry) throw new Error(`받을 수 없는 모델: ${id}`);
	cancelled.delete(id);
	const total = entry.sizeBytes;
	for (let i = 1; i <= 40; i++) {
		await new Promise((r) => setTimeout(r, 100));
		if (cancelled.delete(id)) return false;
		send('model:download', {
			modelId: id,
			downloadedBytes: Math.round((total * i) / 40),
			totalBytes: total
		});
	}
	models.push({
		id,
		name: entry.name,
		family: entry.family,
		languages: entry.languages,
		sampleRate: 16000,
		streaming: false,
		sizeBytes: total
	});
	return true;
}

const sources: AudioSources = {
	inputs: [
		{ id: 'builtin', name: 'MacBook Pro 마이크', isDefault: true },
		{ id: 'airpods', name: 'AirPods Pro', isDefault: false }
	],
	apps: [
		{ id: 'com.google.Chrome', name: 'Chrome' },
		{ id: 'us.zoom.xos', name: 'Zoom' },
		{ id: 'com.tinyspeck.slackmacgap', name: 'Slack' }
	],
	systemAvailable: true,
	systemError: null
};

const MIC: NoteSource = { id: 'input', kind: 'input', label: 'MacBook Pro 마이크' };
const ZOOM: NoteSource = { id: 'app:us.zoom.xos', kind: 'app', label: 'Zoom' };
const SYSTEM: NoteSource = { id: 'system', kind: 'system', label: '시스템 오디오' };

const lines: [NoteSource, string][] = [
	[ZOOM, '네, 그럼 오늘 회의 시작하겠습니다. 지난주 이슈부터 정리해볼게요.'],
	[MIC, '모델 로딩 시간이 너무 길다는 피드백이 제일 많았습니다.'],
	[ZOOM, '첫 실행 때만 그런 건가요, 아니면 매번 그런가요?'],
	[MIC, '매번이요. 세션을 열 때마다 ONNX 세션을 새로 만들고 있어서요.'],
	[ZOOM, '그럼 세션을 캐시하는 방향으로 가면 되겠네요.'],
	[MIC, '네, 마지막으로 쓴 모델은 앱 시작할 때 미리 올려두려고 합니다.'],
	[ZOOM, '좋습니다. 메모리 사용량은 따로 측정해서 공유 부탁드려요.'],
	[MIC, '알겠습니다. 다음 주까지 벤치마크 결과 정리해서 올릴게요.']
];

function segmentsFrom(pairs: [NoteSource, string][], gapMs = 6500): TranscriptSegment[] {
	return pairs.map(([src, text], i) => ({
		id: i,
		sourceId: src.id,
		text,
		startMs: i * gapMs + 400,
		endMs: (i + 1) * gapMs
	}));
}

const notes = new Map<string, Note>();

function seed(id: string, title: string, daysAgo: number, srcs: NoteSource[], summary: string) {
	const transcript = segmentsFrom(lines.filter(([s]) => srcs.includes(s)));
	notes.set(id, {
		meta: {
			id,
			title,
			createdAt: Date.now() - daysAgo * 24 * 60 * MIN,
			durationMs: (transcript.at(-1)?.endMs ?? 0) + 2000,
			modelId: models[0].id,
			sources: srcs,
			recordings: []
		},
		summary,
		transcript,
		audioPath: null
	});
}

seed(
	'n3',
	'주간 엔진 회의',
	0,
	[MIC, ZOOM],
	`## 요약

- 모델 로딩 시간이 가장 큰 불만 사항
- 원인: 세션을 열 때마다 ONNX 세션을 새로 생성

## 결정 사항

- [ ] 마지막 사용 모델을 앱 시작 시 미리 로드
- [ ] 메모리 사용량 벤치마크 공유 (다음 주)
`
);
seed('n2', '혼자 정리한 아이디어', 2, [MIC], '');
seed('n1', '유튜브 강의 — Rust async', 6, [SYSTEM], '');

// ── 오디오: 길이에 맞는 무음 WAV를 만들어 재생 바를 테스트할 수 있게 한다 ──

const audioCache = new Map<number, string>();

function silentWav(durationMs: number): string {
	const cached = audioCache.get(durationMs);
	if (cached) return cached;
	const rate = 8000;
	const n = Math.floor((rate * durationMs) / 1000);
	const buf = new DataView(new ArrayBuffer(44 + n));
	const str = (o: number, s: string) =>
		[...s].forEach((c, i) => buf.setUint8(o + i, c.charCodeAt(0)));
	str(0, 'RIFF');
	buf.setUint32(4, 36 + n, true);
	str(8, 'WAVEfmt ');
	buf.setUint32(16, 16, true);
	buf.setUint16(20, 1, true); // PCM
	buf.setUint16(22, 1, true); // mono
	buf.setUint32(24, rate, true);
	buf.setUint32(28, rate, true);
	buf.setUint16(32, 1, true);
	buf.setUint16(34, 8, true); // 8-bit
	str(36, 'data');
	buf.setUint32(40, n, true);
	for (let i = 0; i < n; i++) buf.setUint8(44 + i, 128);
	const url = URL.createObjectURL(new Blob([buf], { type: 'audio/wav' }));
	audioCache.set(durationMs, url);
	return url;
}

// ── 녹음 시뮬레이션 ──

let recording: { noteId: string; startedAt: number; offsetMs: number; timers: number[] } | null =
	null;

function send<K extends keyof EventMap>(event: K, payload: EventMap[K]) {
	void emit(event, payload);
}

function toNoteSource(c: CaptureSource): NoteSource {
	switch (c.kind) {
		case 'input': {
			const dev = sources.inputs.find((d) => d.id === c.deviceId) ?? sources.inputs[0];
			return { id: 'input', kind: 'input', label: dev.name };
		}
		case 'app': {
			const app = sources.apps.find((a) => a.id === c.appId);
			return { id: `app:${c.appId}`, kind: 'app', label: app?.name ?? c.appId };
		}
		case 'system':
			return SYSTEM;
	}
}

function createNote(title: string) {
	const meta = {
		id: `n${Date.now()}`,
		title,
		createdAt: Date.now(),
		durationMs: 0,
		modelId: null,
		sources: [],
		recordings: []
	};
	notes.set(meta.id, { meta, summary: '', transcript: [], audioPath: null });
	return meta;
}

function start(id: string, config: RecordingConfig) {
	if (recording) throw new Error('이미 녹음 중입니다.');
	if (config.sources.length === 0) throw new Error('입력 소스를 하나 이상 선택하세요.');

	const note = notes.get(id);
	if (!note) throw new Error(`필기를 찾을 수 없습니다: ${id}`);
	const noteSources = config.sources.map(toNoteSource);
	for (const src of noteSources) {
		if (!note.meta.sources.some((s) => s.id === src.id)) note.meta.sources.push(src);
	}
	if (config.modelId) note.meta.modelId = config.modelId;
	const meta = note.meta;

	send('recorder:status', { state: 'loading', modelId: config.modelId });
	const timers: number[] = [];
	recording = { noteId: id, startedAt: 0, offsetMs: meta.durationMs, timers };

	timers.push(
		window.setTimeout(() => {
			if (!recording) return;
			recording.startedAt = Date.now();
			const transcribing = config.modelId !== null;
			send('recorder:status', {
				state: 'recording',
				noteId: id,
				startedAt: recording.startedAt,
				transcribing
			});
			simulate(id, noteSources, timers, transcribing);
		}, 800)
	);
	return meta;
}

function simulate(noteId: string, srcs: NoteSource[], timers: number[], transcribing: boolean) {
	const note = notes.get(noteId)!;
	// 시각은 필기 음성 기준: 이전 녹음 길이만큼 offset
	const offset = recording?.offsetMs ?? 0;
	const elapsed = () => offset + Date.now() - (recording?.startedAt ?? Date.now());

	timers.push(
		window.setInterval(() => {
			const levels: AudioLevels = {};
			for (const s of srcs) {
				const rms = Math.random() * 0.5;
				levels[s.id] = { rms, peak: Math.min(1, rms + Math.random() * 0.3) };
			}
			send('audio:levels', levels);
		}, 50)
	);

	if (!transcribing) return;
	let line = 0;
	let word = 0;
	let startMs = 0;
	timers.push(
		window.setInterval(() => {
			const src = srcs[line % srcs.length];
			const words = lines[line % lines.length][1].split(' ');
			if (word === 0) startMs = elapsed();
			word++;
			if (word < words.length) {
				send('transcript:partial', {
					noteId,
					sourceId: src.id,
					text: words.slice(0, word).join(' '),
					startMs
				});
				return;
			}
			const segment: TranscriptSegment = {
				id: note.transcript.length,
				sourceId: src.id,
				text: words.join(' '),
				startMs,
				endMs: elapsed()
			};
			note.transcript.push(segment);
			send('transcript:final', { ...segment, noteId });
			line++;
			word = 0;
		}, 220)
	);
}

function stop() {
	if (!recording) return;
	const { noteId, startedAt, offsetMs, timers } = recording;
	timers.forEach((t) => (clearTimeout(t), clearInterval(t)));
	const note = notes.get(noteId);
	if (note && startedAt) {
		const durationMs = Date.now() - startedAt;
		note.meta.recordings.push({ startedAt, offsetMs, durationMs, tracks: [] });
		note.meta.durationMs = offsetMs + durationMs;
	}
	recording = null;
	send('recorder:status', { state: 'idle' });
}

// ── 명령 디스패치 ──

function getNote(id: string): Note {
	const note = notes.get(id);
	if (!note) throw new Error(`필기를 찾을 수 없습니다: ${id}`);
	const done = recording?.noteId !== id && note.meta.durationMs > 0;
	return { ...note, audioPath: done ? silentWav(note.meta.durationMs) : null };
}

function updateNote(id: string, patch: NotePatch) {
	const note = notes.get(id);
	if (!note) throw new Error(`필기를 찾을 수 없습니다: ${id}`);
	if (patch.title !== undefined) note.meta.title = patch.title;
	if (patch.summary !== undefined) note.summary = patch.summary;
	return note.meta;
}

// ── 가져오기 / 요약 / 설정 ──

function importAudio(path: string, title: string | null) {
	const name = path.split('/').pop() ?? path;
	const id = `n${Date.now()}`;
	const meta = {
		id,
		title: title || name.replace(/\.[^.]+$/, ''),
		createdAt: Date.now(),
		durationMs: 95_000,
		modelId: null,
		sources: [{ id: 'file', kind: 'file' as const, label: name }],
		recordings: [{ startedAt: Date.now(), offsetMs: 0, durationMs: 95_000, tracks: [] }]
	};
	notes.set(id, { meta, summary: '', transcript: [], audioPath: null });
	return meta;
}

async function generateSummary(id: string) {
	const note = getNote(id);
	const { provider } = settings.summary;
	const remote = provider === 'local' ? null : settings.summary[provider];
	const model = remote ? remote.model : settings.summary.model;
	if (!model) throw new Error('설정 > 요약에서 사용할 LLM 모델을 지정하세요.');
	if (remote && !remote.apiKey) throw new Error('설정 > 요약에서 API 키를 입력하세요.');
	if (note.transcript.length === 0) throw new Error('전사 내용이 없어 요약할 수 없습니다.');
	await new Promise((r) => setTimeout(r, 1500));
	const summary = `## 요약\n\n${note.transcript
		.slice(0, 3)
		.map((s) => `- ${s.text}`)
		.join('\n')}\n\n_(mock 요약 · ${provider} · ${model})_\n`;
	notes.get(id)!.summary = summary;
	return summary;
}

let settings: Settings = {
	theme: 'system',
	themeId: 'fillgi',
	customThemes: [],
	language: null,
	summary: {
		provider: 'local',
		baseUrl: 'http://localhost:11434/v1',
		model: '',
		prompt: '전사 원본을 요약하라.',
		claude: { model: '', apiKey: '' },
		gemini: { model: '', apiKey: '' },
		openrouter: { model: '', apiKey: '' }
	}
};

type Args = Record<string, unknown>;

const handlers: Record<string, (args: Args) => unknown> = {
	list_models: () => models,
	list_catalog: () => listCatalog(),
	download_model: (a) => downloadModel(a.id as string),
	cancel_download: (a) => void cancelled.add(a.id as string),
	list_audio_sources: () => sources,
	list_notes: () =>
		[...notes.values()].map((n) => n.meta).sort((a, b) => b.createdAt - a.createdAt),
	get_note: (a) => getNote(a.id as string),
	update_note: (a) => updateNote(a.id as string, a.patch as NotePatch),
	delete_note: (a) => void notes.delete(a.id as string),
	create_note: (a) => createNote(a.title as string),
	start_recording: (a) => start(a.noteId as string, a.config as RecordingConfig),
	stop_recording: () => stop(),
	import_audio: (a) => importAudio(a.path as string, a.title as string | null),
	generate_summary: (a) => generateSummary(a.id as string),
	get_settings: () => settings,
	update_settings: (a) => (settings = a.settings as Settings),
	app_paths: () => ({
		notesDir: '~/Library/Application Support/io.github.remoen.fillgi/notes',
		modelsDir: '~/Library/Application Support/io.github.remoen.fillgi/models'
	}),
	open_dir: () => console.info('[mock] open_dir'),
	open_privacy_settings: () => console.info('[mock] open_privacy_settings'),
	'plugin:dialog|open': () => '/Users/me/Downloads/강의 녹음.m4a'
};

export function installMockBackend() {
	mockIPC(
		async (cmd, args) => {
			const handler = handlers[cmd];
			if (!handler) throw new Error(`[mock] 알 수 없는 명령: ${cmd}`);
			await new Promise((r) => setTimeout(r, 60));
			return handler((args ?? {}) as Args);
		},
		{ shouldMockEvents: true }
	);
	console.info('[fillgi] mock 백엔드로 실행 중');
}
