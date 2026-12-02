import type { FinalTranscript, PartialTranscript, TranscriptSegment } from '#lib/ipc/index.ts';

/** 녹음 중인 필기의 실시간 전사. 확정 세그먼트 + 소스별 partial 하나씩으로 구성된다. */
export class LiveTranscript {
	noteId = $state<string | null>(null);
	segments = $state<TranscriptSegment[]>([]);
	/** sourceId → partial */
	partials = $state<Record<string, PartialTranscript>>({});

	reset(noteId: string | null = null) {
		this.noteId = noteId;
		this.segments = [];
		this.partials = {};
	}

	applyPartial(p: PartialTranscript) {
		if (p.noteId !== this.noteId) return;
		this.partials[p.sourceId] = p;
	}

	applyFinal({ noteId, ...segment }: FinalTranscript) {
		if (noteId !== this.noteId) return;
		this.segments.push(segment);
		delete this.partials[segment.sourceId];
	}
}
