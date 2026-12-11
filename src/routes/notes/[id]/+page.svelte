<script lang="ts">
	import Trash from '@lucide/svelte/icons/trash';
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import AudioBar from '#lib/components/AudioBar.svelte';
	import SourceIcon from '#lib/components/SourceIcon.svelte';
	import SummaryPane from '#lib/components/SummaryPane.svelte';
	import TranscriptPane from '#lib/components/TranscriptPane.svelte';
	import { formatDateTime, formatDuration } from '#lib/format.ts';
	import { audioUrl } from '#lib/ipc/index.ts';
	import { notes } from '#lib/stores/notes.svelte.ts';
	import { recorder } from '#lib/stores/recorder.svelte.ts';

	const id = $derived(page.params.id ?? '');

	$effect(() => {
		const target = id;
		untrack(() => void notes.open(target));
		return () => untrack(() => notes.close());
	});

	const note = $derived(notes.current?.meta.id === id ? notes.current : null);
	const live = $derived(recorder.recordingNoteId === id);
	// 녹음 중에는 기존 전사 뒤에 이번 녹음의 실시간 전사를 이어서 보여준다
	const segments = $derived(
		note ? (live ? [...note.transcript, ...recorder.live.segments] : note.transcript) : []
	);

	/** 방금 만든 필기면 제목을 바로 고칠 수 있게 포커스 */
	function focusIfNew(input: HTMLInputElement) {
		if (notes.justCreated !== id) return;
		notes.justCreated = null;
		input.focus();
		input.select();
	}

	let confirmDelete = $state(false);
	$effect(() => {
		void id;
		confirmDelete = false;
	});

	async function remove() {
		if (!confirmDelete) {
			confirmDelete = true;
			return;
		}
		if (await notes.remove(id)) await goto(resolve('/'));
	}
</script>

{#if note}
	<header class="flex items-center gap-3 border-b border-base-300 px-4 py-2">
		<div class="min-w-0 flex-1">
			<input
				class="w-full truncate bg-transparent text-lg font-semibold outline-none"
				value={note.meta.title}
				oninput={(e) => notes.edit({ title: e.currentTarget.value })}
				placeholder="제목 없음"
				aria-label="제목"
				onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
				{@attach focusIfNew}
			/>
			<div class="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-base-content/50">
				<span>{formatDateTime(note.meta.createdAt)}</span>
				{#if note.meta.durationMs > 0}<span>{formatDuration(note.meta.durationMs)}</span>{/if}
				{#each note.meta.sources as source (source.id)}
					<span class="flex items-center gap-1">
						<SourceIcon kind={source.kind} size={12} />{source.label}
					</span>
				{/each}
			</div>
		</div>
		<button
			class={['btn btn-sm', confirmDelete ? 'btn-error' : 'btn-ghost']}
			onclick={remove}
			onblur={() => (confirmDelete = false)}
			disabled={live || recorder.isLoading}
		>
			<Trash size={14} />
			{confirmDelete ? '정말 삭제' : '삭제'}
		</button>
	</header>

	<div class="grid min-h-0 flex-1 grid-cols-2 divide-x divide-base-300">
		<SummaryPane
			noteId={note.meta.id}
			summary={note.summary}
			canSummarize={!live && note.transcript.length > 0}
		/>
		<TranscriptPane
			{segments}
			partials={live ? Object.values(recorder.live.partials) : []}
			sources={note.meta.sources}
			{live}
			transcribing={recorder.transcribing}
		/>
	</div>

	<AudioBar
		src={!live && note.audioPath ? audioUrl(note.audioPath) : null}
		fallbackDurationMs={note.meta.durationMs}
	/>
{:else}
	<div class="flex flex-1 items-center justify-center">
		<span class="loading loading-dots text-base-content/30"></span>
	</div>
{/if}
