<script lang="ts">
	import { api, type Discovered, type Install, type LinkMode } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { TARGET_LABEL } from '#lib/format.ts';
	import Modal from '#lib/components/Modal.svelte';
	import ServerDialog from '#lib/components/ServerDialog.svelte';
	import { pickFolder } from '#lib/native.ts';
	import { CircleCheck, CloudUpload, FolderPlus, HardDrive, Pencil, RefreshCw, Server, ShieldAlert, Trash2, TriangleAlert } from '@lucide/svelte';
	import { onMount } from 'svelte';

	let found = $state<Discovered[]>([]);
	let serverDialog = $state<{ existing: Install | null } | null>(null);
	let editing = $state<Install | null>(null);
	let removing = $state<Install | null>(null);
	let editName = $state('');
	let editLink = $state<LinkMode>('auto');
	let editLaunch = $state('');

	async function scan() {
		found = await api.discover();
	}
	onMount(scan);

	const installs = $derived(app.snapshot?.installs ?? []);
	const profiles = $derived(app.snapshot?.profiles ?? []);
	const fresh = $derived(found.filter((f) => !f.added));

	const LAUNCHER: Record<string, string> = {
		steam: 'Steam',
		steamflatpak: 'Steam (Flatpak)',
		steamsnap: 'Steam (Snap)',
		manual: 'Added by path'
	};

	async function addPath(path: string) {
		const id = await app.run('Adding install', () => api.installAddLocal(path));
		if (id) {
			app.toast('ok', 'Install added');
			await scan();
			app.checkUpdates();
		}
	}

	async function addFolder() {
		const path = await pickFolder('Satisfactory folder');
		if (path) await addPath(path);
	}

	function edit(i: Install) {
		if (i.location.kind === 'sftp') {
			serverDialog = { existing: i };
			return;
		}
		editing = i;
		editName = i.name;
		editLink = i.link_mode;
		editLaunch = i.launch_command ?? '';
	}

	async function saveEdit() {
		const i = editing;
		if (!i) return;
		editing = null;
		await app.run(`Saving ${i.name}`, () =>
			api.installUpdate(i.id, {
				name: editName,
				launch_command: editLaunch,
				...(editLink !== i.link_mode ? { link_mode: editLink } : {})
			})
		);
	}

	async function remove(i: Install) {
		removing = null;
		await app.run(`Removing ${i.name}`, () => api.installRemove(i.id));
		await scan();
	}

	async function setProfile(i: Install, profile: string) {
		app.report(await app.run(`Switching ${i.name} to ${profile}`, () => api.installSetProfile(i.id, profile)));
	}

	async function refresh(i: Install) {
		const info = await app.run(`Checking ${i.name}`, () => api.installRefresh(i.id));
		if (info) app.toast('ok', `${i.name}: game version ${info.changelist}`);
	}

</script>

<div class="h-full overflow-y-auto p-5">
	<div class="mx-auto max-w-4xl">
		<div class="mb-4 flex items-center gap-2">
			<div class="mr-auto">
				<h1 class="text-base font-semibold">Installs</h1>
				<p class="text-xs text-dim">Game installs on this computer and dedicated servers reached over SFTP.</p>
			</div>
			<button class="btn" onclick={addFolder}><FolderPlus size={14} />Add folder…</button>
			<button class="btn btn-primary" onclick={() => (serverDialog = { existing: null })}><Server size={14} />Add server…</button>
		</div>

		{#if fresh.length}
			<div class="card mb-4 border-accent/40 p-4">
				<div class="mb-2 text-sm font-medium">Found on this computer</div>
				{#each fresh as f (f.path)}
					<div class="flex items-center gap-3 py-1.5">
						<HardDrive size={16} class="text-faint" />
						<div class="min-w-0 flex-1">
							<div class="selectable truncate text-sm">{f.path}</div>
							<div class="text-xs text-dim">
								{TARGET_LABEL[f.info.target]} · {LAUNCHER[f.launcher] ?? f.launcher} · {f.info.branch ?? ''} · game version {f.info.changelist}
							</div>
						</div>
						<button class="btn" disabled={!!app.busy} onclick={() => addPath(f.path)}>Add</button>
					</div>
				{/each}
			</div>
		{/if}

		{#if installs.length === 0}
			<div class="card p-8 text-center text-dim">
				No installs yet. {fresh.length ? 'Add one of the installs found above.' : 'Add your Satisfactory folder or a server.'}
			</div>
		{/if}

		<div class="flex flex-col gap-2">
			{#each installs as i (i.id)}
				{@const needsKey = i.location.kind === 'sftp' && !i.location.host_key}
				<div class="card p-4">
					<div class="flex items-start gap-3">
						<div class="pt-0.5">{#if i.location.kind === 'sftp'}<Server size={18} class="text-faint" />{:else}<HardDrive size={18} class="text-faint" />{/if}</div>
						<div class="min-w-0 flex-1">
							<div class="flex items-center gap-2">
								<span class="truncate font-medium">{i.name}</span>
								{#if app.install?.id === i.id}<span class="chip bg-accent/20 text-accent">selected</span>{/if}
								{#if i.vanilla}<span class="chip bg-line/60 text-dim">mods off</span>{/if}
							</div>
							<div class="selectable truncate text-xs text-dim">{i.label}</div>
							<div class="mt-1 text-xs text-dim">
								{#if i.info}
									{TARGET_LABEL[i.info.target]} · game version {i.info.changelist}{i.info.branch ? ` · ${i.info.branch}` : ''}
								{:else}
									Not checked yet
								{/if}
								{#if i.location.kind === 'local'}
									· {LAUNCHER[i.launcher ?? 'manual']} · links: {i.link_mode}
								{:else if i.shell.enabled}
									· shell unpacking on
								{/if}
							</div>
						</div>
						<div class="flex items-center gap-1.5">
							<select class="input max-w-44" value={i.profile} disabled={!!app.busy} onchange={(e) => setProfile(i, e.currentTarget.value)} aria-label="Profile for {i.name}">
								{#each profiles as p}<option value={p.name}>{p.name}</option>{/each}
							</select>
							<button class="btn btn-ghost btn-icon" title="Re-read game version" disabled={!!app.busy || needsKey} onclick={() => refresh(i)}><RefreshCw size={14} /></button>
							<button class="btn btn-ghost btn-icon" title="Edit" onclick={() => edit(i)}><Pencil size={14} /></button>
							<button class="btn btn-ghost btn-icon" title="Remove from this app" onclick={() => (removing = i)}><Trash2 size={14} /></button>
						</div>
					</div>
					<div class="mt-3 flex items-center gap-2 border-t border-line pt-3 text-xs">
						{#if needsKey}
							<ShieldAlert size={14} class="text-warn" />
							<span class="flex-1 text-warn">The host key has not been verified yet.</span>
							<button class="btn h-7" onclick={() => edit(i)}>Verify…</button>
						{:else if i.in_sync}
							<CircleCheck size={14} class="text-ok" />
							<span class="flex-1 text-dim">Matches profile {i.profile}.</span>
							{#if i.location.kind === 'sftp'}<button class="btn btn-ghost h-7" onclick={() => (app.deploying = i.id)}>Compare with server</button>{/if}
						{:else}
							<TriangleAlert size={14} class="text-warn" />
							<span class="flex-1 text-dim">{i.location.kind === 'sftp' ? 'Changes have not been deployed to this server.' : 'Does not match the profile yet.'}</span>
							<button class="btn btn-primary h-7" disabled={!!app.busy} onclick={() => (app.deploying = i.id)}>
								{#if i.location.kind === 'sftp'}<CloudUpload size={13} />Deploy…{:else}Apply…{/if}
							</button>
						{/if}
					</div>
				</div>
			{/each}
		</div>
	</div>
</div>

{#if serverDialog}
	<ServerDialog existing={serverDialog.existing} onclose={() => (serverDialog = null)} />
{/if}

{#if editing}
	<Modal title="Edit {editing.name}" onclose={() => (editing = null)} width="max-w-lg">
		<div class="flex flex-col gap-3">
			<label><span class="label">Name</span><input class="input w-full" bind:value={editName} /></label>
			<label>
				<span class="label">How mods are placed in the game folder</span>
				<select class="input w-full" bind:value={editLink}>
					<option value="auto">Automatic (links, or copies for sandboxed Steam)</option>
					<option value="symlink">Link to the app's mod store</option>
					<option value="hardlink">Hard links (same disk only)</option>
					<option value="copy">Copy files</option>
				</select>
				<span class="mt-1 block text-xs text-faint">Links make enabling, disabling and switching profiles instant. Choose “Copy” if the game does not load linked mods.</span>
			</label>
			<label>
				<span class="label">Launch command (optional)</span>
				<input class="input w-full font-mono" bind:value={editLaunch} placeholder="Leave empty to start through Steam" spellcheck="false" />
			</label>
		</div>
		{#snippet footer()}
			<button class="btn" onclick={() => (editing = null)}>Cancel</button>
			<button class="btn btn-primary" onclick={saveEdit}>Save</button>
		{/snippet}
	</Modal>
{/if}

{#if removing}
	<Modal title="Remove install" onclose={() => (removing = null)} width="max-w-md">
		<p>Remove “{removing.name}” from this app? Mods already in the game folder{removing.location.kind === 'sftp' ? ' on the server' : ''} stay where they are{removing.location.kind === 'sftp' ? ', and the stored password is deleted' : ''}.</p>
		{#snippet footer()}
			<button class="btn" onclick={() => (removing = null)}>Cancel</button>
			<button class="btn btn-danger" onclick={() => remove(removing!)}>Remove</button>
		{/snippet}
	</Modal>
{/if}
