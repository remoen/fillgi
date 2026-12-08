import {
	appPaths,
	getSettings,
	updateSettings,
	type AppPaths,
	type Settings,
	type Theme
} from '#lib/ipc/index.ts';
import { errors } from './errors.svelte.ts';

const SAVE_DELAY_MS = 400;

const THEMES: Record<Theme, string | null> = { system: null, light: 'fillgi', dark: 'fillgi-dark' };

class SettingsStore {
	value = $state<Settings>({
		theme: 'system',
		language: null,
		summary: {
			provider: 'local',
			baseUrl: '',
			model: '',
			prompt: '',
			claude: { model: '', apiKey: '' },
			gemini: { model: '', apiKey: '' },
			openrouter: { model: '', apiKey: '' }
		}
	});
	paths = $state<AppPaths | null>(null);
	/** 설정 모달 열림 여부 */
	open = $state(false);

	#timer: ReturnType<typeof setTimeout> | undefined;

	async load() {
		const [value, paths] = await Promise.all([errors.guard(getSettings), errors.guard(appPaths)]);
		if (value) this.value = value;
		if (paths) this.paths = paths;
	}

	/** 즉시 반영하고 저장은 디바운스한다 */
	update(patch: Partial<Settings>) {
		this.value = { ...this.value, ...patch };
		clearTimeout(this.#timer);
		this.#timer = setTimeout(() => {
			void errors.guard(() => updateSettings($state.snapshot(this.value)));
		}, SAVE_DELAY_MS);
	}

	/** <html data-theme>에 반영. system이면 OS 설정(prefers-color-scheme)을 따른다 */
	applyTheme() {
		const theme = THEMES[this.value.theme];
		if (theme) document.documentElement.dataset.theme = theme;
		else delete document.documentElement.dataset.theme;
	}
}

export const settings = new SettingsStore();
