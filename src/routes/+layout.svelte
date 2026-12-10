<script lang="ts">
	import './layout.css';
	import X from '@lucide/svelte/icons/x';
	import favicon from '#lib/assets/favicon.svg';
	import { page } from '$app/state';
	import Dock from '#lib/components/Dock.svelte';
	import RecorderPanel from '#lib/components/RecorderPanel.svelte';
	import SettingsModal from '#lib/components/SettingsModal.svelte';
	import { connectBackend } from '#lib/ipc/index.ts';
	import { errors } from '#lib/stores/errors.svelte.ts';
	import { notes } from '#lib/stores/notes.svelte.ts';
	import { recorder } from '#lib/stores/recorder.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	let ready = $state(false);

	$effect(() => {
		let dispose = () => {};
		let cancelled = false;
		void (async () => {
			if (!(await connectBackend())) {
				errors.report('백엔드에 연결할 수 없습니다. `bun run tauri dev` 로 실행하세요.');
				return;
			}
			const unlisten = await recorder.init();
			if (cancelled) return unlisten();
			dispose = unlisten;
			await Promise.all([notes.refresh(), settings.load()]);
			ready = true;
		})();
		return () => {
			cancelled = true;
			dispose();
		};
	});

	$effect(() => {
		// applyTheme이 읽는 값(모드, 선택 테마, 미리보기)이 바뀌면 다시 적용된다
		settings.applyTheme();
	});

	// 필기 화면에서는 하단 재생 바 위에 떠 있도록
	const onNote = $derived(page.route.id === '/notes/[id]');
	const aboveAudioBar = $derived(onNote);
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>fillgi</title>
</svelte:head>

<div class="flex h-screen">
	<Dock />

	<div class="relative flex min-w-0 flex-1 flex-col">
		{#if ready}
			{@render children()}
		{/if}

		{#if onNote || recorder.isBusy}
			<div
				class={[
					'pointer-events-none absolute inset-x-0 flex justify-center px-4',
					aboveAudioBar ? 'bottom-[4.5rem]' : 'bottom-6'
				]}
			>
				<div class="pointer-events-auto">
					<RecorderPanel noteId={onNote ? (page.params.id ?? null) : null} />
				</div>
			</div>
		{/if}

		<SettingsModal />

		{#if errors.message}
			<div class="toast toast-end toast-top z-20">
				<div role="alert" class="alert max-w-md alert-soft text-sm alert-error">
					<span>{errors.message}</span>
					<button
						class="btn btn-square btn-ghost btn-xs"
						onclick={() => errors.dismiss()}
						aria-label="닫기"
					>
						<X size={14} />
					</button>
				</div>
			</div>
		{/if}
	</div>
</div>
