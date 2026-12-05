<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import Cpu from '@lucide/svelte/icons/cpu';
	import Download from '@lucide/svelte/icons/download';
	import FolderOpen from '@lucide/svelte/icons/folder-open';
	import HardDrive from '@lucide/svelte/icons/hard-drive';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
	import Sparkles from '@lucide/svelte/icons/sparkles';
	import X from '@lucide/svelte/icons/x';
	import { formatBytes } from '#lib/format.ts';
	import {
		openDir,
		openPrivacySettings,
		type RemoteProviderSettings,
		type SummaryProvider,
		type Theme
	} from '#lib/ipc/index.ts';
	import { downloads } from '#lib/stores/downloads.svelte.ts';
	import { errors } from '#lib/stores/errors.svelte.ts';
	import { recorder } from '#lib/stores/recorder.svelte.ts';
	import { settings } from '#lib/stores/settings.svelte.ts';

	type Tab = 'general' | 'storage' | 'models' | 'summary';
	let tab = $state<Tab>('general');

	const TABS = [
		{ id: 'general', label: '일반', icon: SlidersHorizontal },
		{ id: 'storage', label: '저장 및 권한', icon: HardDrive },
		{ id: 'models', label: '모델', icon: Cpu },
		{ id: 'summary', label: '요약', icon: Sparkles }
	] as const;

	const THEMES: { value: Theme; label: string }[] = [
		{ value: 'system', label: '시스템' },
		{ value: 'light', label: '라이트' },
		{ value: 'dark', label: '다크' }
	];

	const LANGUAGES = [
		{ value: null, label: '자동 감지' },
		{ value: 'ko', label: '한국어' },
		{ value: 'en', label: 'English' },
		{ value: 'ja', label: '日本語' },
		{ value: 'zh', label: '中文' }
	];

	const v = $derived(settings.value);

	type RemoteProvider = Exclude<SummaryProvider, 'local'>;
	const REMOTE: Record<RemoteProvider, { label: string; modelPlaceholder: string }> = {
		claude: { label: 'Claude', modelPlaceholder: '예: claude-sonnet-5-5' },
		gemini: { label: 'Gemini', modelPlaceholder: '예: gemini-2.5-flash' },
		openrouter: { label: 'OpenRouter', modelPlaceholder: '예: anthropic/claude-sonnet-4.5' }
	};

	function updateRemote(provider: RemoteProvider, patch: Partial<RemoteProviderSettings>) {
		settings.update({
			summary: { ...v.summary, [provider]: { ...v.summary[provider], ...patch } }
		});
	}
	const close = () => (settings.open = false);

	// 모델 탭을 열 때마다 받을 수 있는 목록(설치 여부)을 새로 읽는다
	$effect(() => {
		if (settings.open && tab === 'models') void downloads.refresh();
	});

	function onKeydown(e: KeyboardEvent) {
		if (settings.open && e.key === 'Escape') close();
	}
</script>

<svelte:window onkeydown={onKeydown} />

{#snippet field(label: string, hint?: string)}
	<div class="flex flex-col gap-0.5">
		<span class="text-sm font-medium">{label}</span>
		{#if hint}<span class="text-xs text-base-content/50">{hint}</span>{/if}
	</div>
{/snippet}

{#snippet pathRow(label: string, path: string | undefined, kind: 'notes' | 'models')}
	<div class="flex flex-col gap-1.5">
		{@render field(label)}
		<div class="flex gap-2">
			<code class="flex-1 truncate rounded-field bg-base-200 px-2 py-1.5 text-xs" title={path}>
				{path ?? '…'}
			</code>
			<button class="btn btn-sm" onclick={() => errors.guard(() => openDir(kind))}>
				<FolderOpen size={14} /> 열기
			</button>
		</div>
	</div>
{/snippet}

<div
	class={['modal', settings.open && 'modal-open']}
	role="dialog"
	aria-modal="true"
	aria-label="설정"
>
	<div class="modal-box flex h-[32rem] max-w-3xl gap-0 overflow-hidden p-0">
		<nav class="flex w-44 shrink-0 flex-col gap-0.5 border-r border-base-300 bg-base-200 p-2">
			<h2 class="px-3 pt-2 pb-3 text-base font-semibold">설정</h2>
			{#each TABS as t (t.id)}
				<button
					class={[
						'flex items-center gap-2 rounded-field px-3 py-2 text-left text-sm',
						tab === t.id ? 'bg-base-300 font-medium' : 'hover:bg-base-300/60'
					]}
					onclick={() => (tab = t.id)}
				>
					<t.icon size={15} />
					{t.label}
				</button>
			{/each}
		</nav>

		<div class="relative min-w-0 flex-1 overflow-y-auto p-6">
			<button
				class="btn absolute top-3 right-3 btn-square btn-ghost btn-sm"
				onclick={close}
				aria-label="닫기"
			>
				<X size={16} />
			</button>

			{#if tab === 'general'}
				<div class="flex flex-col gap-6">
					<div class="flex items-center justify-between gap-4">
						{@render field('테마')}
						<div class="join">
							{#each THEMES as t (t.value)}
								<button
									class={['btn join-item btn-sm', v.theme === t.value && 'btn-primary']}
									onclick={() => settings.update({ theme: t.value })}
								>
									{t.label}
								</button>
							{/each}
						</div>
					</div>
					<div class="flex items-center justify-between gap-4">
						{@render field('전사 언어', '모델이 여러 언어를 지원할 때 사용할 언어')}
						<select
							class="select w-40 select-sm"
							value={v.language}
							onchange={(e) => settings.update({ language: e.currentTarget.value || null })}
						>
							{#each LANGUAGES as l (l.value)}
								<option value={l.value ?? ''}>{l.label}</option>
							{/each}
						</select>
					</div>
				</div>
			{:else if tab === 'storage'}
				<div class="flex flex-col gap-6">
					{@render pathRow('필기 저장 위치', settings.paths?.notesDir, 'notes')}
					<p class="-mt-3 text-xs leading-relaxed text-base-content/60">
						필기 하나는 폴더 하나입니다: <code>meta.json</code>, <code>audio.wav</code>(믹스),
						<code>tracks/</code>(소스별 트랙), <code>transcript.md</code>, <code>summary.md</code>
					</p>
					<div class="flex flex-col gap-2">
						{@render field('권한', '소리가 잡히지 않으면 macOS 권한을 확인하세요')}
						<div class="flex flex-wrap gap-2">
							<button
								class="btn btn-sm"
								onclick={() => errors.guard(() => openPrivacySettings('microphone'))}
							>
								마이크 권한
							</button>
							<button
								class="btn btn-sm"
								onclick={() => errors.guard(() => openPrivacySettings('screen'))}
							>
								화면 및 시스템 오디오 녹음 권한
							</button>
						</div>
						{#if recorder.available.systemError}
							<p class="text-xs text-warning">{recorder.available.systemError}</p>
						{/if}
					</div>
				</div>
			{:else if tab === 'models'}
				<div class="flex flex-col gap-4">
					{@render pathRow('모델 폴더', settings.paths?.modelsDir, 'models')}
					<div class="flex items-center justify-between">
						{@render field('설치된 모델')}
						<button class="btn btn-ghost btn-xs" onclick={() => recorder.refreshModels()}>
							<RefreshCw size={12} /> 새로고침
						</button>
					</div>
					{#if recorder.models.length === 0}
						<div class="rounded-box bg-base-200 p-4 text-sm leading-relaxed">
							<p class="font-medium">설치된 모델이 없습니다.</p>
							<p class="mt-1 text-base-content/70">
								아래 <b>모델 받기</b>에서 받거나, <code>skills/fillgi-model-adapter</code> 스킬로
								STT 모델을 fillgi 형식(ONNX + <code>fillgi.model.toml</code>)으로 변환해 모델 폴더에
								넣으세요. 모델이 없어도 녹음은 할 수 있습니다.
							</p>
						</div>
					{:else}
						<div class="overflow-x-auto rounded-box border border-base-300">
							<table class="table table-sm">
								<thead>
									<tr><th>이름</th><th>패밀리</th><th>언어</th><th class="text-right">크기</th></tr>
								</thead>
								<tbody>
									{#each recorder.models as model (model.id)}
										<tr>
											<td>
												<div class="font-medium">{model.name}</div>
												<div class="font-mono text-xs text-base-content/50">{model.id}</div>
											</td>
											<td><span class="badge badge-ghost badge-sm">{model.family}</span></td>
											<td>{model.languages.length ? model.languages.join(', ') : '다국어'}</td>
											<td class="text-right tabular-nums">{formatBytes(model.sizeBytes)}</td>
										</tr>
									{/each}
								</tbody>
							</table>
						</div>
					{/if}

					<div class="flex flex-col gap-2">
						{@render field(
							'모델 받기',
							'HuggingFace에서 받아 모델 폴더에 바로 설치합니다 (int8 양자화)'
						)}
						<ul class="divide-y divide-base-300 rounded-box border border-base-300 text-sm">
							{#each downloads.catalog as m (m.id)}
								{@const p = downloads.progress[m.id]}
								<li class="flex items-center gap-3 px-3 py-2.5">
									<div class="min-w-0 flex-1">
										<div class="flex items-baseline gap-2">
											<span class="font-medium">{m.name}</span>
											<span class="text-xs text-base-content/50 tabular-nums">
												{formatBytes(m.sizeBytes)}
											</span>
										</div>
										<div class="text-xs text-base-content/60">{m.description}</div>
										{#if p}
											<progress
												class="progress mt-2 w-full progress-primary"
												value={p.downloadedBytes}
												max={p.totalBytes || 1}
											></progress>
											<div class="text-xs text-base-content/50 tabular-nums">
												{formatBytes(p.downloadedBytes)} / {formatBytes(p.totalBytes)}
											</div>
										{/if}
									</div>
									{#if m.installed}
										<span class="badge badge-soft badge-sm badge-success">
											<Check size={12} /> 설치됨
										</span>
									{:else if p}
										<button class="btn btn-ghost btn-xs" onclick={() => downloads.cancel(m.id)}>
											<X size={12} /> 취소
										</button>
									{:else}
										<button class="btn btn-primary btn-xs" onclick={() => downloads.download(m.id)}>
											<Download size={12} /> 받기
										</button>
									{/if}
								</li>
							{:else}
								<li class="px-3 py-2.5 text-sm text-base-content/50">불러오는 중…</li>
							{/each}
						</ul>
					</div>
				</div>
			{:else}
				<div class="flex flex-col gap-5">
					<label class="flex flex-col gap-1.5">
						{@render field('LLM 종류', '로컬 서버와 외부 API 중에서 고릅니다. 종류별 설정은 따로 저장됩니다.')}
						<select
							class="select w-full select-sm"
							value={v.summary.provider}
							onchange={(e) =>
								settings.update({
									summary: { ...v.summary, provider: e.currentTarget.value as SummaryProvider }
								})}
						>
							<option value="local">로컬 서버 (OpenAI 호환: Ollama, LM Studio 등)</option>
							<option value="claude">Claude</option>
							<option value="gemini">Gemini</option>
							<option value="openrouter">OpenRouter</option>
						</select>
					</label>
					{#if v.summary.provider === 'local'}
						<p class="text-xs leading-relaxed text-base-content/60">
							로컬 LLM 서버의 OpenAI 호환 API로 전사 원본을 요약합니다. 예: Ollama
							<code>http://localhost:11434/v1</code>, LM Studio <code>http://localhost:1234/v1</code>
						</p>
						<label class="flex flex-col gap-1.5">
							{@render field('API 주소')}
							<input
								class="input w-full font-mono input-sm"
								value={v.summary.baseUrl}
								oninput={(e) =>
									settings.update({ summary: { ...v.summary, baseUrl: e.currentTarget.value } })}
								placeholder="http://localhost:11434/v1"
							/>
						</label>
						<label class="flex flex-col gap-1.5">
							{@render field('모델', 'LLM 서버에 설치된 모델 이름')}
							<input
								class="input w-full font-mono input-sm"
								value={v.summary.model}
								oninput={(e) =>
									settings.update({ summary: { ...v.summary, model: e.currentTarget.value } })}
								placeholder="예: qwen3:8b"
							/>
						</label>
					{:else}
						{@const p = v.summary.provider as RemoteProvider}
						<p class="text-xs leading-relaxed text-base-content/60">
							{REMOTE[p].label} API로 요약합니다. 전사 내용이 외부 서비스로 전송됩니다.
						</p>
						<label class="flex flex-col gap-1.5">
							{@render field('모델')}
							<input
								class="input w-full font-mono input-sm"
								value={v.summary[p].model}
								oninput={(e) => updateRemote(p, { model: e.currentTarget.value })}
								placeholder={REMOTE[p].modelPlaceholder}
							/>
						</label>
						<label class="flex flex-col gap-1.5">
							{@render field('API 키', '이 컴퓨터의 설정 파일에 그대로 저장됩니다')}
							<input
								class="input w-full font-mono input-sm"
								type="password"
								autocomplete="off"
								value={v.summary[p].apiKey}
								oninput={(e) => updateRemote(p, { apiKey: e.currentTarget.value })}
							/>
						</label>
					{/if}
					<label class="flex flex-col gap-1.5">
						{@render field('요약 지시문')}
						<textarea
							class="textarea h-28 w-full leading-relaxed textarea-sm"
							value={v.summary.prompt}
							oninput={(e) =>
								settings.update({ summary: { ...v.summary, prompt: e.currentTarget.value } })}
						></textarea>
					</label>
				</div>
			{/if}
		</div>
	</div>
	<button class="modal-backdrop" onclick={close} aria-label="닫기"></button>
</div>
