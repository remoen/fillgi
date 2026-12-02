<script lang="ts">
	import type { AudioLevel } from '#lib/ipc/index.ts';

	let { level, class: klass = 'w-full' }: { level?: AudioLevel; class?: string } = $props();
</script>

<div class="relative h-1 overflow-hidden rounded-full bg-base-300 {klass}" aria-hidden="true">
	{#if level}
		<div
			class="absolute inset-y-0 left-0 bg-secondary transition-[width] duration-75"
			style:width="{Math.min(level.rms, 1) * 100}%"
		></div>
		<div
			class="absolute inset-y-0 w-0.5 bg-primary"
			style:left="{Math.min(level.peak, 1) * 100}%"
		></div>
	{/if}
</div>
