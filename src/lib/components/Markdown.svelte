<script lang="ts">
	import DOMPurify from 'dompurify';
	import { marked } from 'marked';
	import { openUrl } from '#lib/native.ts';

	let { source }: { source: string } = $props();

	const html = $derived(
		DOMPurify.sanitize(marked.parse(source ?? '', { async: false, gfm: true, breaks: true }) as string, {
			FORBID_TAGS: ['style', 'form', 'input', 'iframe', 'script'],
			FORBID_ATTR: ['style', 'onerror', 'onclick']
		})
	);

	// Links leave the app: open them in the system browser instead of navigating the window.
	function click(e: MouseEvent) {
		const a = (e.target as HTMLElement).closest('a');
		if (!a) return;
		e.preventDefault();
		const href = a.getAttribute('href') ?? '';
		if (/^https?:\/\//i.test(href)) openUrl(href);
	}
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="prose selectable" onclick={click}>{@html html}</div>
