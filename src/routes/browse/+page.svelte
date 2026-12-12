<script lang="ts">
	import type { Mod } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { compat } from '#lib/compat.ts';
	import { ago, compact } from '#lib/format.ts';
	import ModRow from '#lib/components/ModRow.svelte';
	import VirtualList from '#lib/components/VirtualList.svelte';
	import Fuse from 'fuse.js';
	import { Check, Download, RefreshCw, Search } from '@lucide/svelte';

	type Sort = 'last_version_date' | 'popularity' | 'hotness' | 'downloads' | 'views' | 'name' | 'created_at';
	type Show = 'all' | 'compatible' | 'favourites' | 'not-installed';

	let query = $state('');
	let sort = $state<Sort>('last_version_date');
	let show = $state<Show>('all');
	let tag = $state('');
	let refreshing = $state(false);

	const visibleMods = $derived(app.index.mods.filter((m) => !m.hidden));
	const fuse = $derived(
		new Fuse(visibleMods, {
			keys: [
				{ name: 'name', weight: 3 },
				{ name: 'mod_reference', weight: 2 },
				{ name: 'short_description', weight: 1 },
				{ name: 'authors.user.username', weight: 1 }
			],
			threshold: 0.3,
			ignoreLocation: true
		})
	);
	const tags = $derived(
		[...new Set(visibleMods.flatMap((m) => m.tags.map((t) => t.name)))].sort((a, b) => a.localeCompare(b))
	);
	const favourites = $derived(new Set(app.snapshot?.settings.favourites ?? []));
	const lock = $derived(app.profile?.lock.mods ?? {});
	const chosen = $derived(app.profile?.mods ?? {});

	const results = $derived.by(() => {
		const q = query.trim();
		let list: Mod[] = q.length >= 2 ? fuse.search(q).map((r) => r.item) : visibleMods.slice();
		if (tag) list = list.filter((m) => m.tags.some((t) => t.name === tag));
		if (show === 'favourites') list = list.filter((m) => favourites.has(m.mod_reference));
		if (show === 'not-installed') list = list.filter((m) => !(m.mod_reference in lock));
		if (show === 'compatible') {
			const info = app.install?.info;
			list = list.filter((m) => {
				const level = compat(m, info).level;
				return level === 'ok' || level === 'warn';
			});
		}
		// With a search term the best matches stay on top; otherwise apply the chosen order.
		if (q.length < 2) {
			if (sort === 'name') list.sort((a, b) => a.name.localeCompare(b.name));
			else if (sort === 'last_version_date' || sort === 'created_at') {
				const key = sort;
				list.sort((a, b) => (b[key] ?? '').localeCompare(a[key] ?? ''));
			} else {
				const key = sort;
				list.sort((a, b) => b[key] - a[key]);
			}
		}
		return list;
	});

	async function refresh() {
		refreshing = true;
		await app.refreshIndex(true);
		refreshing = false;
	}
</script>

<div class="flex h-full flex-col">
	<div class="flex shrink-0 flex-wrap items-center gap-2 border-b border-line px-4 py-2.5">
		<div class="relative min-w-52 flex-1">
			<Search size={14} class="absolute top-2 left-2.5 text-faint" />
			<input class="input w-full pl-8" placeholder="Search {visibleMods.length} mods by name, author or description" bind:value={query} />
		</div>
		<select class="input" bind:value={show} aria-label="Show">
			<option value="all">All mods</option>
			<option value="compatible">Works with this install</option>
			<option value="not-installed">Not installed</option>
			<option value="favourites">Favourites</option>
		</select>
		<select class="input max-w-40" bind:value={tag} aria-label="Tag">
			<option value="">Any tag</option>
			{#each tags as t}<option value={t}>{t}</option>{/each}
		</select>
		<select class="input" bind:value={sort} aria-label="Sort" disabled={query.trim().length >= 2} title={query.trim().length >= 2 ? 'Search results are ordered by relevance' : 'Sort order'}>
			<option value="last_version_date">Recently updated</option>
			<option value="created_at">Newest</option>
			<option value="popularity">Popular</option>
			<option value="hotness">Trending</option>
			<option value="downloads">Most downloaded</option>
			<option value="views">Most viewed</option>
			<option value="name">Name</option>
		</select>
		<button class="btn btn-icon" onclick={refresh} disabled={refreshing} title="Reload the catalogue from ficsit.app">
			<RefreshCw size={14} class={refreshing ? 'animate-spin' : ''} />
		</button>
	</div>

	<div class="min-h-0 flex-1">
		{#if app.index.mods.length === 0}
			<div class="p-8 text-dim">Loading the mod catalogue…</div>
		{:else if results.length === 0}
			<div class="p-8 text-dim">No mods match.</div>
		{:else}
			<VirtualList items={results} rowHeight={64}>
				{#snippet row(m: Mod)}
					<ModRow reference={m.mod_reference} mod={m}>
						{#snippet meta()}
							<span class="shrink-0 text-xs text-faint">
								{m.authors[0]?.user.username ?? ''} · <Download size={10} class="inline" /> {compact(m.downloads)} · {ago(m.last_version_date)}
							</span>
						{/snippet}
						{#snippet actions()}
							{#if m.mod_reference in chosen}
								<span class="chip bg-ok/15 text-ok"><Check size={11} />Installed</span>
							{:else if m.mod_reference in lock}
								<span class="chip bg-line/60 text-dim" title="Installed because another mod needs it">Dependency</span>
							{:else}
								<button class="btn h-7" disabled={!!app.busy || !app.profile} onclick={() => app.installMod(m.mod_reference)}>Install</button>
							{/if}
						{/snippet}
					</ModRow>
				{/snippet}
			</VirtualList>
		{/if}
	</div>
</div>
