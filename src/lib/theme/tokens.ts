/**
 * 테마 추상화: 네 가지 색(ThemeColors) → daisyUI 색 토큰 전체(라이트/다크).
 *
 * 컴포넌트는 daisyUI 의미 토큰(bg-base-100, btn-primary, text-base-content …)만 쓰고,
 * 실제 색은 여기서 계산해 `<style id="fillgi-theme">`로 주입한다.
 * layout.css의 정적 테마는 JS가 돌기 전 첫 화면용 기본값일 뿐이다.
 */
import type { ThemeColors } from '#lib/ipc/index.ts';
import { darken, ensureContrast, lighten, luminance, mix, readableOn, contrast } from './color.ts';

export type Mode = 'light' | 'dark';

export const TOKEN_NAMES = [
	'base-100',
	'base-200',
	'base-300',
	'base-content',
	'primary',
	'primary-content',
	'secondary',
	'secondary-content',
	'accent',
	'accent-content',
	'neutral',
	'neutral-content',
	'info',
	'info-content',
	'success',
	'success-content',
	'warning',
	'warning-content',
	'error',
	'error-content'
] as const;

export type TokenName = (typeof TOKEN_NAMES)[number];
export type Tokens = Record<TokenName, string>;

/** 상태 색(정보/성공/경고/오류)은 의미가 바뀌지 않도록 팔레트와 무관하게 고정 */
const STATUS: Record<Mode, Record<'info' | 'success' | 'warning' | 'error', string>> = {
	light: { info: '#5f7f8c', success: '#6f8a4a', warning: '#c99a3c', error: '#b0533f' },
	dark: { info: '#8fb0bd', success: '#a3b878', warning: '#e0b35a', error: '#d97a63' }
};

/** seed를 어둡게 해 목표 휘도에 맞춘다 (seed가 밝은 색이어도 다크 배경이 충분히 어둡도록) */
function shadeTo(seed: string, targetLum: number): string {
	if (luminance(seed) <= targetLum) return seed;
	let lo = 0;
	let hi = 1;
	for (let i = 0; i < 20; i++) {
		const t = (lo + hi) / 2;
		if (luminance(darken(seed, t)) > targetLum) lo = t;
		else hi = t;
	}
	return darken(seed, hi);
}

function statusTokens(mode: Mode, dark: string, light: string) {
	const s = STATUS[mode];
	const on = (bg: string) => readableOn(bg, [light, dark]);
	return {
		info: s.info,
		'info-content': on(s.info),
		success: s.success,
		'success-content': on(s.success),
		warning: s.warning,
		'warning-content': on(s.warning),
		error: s.error,
		'error-content': on(s.error)
	};
}

function deriveLight(c: ThemeColors): Tokens {
	const base100 = lighten(c.base, 0.5);
	const content = ensureContrast(darken(c.primary, 0.42), base100, 7);
	const neutral = darken(c.primary, 0.27);
	const deep = (hex: string) => darken(hex, 0.78);
	return {
		'base-100': base100,
		'base-200': c.base,
		'base-300': mix(c.base, c.primary, 0.12),
		'base-content': content,
		primary: c.primary,
		'primary-content': readableOn(c.primary, [c.base, content]),
		secondary: c.secondary,
		'secondary-content': readableOn(c.secondary, [deep(c.secondary), c.base]),
		accent: c.accent,
		'accent-content': readableOn(c.accent, [content, c.base]),
		neutral,
		'neutral-content': readableOn(neutral, [c.base, content]),
		...statusTokens('light', content, base100)
	};
}

function deriveDark(c: ThemeColors): Tokens {
	// 휘도 목표치는 기본 fillgi 다크 테마에서 잰 값
	const base100 = shadeTo(c.primary, 0.016);
	const content = ensureContrast(c.base, base100, 7);
	// 어두운 배경 위에서는 더 잘 보이는 쪽을 primary로, 나머지를 accent로
	const [primary, accent] =
		contrast(c.accent, base100) >= contrast(c.primary, base100)
			? [c.accent, c.primary]
			: [c.primary, c.accent];
	const neutral = shadeTo(c.primary, 0.006);
	const deep = (hex: string) => darken(hex, 0.78);
	return {
		'base-100': base100,
		'base-200': shadeTo(c.primary, 0.011),
		'base-300': shadeTo(c.primary, 0.028),
		'base-content': content,
		primary,
		'primary-content': readableOn(primary, [base100, content]),
		secondary: c.secondary,
		'secondary-content': readableOn(c.secondary, [deep(c.secondary), content]),
		accent,
		'accent-content': readableOn(accent, [content, base100]),
		neutral,
		'neutral-content': readableOn(neutral, [content, base100]),
		...statusTokens('dark', base100, content)
	};
}

export function deriveTokens(colors: ThemeColors, mode: Mode): Tokens {
	return mode === 'light' ? deriveLight(colors) : deriveDark(colors);
}

/** 테마 정의. 기본 제공 테마는 손으로 다듬은 값(overrides)으로 계산값을 덮어쓸 수 있다 */
export interface ThemeDefinition {
	id: string;
	name: string;
	colors: ThemeColors;
	builtin?: boolean;
	overrides?: Partial<Record<Mode, Partial<Tokens>>>;
}

export function resolveTokens(theme: ThemeDefinition, mode: Mode): Tokens {
	return { ...deriveTokens(theme.colors, mode), ...theme.overrides?.[mode] };
}

/** `--color-*: …;` 선언 목록 */
export function tokenDeclarations(tokens: Tokens): string {
	return TOKEN_NAMES.map((n) => `--color-${n}: ${tokens[n]};`).join(' ');
}

/**
 * 앱 전체에 적용할 CSS.
 * `<html data-theme>`: 없음 → OS 설정, `fillgi` → 라이트, `fillgi-dark` → 다크.
 * `:root:root`로 명시도를 높여 layout.css의 정적 기본 테마보다 항상 우선한다.
 */
export function themeCss(theme: ThemeDefinition): string {
	const light = tokenDeclarations(resolveTokens(theme, 'light'));
	const dark = tokenDeclarations(resolveTokens(theme, 'dark'));
	return [
		`:root:root { color-scheme: light; ${light} }`,
		`:root:root[data-theme='fillgi-dark'] { color-scheme: dark; ${dark} }`,
		`@media (prefers-color-scheme: dark) { :root:root:not([data-theme]) { color-scheme: dark; ${dark} } }`
	].join('\n');
}
