<script lang="ts">
	import { formatTimestamp } from '#lib/format.ts';
	import type { Transcript } from '#lib/stores/transcript.svelte.ts';

	let { transcript }: { transcript: Transcript } = $props();

	let scroller: HTMLElement;
	let followTail = true;

	function onScroll() {
		followTail = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 32;
	}

	$effect(() => {
		// 새 세그먼트나 partial이 들어오면, 사용자가 맨 아래를 보고 있을 때만 따라간다
		void transcript.segments.length;
		void transcript.partial?.text;
		if (followTail) scroller.scrollTop = scroller.scrollHeight;
	});
</script>

<div bind:this={scroller} onscroll={onScroll} class="h-full overflow-y-auto px-1">
	{#if transcript.isEmpty}
		<p class="py-16 text-center text-base-content/50">
			녹음을 시작하면 전사 결과가 여기에 표시됩니다.
		</p>
	{:else}
		<ol class="space-y-2 leading-relaxed">
			{#each transcript.segments as segment (segment.id)}
				<li class="flex gap-3">
					<time class="w-14 shrink-0 pt-0.5 font-mono text-xs text-base-content/40 tabular-nums">
						{formatTimestamp(segment.startMs)}
					</time>
					<span>{segment.text}</span>
				</li>
			{/each}
			{#if transcript.partial}
				<li class="flex gap-3" aria-live="polite">
					<time class="w-14 shrink-0 pt-0.5 font-mono text-xs text-base-content/30 tabular-nums">
						{formatTimestamp(transcript.partial.startMs)}
					</time>
					<span class="text-base-content/50 italic">{transcript.partial.text}</span>
				</li>
			{/if}
		</ol>
	{/if}
</div>
