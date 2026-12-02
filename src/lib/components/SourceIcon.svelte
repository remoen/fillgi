<script lang="ts">
	import AppWindow from '@lucide/svelte/icons/app-window';
	import FileMusic from '@lucide/svelte/icons/file-music';
	import Mic from '@lucide/svelte/icons/mic';
	import MonitorSpeaker from '@lucide/svelte/icons/monitor-speaker';
	import type { SourceKind } from '#lib/ipc/index.ts';

	let {
		kind,
		size = 16,
		class: klass = ''
	}: { kind: SourceKind; size?: number; class?: string } = $props();

	const Icon = $derived(
		{ input: Mic, app: AppWindow, system: MonitorSpeaker, file: FileMusic }[kind]
	);
</script>

<Icon {size} class={klass} />
