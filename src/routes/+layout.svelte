<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';
	import { api, type Announcement } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { TARGET_LABEL } from '#lib/format.ts';
	import DeployDialog from '#lib/components/DeployDialog.svelte';
	import ModDetails from '#lib/components/ModDetails.svelte';
	import Toasts from '#lib/components/Toasts.svelte';
	import Toggle from '#lib/components/Toggle.svelte';
	import UpdateDialog from '#lib/components/UpdateDialog.svelte';
	import { Boxes, CloudUpload, HardDrive, Layers, Play, Search, Settings, TriangleAlert } from '@lucide/svelte';
	import { onMount } from 'svelte';

	let { children } = $props();
	let announcements = $state<Announcement[]>([]);

	onMount(() => {
		app.init();
		api.announcements().then((a) => (announcements = a)).catch(() => {});
		window.addEventListener('error', (e) => api.log('error', `${e.message} (${e.filename}:${e.lineno})`));
		window.addEventListener('unhandledrejection', (e) => api.log('error', `unhandled: ${String(e.reason)}`));
	});

	const nav = [
		{ href: '/', label: 'Installed', icon: Boxes },
		{ href: '/browse', label: 'Browse', icon: Search },
		{ href: '/profiles', label: 'Profiles', icon: Layers },
		{ href: '/installs', label: 'Installs', icon: HardDrive },
		{ href: '/settings', label: 'Settings', icon: Settings }
	];

	const install = $derived(app.install);
	const isClient = $derived(install?.location.kind === 'local' && install.info?.target === 'Windows');
	const canLaunch = $derived(
		!!install &&
			install.location.kind === 'local' &&
			(!!install.launch_command || (isClient && !!install.launcher && install.launcher !== 'manual'))
	);

	const PHASE: Record<string, string> = {
		resolve: 'Working out versions',
		download: 'Downloading',
		extract: 'Unpacking',
		link: 'Installing',
		upload: 'Uploading',
		remove: 'Removing',
		command: 'Running server command'
	};
	const progressText = $derived.by(() => {
		// Progress only means something while an action runs; late events are ignored.
		const p = app.busy ? app.progress : null;
		if (!p) return app.busy ?? '';
		const item = p.item ? ` ${app.modMap.get(p.item)?.name ?? p.item}` : '';
		return `${PHASE[p.phase] ?? p.phase}${item}`;
	});
	const fraction = $derived(
		app.busy && app.progress && app.progress.total > 1 ? app.progress.current / app.progress.total : null
	);

	async function selectInstall(id: string) {
		await api.installSelect(id);
		await app.reload();
		app.checkUpdates();
	}

	async function setProfile(name: string) {
		if (!install) {
			app.looseProfile = name;
			return;
		}
		app.report(await app.run(`Switching to ${name}`, () => api.installSetProfile(install.id, name)));
		app.checkUpdates();
	}

	async function setVanilla(off: boolean) {
		if (!install) return;
		await app.run(off ? 'Switching mods off' : 'Switching mods on', () => api.installSetVanilla(install.id, off));
	}

	async function launch() {
		if (!install) return;
		const ok = await app.run('Starting the game', async () => {
			await api.launch(install.id);
			return true;
		});
		if (ok) app.toast('ok', 'Game is starting');
	}

</script>

{#if app.loadError}
	<div class="flex h-screen items-center justify-center p-10">
		<div class="card selectable max-w-xl p-6">
			<h1 class="mb-2 text-lg font-semibold text-bad">The app could not start</h1>
			<p class="text-sm whitespace-pre-wrap text-dim">{app.loadError}</p>
		</div>
	</div>
{:else}
	<div class="flex h-screen">
		<nav class="flex w-[188px] shrink-0 flex-col border-r border-line bg-panel">
			<div class="flex items-center gap-2.5 px-4 py-4">
				<img src="/icon.png" alt="" class="h-7 w-7 rounded-md" />
				<div class="leading-tight">
					<div class="text-sm font-semibold">Mod Workshop</div>
					<div class="text-[11px] text-faint">Satisfactory</div>
				</div>
			</div>
			<div class="flex flex-col gap-0.5 px-2">
				{#each nav as n}
					{@const active = page.url.pathname === n.href}
					<a
						href={n.href}
						class="flex items-center gap-2.5 rounded-md px-2.5 py-2 text-sm {active ? 'bg-raised font-medium text-ink' : 'text-dim hover:bg-hover hover:text-ink'}"
					>
						<n.icon size={16} class={active ? 'text-accent' : ''} />
						<span class="flex-1">{n.label}</span>
						{#if n.href === '/' && app.pendingUpdates.length}
							<span class="chip bg-accent text-accent-ink">{app.pendingUpdates.length}</span>
						{/if}
					</a>
				{/each}
			</div>
			<div class="mt-auto p-3 text-[11px] text-faint">
				{app.index.mods.length ? `${app.index.mods.length} mods in catalogue` : 'Loading catalogue…'}
			</div>
		</nav>

		<div class="flex min-w-0 flex-1 flex-col">
			<header class="flex h-[52px] shrink-0 items-center gap-3 border-b border-line bg-panel px-4">
				{#if app.snapshot?.installs.length}
					<select class="input max-w-[230px]" value={install?.id} onchange={(e) => selectInstall(e.currentTarget.value)} aria-label="Install">
						{#each app.snapshot.installs as i}
							<option value={i.id}>{i.name}{i.location.kind === 'sftp' ? ' (server)' : ''}</option>
						{/each}
					</select>
				{:else}
					<a class="btn" href="/installs"><HardDrive size={14} />Add a game install</a>
				{/if}
				<span class="text-xs text-faint">uses</span>
				<select class="input max-w-[200px]" value={app.profile?.name} onchange={(e) => setProfile(e.currentTarget.value)} disabled={!!app.busy} aria-label="Profile">
					{#each app.snapshot?.profiles ?? [] as p}
						<option value={p.name}>{p.name}</option>
					{/each}
				</select>
				{#if install?.info}
					<span class="hidden text-xs text-dim xl:inline" title="Platform and game version of this install">
						{TARGET_LABEL[install.info.target]} · CL {install.info.changelist}{install.info.branch === 'experimental' ? ' · experimental' : ''}
					</span>
				{/if}
				<div class="flex-1"></div>
				{#if install}
					<div class="flex items-center gap-2 text-xs text-dim" title="Switch all mods off for this install without changing the profile">
						Mods
						<Toggle checked={!install.vanilla} onchange={(on) => setVanilla(!on)} disabled={!!app.busy} label="Mods on or off for this install" />
					</div>
					{#if !install.in_sync}
						{#if install.location.kind === 'sftp'}
							<button class="btn btn-primary" disabled={!!app.busy} onclick={() => (app.deploying = install.id)}>
								<CloudUpload size={14} />Deploy changes
							</button>
						{:else}
							<button class="btn" disabled={!!app.busy} onclick={() => (app.deploying = install.id)} title="This install does not match the profile yet">
								<TriangleAlert size={14} class="text-warn" />Apply changes
							</button>
						{/if}
					{/if}
					{#if canLaunch}
						<button class="btn btn-primary" disabled={!!app.busy} onclick={launch}><Play size={14} />Launch</button>
					{/if}
				{/if}
			</header>

			<div class="h-[3px] shrink-0 bg-bg">
				{#if app.busy}
					<div
						class="h-full bg-accent transition-[width] duration-200 {fraction === null ? 'animate-pulse' : ''}"
						style="width: {fraction === null ? 100 : Math.max(3, fraction * 100)}%"
					></div>
				{/if}
			</div>

			{#each announcements as a (a.id)}
				<div class="selectable border-b border-line px-4 py-1.5 text-xs {a.importance === 'Alert' || a.importance === 'Warning' ? 'bg-warn/10 text-warn' : 'bg-info/10 text-info'}">
					{a.message}
				</div>
			{/each}

			<div class="flex min-h-0 flex-1">
				<main class="min-w-0 flex-1 overflow-hidden">{@render children()}</main>
				{#if app.detail}
					<ModDetails reference={app.detail} />
				{/if}
			</div>

			<footer class="flex h-6 shrink-0 items-center gap-3 border-t border-line bg-panel px-4 text-[11px] text-dim" aria-live="polite">
				<span class="truncate">{progressText || 'Ready'}</span>
			</footer>
		</div>
	</div>

	{#if app.updatesOpen}<UpdateDialog />{/if}
	{#if app.deploying}<DeployDialog id={app.deploying} />{/if}
{/if}
<Toasts />
