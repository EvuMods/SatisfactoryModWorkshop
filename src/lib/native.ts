import { inApp } from './api.ts';

/** File dialogs and "open in system" helpers. In a browser (dev bridge) they fall back to prompts. */

export async function pickFile(title: string, extensions?: string[]): Promise<string | null> {
	if (!inApp) return window.prompt(`${title} (path)`);
	const { open } = await import('@tauri-apps/plugin-dialog');
	const r = await open({ title, multiple: false, filters: extensions ? [{ name: title, extensions }] : undefined });
	return typeof r === 'string' ? r : null;
}

export async function pickFolder(title: string): Promise<string | null> {
	if (!inApp) return window.prompt(`${title} (path)`);
	const { open } = await import('@tauri-apps/plugin-dialog');
	const r = await open({ title, directory: true });
	return typeof r === 'string' ? r : null;
}

export async function pickSave(title: string, defaultPath: string, extensions: string[]): Promise<string | null> {
	if (!inApp) return window.prompt(`${title} (path)`, defaultPath);
	const { save } = await import('@tauri-apps/plugin-dialog');
	return save({ title, defaultPath, filters: [{ name: title, extensions }] });
}

export async function openUrl(url: string) {
	if (!inApp) {
		window.open(url, '_blank', 'noopener');
		return;
	}
	const { openUrl } = await import('@tauri-apps/plugin-opener');
	await openUrl(url);
}

export async function openPath(path: string) {
	if (!inApp) throw new Error(`Open ${path} in your file manager.`);
	const { openPath } = await import('@tauri-apps/plugin-opener');
	await openPath(path);
}
