<script lang="ts">
	import { X } from '@lucide/svelte';
	import type { Snippet } from 'svelte';

	let {
		title,
		onclose,
		width = 'max-w-2xl',
		children,
		footer
	}: { title: string; onclose: () => void; width?: string; children: Snippet; footer?: Snippet } = $props();

	function key(e: KeyboardEvent) {
		if (e.key === 'Escape') onclose();
	}
</script>

<svelte:window onkeydown={key} />

<div class="fixed inset-0 z-40 flex items-center justify-center bg-black/60 p-6" role="presentation">
	<div class="card flex max-h-full w-full {width} flex-col shadow-2xl" role="dialog" aria-modal="true" aria-label={title}>
		<div class="flex items-center justify-between border-b border-line px-5 py-3">
			<h2 class="text-base font-semibold">{title}</h2>
			<button class="btn btn-ghost btn-icon" onclick={onclose} aria-label="Close"><X size={16} /></button>
		</div>
		<div class="min-h-0 flex-1 overflow-y-auto px-5 py-4">{@render children()}</div>
		{#if footer}
			<div class="flex items-center justify-end gap-2 border-t border-line px-5 py-3">{@render footer()}</div>
		{/if}
	</div>
</div>
