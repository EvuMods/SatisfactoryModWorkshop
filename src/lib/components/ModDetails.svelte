<script lang="ts">
	import { api, type ModDetails, type Version } from '#lib/api.ts';
	import { app, dependants } from '#lib/app.svelte.ts';
	import { compat, versionFits } from '#lib/compat.ts';
	import { ago, bytes, compact, date } from '#lib/format.ts';
	import { openUrl } from '#lib/native.ts';
	import { ChevronDown, ChevronRight, Download, ExternalLink, Eye, Pin, PinOff, Star, Trash2, X } from '@lucide/svelte';
	import CompatChip from './CompatChip.svelte';
	import Markdown from './Markdown.svelte';
	import ModLogo from './ModLogo.svelte';

	let { reference }: { reference: string } = $props();

	let details = $state<ModDetails | null>(null);

	const DEFAULT_WIDTH = 690;
	const MIN_WIDTH = 360;
	const WIDTH_KEY = 'smw.detailWidth';
	// Leave room for the sidebar and a usable mod list.
	const maxWidth = () => Math.max(MIN_WIDTH, window.innerWidth - 760);
	const clamp = (w: number) => Math.round(Math.min(Math.max(w, MIN_WIDTH), maxWidth()));
	let width = $state(clamp(Number(localStorage.getItem(WIDTH_KEY)) || DEFAULT_WIDTH));
	let dragging = $state(false);

	function setWidth(w: number) {
		width = clamp(w);
		localStorage.setItem(WIDTH_KEY, String(width));
	}
	function startResize(e: PointerEvent) {
		dragging = true;
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
		e.preventDefault();
	}
	function resize(e: PointerEvent) {
		if (dragging) width = clamp(window.innerWidth - e.clientX);
	}
	function endResize() {
		if (!dragging) return;
		dragging = false;
		localStorage.setItem(WIDTH_KEY, String(width));
	}
	let error = $state<string | null>(null);
	let tab = $state<'about' | 'versions'>('about');
	let open = $state<Record<string, boolean>>({});

	$effect(() => {
		const r = reference;
		details = null;
		error = null;
		open = {};
		api.modDetails(r)
			.then((d) => {
				if (r === reference) details = d;
			})
			.catch((e) => {
				if (r === reference) error = String(e);
			});
	});

	const mod = $derived(app.modMap.get(reference));
	const info = $derived(app.install?.info ?? null);
	const chosen = $derived(app.profile?.mods[reference]);
	const locked = $derived(app.profile?.lock.mods[reference]);
	const pinned = $derived(!!chosen && chosen.version !== '>=0.0.0');
	const favourite = $derived(app.snapshot?.settings.favourites.includes(reference) ?? false);
	const neededBy = $derived(app.profile ? dependants(app.profile, reference) : []);

	function fits(v: Version) {
		return info ? versionFits(v, info) : null;
	}

	async function pin(version: string | null) {
		const p = app.profile;
		if (!p) return;
		app.report(
			await app.run(version ? `Pinning ${version}` : 'Unpinning', () =>
				api.modSetConstraint(p.name, reference, version ?? '>=0.0.0')
			)
		);
	}
</script>

<svelte:window onresize={() => (width = clamp(width))} />

<aside class="relative flex h-full shrink-0 flex-col border-l border-line bg-panel" style:width="{width}px">
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
	<div
		class="absolute top-0 -left-1 z-10 h-full w-2 cursor-col-resize touch-none transition-colors hover:bg-accent/40 {dragging ? 'bg-accent/40' : ''}"
		role="separator"
		aria-orientation="vertical"
		aria-label="Resize details panel"
		aria-valuenow={width}
		aria-valuemin={MIN_WIDTH}
		aria-valuemax={maxWidth()}
		tabindex="0"
		title="Drag to resize, double-click to reset"
		onpointerdown={startResize}
		onpointermove={resize}
		onpointerup={endResize}
		onpointercancel={endResize}
		ondblclick={() => setWidth(DEFAULT_WIDTH)}
		onkeydown={(e) => {
			if (e.key === 'ArrowLeft') setWidth(width + 24);
			if (e.key === 'ArrowRight') setWidth(width - 24);
		}}
	></div>
	<div class="flex items-start gap-3 border-b border-line p-4">
		<ModLogo src={mod?.logo ?? details?.logo} size={56} />
		<div class="min-w-0 flex-1">
			<div class="selectable truncate text-base font-semibold">{mod?.name ?? details?.name ?? reference}</div>
			<div class="truncate text-xs text-dim">
				{mod?.authors.map((a) => a.user.username).join(', ') || reference}
			</div>
			<div class="mt-1.5 flex flex-wrap items-center gap-2 text-xs text-dim">
				<CompatChip value={compat(mod, info)} />
				{#if mod}
					<span class="inline-flex items-center gap-1" title="Downloads"><Download size={12} />{compact(mod.downloads)}</span>
					<span class="inline-flex items-center gap-1" title="Views"><Eye size={12} />{compact(mod.views)}</span>
					{#if mod.last_version_date}<span>updated {ago(mod.last_version_date)}</span>{/if}
				{/if}
			</div>
		</div>
		<button class="btn btn-ghost btn-icon" onclick={() => (app.detail = null)} aria-label="Close details"><X size={16} /></button>
	</div>

	<div class="flex flex-wrap items-center gap-2 border-b border-line px-4 py-2.5">
		{#if chosen}
			<button class="btn btn-danger" disabled={!!app.busy} onclick={() => app.removeMod(reference)}><Trash2 size={14} />Remove</button>
			{#if pinned}
				<button class="btn" disabled={!!app.busy} onclick={() => pin(null)} title="Follow the newest compatible version again">
					<PinOff size={14} />Unpin {chosen.version}
				</button>
			{/if}
		{:else}
			<button class="btn btn-primary" disabled={!!app.busy || !app.profile} onclick={() => app.installMod(reference)}>
				<Download size={14} />{locked ? 'Add to my mods' : 'Install'}
			</button>
		{/if}
		{#if locked}
			<span class="text-xs text-dim">Installed: <span class="text-ink">{locked.version}</span></span>
		{/if}
		<div class="flex-1"></div>
		<button class="btn btn-ghost btn-icon" onclick={() => app.toggleFavourite(reference)} title={favourite ? 'Remove from favourites' : 'Add to favourites'}>
			<Star size={15} class={favourite ? 'fill-accent text-accent' : ''} />
		</button>
		<button class="btn btn-ghost btn-icon" onclick={() => openUrl(`https://ficsit.app/mod/${reference}`)} title="Open on ficsit.app">
			<ExternalLink size={15} />
		</button>
	</div>

	{#if locked && !chosen && neededBy.length}
		<div class="border-b border-line px-4 py-2 text-xs text-dim">Installed because {neededBy.join(', ')} needs it.</div>
	{/if}

	<div class="flex gap-1 border-b border-line px-3 pt-2">
		{#each [['about', 'About'], ['versions', 'Versions']] as [id, label]}
			<button
				class="cursor-pointer rounded-t-md px-3 py-1.5 text-sm {tab === id ? 'border-b-2 border-accent font-medium text-ink' : 'text-dim hover:text-ink'}"
				onclick={() => (tab = id as typeof tab)}>{label}</button>
		{/each}
	</div>

	<div class="min-h-0 flex-1 overflow-y-auto p-4">
		{#if error}
			<div class="text-sm text-bad">Details could not be loaded: {error}</div>
		{:else if !details}
			<div class="text-sm text-dim">Loading…</div>
		{:else if tab === 'about'}
			{#if mod?.tags.length}
				<div class="mb-3 flex flex-wrap gap-1.5">
					{#each mod.tags as t}<span class="chip bg-line/60 text-dim">{t.name}</span>{/each}
				</div>
			{/if}
			<Markdown source={details.full_description || mod?.short_description || ''} />
		{:else}
			<div class="flex flex-col gap-2">
				{#each details.versions as v (v.id)}
					{@const f = fits(v)}
					<div class="rounded-md border border-line bg-raised/50">
						<div class="flex items-center gap-2 px-3 py-2">
							<button class="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left" onclick={() => (open[v.id] = !open[v.id])}>
								{#if open[v.id]}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
								<span class="font-medium">{v.version}</span>
								{#if locked?.version === v.version}<span class="chip bg-accent/20 text-accent">installed</span>{/if}
								<span class="truncate text-xs text-dim">{date(v.created_at)} · {bytes(v.size)}</span>
							</button>
							{#if f}
								<span
									class="chip {f.game && f.target ? 'bg-ok/15 text-ok' : 'bg-bad/15 text-bad'}"
									title="Needs game version {v.game_version}; built for {v.targets.map((t) => t.targetName).join(', ') || 'nothing'}"
								>
									{f.game ? (f.target ? 'fits' : 'no build') : 'wrong game'}
								</span>
							{:else}
								<span class="chip bg-line/60 text-dim" title="Game version this needs">game {v.game_version}</span>
							{/if}
							{#if locked?.version !== v.version || !pinned}
								<button
									class="btn btn-ghost btn-icon h-6 w-6"
									disabled={!!app.busy || !app.profile}
									title="Install exactly this version and keep it"
									onclick={() => pin(v.version)}><Pin size={13} /></button>
							{/if}
						</div>
						{#if open[v.id]}
							<div class="border-t border-line px-3 py-2">
								{#if v.dependencies.length}
									<div class="mb-2 text-xs text-dim">
										Needs: {v.dependencies.map((d) => `${d.mod_reference} ${d.condition}${d.optional ? ' (optional)' : ''}`).join(', ')}
									</div>
								{/if}
								<Markdown source={v.changelog || '_No changelog._'} />
							</div>
						{/if}
					</div>
				{/each}
			</div>
		{/if}
	</div>
</aside>
