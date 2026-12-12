<script lang="ts">
	import { api, type Auth, type Install, type RemoteDir, type ServerParams } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { pickFile } from '#lib/native.ts';
	import { CornerLeftUp, Folder, ShieldCheck } from '@lucide/svelte';
	import { untrack } from 'svelte';
	import Modal from './Modal.svelte';

	let { existing: current, onclose }: { existing: Install | null; onclose: () => void } = $props();

	// The dialog is created for one server and never re-targeted, so its fields start from a snapshot.
	const existing = untrack(() => current);
	const loc = existing?.location.kind === 'sftp' ? existing.location : null;

	let name = $state(existing?.name ?? '');
	let host = $state(loc?.host ?? '');
	let port = $state(loc?.port ?? 22);
	let user = $state(loc?.user ?? '');
	let authType = $state<Auth['type']>(loc?.auth.type ?? 'password');
	let keyPath = $state(loc?.auth.type === 'key' ? loc.auth.path : '');
	let secret = $state('');
	let hostKey = $state<string | null>(loc?.host_key ?? null);
	let offered = $state<string | null>(null);
	let root = $state(loc?.root ?? '');
	let shell = $state(existing?.shell.enabled ?? false);
	let postApply = $state(existing?.shell.post_apply ?? '');

	let working = $state<string | null>(null);
	let error = $state<string | null>(null);
	let listing = $state<RemoteDir | null>(null);

	const params = $derived<ServerParams>({
		host: host.trim(),
		port: Number(port) || 22,
		user: user.trim(),
		auth: authType === 'key' ? { type: 'key', path: keyPath } : { type: authType },
		secret: secret || null,
		host_key: hostKey
	});
	const ready = $derived(!!params.host && !!params.user && !!hostKey && (authType !== 'key' || !!keyPath));

	// A different host or port means a different key.
	let verifiedFor = $state(loc ? `${loc.host}:${loc.port}` : '');
	$effect(() => {
		if (`${host.trim()}:${port}` !== verifiedFor) {
			hostKey = null;
			offered = null;
			listing = null;
		}
	});

	async function step<T>(label: string, fn: () => Promise<T>): Promise<T | undefined> {
		working = label;
		error = null;
		try {
			return await fn();
		} catch (e) {
			error = String(e);
		} finally {
			working = null;
		}
	}

	async function verify() {
		const fp = await step('Contacting the server…', () => api.serverProbe(params.host, params.port));
		if (fp) offered = fp;
	}

	function trust() {
		hostKey = offered;
		verifiedFor = `${host.trim()}:${port}`;
	}

	async function browse(path: string) {
		const dir = await step('Listing folders…', () => api.serverList(params, existing?.id ?? null, path));
		if (dir) {
			listing = dir;
			root = dir.path;
		}
	}

	function parent(path: string) {
		const p = path.replace(/\/+$/, '').split('/').slice(0, -1).join('/');
		return p || '/';
	}

	async function chooseKey() {
		const f = await pickFile('Private key');
		if (f) keyPath = f;
	}

	async function save() {
		const id = await step('Checking the server…', () =>
			api.serverSave(existing?.id ?? null, name, params, root, { enabled: shell, post_apply: postApply.trim() || null })
		);
		if (id) {
			await app.reload();
			app.toast('ok', existing ? 'Server updated' : 'Server added');
			onclose();
		}
	}
</script>

<Modal title={existing ? `Edit ${existing.name}` : 'Add a server'} {onclose}>
	<div class="grid grid-cols-6 gap-3">
		<label class="col-span-6">
			<span class="label">Name</span>
			<input class="input w-full" bind:value={name} placeholder="e.g. Friends server" />
		</label>
		<label class="col-span-4">
			<span class="label">Host</span>
			<input class="input w-full" bind:value={host} placeholder="server.example.org" autocapitalize="off" spellcheck="false" />
		</label>
		<label class="col-span-2">
			<span class="label">SFTP port</span>
			<input class="input w-full" type="number" min="1" max="65535" bind:value={port} />
		</label>
		<label class="col-span-3">
			<span class="label">User</span>
			<input class="input w-full" bind:value={user} autocapitalize="off" spellcheck="false" />
		</label>
		<label class="col-span-3">
			<span class="label">Sign in with</span>
			<select class="input w-full" bind:value={authType}>
				<option value="password">Password</option>
				<option value="key">Private key file</option>
				<option value="agent">ssh-agent</option>
			</select>
		</label>
		{#if authType === 'key'}
			<div class="col-span-6">
				<span class="label">Private key</span>
				<div class="flex gap-2">
					<input class="input min-w-0 flex-1" bind:value={keyPath} placeholder="~/.ssh/id_ed25519" spellcheck="false" />
					<button class="btn" onclick={chooseKey}>Choose…</button>
				</div>
			</div>
		{/if}
		{#if authType !== 'agent'}
			<label class="col-span-6">
				<span class="label">{authType === 'password' ? 'Password' : 'Key passphrase (if it has one)'}</span>
				<input
					class="input w-full"
					type="password"
					bind:value={secret}
					placeholder={existing ? 'Leave empty to keep the stored one' : ''}
					autocomplete="off"
				/>
				<span class="mt-1 block text-xs text-faint">Stored in your system keyring, not in the app's files.</span>
			</label>
		{/if}

		<div class="col-span-6 rounded-md border border-line p-3">
			<div class="flex items-center gap-2">
				<ShieldCheck size={16} class={hostKey ? 'text-ok' : 'text-faint'} />
				<div class="min-w-0 flex-1">
					{#if hostKey}
						<div class="text-sm">Host key trusted</div>
						<div class="selectable truncate font-mono text-xs text-dim">{hostKey}</div>
					{:else if offered}
						<div class="text-sm">The server identifies itself with this key. Trust it?</div>
						<div class="selectable font-mono text-xs break-all text-accent">{offered}</div>
					{:else}
						<div class="text-sm text-dim">Verify the server's host key before signing in.</div>
					{/if}
				</div>
				{#if offered && !hostKey}
					<button class="btn btn-primary" onclick={trust}>Trust</button>
				{:else}
					<button class="btn" disabled={!params.host || !!working} onclick={verify}>{hostKey ? 'Check again' : 'Verify'}</button>
				{/if}
			</div>
		</div>

		<div class="col-span-6">
			<span class="label">Server folder (the one containing FactoryServer.sh / FactoryServer.exe)</span>
			<div class="flex gap-2">
				<input class="input min-w-0 flex-1" bind:value={root} placeholder="/" spellcheck="false" />
				<button class="btn" disabled={!ready || !!working} onclick={() => browse(root)}>Browse…</button>
			</div>
			{#if listing}
				<div class="mt-2 max-h-40 overflow-y-auto rounded-md border border-line bg-bg">
					<button class="flex w-full cursor-pointer items-center gap-2 px-3 py-1 text-left text-dim hover:bg-hover" onclick={() => browse(parent(listing!.path))}>
						<CornerLeftUp size={13} /> ..
					</button>
					{#each listing.dirs as d}
						<button
							class="flex w-full cursor-pointer items-center gap-2 px-3 py-1 text-left hover:bg-hover"
							onclick={() => browse(`${listing!.path.replace(/\/+$/, '')}/${d}`)}
						>
							<Folder size={13} class="text-faint" />{d}
						</button>
					{/each}
				</div>
				<div class="mt-1 text-xs {listing.is_server ? 'text-ok' : 'text-dim'}">
					{listing.is_server ? 'This folder contains a dedicated server.' : 'No server found in this folder yet.'}
				</div>
			{/if}
		</div>

		<div class="col-span-6 rounded-md border border-line p-3">
			<label class="flex cursor-pointer items-center gap-2">
				<input type="checkbox" class="accent-accent" bind:checked={shell} />
				<span>Use an SSH shell when the server has one</span>
			</label>
			<div class="mt-1 text-xs text-faint">
				Mods are then sent as one archive each and unpacked on the server, which is much faster. Hosts that only offer SFTP are detected and get plain file uploads.
			</div>
			{#if shell}
				<label class="mt-2 block">
					<span class="label">Command to run on the server after a deploy (optional)</span>
					<input class="input w-full font-mono" bind:value={postApply} placeholder="systemctl --user restart satisfactory" spellcheck="false" />
				</label>
			{/if}
		</div>
	</div>
	{#if error}
		<div class="selectable mt-3 rounded-md border border-bad/40 bg-bad/10 p-2.5 text-sm whitespace-pre-wrap text-bad">{error}</div>
	{/if}
	{#snippet footer()}
		{#if working}<span class="mr-auto text-xs text-dim">{working}</span>{/if}
		<button class="btn" onclick={onclose}>Cancel</button>
		<button class="btn btn-primary" disabled={!ready || !!working} onclick={save}>{existing ? 'Save' : 'Add server'}</button>
	{/snippet}
</Modal>
