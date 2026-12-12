<script lang="ts">
	let {
		checked,
		onchange,
		disabled = false,
		label
	}: { checked: boolean; onchange: (v: boolean) => void; disabled?: boolean; label: string } = $props();
</script>

<button
	role="switch"
	aria-checked={checked}
	aria-label={label}
	title={label}
	{disabled}
	class="relative h-[18px] w-8 shrink-0 cursor-pointer rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-50 {checked
		? 'bg-accent'
		: 'bg-line'}"
	onclick={(e) => {
		e.stopPropagation();
		onchange(!checked);
	}}
>
	<span
		class="absolute top-0.5 left-0.5 h-3.5 w-3.5 rounded-full bg-white transition-transform {checked ? 'translate-x-3.5' : ''}"
	></span>
</button>
