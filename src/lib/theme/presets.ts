import type { ThemeDefinition } from './tokens.ts';

export const DEFAULT_THEME_ID = 'fillgi';

/** 기본 제공 테마. 사용자 테마와 똑같이 네 가지 색으로 정의된다 */
export const BUILTIN_THEMES: ThemeDefinition[] = [
	{
		id: DEFAULT_THEME_ID,
		name: 'fillgi',
		builtin: true,
		// bark · olive · sage · cream
		colors: { primary: '#654d3e', secondary: '#8d9059', accent: '#c5c598', base: '#f5eecd' },
		// 원래 디자인을 그대로 유지하기 위해 손으로 다듬은 값
		overrides: {
			light: {
				'base-100': '#fbf8ea',
				'base-300': '#e8deb5',
				'base-content': '#3a2d24',
				'secondary-content': '#1f2010',
				'accent-content': '#3a2d24',
				neutral: '#4a382d',
				'neutral-content': '#f5eecd',
				'info-content': '#f5eecd',
				'success-content': '#f5eecd',
				'warning-content': '#2a1f12',
				'error-content': '#fbf8ea'
			},
			dark: {
				'base-100': '#2a221c',
				'base-200': '#221b16',
				'base-300': '#3a2f27',
				'base-content': '#f5eecd',
				'primary-content': '#2a221c',
				'secondary-content': '#1f2010',
				'accent-content': '#f5eecd',
				neutral: '#171210',
				'neutral-content': '#f5eecd',
				'info-content': '#1a2226',
				'success-content': '#1f2010',
				'warning-content': '#2a1f12',
				'error-content': '#2a1712'
			}
		}
	},
	{
		id: 'ocean',
		name: '바다',
		builtin: true,
		colors: { primary: '#1f4e6b', secondary: '#4f8a8b', accent: '#a9d1df', base: '#eef5f7' }
	},
	{
		id: 'plum',
		name: '자두',
		builtin: true,
		colors: { primary: '#5b3256', secondary: '#9a6b8f', accent: '#e3b7c8', base: '#f8eef1' }
	}
];
