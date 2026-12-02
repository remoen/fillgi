<script lang="ts">
	import FileUp from '@lucide/svelte/icons/file-up';
	import NotebookPen from '@lucide/svelte/icons/notebook-pen';
	import Plus from '@lucide/svelte/icons/plus';
	import Settings from '@lucide/svelte/icons/settings';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { dayGroup, formatDuration, formatTime } from '#lib/format.ts';
	import type { NoteMeta } from '#lib/ipc/index.ts';
	import { notes } from '#lib/stores/notes.svelte.ts';
	import { recorder } from '#lib/stores/recorder.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import SourceIcon from './SourceIcon.svelte';

	const groups = $derived.by(() => {
		const out: { label: string; items: NoteMeta[] }[] = [];
		for (const note of notes.list) {
			const label = dayGroup(note.createdAt);
			const last = out.at(-1);
			if (last?.label === label) last.items.push(note);
			else out.push({ label, items: [note] });
		}
		return out;
	});

	const kinds = (note: NoteMeta) => [...new Set(note.sources.map((s) => s.kind))];

	const open = (id: string | undefined) => id && goto(resolve('/notes/[id]', { id }));
</script>

<aside class="flex w-64 shrink-0 flex-col border-r border-base-300 bg-base-200">
	<a href={resolve('/')} class="flex items-center gap-2 px-4 pt-4 pb-3">
		<NotebookPen size={20} class="text-primary" />
		<span class="text-lg font-bold tracking-tight">필기</span>
	</a>

	<div class="flex gap-1.5 px-3 pb-2">
		<button class="btn flex-1 btn-primary btn-sm" onclick={async () => open(await notes.create())}>
			<Plus size={16} /> 새 필기
		</button>
		<button
			class="btn btn-square btn-ghost btn-sm"
			onclick={async () => open(await notes.importFile())}
			disabled={notes.importing}
			title="음성 파일 가져오기"
			aria-label="음성 파일 가져오기"
		>
			{#if notes.importing}
				<span class="loading loading-xs loading-spinner"></span>
			{:else}
				<FileUp size={16} />
			{/if}
		</button>
	</div>

	<nav class="min-h-0 flex-1 overflow-y-auto px-2 pb-2" aria-label="필기 목록">
		{#each groups as { label, items } (label)}
			<h2 class="px-2 pt-3 pb-1 text-xs font-medium text-base-content/50">{label}</h2>
			<ul class="flex flex-col gap-0.5">
				{#each items as note (note.id)}
					{@const active = page.params.id === note.id}
					{@const live = recorder.recordingNoteId === note.id}
					<li>
						<a
							href={resolve('/notes/[id]', { id: note.id })}
							class={[
								'block rounded-field px-3 py-2 transition-colors',
								active ? 'bg-primary text-primary-content' : 'hover:bg-base-300'
							]}
							aria-current={active ? 'page' : undefined}
						>
							<div class="flex items-center gap-1.5">
								{#if live}
									<span class="status animate-pulse status-error" aria-label="녹음 중"></span>
								{/if}
								<span class="truncate text-sm font-medium">{note.title || '제목 없음'}</span>
							</div>
							<div
								class={[
									'mt-0.5 flex items-center gap-1.5 text-xs',
									active ? 'text-primary-content/70' : 'text-base-content/50'
								]}
							>
								<span>{formatTime(note.createdAt)}</span>
								{#if note.durationMs > 0}
									<span>· {formatDuration(note.durationMs)}</span>
								{/if}
								<span class="ml-auto flex gap-1">
									{#each kinds(note) as kind (kind)}
										<SourceIcon {kind} size={12} />
									{/each}
								</span>
							</div>
						</a>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="px-3 py-6 text-sm text-base-content/50">아직 필기가 없습니다.</p>
		{/each}
	</nav>

	<footer class="border-t border-base-300 p-2">
		<button
			class="flex w-full items-center gap-2 rounded-field px-3 py-2 text-sm hover:bg-base-300"
			onclick={() => (settings.open = true)}
		>
			<Settings size={16} /> 설정
		</button>
	</footer>
</aside>
