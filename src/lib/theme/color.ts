/** 테마 생성에 쓰는 최소한의 색 연산 (sRGB hex 기준) */

export type Rgb = [number, number, number];

const HEX_RE = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i;

/** `#abc`, `abc`, `#aabbcc` → `#aabbcc`. 올바르지 않으면 null */
export function normalizeHex(input: string): string | null {
	const m = HEX_RE.exec(input.trim());
	if (!m) return null;
	let h = m[1].toLowerCase();
	if (h.length === 3) h = [...h].map((c) => c + c).join('');
	return `#${h}`;
}

export function hexToRgb(hex: string): Rgb {
	const h = (normalizeHex(hex) ?? '#000000').slice(1);
	return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
}

export function rgbToHex([r, g, b]: Rgb): string {
	const c = (v: number) =>
		Math.round(Math.min(255, Math.max(0, v)))
			.toString(16)
			.padStart(2, '0');
	return `#${c(r)}${c(g)}${c(b)}`;
}

/** a를 b 쪽으로 t(0..1)만큼 섞는다 */
export function mix(a: string, b: string, t: number): string {
	const x = hexToRgb(a);
	const y = hexToRgb(b);
	return rgbToHex([0, 1, 2].map((i) => x[i] + (y[i] - x[i]) * t) as Rgb);
}

export const darken = (hex: string, t: number) => mix(hex, '#000000', t);
export const lighten = (hex: string, t: number) => mix(hex, '#ffffff', t);

/** WCAG 상대 휘도 */
export function luminance(hex: string): number {
	const [r, g, b] = hexToRgb(hex).map((v) => {
		const s = v / 255;
		return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	});
	return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
	const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
	return (hi + 0.05) / (lo + 0.05);
}

export const isDark = (hex: string) => luminance(hex) < 0.18;

/** 후보 중 bg 위에서 가장 잘 읽히는 색 */
export function readableOn(bg: string, candidates: string[]): string {
	return candidates.reduce((best, c) => (contrast(c, bg) > contrast(best, bg) ? c : best));
}

/**
 * fg가 bg 위에서 최소 대비(min)를 만족할 때까지 bg 반대쪽(검정/흰색)으로 민다.
 * 사용자가 고른 색이 너무 밝거나 어두워도 글자가 읽히도록 하는 안전장치.
 */
export function ensureContrast(fg: string, bg: string, min: number): string {
	if (contrast(fg, bg) >= min) return fg;
	const target = isDark(bg) ? '#ffffff' : '#000000';
	for (let t = 0.05; t <= 1; t += 0.05) {
		const c = mix(fg, target, t);
		if (contrast(c, bg) >= min) return c;
	}
	return target;
}
