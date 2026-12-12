<script lang="ts">
	import { api, type ChangelogEntry, type UpdateItem } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { date } from '#lib/format.ts';
	import { ArrowRight, ChevronDown, ChevronRight } from '@lucide/svelte';
	import Markdown from './Markdown.svelte';
	import Modal from './Modal.svelte';
	import ModLogo from './ModLogo.svelte';

	const items = $derived(app.updates ?? []);
	const upgrades = $derived(items.filter((u) => u.from && u.to));
	const added = $derived(items.filter((u) => !u.from && u.to));
	const removed = $derived(items.filter((u) => u.from && !u.to));

	let selected = $state<Record<string, boolean>>({});
	let open = $state<Record<string, boolean>>({});
	let logs = $state<Record<string, ChangelogEntry[] | string>>({});

	// Everything that is not being skipped is ticked until the user says otherwise.
	const isSelected = (u: UpdateItem) => selected[u.reference] ?? !u.ignored;
	const chosen = $derived(upgrades.filter(isSelected).map((u) => u.reference));

	function name(r: string) {
		return app.modMap.get(r)?.name ?? r;
	}

	async function toggle(u: UpdateItem) {
		open[u.reference] = !open[u.reference];
		if (open[u.reference] && !logs[u.reference] && u.to) {
			try {
				logs[u.reference] = await api.changelogs(u.reference, u.from, u.to);
			} catch (e) {
				logs[u.reference] = String(e);
			}
		}
	}

	async function skip(u: UpdateItem) {
		await api.updateIgnore(u.reference, u.ignored ? null : u.to);
		delete selected[u.reference];
		await app.reload();
		await app.checkUpdates();
	}

	async function confirm() {
		const p = app.profile;
		if (!p) return;
		const refs = chosen;
		app.updatesOpen = false;
		const r = await app.run(`Updating ${refs.length} mod${refs.length === 1 ? '' : 's'}`, () => api.updatesApply(p.name, refs));
		app.report(r);
		if (r && r.failed.length === 0) app.toast('ok', 'Mods updated');
		await app.checkUpdates();
	}
</script>

<Modal title="Update mods" onclose={() => (app.updatesOpen = false)} width="max-w-3xl">
	{#if upgrades.length === 0}
		<p class="text-dim">Everything is up to date.</p>
	{:else}
		<div class="mb-2 flex items-center justify-between text-xs text-dim">
			<span>{chosen.length} of {upgrades.length} selected</span>
			<span class="flex gap-3">
				<button class="cursor-pointer hover:text-ink" onclick={() => upgrades.forEach((u) => (selected[u.reference] = true))}>Select all</button>
				<button class="cursor-pointer hover:text-ink" onclick={() => upgrades.forEach((u) => (selected[u.reference] = false))}>Select none</button>
			</span>
		</div>
		<div class="flex flex-col gap-1.5">
			{#each upgrades as u (u.reference)}
				<div class="rounded-md border border-line bg-raised/50">
					<div class="flex items-center gap-3 px-3 py-2">
						<input type="checkbox" class="accent-accent" checked={isSelected(u)} onchange={(e) => (selected[u.reference] = e.currentTarget.checked)} aria-label="Update {name(u.reference)}" />
						<ModLogo src={app.modMap.get(u.reference)?.logo} size={28} />
						<div class="min-w-0 flex-1">
							<div class="truncate font-medium">
								{name(u.reference)}
								{#if !u.direct}<span class="chip ml-1 bg-line/60 text-dim">dependency</span>{/if}
								{#if u.ignored}<span class="chip ml-1 bg-warn/15 text-warn">skipped</span>{/if}
							</div>
						</div>
						<div class="flex items-center gap-1.5 text-sm tabular-nums">
							<span class="text-dim">{u.from}</span><ArrowRight size={13} class="text-faint" /><span class="font-medium text-ok">{u.to}</span>
						</div>
						<button class="btn btn-ghost h-7 px-2 text-xs" onclick={() => toggle(u)}>
							{#if open[u.reference]}<ChevronDown size={13} />{:else}<ChevronRight size={13} />{/if}Changelog
						</button>
						<button class="btn btn-ghost h-7 px-2 text-xs" onclick={() => skip(u)} title={u.ignored ? 'Offer this version again' : 'Do not offer this version again'}>
							{u.ignored ? 'Unskip' : 'Skip version'}
						</button>
					</div>
					{#if open[u.reference]}
						<div class="border-t border-line px-4 py-3">
							{#if !logs[u.reference]}
								<div class="text-xs text-dim">Loading…</div>
							{:else if typeof logs[u.reference] === 'string'}
								<div class="text-xs text-bad">{logs[u.reference]}</div>
							{:else}
								{#each logs[u.reference] as ChangelogEntry[] as entry}
									<div class="mb-3 last:mb-0">
										<div class="mb-1 text-xs font-semibold text-accent">{entry.version} <span class="font-normal text-faint">· {date(entry.date)}</span></div>
										<Markdown source={entry.changelog || '_No changelog._'} />
									</div>
								{:else}
									<div class="text-xs text-dim">No changelog was published.</div>
								{/each}
							{/if}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	{/if}
	{#if added.length || removed.length}
		<div class="mt-4 text-xs text-dim">
			{#if added.length}<div>New dependencies the updates bring in: {added.map((u) => `${name(u.reference)} ${u.to}`).join(', ')}</div>{/if}
			{#if removed.length}<div>No longer needed after updating: {removed.map((u) => name(u.reference)).join(', ')}</div>{/if}
		</div>
	{/if}
	{#snippet footer()}
		<button class="btn" onclick={() => (app.updatesOpen = false)}>Cancel</button>
		<button class="btn btn-primary" disabled={chosen.length === 0 || !!app.busy} onclick={confirm}>
			Update {chosen.length} mod{chosen.length === 1 ? '' : 's'}
		</button>
	{/snippet}
</Modal>
