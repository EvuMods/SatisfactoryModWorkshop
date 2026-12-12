<script lang="ts">
	import { api, type Profile } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import Modal from '#lib/components/Modal.svelte';
	import { pickFile, pickSave } from '#lib/native.ts';
	import { Copy, Download, FileInput, Pencil, Plus, Trash2, Upload } from '@lucide/svelte';
	import { onMount } from 'svelte';

	let smm = $state(false);
	let notes = $state<string[] | null>(null);
	let dialog = $state<{ mode: 'new' | 'rename' | 'copy'; target?: string } | null>(null);
	let name = $state('');
	let confirmDelete = $state<string | null>(null);

	onMount(async () => {
		smm = await api.smmAvailable();
	});

	const profiles = $derived(app.snapshot?.profiles ?? []);
	function usedBy(p: Profile) {
		return (app.snapshot?.installs ?? []).filter((i) => i.profile === p.name).map((i) => i.name);
	}

	function ask(mode: 'new' | 'rename' | 'copy', target?: string) {
		dialog = { mode, target };
		name = mode === 'rename' ? (target ?? '') : mode === 'copy' ? `${target} copy` : '';
	}

	async function submit() {
		const d = dialog;
		if (!d) return;
		dialog = null;
		await app.run('Saving profile', async () => {
			if (d.mode === 'rename') await api.profileRename(d.target!, name);
			else await api.profileCreate(name, d.mode === 'copy' ? d.target! : null);
		});
	}

	async function remove(n: string) {
		confirmDelete = null;
		await app.run(`Deleting ${n}`, () => api.profileDelete(n));
	}

	async function exportProfile(p: Profile) {
		const d = new Date();
		const two = (n: number) => String(n).padStart(2, '0');
		const stamp = [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds()].map(two).join('-');
		// Characters Windows refuses in file names are replaced.
		const safe = p.name.replace(/[<>:"/\\|?*\x00-\x1f]/g, '_');
		const path = await pickSave('Export profile', `${safe}-${stamp}.smmprofile`, ['smmprofile']);
		if (!path) return;
		const ok = await app.run('Exporting', async () => {
			await api.profileExport(p.name, path);
			return true;
		});
		if (ok) app.toast('ok', 'Profile exported', path);
	}

	async function importProfile() {
		const path = await pickFile('Import profile', ['smmprofile']);
		if (!path) return;
		const created = await app.run('Importing', () => api.profileImport(path));
		if (created) app.toast('ok', `Imported as “${created}”`, 'Pick it for an install in the top bar to install its mods.');
	}

	async function importSmm() {
		const result = await app.run('Importing from Satisfactory Mod Manager', () => api.smmImport());
		if (result) {
			notes = result;
			app.toast('ok', 'Imported from Satisfactory Mod Manager');
			app.checkUpdates();
		}
	}
</script>

<div class="h-full overflow-y-auto p-5">
	<div class="mx-auto max-w-4xl">
		<div class="mb-4 flex items-center gap-2">
			<div class="mr-auto">
				<h1 class="text-base font-semibold">Profiles</h1>
				<p class="text-xs text-dim">A profile is a list of mods. Each install uses one profile; several installs can share one.</p>
			</div>
			<button class="btn" onclick={importProfile}><FileInput size={14} />Import .smmprofile</button>
			<button class="btn btn-primary" onclick={() => ask('new')}><Plus size={14} />New profile</button>
		</div>

		{#if smm && !app.snapshot?.settings.smm_import_done}
			<div class="card mb-4 flex items-center gap-3 border-accent/40 p-4">
				<div class="flex-1">
					<div class="font-medium">Satisfactory Mod Manager data found</div>
					<div class="text-xs text-dim">Copy its profiles, game installs and servers into this app. Nothing in Satisfactory Mod Manager is changed.</div>
				</div>
				<button class="btn" onclick={async () => { await api.smmDismiss(); await app.reload(); }}>Not now</button>
				<button class="btn btn-primary" disabled={!!app.busy} onclick={importSmm}><Download size={14} />Import</button>
			</div>
		{/if}
		{#if notes?.length}
			<div class="card selectable mb-4 p-4 text-sm">
				<div class="mb-1 font-medium">Import notes</div>
				<ul class="list-disc pl-5 text-dim">{#each notes as n}<li>{n}</li>{/each}</ul>
			</div>
		{/if}

		<div class="flex flex-col gap-2">
			{#each profiles as p (p.name)}
				{@const installs = usedBy(p)}
				<div class="card flex items-center gap-3 p-4">
					<div class="min-w-0 flex-1">
						<div class="flex items-center gap-2">
							<span class="truncate font-medium">{p.name}</span>
							{#if app.profile?.name === p.name}<span class="chip bg-accent/20 text-accent">showing</span>{/if}
						</div>
						<div class="text-xs text-dim">
							{Object.keys(p.mods).length} {Object.keys(p.mods).length === 1 ? 'mod' : 'mods'} chosen · {Object.keys(p.lock.mods).length} installed with dependencies
							· {installs.length ? `used by ${installs.join(', ')}` : 'not used by any install'}
						</div>
					</div>
					<button class="btn btn-ghost btn-icon" title="Export as .smmprofile" onclick={() => exportProfile(p)}><Upload size={14} /></button>
					<button class="btn btn-ghost btn-icon" title="Duplicate" onclick={() => ask('copy', p.name)}><Copy size={14} /></button>
					<button class="btn btn-ghost btn-icon" title="Rename" onclick={() => ask('rename', p.name)}><Pencil size={14} /></button>
					<button class="btn btn-ghost btn-icon" title={installs.length ? 'In use by an install' : 'Delete'} disabled={installs.length > 0 || profiles.length <= 1} onclick={() => (confirmDelete = p.name)}>
						<Trash2 size={14} />
					</button>
				</div>
			{/each}
		</div>
		{#if smm && app.snapshot?.settings.smm_import_done}
			<button class="mt-4 cursor-pointer text-xs text-dim hover:text-ink" disabled={!!app.busy} onclick={importSmm}>Import from Satisfactory Mod Manager again</button>
		{/if}
	</div>
</div>

{#if dialog}
	<Modal title={dialog.mode === 'rename' ? 'Rename profile' : dialog.mode === 'copy' ? `Duplicate ${dialog.target}` : 'New profile'} onclose={() => (dialog = null)} width="max-w-md">
		<label>
			<span class="label">Name</span>
			<!-- svelte-ignore a11y_autofocus -->
			<input class="input w-full" bind:value={name} autofocus onkeydown={(e) => e.key === 'Enter' && name.trim() && submit()} />
		</label>
		{#snippet footer()}
			<button class="btn" onclick={() => (dialog = null)}>Cancel</button>
			<button class="btn btn-primary" disabled={!name.trim()} onclick={submit}>Save</button>
		{/snippet}
	</Modal>
{/if}

{#if confirmDelete}
	<Modal title="Delete profile" onclose={() => (confirmDelete = null)} width="max-w-md">
		<p>Delete “{confirmDelete}” and its list of mods? This cannot be undone.</p>
		{#snippet footer()}
			<button class="btn" onclick={() => (confirmDelete = null)}>Cancel</button>
			<button class="btn btn-danger" onclick={() => remove(confirmDelete!)}>Delete</button>
		{/snippet}
	</Modal>
{/if}
