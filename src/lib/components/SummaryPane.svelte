<script lang="ts">
	import Sparkles from '@lucide/svelte/icons/sparkles';
	import MarkdownEditor from '#lib/editor/MarkdownEditor.svelte';
	import { notes } from '#lib/stores/notes.svelte.ts';

	let {
		noteId,
		summary,
		canSummarize
	}: { noteId: string; summary: string; canSummarize: boolean } = $props();

	const generating = $derived(notes.summarizing === noteId);
	// 이미 내용이 있으면 덮어쓰기 전에 한 번 더 확인
	let confirmOverwrite = $state(false);
	$effect.pre(() => {
		void noteId;
		confirmOverwrite = false;
	});

	async function generate() {
		if (summary.trim() && !confirmOverwrite) {
			confirmOverwrite = true;
			return;
		}
		confirmOverwrite = false;
		await notes.summarize(noteId);
	}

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
	</header>

	<!-- 필기가 바뀌면 에디터를 새로 만들어 되돌리기 기록이 섞이지 않게 한다 -->
	<div class="min-h-0 flex-1 px-4">
		{#key noteId}
			<MarkdownEditor
				value={summary}
				onchange={(value: string) => notes.edit({ summary: value })}
				readonly={generating}
				placeholder="마크다운으로 요약 노트를 작성하세요. ## 제목, - 목록, - [ ] 할 일"
			/>
		{/key}
	</div>
</section>
