<script lang="ts">
	import { app } from '#lib/app.svelte.ts';
	import { api } from '#lib/api.ts';
	import { openPath } from '#lib/native.ts';
	import { CircleAlert, CircleCheck, Info, X } from '@lucide/svelte';

	async function showLog() {
		try {
			await openPath(await api.logDir());
		} catch (e) {
			app.toast('info', 'Log folder', await api.logDir());
		}
	}
</script>

<div class="pointer-events-none fixed right-4 bottom-4 z-50 flex w-[420px] flex-col gap-2">
	{#each app.toasts as t (t.id)}
		<div
			class="card pointer-events-auto flex gap-3 p-3 shadow-xl {t.kind === 'error' ? 'border-bad/50' : ''}"
			role={t.kind === 'error' ? 'alert' : 'status'}
		>
			<div class="pt-0.5">
				{#if t.kind === 'error'}<CircleAlert size={16} class="text-bad" />
				{:else if t.kind === 'ok'}<CircleCheck size={16} class="text-ok" />
				{:else}<Info size={16} class="text-info" />{/if}
			</div>
			<div class="min-w-0 flex-1">
				<div class="font-medium">{t.text}</div>
				{#if t.detail}
					<div class="selectable mt-1 max-h-40 overflow-y-auto text-xs whitespace-pre-wrap text-dim">{t.detail}</div>
				{/if}
				{#if t.kind === 'error'}
					<button class="mt-1.5 cursor-pointer text-xs text-accent hover:underline" onclick={showLog}>Show log folder</button>
				{/if}
			</div>
			<button class="btn btn-ghost btn-icon h-6 w-6" onclick={() => app.dismiss(t.id)} aria-label="Dismiss"><X size={14} /></button>
		</div>
	{/each}
</div>
