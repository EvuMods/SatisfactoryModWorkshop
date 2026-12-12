<script lang="ts" generics="T">
	import type { Snippet } from 'svelte';

	let { items, rowHeight, row }: { items: T[]; rowHeight: number; row: Snippet<[T, number]> } = $props();

	let viewport = $state<HTMLDivElement>();
	let scrollTop = $state(0);
	let height = $state(600);

	const first = $derived(Math.max(0, Math.floor(scrollTop / rowHeight) - 4));
	const last = $derived(Math.min(items.length, Math.ceil((scrollTop + height) / rowHeight) + 4));
	const visible = $derived(items.slice(first, last));

	// A new list (search, sort) starts at the top.
	$effect(() => {
		void items;
		if (viewport) viewport.scrollTop = 0;
	});
</script>

<div
	bind:this={viewport}
	bind:clientHeight={height}
	class="h-full overflow-y-auto"
	onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
>
	<div style="height: {items.length * rowHeight}px; position: relative;">
		<div style="position: absolute; top: {first * rowHeight}px; left: 0; right: 0;">
			{#each visible as item, i (first + i)}
				<div style="height: {rowHeight}px;">{@render row(item, first + i)}</div>
			{/each}
		</div>
	</div>
</div>
