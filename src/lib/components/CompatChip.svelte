<script lang="ts">
	import type { Compat } from '#lib/compat.ts';
	let { value }: { value: Compat } = $props();
	const style = {
		ok: 'bg-ok/15 text-ok',
		warn: 'bg-warn/15 text-warn',
		bad: 'bg-bad/15 text-bad',
		unknown: 'bg-line/60 text-dim'
	};
</script>

<span class="chip {style[value.level]}" title={value.detail}>{value.label}</span>
