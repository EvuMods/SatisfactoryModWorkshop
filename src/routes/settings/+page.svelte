<script lang="ts">
	import { api } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { ago, bytes } from '#lib/format.ts';
	import { openPath } from '#lib/native.ts';
	import { ClipboardCopy, FolderOpen, RefreshCw, Trash2 } from '@lucide/svelte';
	import { onMount } from 'svelte';

	let logDir = $state('');
	let storage = $state<[number, number] | null>(null);

	async function load() {
		logDir = await api.logDir();
		storage = await api.storage();
	}
	onMount(load);

	async function openLogs() {
		try {
			await openPath(logDir);
		} catch (e) {
			app.toast('error', 'The log folder could not be opened', `${logDir}\n${e}`);
		}
	}

	async function copyDebug() {
		const text = await api.debugInfo();
		await navigator.clipboard.writeText(text);
		app.toast('ok', 'Debug info copied');
	}

	async function clean() {
		const freed = await app.run('Cleaning up', () => api.storageClean());
		if (freed !== undefined) app.toast('ok', `Freed ${bytes(freed) === '—' ? 'nothing' : bytes(freed)}`);
		await load();
	}

	async function setConcurrency(v: number) {
		await api.setConcurrency(v);
		await app.reload();
	}
</script>

<div class="h-full overflow-y-auto p-5">
	<div class="mx-auto flex max-w-3xl flex-col gap-4">
		<h1 class="text-base font-semibold">Settings</h1>

		<section class="card p-4">
			<h2 class="mb-1 font-medium">Logs</h2>
			<p class="mb-3 text-xs text-dim">Every install, update, deploy and error is written to a daily log file; a week of logs is kept.</p>
			<div class="selectable mb-3 truncate font-mono text-xs text-dim">{logDir}</div>
			<div class="flex gap-2">
				<button class="btn" onclick={openLogs}><FolderOpen size={14} />Open log folder</button>
				<button class="btn" onclick={copyDebug}><ClipboardCopy size={14} />Copy debug info</button>
			</div>
		</section>

		<section class="card p-4">
			<h2 class="mb-1 font-medium">Storage</h2>
			<p class="mb-3 text-xs text-dim">
				Downloaded archives: {storage ? bytes(storage[0]) : '…'} · Unpacked mod store: {storage ? bytes(storage[1]) : '…'}
			</p>
			<button class="btn" disabled={!!app.busy} onclick={clean} title="Deletes downloaded archives and unpacked mods no profile uses any more">
				<Trash2 size={14} />Clean up unused files
			</button>
		</section>

		<section class="card p-4">
			<h2 class="mb-1 font-medium">Downloads and uploads</h2>
			<label class="flex items-center gap-3 text-sm">
				<span class="text-dim">At the same time</span>
				<select class="input" value={app.snapshot?.settings.concurrency ?? 4} onchange={(e) => setConcurrency(Number(e.currentTarget.value))}>
					{#each [1, 2, 3, 4, 6, 8] as n}<option value={n}>{n}</option>{/each}
				</select>
			</label>
		</section>

		<section class="card p-4">
			<h2 class="mb-1 font-medium">Mod catalogue</h2>
			<p class="mb-3 text-xs text-dim">
				{app.index.mods.length} mods from ficsit.app{app.index.fetched_at ? `, loaded ${ago(new Date(app.index.fetched_at * 1000).toISOString())}` : ''}.
			</p>
			<button class="btn" onclick={() => app.refreshIndex(true)}><RefreshCw size={14} />Reload now</button>
		</section>
	</div>
</div>
