<script lang="ts">
	import { app, dependants } from '#lib/app.svelte.ts';
	import ModRow from '#lib/components/ModRow.svelte';
	import Toggle from '#lib/components/Toggle.svelte';
	import { ArrowRight, ArrowUpCircle, ChevronDown, ChevronRight, Pin, RefreshCw, Search, Trash2 } from '@lucide/svelte';

	let query = $state('');
	let showDeps = $state(false);
	let checking = $state(false);

	const profile = $derived(app.profile);
	const updateFor = $derived(new Map(app.pendingUpdates.map((u) => [u.reference, u])));

	function matches(reference: string) {
		const q = query.trim().toLowerCase();
		if (!q) return true;
		const name = app.modMap.get(reference)?.name ?? '';
		return reference.toLowerCase().includes(q) || name.toLowerCase().includes(q);
	}
	function byName(a: string, b: string) {
		return (app.modMap.get(a)?.name ?? a).localeCompare(app.modMap.get(b)?.name ?? b);
	}

	const chosen = $derived(profile ? Object.keys(profile.mods).filter(matches).sort(byName) : []);
	const deps = $derived(
		profile ? Object.keys(profile.lock.mods).filter((r) => !(r in profile.mods) && matches(r)).sort(byName) : []
	);
	const enabledCount = $derived(profile ? Object.values(profile.mods).filter((m) => m.enabled).length : 0);
	const total = $derived(profile ? Object.keys(profile.mods).length : 0);

	async function check() {
		checking = true;
		await app.checkUpdates(false);
		checking = false;
	}

	function remove(reference: string) {
		app.removeMod(reference);
	}
</script>

<div class="flex h-full flex-col">
	<div class="flex shrink-0 items-center gap-2 border-b border-line px-4 py-2.5">
		<div class="mr-2 min-w-0 shrink overflow-hidden whitespace-nowrap">
			<h1 class="text-base font-semibold">Installed mods</h1>
			<div class="text-xs text-dim">
				{profile?.name ?? ''} · {enabledCount} of {total} enabled{deps.length ? ` · ${deps.length} ${deps.length === 1 ? 'dependency' : 'dependencies'}` : ''}
			</div>
		</div>
		<div class="relative ml-auto min-w-24 max-w-56 flex-1">
			<Search size={14} class="absolute top-2 left-2.5 text-faint" />
			<input class="input w-full pl-8" placeholder="Filter installed" bind:value={query} />
		</div>
		{#if total > 0}
			<button class="btn btn-ghost" disabled={!!app.busy} onclick={() => app.setEnabled(Object.keys(profile!.mods), enabledCount < total)}>
				{enabledCount < total ? 'Enable all' : 'Disable all'}
			</button>
		{/if}
		<button class="btn" disabled={checking || !!app.busy || total === 0} onclick={check}>
			<RefreshCw size={14} class={checking ? 'animate-spin' : ''} />Check for updates
		</button>
		{#if app.pendingUpdates.length}
			<button class="btn btn-primary" disabled={!!app.busy} onclick={() => (app.updatesOpen = true)}>
				<ArrowUpCircle size={14} />Update all ({app.pendingUpdates.length})
			</button>
		{/if}
	</div>

	<div class="min-h-0 flex-1 overflow-y-auto">
		{#if !profile}
			<div class="p-8 text-dim">Loading…</div>
		{:else if total === 0}
			<div class="mx-auto mt-16 max-w-md text-center">
				<h2 class="text-lg font-semibold">No mods in this profile yet</h2>
				<p class="mt-2 text-dim">Find mods under Browse, or bring an existing setup over under Profiles.</p>
				<div class="mt-4 flex justify-center gap-2">
					<a class="btn btn-primary" href="/browse">Browse mods</a>
					<a class="btn" href="/profiles">Profiles</a>
				</div>
			</div>
		{:else}
			{#if !app.install}
				<div class="border-b border-line bg-warn/10 px-4 py-2 text-xs text-warn">
					No game install is set up, so mods are chosen without checking the game version and nothing is installed yet.
					<a class="underline" href="/installs">Add an install</a>
				</div>
			{/if}
			{#each chosen as r (r)}
				{@const m = profile.mods[r]}
				{@const locked = profile.lock.mods[r]}
				{@const up = updateFor.get(r)}
				<div class="h-[60px]">
					<ModRow reference={r} mod={app.modMap.get(r)} dimmed={!m.enabled}>
						{#snippet lead()}
							<Toggle checked={m.enabled} disabled={!!app.busy} label={m.enabled ? 'Disable' : 'Enable'} onchange={(v) => app.setEnabled([r], v)} />
						{/snippet}
						{#snippet meta()}
							<span class="text-xs tabular-nums text-dim">{m.enabled ? (locked?.version ?? 'not resolved') : 'disabled'}</span>
							{#if m.version !== '>=0.0.0'}
								<span class="chip bg-info/15 text-info" title="Kept at {m.version}"><Pin size={10} />{m.version}</span>
							{/if}
							{#if up}
								<span class="chip bg-accent/20 text-accent"><ArrowRight size={10} />{up.to}</span>
							{/if}
						{/snippet}
						{#snippet actions()}
							<button class="btn btn-ghost btn-icon opacity-0 group-hover:opacity-100 focus:opacity-100" disabled={!!app.busy} title="Remove" onclick={() => remove(r)}>
								<Trash2 size={14} />
							</button>
						{/snippet}
					</ModRow>
				</div>
			{/each}

			{#if deps.length}
				<button class="flex w-full cursor-pointer items-center gap-2 border-b border-line/60 bg-panel/60 px-4 py-2 text-left text-xs font-medium text-dim hover:text-ink" onclick={() => (showDeps = !showDeps)}>
					{#if showDeps}<ChevronDown size={14} />{:else}<ChevronRight size={14} />{/if}
					Dependencies ({deps.length}) — installed because other mods need them
				</button>
				{#if showDeps}
					{#each deps as r (r)}
						{@const up = updateFor.get(r)}
						<div class="h-[60px]">
							<ModRow reference={r} mod={app.modMap.get(r)} subtitle={`Needed by ${dependants(profile, r).map((d) => app.modMap.get(d)?.name ?? d).join(', ')}`}>
								{#snippet meta()}
									<span class="text-xs tabular-nums text-dim">{profile.lock.mods[r].version}</span>
									{#if up}<span class="chip bg-accent/20 text-accent"><ArrowRight size={10} />{up.to}</span>{/if}
								{/snippet}
							</ModRow>
						</div>
					{/each}
				{/if}
			{/if}
		{/if}
	</div>
</div>
