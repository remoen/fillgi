<script lang="ts">
	import Eye from '@lucide/svelte/icons/eye';
	import Pencil from '@lucide/svelte/icons/pencil';
	import Sparkles from '@lucide/svelte/icons/sparkles';
	import { untrack } from 'svelte';
	import { renderMarkdown } from '#lib/markdown.ts';
	import { notes } from '#lib/stores/notes.svelte.ts';

	let {
		noteId,
		summary,
		canSummarize
	}: { noteId: string; summary: string; canSummarize: boolean } = $props();

	const generating = $derived(notes.summarizing === noteId);
	// 이미 내용이 있으면 덮어쓰기 전에 한 번 더 확인
	let confirmOverwrite = $state(false);

	async function generate() {
		if (summary.trim() && !confirmOverwrite) {
			confirmOverwrite = true;
			return;
		}
		confirmOverwrite = false;
		await notes.summarize(noteId);
		editing = false;
	}

	let editing = $state(false);
	// 필기를 바꿀 때마다: 비어 있으면 편집, 내용이 있으면 미리보기로 시작
	// summary는 추적하지 않는다: 입력할 때마다 다시 판정되면 첫 글자에서 편집이 풀린다
	$effect.pre(() => {
		void noteId;
		editing = untrack(() => summary.trim() === '');
		confirmOverwrite = false;
	});

	const html = $derived(editing ? '' : renderMarkdown(summary));
	const saveLabel = $derived(
		{ saved: '저장됨', pending: '수정 중', saving: '저장 중…' }[notes.saveState]
	);
</script>

<!-- 칸이 좁으면(@container) 버튼은 아이콘만 -->
<section class="@container flex min-h-0 flex-col">
	<header class="flex h-10 items-center gap-2 px-4">
		<h2 class="shrink-0 text-sm font-semibold whitespace-nowrap">요약 노트</h2>
		<span class="min-w-0 truncate text-xs whitespace-nowrap text-base-content/40">{saveLabel}</span>
		<button
			class={['btn ml-auto shrink-0 btn-xs', confirmOverwrite ? 'btn-warning' : 'btn-ghost']}
			onclick={generate}
			onblur={() => (confirmOverwrite = false)}
			disabled={!canSummarize || !!notes.summarizing}
			title={canSummarize ? '전사 원본으로 요약 노트 생성 (설정 > 요약)' : '전사 내용이 없습니다'}
		>
			{#if generating}
				<span class="loading loading-xs loading-spinner"></span>
				<span class="hidden @sm:inline">요약 중…</span>
			{:else}
				<Sparkles size={14} />
				{#if confirmOverwrite}
					덮어쓸까요?
				{:else}
					<span class="hidden @sm:inline">요약 생성</span>
				{/if}
			{/if}
		</button>
		<div class="join shrink-0">
			<button
				class={['btn join-item btn-xs', !editing && 'btn-active']}
				onclick={() => (editing = false)}
				aria-pressed={!editing}
				aria-label="보기"
			>
				<Eye size={14} /> <span class="hidden @sm:inline">보기</span>
			</button>
			<button
				class={['btn join-item btn-xs', editing && 'btn-active']}
				onclick={() => (editing = true)}
				aria-pressed={editing}
				aria-label="편집"
			>
				<Pencil size={14} /> <span class="hidden @sm:inline">편집</span>
			</button>
		</div>
	</header>

	<div class="min-h-0 flex-1 overflow-y-auto px-4 pb-28">
		{#if editing}
			<textarea
				class="h-full min-h-64 w-full resize-none bg-transparent font-mono text-sm leading-relaxed outline-none"
				value={summary}
				oninput={(e) => notes.edit({ summary: e.currentTarget.value })}
				placeholder="# 요약&#10;&#10;마크다운으로 요약 노트를 작성하세요."></textarea>
		{:else if summary.trim()}
			<!-- eslint-disable-next-line svelte/no-at-html-tags -- renderMarkdown은 DOMPurify로 정화됨 -->
			<article class="markdown">{@html html}</article>
		{:else}
			<p class="py-12 text-center text-sm text-base-content/40">요약 노트가 비어 있습니다.</p>
		{/if}
	</div>
</section>
