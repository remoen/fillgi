import { isTauri } from '@tauri-apps/api/core';

/** 백엔드 연결을 준비한다. Tauri 밖(브라우저 dev)에서는 mock 백엔드를 설치한다. */
export async function connectBackend(): Promise<boolean> {
	if (isTauri()) return true;
	if (import.meta.env.DEV) {
		const { installMockBackend } = await import('./mock.ts');
		installMockBackend();
		return true;
	}
	return false;
}
