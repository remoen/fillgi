<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import Copy from '@lucide/svelte/icons/copy';
	import Download from '@lucide/svelte/icons/download';
	import Pencil from '@lucide/svelte/icons/pencil';
	import Plus from '@lucide/svelte/icons/plus';
	import Trash2 from '@lucide/svelte/icons/trash-2';
	import Upload from '@lucide/svelte/icons/upload';
	import type { CustomTheme, Theme, ThemeColors } from '#lib/ipc/index.ts';
	import { newThemeId, settings } from '#lib/stores/settings.svelte.ts';
	import {
		exportThemeFile,
		importThemeFile,
		normalizeHex,
		resolveTokens,
		tokenDeclarations,
		type Mode,
		type ThemeDefinition
	} from '#lib/theme/index.ts';

	const MODES: { value: Theme; label: string }[] = [
		{ value: 'system', label: '시스템' },
		{ value: 'light', label: '라이트' },
		{ value: 'dark', label: '다크' }
	];

	const COLOR_FIELDS: { key: keyof ThemeColors; label: string; hint: string }[] = [
		{ key: 'primary', label: '주 색', hint: '버튼과 강조. 다크 모드 배경의 바탕 (진한 색 권장)' },
		{ key: 'secondary', label: '보조 색', hint: '보조 버튼과 배지' },
		{ key: 'accent', label: '강조 색', hint: '인용·포인트. 다크 모드의 주 색 (밝은 색 권장)' },
		{ key: 'base', label: '바탕 색', hint: '라이트 모드 배경, 다크 모드 글자 (아주 밝은 색 권장)' }
	];

	const v = $derived(settings.value);

	/** 편집 중인 테마. null이면 목록 화면 */
	let draft = $state<CustomTheme | null>(null);
	let notice = $state<{ kind: 'error' | 'success'; text: string } | null>(null);

	const isNew = $derived(draft !== null && !v.customThemes.some((t) => t.id === draft!.id));

	// 편집 중에는 앱 전체에 바로 미리보기로 적용한다
	$effect(() => {
		settings.previewTheme = draft ? $state.snapshot(draft) : null;
		return () => (settings.previewTheme = null);
	});

	// 설정 창을 닫으면 편집을 취소한다
	$effect(() => {
		if (!settings.open) draft = null;
	});

	function startEdit(from: ThemeDefinition, asCopy: boolean) {
		notice = null;
		draft = {
			id: asCopy ? newThemeId() : from.id,
			name: asCopy ? `${from.name} 사본` : from.name,
			colors: { ...from.colors }
		};
	}

	function saveDraft() {
		if (!draft) return;
		const name = draft.name.trim() || '이름 없는 테마';
		settings.saveCustomTheme({ ...$state.snapshot(draft), name });
		draft = null;
	}

	function remove(theme: ThemeDefinition) {
		if (confirm(`"${theme.name}" 테마를 삭제할까요?`)) settings.deleteCustomTheme(theme.id);
	}

	async function exportTheme(theme: ThemeDefinition) {
		notice = null;
		try {
			if (await exportThemeFile({ name: theme.name, colors: theme.colors })) {
				notice = { kind: 'success', text: `"${theme.name}" 테마를 파일로 내보냈습니다.` };
			}
		} catch (e) {
			notice = { kind: 'error', text: e instanceof Error ? e.message : String(e) };
		}
	}

	async function importTheme() {
		notice = null;
		try {
			const file = await importThemeFile();
			if (!file) return;
			settings.saveCustomTheme({ id: newThemeId(), name: file.name, colors: file.colors });
			notice = { kind: 'success', text: `"${file.name}" 테마를 가져와 적용했습니다.` };
		} catch (e) {
			notice = { kind: 'error', text: e instanceof Error ? e.message : String(e) };
		}
	}

	function setColor(key: keyof ThemeColors, value: string) {
		const hex = normalizeHex(value);
		if (draft && hex) draft.colors[key] = hex;
	}

	const previewStyle = (theme: ThemeDefinition, mode: Mode) =>
		tokenDeclarations(resolveTokens(theme, mode));
</script>

{#snippet field(label: string, hint?: string)}
	<div class="flex flex-col gap-0.5">
		<span class="text-sm font-medium">{label}</span>
		{#if hint}<span class="text-xs text-base-content/50">{hint}</span>{/if}
	</div>
{/snippet}

{#snippet swatches(colors: ThemeColors)}
	<div class="flex h-6 overflow-hidden rounded-field border border-base-content/10">
		{#each COLOR_FIELDS as f (f.key)}
			<span class="flex-1" style:background-color={colors[f.key]}></span>
		{/each}
	</div>
{/snippet}

<!-- 테마 토큰을 scope로 주입한 작은 화면. 라이트/다크 결과를 나란히 보여준다 -->
{#snippet preview(theme: ThemeDefinition, mode: Mode)}
	<div
		class="flex flex-col gap-2 rounded-box border border-base-300 bg-base-100 p-3 text-base-content"
		style={previewStyle(theme, mode)}
	>
		<div class="flex items-center justify-between text-xs">
			<span class="font-semibold">{mode === 'light' ? '라이트' : '다크'}</span>
			<span class="badge badge-sm badge-secondary">배지</span>
		</div>
		<div class="rounded-field bg-base-200 p-2 text-xs leading-relaxed">
			<p>회의 요약 노트</p>
			<p class="text-base-content/60">보조 텍스트 · <span class="text-primary">링크</span></p>
			<blockquote class="mt-1 border-l-4 border-accent pl-2 text-base-content/70">
				인용문
			</blockquote>
		</div>
		<div class="flex flex-wrap gap-1">
			<span class="btn btn-primary btn-xs">주 버튼</span>
			<span class="btn btn-secondary btn-xs">보조</span>
			<span class="btn btn-accent btn-xs">강조</span>
			<span class="btn btn-xs">기본</span>
		</div>
		<div class="flex gap-1">
			{#each ['info', 'success', 'warning', 'error'] as s (s)}
				<span class="h-1.5 flex-1 rounded-full" style:background-color="var(--color-{s})"></span>
			{/each}
		</div>
	</div>
{/snippet}

{#if draft}
	<div class="flex flex-col gap-5">
		<div class="flex items-center gap-2 pr-8">
			<h3 class="text-base font-semibold">{isNew ? '새 테마' : '테마 편집'}</h3>
			<span class="text-xs text-base-content/50">편집하는 동안 앱 전체에 미리 적용됩니다</span>
		</div>

		<label class="flex flex-col gap-1.5">
			{@render field('이름')}
			<input class="input w-full input-sm" bind:value={draft.name} maxlength="60" />
		</label>

		<div class="grid grid-cols-2 gap-x-4 gap-y-3">
			{#each COLOR_FIELDS as f (f.key)}
				<div class="flex flex-col gap-1.5">
					{@render field(f.label, f.hint)}
					<div class="flex items-center gap-2">
						<input
							type="color"
							class="h-8 w-10 shrink-0 cursor-pointer rounded-field border border-base-300 bg-base-100 p-0.5"
							value={draft.colors[f.key]}
							oninput={(e) => setColor(f.key, e.currentTarget.value)}
							aria-label="{f.label} 선택"
						/>
						<input
							class="input w-full font-mono input-sm"
							value={draft.colors[f.key]}
							oninput={(e) => {
								// 3자리(#abc)는 입력 도중일 수 있으므로 6자리일 때만 바로 반영하고, 나머지는 blur에서
								if (/^#?[0-9a-f]{6}$/i.test(e.currentTarget.value.trim()))
									setColor(f.key, e.currentTarget.value);
							}}
							onblur={(e) => {
								setColor(f.key, e.currentTarget.value);
								if (draft) e.currentTarget.value = draft.colors[f.key];
							}}
							maxlength="7"
							spellcheck="false"
							aria-label="{f.label} 색 코드"
						/>
					</div>
				</div>
			{/each}
		</div>

		<div class="grid grid-cols-2 gap-3">
			{@render preview(draft, 'light')}
			{@render preview(draft, 'dark')}
		</div>

		<div class="flex justify-end gap-2">
			<button class="btn btn-ghost btn-sm" onclick={() => (draft = null)}>취소</button>
			<button class="btn btn-primary btn-sm" onclick={saveDraft}>
				<Check size={14} />
				{isNew ? '만들기' : '저장'}
			</button>
		</div>
	</div>
{:else}
	<div class="flex flex-col gap-6">
		<div class="flex items-center justify-between gap-4 pr-8">
			{@render field('모드', '시스템은 OS의 라이트/다크 설정을 따릅니다')}
			<div class="join">
				{#each MODES as m (m.value)}
					<button
						class={['btn join-item btn-sm', v.theme === m.value && 'btn-primary']}
						onclick={() => settings.update({ theme: m.value })}
					>
						{m.label}
					</button>
				{/each}
			</div>
		</div>

		<div class="flex flex-col gap-3">
			<div class="flex items-end justify-between gap-4">
				{@render field('테마', '색 코드 네 개로 나만의 테마를 만들 수 있습니다')}
				<div class="flex shrink-0 gap-1.5">
					<button class="btn btn-sm" onclick={importTheme}>
						<Upload size={14} /> 가져오기
					</button>
					<button
						class="btn btn-primary btn-sm"
						onclick={() => startEdit(settings.activeTheme, true)}
					>
						<Plus size={14} /> 새 테마
					</button>
				</div>
			</div>

			{#if notice}
				<p class={['text-xs', notice.kind === 'error' ? 'text-error' : 'text-success']}>
					{notice.text}
				</p>
			{/if}

			<div class="grid grid-cols-2 gap-2">
				{#each settings.themes as t (t.id)}
					{@const selected = settings.activeTheme.id === t.id}
					<div
						class={[
							'group flex flex-col gap-2 rounded-box border p-2.5 transition-colors',
							selected ? 'border-primary bg-base-200' : 'border-base-300 hover:bg-base-200/60'
						]}
					>
						<button
							class="flex flex-col gap-2 text-left"
							onclick={() => settings.update({ themeId: t.id })}
							aria-pressed={selected}
						>
							{@render swatches(t.colors)}
							<span class="flex items-center gap-1.5 text-sm font-medium">
								{#if selected}<Check size={14} class="text-primary" />{/if}
								<span class="truncate">{t.name}</span>
								{#if t.builtin}<span class="badge badge-ghost badge-xs">기본</span>{/if}
							</span>
						</button>
						<div class="flex gap-0.5">
							{#if t.builtin}
								<button
									class="btn btn-ghost btn-xs"
									onclick={() => startEdit(t, true)}
									title="복제해서 편집"
								>
									<Copy size={12} /> 복제
								</button>
							{:else}
								<button class="btn btn-ghost btn-xs" onclick={() => startEdit(t, false)}>
									<Pencil size={12} /> 편집
								</button>
							{/if}
							<button class="btn btn-ghost btn-xs" onclick={() => exportTheme(t)}>
								<Download size={12} /> 내보내기
							</button>
							{#if !t.builtin}
								<button
									class="btn ml-auto btn-square btn-ghost btn-xs"
									onclick={() => remove(t)}
									aria-label="삭제"
									title="삭제"
								>
									<Trash2 size={12} />
								</button>
							{/if}
						</div>
					</div>
				{/each}
			</div>
		</div>
	</div>
{/if}
