import { api, type Install, type Mod, type ModIndex, type Profile, type Progress, type Snapshot, type SyncReport, type UpdateItem } from './api';

export interface Toast {
	id: number;
	kind: 'info' | 'ok' | 'error';
	text: string;
	detail?: string;
}

class App {
	snapshot = $state<Snapshot | null>(null);
	index = $state<ModIndex>({ fetched_at: 0, mods: [] });
	progress = $state<Progress | null>(null);
	/** What is running right now, shown next to the progress bar; null when idle. */
	busy = $state<string | null>(null);
	toasts = $state<Toast[]>([]);
	/** Mod shown in the details panel. */
	detail = $state<string | null>(null);
	updates = $state<UpdateItem[] | null>(null);
	updatesOpen = $state(false);
	/** Install whose deploy dialog is open. */
	deploying = $state<string | null>(null);
	/** Profile looked at while no install exists yet. */
	looseProfile = $state<string | null>(null);
	loadError = $state<string | null>(null);

	modMap = $derived(new Map<string, Mod>(this.index.mods.map((m) => [m.mod_reference, m])));

	install = $derived.by<Install | null>(() => {
		const s = this.snapshot;
		if (!s) return null;
		return s.installs.find((i) => i.id === s.settings.selected_install) ?? s.installs[0] ?? null;
	});

	profile = $derived.by<Profile | null>(() => {
		const s = this.snapshot;
		if (!s) return null;
		const name = this.install?.profile ?? this.looseProfile;
		return s.profiles.find((p) => p.name === name) ?? s.profiles[0] ?? null;
	});

	pendingUpdates = $derived((this.updates ?? []).filter((u) => !u.ignored && u.from && u.to));

	private nextToast = 1;

	toast(kind: Toast['kind'], text: string, detail?: string) {
		const id = this.nextToast++;
		this.toasts.push({ id, kind, text, detail });
		if (kind !== 'error') setTimeout(() => this.dismiss(id), 4500);
	}

	dismiss(id: number) {
		this.toasts = this.toasts.filter((t) => t.id !== id);
	}

	async reload() {
		this.snapshot = await api.snapshot();
	}

	/** Runs an action with a busy label; failures become an error toast and are logged by the backend. */
	async run<T>(label: string, fn: () => Promise<T>): Promise<T | undefined> {
		if (this.busy) {
			this.toast('info', 'Still working on the previous change…');
			return undefined;
		}
		this.busy = label;
		try {
			return await fn();
		} catch (e) {
			this.toast('error', `${label} failed`, String(e));
			return undefined;
		} finally {
			this.busy = null;
			this.progress = null;
			await this.reload().catch(() => {});
		}
	}

	report(r: SyncReport | undefined) {
		if (!r) return;
		for (const [name, why] of r.failed) this.toast('error', `${name} could not be updated`, why);
	}

	async checkUpdates(quiet = true) {
		const p = this.profile;
		if (!p || Object.keys(p.mods).length === 0) {
			this.updates = [];
			return;
		}
		try {
			this.updates = await api.updatesCheck(p.name);
			if (!quiet && this.pendingUpdates.length === 0) this.toast('ok', 'Everything is up to date');
		} catch (e) {
			if (!quiet) this.toast('error', 'Checking for updates failed', String(e));
		}
	}

	async refreshIndex(force: boolean) {
		try {
			this.index = await api.refreshIndex(force);
		} catch (e) {
			this.toast('error', 'The mod catalogue could not be loaded', String(e));
		}
	}

	async init() {
		try {
			await api.onProgress((p) => {
				this.progress = p.phase === 'done' ? null : p;
			});
			await this.reload();
			this.index = await api.getIndex();
		} catch (e) {
			this.loadError = String(e);
			return;
		}
		this.refreshIndex(false).then(() => this.checkUpdates());
	}

	// ---- mod actions shared by several pages ----

	async installMod(reference: string, version: string | null = null) {
		const p = this.profile;
		if (!p) return;
		const name = this.modMap.get(reference)?.name ?? reference;
		const r = await this.run(`Installing ${name}`, () => api.modInstall(p.name, reference, version));
		this.report(r);
		if (r) this.checkUpdates();
	}

	async removeMod(reference: string) {
		const p = this.profile;
		if (!p) return;
		const name = this.modMap.get(reference)?.name ?? reference;
		this.report(await this.run(`Removing ${name}`, () => api.modRemove(p.name, reference)));
	}

	async setEnabled(references: string[], enabled: boolean) {
		const p = this.profile;
		if (!p) return;
		this.report(
			await this.run(enabled ? 'Enabling' : 'Disabling', () => api.modSetEnabled(p.name, references, enabled))
		);
	}

	async toggleFavourite(reference: string) {
		await api.favouriteToggle(reference);
		await this.reload();
	}
}

export const app = new App();

/** Mods that need `reference` (directly) according to the profile's lock. */
export function dependants(profile: Profile, reference: string): string[] {
	return Object.entries(profile.lock.mods)
		.filter(([, m]) => reference in (m.dependencies ?? {}))
		.map(([r]) => r);
}
