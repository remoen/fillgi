<script lang="ts">
	import './layout.css';
	import favicon from '#lib/assets/favicon.svg';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { session } from '#lib/stores/session.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	const nav = [
		{ href: '/', label: '전사' },
		{ href: '/models', label: '모델' }
	] as const;

	$effect(() => {
		const dispose = session.init();
		return () => void dispose.then((fn) => fn());
	});
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
	<title>fillgi</title>
</svelte:head>

<div class="flex h-screen flex-col">
	<header class="navbar min-h-12 gap-4 bg-base-200 px-4">
		<span class="text-lg font-bold">fillgi</span>
		<nav class="tabs-box tabs tabs-sm">
			{#each nav as item (item.href)}
				<a
					role="tab"
					href={resolve(item.href)}
					class="tab"
					class:tab-active={page.url.pathname === item.href}
				>
					{item.label}
				</a>
			{/each}
		</nav>
	</header>

	{#if session.error}
		<div role="alert" class="mx-4 mt-3 alert alert-soft py-2 text-sm alert-error">
			{session.error}
		</div>
	{:else if session.status.state === 'error'}
		<div role="alert" class="mx-4 mt-3 alert alert-soft py-2 text-sm alert-error">
			{session.status.message}
		</div>
	{/if}

	<main class="min-h-0 flex-1 p-4">
		{@render children()}
	</main>
</div>
