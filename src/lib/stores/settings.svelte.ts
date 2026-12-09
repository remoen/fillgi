import {
	appPaths,
	getSettings,
	updateSettings,
	type AppPaths,
	type CustomTheme,
	type Settings,
	type Theme
} from '#lib/ipc/index.ts';
import {
	BUILTIN_THEMES,
	DEFAULT_THEME_ID,
	injectTheme,
	type ThemeDefinition
} from '#lib/theme/index.ts';
import { errors } from './errors.svelte.ts';

const SAVE_DELAY_MS = 400;

/** 밝기 모드 → `<html data-theme>` 값 (layout.css 정적 테마 이름과 같다) */
const MODES: Record<Theme, string | null> = { system: null, light: 'fillgi', dark: 'fillgi-dark' };

class SettingsStore {
	value = $state<Settings>({
		theme: 'system',
		themeId: DEFAULT_THEME_ID,
		customThemes: [],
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
	/** 테마 편집 중 미리보기. 있으면 저장된 테마 대신 앱 전체에 적용된다 */
	previewTheme = $state<ThemeDefinition | null>(null);

	/** 기본 제공 + 사용자 테마 */
	themes = $derived<ThemeDefinition[]>([...BUILTIN_THEMES, ...this.value.customThemes]);
	activeTheme = $derived<ThemeDefinition>(
		this.themes.find((t) => t.id === this.value.themeId) ?? BUILTIN_THEMES[0]
	);

	#timer: ReturnType<typeof setTimeout> | undefined;

	async load() {
		const [value, paths] = await Promise.all([errors.guard(getSettings), errors.guard(appPaths)]);
		// 이전 버전 설정 파일에는 테마 필드가 없을 수 있다
		if (value) this.value = { ...this.value, ...value, customThemes: value.customThemes ?? [] };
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

	/** 사용자 테마를 추가하거나(같은 id가 없으면) 고친다 */
	saveCustomTheme(theme: CustomTheme, select = true) {
		const list = this.value.customThemes;
		const customThemes = list.some((t) => t.id === theme.id)
			? list.map((t) => (t.id === theme.id ? theme : t))
			: [...list, theme];
		this.update({ customThemes, ...(select && { themeId: theme.id }) });
	}

	deleteCustomTheme(id: string) {
		this.update({
			customThemes: this.value.customThemes.filter((t) => t.id !== id),
			...(this.value.themeId === id && { themeId: DEFAULT_THEME_ID })
		});
	}

	/** 밝기 모드는 `<html data-theme>`, 색은 주입한 `<style>`로 반영한다 */
	applyTheme() {
		const mode = MODES[this.value.theme];
		if (mode) document.documentElement.dataset.theme = mode;
		else delete document.documentElement.dataset.theme;
		injectTheme(this.previewTheme ?? this.activeTheme);
	}
}

export const settings = new SettingsStore();

export function newThemeId() {
	return `custom-${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
}
