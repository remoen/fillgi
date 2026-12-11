<script lang="ts">
	import ArrowUpRight from '@lucide/svelte/icons/arrow-up-right';
	import Check from '@lucide/svelte/icons/check';
	import Circle from '@lucide/svelte/icons/circle';
	import Square from '@lucide/svelte/icons/square';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { formatTimestamp } from '#lib/format.ts';
	import { openPrivacySettings } from '#lib/ipc/index.ts';
	import { errors } from '#lib/stores/errors.svelte.ts';
	import { notes } from '#lib/stores/notes.svelte.ts';
	import { recorder } from '#lib/stores/recorder.svelte.ts';
	import SourceToggle from './SourceToggle.svelte';

	/** 지금 열려 있는 필기. 녹음은 이 필기에 이어 붙는다. */
	let { noteId }: { noteId: string | null } = $props();

	const { available, levels } = $derived(recorder);
	const recording = $derived(recorder.isRecording);
	const locked = $derived(recorder.isBusy);

	const inputName = $derived(
		(
			available.inputs.find((d) => d.id === recorder.input.deviceId) ??
			available.inputs.find((d) => d.isDefault)
		)?.name
	);
	const appNames = $derived(
		available.apps.filter((a) => recorder.apps.ids.includes(a.id)).map((a) => a.name)
	);

	// 다른 필기를 녹음 중이면 그 필기로 가는 링크를 보여준다
	const recordingElsewhere = $derived(
		recorder.recordingNoteId !== null && recorder.recordingNoteId !== noteId
	);
	const recordingTitle = $derived(
		notes.list.find((n) => n.id === recorder.recordingNoteId)?.title ?? '필기'
	);

	let now = $state(Date.now());
	$effect(() => {
		if (!recording) return;
		const t = setInterval(() => (now = Date.now()), 500);
		return () => clearInterval(t);
	});
	const elapsed = $derived(recording ? Math.max(0, now - recorder.startedAt) : 0);

	function toggleApp(id: string) {
		const ids = recorder.apps.ids;
		recorder.apps.ids = ids.includes(id) ? ids.filter((x) => x !== id) : [...ids, id];
		recorder.apps.enabled = recorder.apps.ids.length > 0;
	}
</script>

{#snippet permissionHint()}
	<div class="flex flex-col gap-2 p-2 text-xs">
		<p class="text-warning">{available.systemError}</p>
		<p class="text-base-content/60">
			시스템 설정 &gt; 개인정보 보호 및 보안 &gt; 화면 및 시스템 오디오 녹음에서 필기(개발 중에는
			터미널 앱)를 허용한 뒤 앱을 다시 시작하세요.
		</p>
		<div class="flex gap-1">
			<button
				class="btn btn-primary btn-xs"
				onclick={() => errors.guard(() => openPrivacySettings('screen'))}
			>
				권한 설정 열기
			</button>
			<button class="btn btn-ghost btn-xs" onclick={() => recorder.refreshSources()}>
				다시 확인
			</button>
		</div>
	</div>
{/snippet}

<div
	class={[
		'flex max-w-full items-end gap-1.5 rounded-box border bg-base-100/95 p-1.5 shadow-xl backdrop-blur',
		recording ? 'border-error/50' : 'border-base-300'
	]}
	role="toolbar"
	aria-label="받아 적을 소리"
>
	<SourceToggle
		kind="input"
		label="마이크"
		detail={inputName}
		bind:enabled={recorder.input.enabled}
		disabled={locked}
		levels={recording && recorder.input.enabled ? [levels['input']] : []}
	>
		{#snippet menu()}
			<ul class="menu w-full menu-sm">
				<li class="menu-title">입력 장치</li>
				{#each available.inputs as device (device.id)}
					{@const selected =
						recorder.input.deviceId === device.id ||
						(recorder.input.deviceId === null && device.isDefault)}
					<li>
						<button
							onclick={() => {
								recorder.input.deviceId = device.isDefault ? null : device.id;
								recorder.input.enabled = true;
							}}
						>
							<Check size={14} class={selected ? '' : 'invisible'} />
							<span class="truncate">{device.name}</span>
							{#if device.isDefault}<span class="badge badge-ghost badge-xs">기본</span>{/if}
						</button>
					</li>
				{:else}
					<li class="disabled"><span>입력 장치 없음</span></li>
				{/each}
			</ul>
		{/snippet}
	</SourceToggle>

	<SourceToggle
		kind="app"
		label="프로그램"
		detail={appNames.length ? appNames.join(', ') : undefined}
		badge={appNames.length > 1 ? appNames.length : undefined}
		bind:enabled={recorder.apps.enabled}
		disabled={locked}
		canEnable={recorder.apps.ids.length > 0}
		levels={recording && recorder.apps.enabled
			? recorder.apps.ids.map((id) => levels[`app:${id}`])
			: []}
	>
		{#snippet menu()}
			{#if available.systemError}
				{@render permissionHint()}
			{:else}
				<ul class="menu max-h-72 w-full flex-nowrap overflow-y-auto menu-sm">
					<li class="flex-row items-center justify-between menu-title">
						실행 중인 프로그램
						<button class="link text-xs" onclick={() => recorder.refreshSources()}>새로고침</button>
					</li>
					{#each available.apps as app (app.id)}
						<li>
							<label>
								<input
									type="checkbox"
									class="checkbox checkbox-xs checkbox-primary"
									checked={recorder.apps.ids.includes(app.id)}
									onchange={() => toggleApp(app.id)}
								/>
								{app.name}
							</label>
						</li>
					{:else}
						<li class="disabled"><span>창이 열린 프로그램이 없습니다</span></li>
					{/each}
				</ul>
			{/if}
		{/snippet}
	</SourceToggle>

	{#if available.systemError}
		<SourceToggle
			kind="system"
			label="시스템 소리"
			bind:enabled={recorder.system.enabled}
			disabled={locked}
			canEnable={false}
			menu={permissionHint}
		/>
	{:else}
		<SourceToggle
			kind="system"
			label="시스템 소리"
			bind:enabled={recorder.system.enabled}
			disabled={locked}
			levels={recording && recorder.system.enabled ? [levels['system']] : []}
		/>
	{/if}

	<div class="divider mx-0 divider-horizontal w-1 self-stretch"></div>

	<select
		class="select w-44 min-w-0 shrink select-ghost select-sm"
		bind:value={recorder.modelId}
		disabled={locked}
		aria-label="STT 모델"
	>
		{#each recorder.models as model (model.id)}
			<option value={model.id}>{model.name}</option>
		{/each}
		<option value={null}>전사 없이 녹음만</option>
	</select>

	{#if recording}
		{#if recordingElsewhere}
			<button
				class="btn btn-square btn-ghost btn-sm"
				onclick={() => goto(resolve('/notes/[id]', { id: recorder.recordingNoteId! }))}
				title="녹음 중인 필기로 이동: {recordingTitle}"
				aria-label="녹음 중인 필기로 이동"
			>
				<ArrowUpRight size={16} />
			</button>
		{/if}
		<button
			class="btn btn-error btn-sm"
			onclick={() => recorder.stop()}
			disabled={recorder.stopping}
		>
			<Square size={12} fill="currentColor" />
			<span class="font-mono tabular-nums">{formatTimestamp(elapsed)}</span>
		</button>
	{:else}
		<button
			class="btn btn-secondary btn-sm"
			onclick={() => noteId && recorder.start(noteId)}
			disabled={!noteId || !recorder.canRecord}
			title={!noteId
				? '필기를 먼저 고르거나 만드세요'
				: recorder.sources.length
					? '이 필기에 녹음 (기존 음성 뒤에 이어 붙음)'
					: '받아 적을 소리를 고르세요'}
		>
			{#if recorder.isLoading}
				<span class="loading loading-xs loading-spinner"></span> 준비 중
			{:else}
				<Circle size={12} fill="currentColor" class="text-error" /> 녹음
			{/if}
		</button>
	{/if}
</div>
