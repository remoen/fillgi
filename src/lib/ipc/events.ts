import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { EventMap } from './types.ts';

export function on<K extends keyof EventMap>(
	event: K,
	handler: (payload: EventMap[K]) => void
): Promise<UnlistenFn> {
	return listen<EventMap[K]>(event, (e) => handler(e.payload));
}
