<script lang="ts">
	import { api, type Plan } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { bytes } from '#lib/format.ts';
	import { ArrowRight, Minus, Plus, RefreshCw } from '@lucide/svelte';
	import Modal from './Modal.svelte';

	let { id }: { id: string } = $props();

	const install = $derived(app.snapshot?.installs.find((i) => i.id === id));
	let plan = $state<Plan | null>(null);
	let error = $state<string | null>(null);

	$effect(() => {
		plan = null;
		error = null;
		api.plan(id)
			.then((p) => (plan = p))
			.catch((e) => (error = String(e)));
	});

	const remote = $derived(install?.location.kind === 'sftp');
	const where = $derived(remote ? 'The server' : 'This install');
	const changes = $derived(plan?.items.filter((i) => i.action !== 'keep') ?? []);
	const download = $derived(changes.reduce((n, i) => n + (i.action === 'remove' ? 0 : (i.size ?? 0)), 0));

	function name(r: string) {
		return app.modMap.get(r)?.name ?? r;
	}

	async function deploy() {
		// Read everything before closing: `id` follows `app.deploying` and is gone once it is cleared.
		const target = id;
		const label = install?.name ?? 'install';
		const title = `${remote ? 'Deploying to' : 'Updating'} ${label}`;
		app.deploying = null;
		const done = await app.run(title, () => api.apply(target, false));
		if (done) app.toast('ok', `${label} is up to date`, `${done.items.filter((i) => i.action !== 'keep').length} change(s) applied.`);
	}
</script>

<Modal title="{remote ? 'Deploy to' : 'Apply to'} {install?.name ?? ''}" onclose={() => (app.deploying = null)}>
	<div class="selectable mb-3 text-xs text-dim">{install?.label} · profile {install?.profile}{install?.vanilla ? ' · mods switched off' : ''}</div>
	{#if error}
		<div class="selectable rounded-md border border-bad/40 bg-bad/10 p-3 text-sm whitespace-pre-wrap text-bad">{error}</div>
	{:else if !plan}
		<div class="text-dim">{remote ? 'Connecting and comparing…' : 'Comparing…'}</div>
	{:else if changes.length === 0}
		<p>{where} already has exactly these mods.</p>
	{:else}
		<div class="flex flex-col gap-1">
			{#each changes as c (c.reference)}
				<div class="flex items-center gap-2 rounded-md bg-raised/60 px-3 py-1.5">
					{#if c.action === 'add'}<Plus size={14} class="text-ok" />
					{:else if c.action === 'remove'}<Minus size={14} class="text-bad" />
					{:else}<RefreshCw size={13} class="text-info" />{/if}
					<span class="min-w-0 flex-1 truncate">{name(c.reference)}</span>
					<span class="flex items-center gap-1.5 text-xs tabular-nums text-dim">
						{#if c.action === 'add'}{c.to}
						{:else if c.action === 'remove'}{c.from ?? ''} removed
						{:else}{c.from ?? '?'}<ArrowRight size={12} />{c.to}{/if}
					</span>
				</div>
			{/each}
		</div>
		<div class="mt-3 text-xs text-dim">
			{changes.length} change{changes.length === 1 ? '' : 's'}{download ? ` · about ${bytes(download)} to transfer` : ''}
		</div>
	{/if}
	{#if plan?.skipped.length}
		<div class="mt-3 text-xs text-dim">Not installed here (no build for this platform): {plan.skipped.map(name).join(', ')}</div>
	{/if}
	{#if plan?.unmanaged.length}
		<div class="mt-1 text-xs text-dim">Left untouched (not installed by a mod manager): {plan.unmanaged.join(', ')}</div>
	{/if}
	{#if install?.shell.enabled && install.shell.post_apply && changes.length}
		<div class="mt-3 rounded-md border border-line p-2 text-xs">
			<div class="text-dim">Afterwards this command runs on the server:</div>
			<code class="selectable text-ink">{install.shell.post_apply}</code>
		</div>
	{/if}
	{#snippet footer()}
		<button class="btn" onclick={() => (app.deploying = null)}>Close</button>
		<button class="btn btn-primary" disabled={!plan || !!app.busy} onclick={deploy}>
			{changes.length === 0 ? 'Mark as up to date' : remote ? 'Deploy' : 'Apply'}
		</button>
	{/snippet}
</Modal>
