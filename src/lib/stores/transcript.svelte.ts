import type { PartialTranscript, TranscriptSegment } from '#lib/ipc/index.ts';

/** 한 세션의 전사 결과. 확정 세그먼트 목록 + 진행 중인 partial 하나로 구성된다. */
export class Transcript {
	sessionId = $state<string | null>(null);
	segments = $state<TranscriptSegment[]>([]);
	partial = $state<PartialTranscript | null>(null);

	readonly isEmpty = $derived(this.segments.length === 0 && !this.partial);
	readonly text = $derived(this.segments.map((s) => s.text.trim()).join('\n'));

	reset(sessionId: string | null = null) {
		this.sessionId = sessionId;
		this.segments = [];
		this.partial = null;
	}

	applyPartial(p: PartialTranscript) {
		if (p.sessionId !== this.sessionId) return;
		this.partial = p;
	}

	applyFinal(segment: TranscriptSegment) {
		if (segment.sessionId !== this.sessionId) return;
		this.segments.push(segment);
		this.partial = null;
	}
}
