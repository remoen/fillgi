<script lang="ts">
	import type { AudioLevel } from '#lib/ipc/index.ts';

	let { level }: { level: AudioLevel } = $props();
</script>

<div class="relative h-2 w-24 overflow-hidden rounded-full bg-base-300" aria-hidden="true">
	<div
		class="absolute inset-y-0 left-0 bg-success transition-[width] duration-75"
		style:width="{Math.min(level.rms, 1) * 100}%"
	></div>
	<div
		class="absolute inset-y-0 w-0.5 bg-warning"
		style:left="{Math.min(level.peak, 1) * 100}%"
	></div>
</div>
