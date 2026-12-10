export * from './color.ts';
export * from './tokens.ts';
export * from './presets.ts';
export * from './file.ts';

import { themeCss, type ThemeDefinition } from './tokens.ts';

const STYLE_ID = 'fillgi-theme';

/** 테마 색을 문서에 주입한다 (`<head>`의 style 하나를 갱신) */
export function injectTheme(theme: ThemeDefinition) {
	let el = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
	if (!el) {
		el = document.createElement('style');
		el.id = STYLE_ID;
		document.head.append(el);
	}
	el.textContent = themeCss(theme);
}
