import {
	listAudioSources,
	listModels,
	on,
	startRecording,
	stopRecording,
	type AudioLevels,
	type AudioSources,
	type CaptureSource,
	type ModelInfo,
	type RecorderStatus
} from '#lib/ipc/index.ts';
import { errors } from './errors.svelte.ts';
import { notes } from './notes.svelte.ts';
import { settings } from './settings.svelte.ts';
import { LiveTranscript } from './transcript.svelte.ts';

/** 녹음 소스 선택, 녹음 상태, 실시간 전사 */
class RecorderStore {
	status = $state<RecorderStatus>({ state: 'idle' });
	levels = $state<AudioLevels>({});
	models = $state<ModelInfo[]>([]);
	available = $state<AudioSources>({
		inputs: [],
		apps: [],
		systemAvailable: false,
		systemError: null
	});

	// 소스 선택
	/** null이면 전사 없이 녹음만 */
	modelId = $state<string | null>(null);
	input = $state({ enabled: true, deviceId: null as string | null });
	apps = $state({ enabled: false, ids: [] as string[] });
	system = $state({ enabled: false });

	readonly live = new LiveTranscript();

	readonly isRecording = $derived(this.status.state === 'recording');
	readonly isLoading = $derived(this.status.state === 'loading');
	readonly isBusy = $derived(this.isRecording || this.isLoading);
	readonly recordingNoteId = $derived(
		this.status.state === 'recording' ? this.status.noteId : null
	);
	readonly transcribing = $derived(
		this.status.state === 'recording' ? this.status.transcribing : false
	);
	readonly startedAt = $derived(this.status.state === 'recording' ? this.status.startedAt : 0);

	readonly sources = $derived.by(() => {
		const list: CaptureSource[] = [];
		if (this.input.enabled) list.push({ kind: 'input', deviceId: this.input.deviceId });
		if (this.apps.enabled) for (const appId of this.apps.ids) list.push({ kind: 'app', appId });
		if (this.system.enabled && this.available.systemAvailable) list.push({ kind: 'system' });
		return list;
	});

	readonly canRecord = $derived(!this.isBusy && this.sources.length > 0);

	/** 백엔드 이벤트를 구독한다. 반환값으로 구독을 해제한다. */
	async init(): Promise<() => void> {
		const unlisten = await Promise.all([
			on('recorder:status', (s) => this.#onStatus(s)),
			on('transcript:partial', (p) => this.live.applyPartial(p)),
			on('transcript:final', (f) => this.live.applyFinal(f)),
			on('audio:levels', (l) => (this.levels = l))
		]);
		await Promise.all([this.refreshModels(), this.refreshSources()]);
		return () => unlisten.forEach((fn) => fn());
	}

	async refreshModels() {
		const models = await errors.guard(listModels);
		if (!models) return;
		this.models = models;
		if (!models.some((m) => m.id === this.modelId)) this.modelId = models[0]?.id ?? null;
	}

	async refreshSources() {
		const available = await errors.guard(listAudioSources);
		if (!available) return;
		this.available = available;
		this.apps.ids = this.apps.ids.filter((id) => available.apps.some((a) => a.id === id));
	}

	/** 필기에 녹음을 시작한다 (기존 음성 뒤에 이어 붙음) */
	async start(noteId: string) {
		if (!this.canRecord) return;
		await notes.flush();
		const meta = await errors.guard(() =>
			startRecording(noteId, {
				modelId: this.modelId,
				language: settings.value.language,
				sources: $state.snapshot(this.sources)
			})
		);
		if (!meta) return;
		await notes.refresh();
		// 녹음 소스가 meta에 추가되었으므로 화면의 필기도 갱신
		if (notes.current?.meta.id === noteId) notes.current.meta = meta;
	}

	/** 정지 처리(믹스, 남은 전사) 중. 버튼을 두 번 누르지 않게 한다 */
	stopping = $state(false);

	async stop() {
		if (this.stopping) return;
		this.stopping = true;
		try {
			await errors.guard(stopRecording);
		} finally {
			this.stopping = false;
		}
	}

	#onStatus(status: RecorderStatus) {
		const finished = this.recordingNoteId;
		// 백엔드는 transcript 이벤트보다 recording 상태를 먼저 보내야 한다 (docs/ipc-contract.md)
		// 같은 필기에 다시 녹음해도 이전 녹음분은 note.transcript에 있으므로 매번 비운다
		if (status.state === 'recording' && finished !== status.noteId) {
			this.live.reset(status.noteId);
		}
		if (status.state !== 'recording') this.levels = {};
		if (status.state === 'error') errors.report(status.message);
		this.status = status;

		if (finished && status.state !== 'recording') {
			void notes.refresh();
			if (notes.current?.meta.id === finished) void notes.reload();
		}
	}
}

export const recorder = new RecorderStore();
