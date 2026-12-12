<script lang="ts">
	import type { Mod } from '#lib/api.ts';
	import { app } from '#lib/app.svelte.ts';
	import { compat } from '#lib/compat.ts';
	import { Star } from '@lucide/svelte';
	import type { Snippet } from 'svelte';
	import CompatChip from './CompatChip.svelte';
	import ModLogo from './ModLogo.svelte';

	let {
		reference,
		mod,
		subtitle,
		dimmed = false,
		lead,
		meta,
		actions
	}: {
		reference: string;
		mod: Mod | undefined;
		subtitle?: string;
		dimmed?: boolean;
		lead?: Snippet;
		meta?: Snippet;
		actions?: Snippet;
	} = $props();

	const selected = $derived(app.detail === reference);
	const favourite = $derived(app.snapshot?.settings.favourites.includes(reference) ?? false);
</script>

<div
	class="group flex h-full cursor-pointer items-center gap-3 border-b border-line/60 px-4 {selected ? 'bg-raised' : 'hover:bg-panel'}"
	role="button"
	tabindex="0"
	onclick={() => (app.detail = selected ? null : reference)}
	onkeydown={(e) => {
		if (e.key === 'Enter') app.detail = selected ? null : reference;
	}}
>
	{#if lead}{@render lead()}{/if}
	<div class={dimmed ? 'opacity-50' : ''}><ModLogo src={mod?.logo} size={40} /></div>
	<div class="min-w-0 flex-1 {dimmed ? 'opacity-60' : ''}">
		<div class="flex items-center gap-2">
			<span class="truncate font-medium">{mod?.name ?? reference}</span>
			{#if meta}{@render meta()}{/if}
		</div>
		<div class="truncate text-xs text-dim">{subtitle ?? mod?.short_description ?? ''}</div>
	</div>
	<button
		class="btn btn-ghost btn-icon {favourite ? '' : 'text-faint hover:text-ink'}"
		onclick={(e) => {
			e.stopPropagation();
			app.toggleFavourite(reference);
		}}
		onkeydown={(e) => e.stopPropagation()}
		title={favourite ? 'Remove from favourites' : 'Add to favourites'}
		aria-label={favourite ? 'Remove from favourites' : 'Add to favourites'}
		aria-pressed={favourite}
	>
		<Star size={15} class={favourite ? 'fill-accent text-accent' : ''} />
	</button>
	<CompatChip value={compat(mod, app.install?.info)} />
	{#if actions}
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<div class="flex items-center gap-1.5" onclick={(e) => e.stopPropagation()}>{@render actions()}</div>
	{/if}
</div>
