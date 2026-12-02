<script lang="ts">
	import Pause from '@lucide/svelte/icons/pause';
	import Play from '@lucide/svelte/icons/play';
	import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
	import RotateCw from '@lucide/svelte/icons/rotate-cw';
	import { formatTimestamp } from '#lib/format.ts';
	import { player } from '#lib/stores/player.svelte.ts';

	let { src, fallbackDurationMs = 0 }: { src: string | null; fallbackDurationMs?: number } =
		$props();

	const RATES = [0.75, 1, 1.25, 1.5, 2];

	$effect(() => {
		void src;
		player.reset();
	});

	const durationMs = $derived(player.duration ? player.duration * 1000 : fallbackDurationMs);
	const disabled = $derived(!src);

	// 스페이스바로 재생/일시정지 (입력 중일 때 제외)
	function onKeydown(e: KeyboardEvent) {
		if (disabled || e.code !== 'Space') return;
		if ((e.target as HTMLElement).closest('input, textarea, select, button, [contenteditable]'))
			return;
		e.preventDefault();
		player.paused = !player.paused;
	}

	function nextRate() {
		player.rate = RATES[(RATES.indexOf(player.rate) + 1) % RATES.length];
	}
</script>

<svelte:window onkeydown={onKeydown} />

<footer class="flex h-14 shrink-0 items-center gap-3 border-t border-base-300 bg-base-200 px-4">
	{#if src}
		<audio
			{src}
			preload="metadata"
			bind:currentTime={player.time}
			bind:duration={player.duration}
			bind:paused={player.paused}
			bind:playbackRate={player.rate}
		></audio>
	{/if}

	<div class="flex items-center gap-1">
		<button
			class="btn btn-square btn-ghost btn-sm"
			onclick={() => player.skip(-10_000)}
			{disabled}
			aria-label="10초 뒤로"
		>
			<RotateCcw size={16} />
		</button>
		<button
			class="btn btn-circle btn-primary btn-sm"
			onclick={() => (player.paused = !player.paused)}
			{disabled}
			aria-label={player.paused ? '재생' : '일시정지'}
		>
			{#if player.paused}<Play size={16} />{:else}<Pause size={16} />{/if}
		</button>
		<button
			class="btn btn-square btn-ghost btn-sm"
			onclick={() => player.skip(10_000)}
			{disabled}
			aria-label="10초 앞으로"
		>
			<RotateCw size={16} />
		</button>
	</div>

	<span class="w-12 text-right font-mono text-xs text-base-content/60 tabular-nums">
		{formatTimestamp(player.timeMs)}
	</span>
	<input
		type="range"
		class="range flex-1 range-primary range-xs"
		min="0"
		max={durationMs || 1}
		step="100"
		value={player.timeMs}
		oninput={(e) => player.seek(e.currentTarget.valueAsNumber)}
		{disabled}
		aria-label="재생 위치"
	/>
	<span class="w-12 font-mono text-xs text-base-content/60 tabular-nums">
		{formatTimestamp(durationMs)}
	</span>

	<button class="btn w-12 btn-ghost font-mono btn-xs" onclick={nextRate} {disabled}>
		{player.rate}x
	</button>
</footer>
