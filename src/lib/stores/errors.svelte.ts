/** 사용자에게 보여줄 마지막 에러. 명령 호출 실패 등을 한곳에서 처리한다. */
class ErrorStore {
	message = $state<string | null>(null);

	report(e: unknown) {
		this.message = e instanceof Error ? e.message : String(e);
	}

	dismiss() {
		this.message = null;
	}

	async guard<T>(fn: () => Promise<T>): Promise<T | undefined> {
		try {
			return await fn();
		} catch (e) {
			this.report(e);
		}
	}
}

export const errors = new ErrorStore();
