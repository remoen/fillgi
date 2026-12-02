import {
	cancelDownload,
	downloadModel,
	listCatalog,
	on,
	type CatalogModel,
	type DownloadProgress
} from '#lib/ipc/index.ts';
import { errors } from './errors.svelte.ts';
import { recorder } from './recorder.svelte.ts';

/** 설정 > 모델의 "모델 받기": 받을 수 있는 목록과 받는 중인 진행 상황 */
class DownloadStore {
	catalog = $state<CatalogModel[]>([]);
	/** 받는 중인 모델만 들어 있다 */
	progress = $state<Record<string, DownloadProgress>>({});

	async refresh() {
		const catalog = await errors.guard(listCatalog);
		if (catalog) this.catalog = catalog;
	}

	async download(id: string) {
		if (this.progress[id]) return;
		const total = this.catalog.find((m) => m.id === id)?.sizeBytes ?? 0;
		this.progress[id] = { modelId: id, downloadedBytes: 0, totalBytes: total };
		const unlisten = await on('model:download', (p) => {
			if (p.modelId === id && this.progress[id]) this.progress[id] = p;
		});
		try {
			await downloadModel(id); // 취소하면 false (에러 아님)
		} catch (e) {
			errors.report(e);
		} finally {
			unlisten();
			delete this.progress[id];
		}
		await Promise.all([this.refresh(), recorder.refreshModels()]);
	}

	cancel(id: string) {
		void errors.guard(() => cancelDownload(id));
	}
}

export const downloads = new DownloadStore();
