<script lang="ts">
	import { session } from '#lib/stores/session.svelte.ts';
	import LevelMeter from './LevelMeter.svelte';

	const locked = $derived(session.isRunning || session.isLoading);
</script>

<div class="flex flex-wrap items-center gap-2">
	<select
		class="select w-56 select-sm"
		bind:value={session.config.modelId}
		disabled={locked || session.models.length === 0}
		aria-label="모델"
	>
		{#each session.models as model (model.id)}
			<option value={model.id}>{model.name}</option>
		{:else}
			<option value="">설치된 모델 없음</option>
		{/each}
	</select>

	<select
		class="select w-48 select-sm"
		bind:value={session.config.deviceId}
		disabled={locked}
		aria-label="입력 장치"
	>
		<option value={null}>기본 입력 장치</option>
		{#each session.devices as device (device.id)}
			<option value={device.id}>{device.name}</option>
		{/each}
	</select>

	<div class="ml-auto flex items-center gap-3">
		{#if session.isRunning}
			<LevelMeter level={session.level} />
			<button class="btn btn-error btn-sm" onclick={() => session.stop()}>정지</button>
		{:else}
			<button
				class="btn btn-primary btn-sm"
				onclick={() => session.start()}
				disabled={session.isLoading || !session.config.modelId}
			>
				{#if session.isLoading}
					<span class="loading loading-xs loading-spinner"></span> 모델 로드 중
				{:else}
					녹음 시작
				{/if}
			</button>
		{/if}
	</div>
</div>
