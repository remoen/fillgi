import { open as openDialog } from '@tauri-apps/plugin-dialog';
import {
	createNote,
	deleteNote,
	generateSummary,
	getNote,
	importAudio,
	listNotes,
	updateNote,
	type Note,
	type NoteMeta,
	type NotePatch
} from '#lib/ipc/index.ts';
import { errors } from './errors.svelte.ts';

const SAVE_DELAY_MS = 600;
const titleFmt = new Intl.DateTimeFormat('ko-KR', {
	month: 'long',
	day: 'numeric',
	hour: 'numeric',
	minute: '2-digit'
});
const AUDIO_EXTENSIONS = ['wav', 'mp3', 'm4a', 'aac', 'mp4', 'flac', 'ogg', 'caf', 'aiff'];

/** 필기 목록과 현재 열려 있는 필기 */
class NotesStore {
	list = $state<NoteMeta[]>([]);
	current = $state<Note | null>(null);
	saveState = $state<'saved' | 'pending' | 'saving'>('saved');
	/** 요약 생성 중인 필기 id */
	summarizing = $state<string | null>(null);
	importing = $state(false);
	/** 방금 만든 필기 id — 필기 화면이 제목 입력에 포커스를 준다 */
	justCreated = $state<string | null>(null);

	#pending: NotePatch = {};
	#timer: ReturnType<typeof setTimeout> | undefined;

	async refresh() {
		const list = await errors.guard(listNotes);
		if (list) this.list = list;
	}

	async open(id: string) {
		await this.flush();
		// 저장에 실패해 남은 변경은 이전 필기 것이므로 새 필기로 넘기지 않는다 (에러는 이미 표시됨)
		clearTimeout(this.#timer);
		this.#pending = {};
		this.saveState = 'saved';
		const note = await errors.guard(() => getNote(id));
		this.current = note ?? null;
	}

	/** 백엔드에서 현재 필기를 다시 읽는다 (녹음 종료 후 등) */
	async reload() {
		if (!this.current) return;
		await this.flush();
		const id = this.current?.meta.id;
		if (!id) return;
		const note = await errors.guard(() => getNote(id));
		if (note && this.current?.meta.id === id) this.current = note;
	}

	close() {
		void this.flush();
		this.current = null;
	}

	/** 화면에 즉시 반영하고, 저장은 디바운스한다 */
	edit(patch: NotePatch) {
		const note = this.current;
		if (!note) return;
		if (patch.title !== undefined) {
			note.meta.title = patch.title;
			const item = this.list.find((n) => n.id === note.meta.id);
			if (item) item.title = patch.title;
		}
		if (patch.summary !== undefined) note.summary = patch.summary;

		this.#pending = { ...this.#pending, ...patch };
		this.saveState = 'pending';
		clearTimeout(this.#timer);
		this.#timer = setTimeout(() => void this.flush(), SAVE_DELAY_MS);
	}

	async flush() {
		clearTimeout(this.#timer);
		const note = this.current;
		const patch = this.#pending;
		if (!note || Object.keys(patch).length === 0) return;

		this.#pending = {};
		this.saveState = 'saving';
		const saved = await errors.guard(() => updateNote(note.meta.id, patch));
		if (!saved) {
			// 실패한 변경은 버리지 않고 다음 저장 때 다시 보낸다 (그사이 들어온 변경이 우선)
			if (this.current?.meta.id === note.meta.id) {
				this.#pending = { ...patch, ...this.#pending };
				this.saveState = 'pending';
			}
			return;
		}
		if (Object.keys(this.#pending).length === 0) this.saveState = 'saved';
	}

	/** 빈 필기를 만든다. 성공하면 새 필기 id를 반환한다. */
	async create(): Promise<string | undefined> {
		const meta = await errors.guard(() => createNote(`새 필기 · ${titleFmt.format(Date.now())}`));
		if (!meta) return;
		this.justCreated = meta.id;
		await this.refresh();
		return meta.id;
	}

	/** 파일 선택 → 음성 파일로 새 필기 생성. 성공하면 새 필기 id를 반환한다. */
	async importFile(): Promise<string | undefined> {
		const path = await errors.guard(() =>
			openDialog({
				title: '음성 파일 가져오기',
				multiple: false,
				directory: false,
				filters: [{ name: '음성 파일', extensions: AUDIO_EXTENSIONS }]
			})
		);
		if (!path) return;
		this.importing = true;
		try {
			const meta = await errors.guard(() => importAudio(path));
			if (!meta) return;
			await this.refresh();
			return meta.id;
		} finally {
			this.importing = false;
		}
	}

	/** 전사 원본으로 요약 노트를 생성해 덮어쓴다 */
	async summarize(id: string) {
		if (this.summarizing) return;
		await this.flush();
		this.summarizing = id;
		try {
			const summary = await errors.guard(() => generateSummary(id));
			if (summary !== undefined && this.current?.meta.id === id) this.current.summary = summary;
		} finally {
			this.summarizing = null;
		}
	}

	/** 필기를 지운다. 성공하면 true */
	async remove(id: string): Promise<boolean> {
		const isCurrent = this.current?.meta.id === id;
		// 지울 필기에 저장이 예약돼 있으면 삭제 뒤에 다시 쓰지 않도록 먼저 취소한다
		if (isCurrent) clearTimeout(this.#timer);
		const ok =
			(await errors.guard(async () => {
				await deleteNote(id);
				return true;
			})) ?? false;
		if (ok && this.current?.meta.id === id) {
			this.#pending = {};
			this.current = null;
		} else if (!ok && isCurrent && Object.keys(this.#pending).length > 0) {
			this.#timer = setTimeout(() => void this.flush(), SAVE_DELAY_MS);
		}
		await this.refresh();
		return ok;
	}
}

export const notes = new NotesStore();
