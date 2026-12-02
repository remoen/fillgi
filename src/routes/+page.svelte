<script lang="ts">
	import SessionControls from '#lib/components/SessionControls.svelte';
	import TranscriptView from '#lib/components/TranscriptView.svelte';
	import { session } from '#lib/stores/session.svelte.ts';

	let copied = $state(false);

	async function copy() {
		await navigator.clipboard.writeText(session.transcript.text);
		copied = true;
		setTimeout(() => (copied = false), 1500);
	}
</script>

<div class="flex h-full flex-col gap-3">
	<SessionControls />

	<section class="card min-h-0 flex-1 border border-base-300 bg-base-100">
		<div class="card-body min-h-0 p-4">
			<TranscriptView transcript={session.transcript} />
		</div>
	</section>

	<div class="flex justify-end">
		<button
			class="btn btn-ghost btn-sm"
			onclick={copy}
			disabled={session.transcript.segments.length === 0}
		>
			{copied ? '복사됨' : '전체 복사'}
		</button>
	</div>
</div>
