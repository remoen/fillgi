/** 현재 필기의 음성 재생 상태. AudioBar의 <audio>가 이 값들에 바인딩된다. */
class PlayerStore {
	/** 초 단위 (HTMLMediaElement와 동일) */
	time = $state(0);
	duration = $state(0);
	paused = $state(true);
	rate = $state(1);

	readonly timeMs = $derived(this.time * 1000);

	seek(ms: number) {
		this.time = Math.max(0, Math.min(ms / 1000, this.duration || Infinity));
	}

	skip(deltaMs: number) {
		this.seek(this.timeMs + deltaMs);
	}

	/** 특정 시점부터 재생 */
	playFrom(ms: number) {
		this.seek(ms);
		this.paused = false;
	}

	reset() {
		this.time = 0;
		this.duration = 0;
		this.paused = true;
	}
}

export const player = new PlayerStore();
