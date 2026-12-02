<script lang="ts">
	import ChevronUp from '@lucide/svelte/icons/chevron-up';
	import type { Snippet } from 'svelte';
	import type { AudioLevel, SourceKind } from '#lib/ipc/index.ts';
	import LevelMeter from './LevelMeter.svelte';
	import SourceIcon from './SourceIcon.svelte';

	let {
		kind,
		label,
		detail,
		badge,
		enabled = $bindable(),
		disabled = false,
		canEnable = true,
		levels = [],
		menu
	}: {
		kind: SourceKind;
		label: string;
		/** 선택된 장치/앱 이름 (툴팁에 표시) */
		detail?: string;
		/** 아이콘 옆 작은 표시 (예: 선택한 앱 개수) */
		badge?: string | number;
		enabled: boolean;
		/** 녹음 중 등 전체 잠금 */
		disabled?: boolean;
		/** false면 켜기만 막는다 (메뉴는 열 수 있음). 예: 선택된 앱이 없을 때 */
		canEnable?: boolean;
		/** 녹음 중일 때 표시할 레벨 (앱은 여러 개일 수 있음) */
		levels?: (AudioLevel | undefined)[];
		/** 장치/앱 선택 메뉴 */
		menu?: Snippet;
	} = $props();
</script>

<div class="flex flex-col items-stretch gap-1">
	<div class="flex">
		<button
			class={[
				'btn gap-1 px-2.5 btn-sm',
				menu && 'rounded-r-none',
				enabled ? 'btn-primary' : 'btn-ghost text-base-content/50'
			]}
			onclick={() => (enabled = !enabled)}
			disabled={disabled || (!enabled && !canEnable)}
			aria-pressed={enabled}
			aria-label={label}
			title={detail ? `${label} · ${detail}` : label}
		>
			<SourceIcon {kind} />
			{#if badge}<span class="text-xs tabular-nums">{badge}</span>{/if}
		</button>
		{#if menu}
			<div class="dropdown dropdown-center dropdown-top">
				<div
					tabindex="0"
					role="button"
					class={[
						'btn rounded-l-none px-0.5 btn-sm',
						enabled ? 'btn-primary' : 'btn-ghost text-base-content/50'
					]}
					class:btn-disabled={disabled}
					aria-label="{label} 선택"
				>
					<ChevronUp size={12} />
				</div>
				<div
					tabindex="-1"
					class="dropdown-content z-10 mb-2 w-60 rounded-box border border-base-300 bg-base-100 p-1 shadow-lg"
				>
					{@render menu()}
				</div>
			</div>
		{/if}
	</div>
	{#if levels.length}
		<div class="flex gap-0.5 px-1">
			{#each levels as level, i (i)}
				<LevelMeter {level} class="flex-1" />
			{/each}
		</div>
	{/if}
</div>
