<script lang="ts">
	import { Package } from '@lucide/svelte';
	let { src, size = 40 }: { src: string | null | undefined; size?: number } = $props();
	let failed = $state(false);
	$effect(() => {
		void src;
		failed = false;
	});
</script>

{#if src && !failed}
	<img {src} alt="" loading="lazy" class="shrink-0 rounded-md bg-raised object-cover" style="width:{size}px;height:{size}px" onerror={() => (failed = true)} />
{:else}
	<div class="flex shrink-0 items-center justify-center rounded-md bg-raised text-faint" style="width:{size}px;height:{size}px">
		<Package size={size * 0.5} />
	</div>
{/if}
