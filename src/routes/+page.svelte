<script lang="ts">
	import NotebookPen from '@lucide/svelte/icons/notebook-pen';
	import { notes } from '#lib/stores/notes.svelte.ts';
</script>

<div class="flex h-full flex-col items-center justify-center gap-3 pb-32 text-center">
	<NotebookPen size={40} class="text-accent" />
	{#if notes.list.length}
		<p class="text-base-content/60">왼쪽에서 필기를 고르거나 새 필기를 만드세요.</p>
	{:else}
		<p class="font-medium">첫 필기를 시작해 보세요</p>
		<p class="text-sm text-base-content/60">
			왼쪽 위 <b>새 필기</b>로 필기를 만든 뒤, 받아 적을 소리를 골라 <b>녹음</b>하세요.<br />
			가지고 있는 음성 파일을 가져올 수도 있습니다.
		</p>
	{/if}
</div>
