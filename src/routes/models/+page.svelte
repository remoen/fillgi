<script lang="ts">
	import { formatBytes } from '#lib/format.ts';
	import { session } from '#lib/stores/session.svelte.ts';
</script>

<div class="flex flex-col gap-4">
	<div class="flex items-center justify-between">
		<h1 class="text-lg font-semibold">설치된 모델</h1>
		<button class="btn btn-sm" onclick={() => session.refresh()}>새로고침</button>
	</div>

	{#if session.models.length === 0}
		<div class="rounded-box bg-base-200 p-6 text-sm leading-relaxed">
			<p class="font-medium">설치된 모델이 없습니다.</p>
			<p class="mt-1 text-base-content/70">
				<code>skills/fillgi-model-adapter</code> 스킬로 원하는 STT 모델을 fillgi 형식(ONNX +
				<code>fillgi.model.toml</code>)으로 변환한 뒤 모델 디렉터리에 넣어주세요.
			</p>
		</div>
	{:else}
		<div class="overflow-x-auto">
			<table class="table table-sm">
				<thead>
					<tr>
						<th>이름</th>
						<th>패밀리</th>
						<th>언어</th>
						<th>방식</th>
						<th class="text-right">크기</th>
					</tr>
				</thead>
				<tbody>
					{#each session.models as model (model.id)}
						<tr>
							<td>
								<div class="font-medium">{model.name}</div>
								<div class="font-mono text-xs text-base-content/50">{model.id}</div>
							</td>
							<td><span class="badge badge-ghost badge-sm">{model.family}</span></td>
							<td>{model.languages.length ? model.languages.join(', ') : '다국어'}</td>
							<td>{model.streaming ? '스트리밍' : '청크'}</td>
							<td class="text-right tabular-nums">{formatBytes(model.sizeBytes)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	{/if}
</div>
