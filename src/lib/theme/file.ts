/**
 * 테마 파일(`*.fillgi-theme.json`) 내보내기/가져오기.
 *
 * {
 *   "format": "fillgi-theme",
 *   "version": 1,
 *   "name": "내 테마",
 *   "colors": { "primary": "#654d3e", "secondary": "#8d9059", "accent": "#c5c598", "base": "#f5eecd" }
 * }
 */
import { isTauri } from '@tauri-apps/api/core';
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
import { readThemeFile, writeThemeFile, type ThemeColors } from '#lib/ipc/index.ts';
import { normalizeHex } from './color.ts';

export const THEME_FILE_FORMAT = 'fillgi-theme';
export const THEME_FILE_VERSION = 1;
const COLOR_KEYS = ['primary', 'secondary', 'accent', 'base'] as const;

export interface ThemeFile {
	name: string;
	colors: ThemeColors;
}

export function serializeTheme(theme: ThemeFile): string {
	return (
		JSON.stringify(
			{
				format: THEME_FILE_FORMAT,
				version: THEME_FILE_VERSION,
				name: theme.name,
				colors: theme.colors
			},
			null,
			2
		) + '\n'
	);
}

/** 파일 내용을 검증해 테마로 바꾼다. 문제가 있으면 사용자에게 보여줄 메시지로 throw */
export function parseTheme(text: string): ThemeFile {
	let data: unknown;
	try {
		data = JSON.parse(text);
	} catch {
		throw new Error('테마 파일을 읽을 수 없습니다 (JSON 형식이 아님).');
	}
	const obj = data as Record<string, unknown> | null;
	if (!obj || typeof obj !== 'object' || obj.format !== THEME_FILE_FORMAT) {
		throw new Error('fillgi 테마 파일이 아닙니다.');
	}
	if (typeof obj.version === 'number' && obj.version > THEME_FILE_VERSION) {
		throw new Error('더 새로운 버전의 fillgi에서 만든 테마 파일입니다.');
	}
	const raw = (obj.colors ?? {}) as Record<string, unknown>;
	const colors = {} as ThemeColors;
	for (const key of COLOR_KEYS) {
		const hex = typeof raw[key] === 'string' ? normalizeHex(raw[key]) : null;
		if (!hex) throw new Error(`테마 파일의 색 "${key}" 값이 올바르지 않습니다.`);
		colors[key] = hex;
	}
	const name = typeof obj.name === 'string' && obj.name.trim() ? obj.name.trim() : '가져온 테마';
	return { name: name.slice(0, 60), colors };
}

function fileName(name: string) {
	const safe = name.replace(/[\\/:*?"<>|]+/g, '').trim() || 'theme';
	return `${safe}.fillgi-theme.json`;
}

const FILTERS = [{ name: 'fillgi 테마', extensions: ['json'] }];

/** 저장 위치를 물어 파일로 내보낸다. 취소하면 false */
export async function exportThemeFile(theme: ThemeFile): Promise<boolean> {
	const text = serializeTheme(theme);
	if (!isTauri()) {
		// 브라우저 개발 모드: 다운로드로 대신한다
		const url = URL.createObjectURL(new Blob([text], { type: 'application/json' }));
		const a = Object.assign(document.createElement('a'), {
			href: url,
			download: fileName(theme.name)
		});
		a.click();
		URL.revokeObjectURL(url);
		return true;
	}
	const path = await saveDialog({ defaultPath: fileName(theme.name), filters: FILTERS });
	if (!path) return false;
	await writeThemeFile(path, text);
	return true;
}

/** 파일을 골라 테마를 읽는다. 취소하면 null */
export async function importThemeFile(): Promise<ThemeFile | null> {
	if (!isTauri()) {
		const file = await new Promise<File | null>((resolve) => {
			const input = Object.assign(document.createElement('input'), {
				type: 'file',
				accept: '.json,application/json'
			});
			input.onchange = () => resolve(input.files?.[0] ?? null);
			input.oncancel = () => resolve(null);
			input.click();
		});
		return file ? parseTheme(await file.text()) : null;
	}
	const path = await openDialog({ multiple: false, directory: false, filters: FILTERS });
	if (!path) return null;
	return parseTheme(await readThemeFile(path));
}
