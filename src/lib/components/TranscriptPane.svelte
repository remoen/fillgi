<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import Copy from '@lucide/svelte/icons/copy';
	import { formatTimestamp } from '#lib/format.ts';
	import type { NoteSource, PartialTranscript, TranscriptSegment } from '#lib/ipc/index.ts';
	import { player } from '#lib/stores/player.svelte.ts';
	import SourceIcon from './SourceIcon.svelte';

	let {
		segments,
		partials = [],
		sources,
		live = false,
		transcribing = true
	}: {
		segments: TranscriptSegment[];
		partials?: PartialTranscript[];
		sources: NoteSource[];
		/** 녹음 중이면 새 내용을 따라 스크롤하고, 재생 연동은 끈다 */
		live?: boolean;
		/** 녹음 중 전사가 꺼져 있으면 false */
		transcribing?: boolean;
	} = $props();

	const TONES = ['text-primary', 'text-secondary', 'text-info', 'text-warning'];
	const sourceInfo = $derived(
		new Map(sources.map((s, i) => [s.id, { ...s, tone: TONES[i % TONES.length] }]))
	);

	const activeId = $derived(
		live
			? null
			: (segments.find((s) => player.timeMs >= s.startMs && player.timeMs < s.endMs)?.id ?? null)
	);

	let scroller: HTMLElement;
	let followTail = true;

	function onScroll() {
		followTail = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 48;
	}

	$effect(() => {
		if (!live) return;
		void segments.length;
		void partials.map((p) => p.text).join();
		if (followTail) scroller.scrollTop = scroller.scrollHeight;
	});

	$effect(() => {
		if (activeId === null || player.paused) return;
		scroller.querySelector(`[data-segment="${activeId}"]`)?.scrollIntoView({ block: 'nearest' });
	});

	let copied = $state(false);
	async function copy() {
		const text = segments
			.map(
				(s) =>
					`[${formatTimestamp(s.startMs)}] ${sourceInfo.get(s.sourceId)?.label ?? ''}: ${s.text}`
			)
			.join('\n');
		await navigator.clipboard.writeText(text);
		copied = true;
		setTimeout(() => (copied = false), 1500);
	}
</script>

{#snippet line(sourceId: string, startMs: number, text: string, partial: boolean)}
	{@const src = sourceInfo.get(sourceId)}
	<button
		class="w-12 shrink-0 pt-0.5 text-left font-mono text-xs text-base-content/40 tabular-nums hover:text-primary disabled:hover:text-base-content/40"
		onclick={() => player.playFrom(startMs)}
		disabled={live}
		title="여기서부터 재생"
	>
		{formatTimestamp(startMs)}
	</button>
	<div class="min-w-0 flex-1">
		{#if src}
			<div class={['flex items-center gap-1 text-xs font-medium', src.tone]}>
				<SourceIcon kind={src.kind} size={12} />
				{src.label}
			</div>
		{/if}
		<p class={['leading-relaxed', partial && 'text-base-content/50 italic']}>{text}</p>
	</div>
{/snippet}

<section class="@container flex min-h-0 flex-col">
	<header class="flex h-10 items-center gap-2 px-4">
		<h2 class="shrink-0 text-sm font-semibold whitespace-nowrap">전사 원본</h2>
		{#if live}
			<span class="badge badge-soft badge-xs badge-error">실시간</span>
		{/if}
		<button
			class="btn ml-auto shrink-0 btn-ghost btn-xs"
			onclick={copy}
			disabled={segments.length === 0}
			aria-label="복사"
		>
			{#if copied}<Check size={14} />{:else}<Copy size={14} />{/if}
			<span class="hidden @sm:inline">{copied ? '복사됨' : '복사'}</span>
		</button>
	</header>

	<div bind:this={scroller} onscroll={onScroll} class="min-h-0 flex-1 overflow-y-auto px-2 pb-28">
		{#if segments.length === 0 && partials.length === 0}
			<p class="px-6 py-12 text-center text-sm leading-relaxed text-base-content/40">
				{#if live && !transcribing}
					녹음만 진행 중입니다.<br />STT 모델을 설치하면 실시간으로 받아 적습니다.
				{:else if live}
					말소리를 기다리는 중…
				{:else}
					전사 내용이 없습니다.
				{/if}
			</p>
		{:else}
			<ol class="flex flex-col">
				{#each segments as s, i (i)}
					<li
						data-segment={s.id}
						class={[
							'flex gap-2 rounded-field px-2 py-1.5 transition-colors',
							activeId === s.id && 'bg-accent/40'
						]}
					>
						{@render line(s.sourceId, s.startMs, s.text, false)}
					</li>
				{/each}
				{#each partials as p (p.sourceId)}
					<li class="flex gap-2 px-2 py-1.5" aria-live="polite">
						{@render line(p.sourceId, p.startMs, p.text, true)}
					</li>
				{/each}
			</ol>
		{/if}
	</div>
</section>
