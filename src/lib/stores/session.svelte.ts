import {
	isTauri,
	listInputDevices,
	listModels,
	on,
	startSession,
	stopSession,
	type AudioLevel,
	type InputDevice,
	type ModelInfo,
	type SessionConfig,
	type SessionStatus
} from '#lib/ipc/index.ts';
import { Transcript } from './transcript.svelte.ts';

const SILENT: AudioLevel = { rms: 0, peak: 0 };

class SessionStore {
	status = $state<SessionStatus>({ state: 'idle' });
	level = $state<AudioLevel>(SILENT);
	models = $state<ModelInfo[]>([]);
	devices = $state<InputDevice[]>([]);
	config = $state<SessionConfig>({ modelId: '', deviceId: null, language: null });
	/** 명령 호출 실패 등 status 이벤트로 오지 않는 에러 */
	error = $state<string | null>(null);

	readonly transcript = new Transcript();

	readonly isRunning = $derived(this.status.state === 'running');
	readonly isLoading = $derived(this.status.state === 'loading');
	readonly selectedModel = $derived(this.models.find((m) => m.id === this.config.modelId));

	/** 백엔드 이벤트를 구독하고 목록을 불러온다. 반환값으로 구독을 해제한다. */
	async init(): Promise<() => void> {
		if (!isTauri()) {
			this.error = 'Tauri 환경이 아닙니다. `bun run tauri dev` 로 실행하세요.';
			return () => {};
		}

		const unlisten = await Promise.all([
			on('session:status', (s) => this.#onStatus(s)),
			on('transcript:partial', (p) => this.transcript.applyPartial(p)),
			on('transcript:final', (s) => this.transcript.applyFinal(s)),
			on('audio:level', (l) => (this.level = l))
		]);
		await this.refresh();

		return () => unlisten.forEach((fn) => fn());
	}

	async refresh() {
		await this.#guard(async () => {
			const [models, devices] = await Promise.all([listModels(), listInputDevices()]);
			this.models = models;
			this.devices = devices;
			if (!models.some((m) => m.id === this.config.modelId)) {
				this.config.modelId = models[0]?.id ?? '';
			}
		});
	}

	async start() {
		if (!this.config.modelId) return;
		await this.#guard(() => startSession($state.snapshot(this.config)));
	}

	async stop() {
		await this.#guard(() => stopSession());
	}

	#onStatus(status: SessionStatus) {
		// 백엔드는 transcript 이벤트보다 running 상태를 먼저 보내야 한다 (docs/ipc-contract.md)
		if (status.state === 'running' && status.sessionId !== this.transcript.sessionId) {
			this.transcript.reset(status.sessionId);
		}
		if (status.state !== 'running') this.level = SILENT;
		this.status = status;
	}

	async #guard(fn: () => Promise<unknown>) {
		this.error = null;
		try {
			await fn();
		} catch (e) {
			this.error = e instanceof Error ? e.message : String(e);
		}
	}
}

export const session = new SessionStore();
