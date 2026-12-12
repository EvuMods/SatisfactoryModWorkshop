import { invoke } from '@tauri-apps/api/core';

/** True inside the desktop app; false when the UI runs in a browser against the dev bridge. */
export const inApp = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

async function call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
	if (inApp) return invoke<T>('rpc', { cmd, args });
	const res = await fetch('/__bridge/rpc', { method: 'POST', body: JSON.stringify({ cmd, args }) });
	const body = await res.json();
	if ('error' in body) throw body.error;
	return body.ok as T;
}

export type TargetName = 'Windows' | 'WindowsServer' | 'LinuxServer';
export type LinkMode = 'auto' | 'symlink' | 'hardlink' | 'copy';

export interface LockedMod {
	version: string;
	dependencies: Record<string, string>;
	targets: Record<string, { hash: string; link: string; size?: number }>;
}
export interface LockFile {
	mods: Record<string, LockedMod>;
	version: number;
}
export interface ProfileMod {
	version: string;
	enabled: boolean;
}
export interface Profile {
	name: string;
	mods: Record<string, ProfileMod>;
	lock: LockFile;
	resolved_for: number;
}
export type Auth = { type: 'password' } | { type: 'key'; path: string } | { type: 'agent' };
export type Location =
	| { kind: 'local'; path: string }
	| { kind: 'sftp'; host: string; port: number; user: string; auth: Auth; root: string; host_key: string | null };
export interface GameInfo {
	target: TargetName;
	changelist: number;
	branch: string | null;
}
export interface ShellOpts {
	enabled: boolean;
	post_apply: string | null;
}
export interface Install {
	id: string;
	name: string;
	location: Location;
	profile: string;
	vanilla: boolean;
	link_mode: LinkMode;
	launcher: 'steam' | 'steamflatpak' | 'steamsnap' | 'manual' | null;
	launch_command: string | null;
	shell: ShellOpts;
	info: GameInfo | null;
	label: string;
	in_sync: boolean;
}
export interface Settings {
	selected_install: string | null;
	favourites: string[];
	ignored_updates: Record<string, string>;
	concurrency: number;
	smm_import_done: boolean;
}
export interface Snapshot {
	profiles: Profile[];
	installs: Install[];
	settings: Settings;
}

export interface Dependency {
	mod_reference: string;
	condition: string;
	optional: boolean;
}
export interface Version {
	id: string;
	version: string;
	game_version: string;
	required_on_remote: boolean;
	created_at: string | null;
	size: number | null;
	changelog: string | null;
	stability: string | null;
	downloads: number | null;
	dependencies: Dependency[];
	targets: { targetName: string; size: number | null }[];
}
export interface CompatInfo {
	state: 'Works' | 'Damaged' | 'Broken';
	note: string | null;
}
export interface Mod {
	id: string;
	mod_reference: string;
	name: string;
	logo: string | null;
	short_description: string;
	hidden: boolean;
	popularity: number;
	hotness: number;
	views: number;
	downloads: number;
	last_version_date: string | null;
	created_at: string | null;
	tags: { id: string; name: string }[];
	authors: { role: string; user: { id: string; username: string } }[];
	compatibility: { EA: CompatInfo | null; EXP: CompatInfo | null } | null;
	versions: Version[];
}
export interface ModDetails {
	id: string;
	mod_reference: string;
	name: string;
	logo: string | null;
	source_url: string | null;
	full_description: string | null;
	created_at: string | null;
	versions: Version[];
}
export interface ModIndex {
	fetched_at: number;
	mods: Mod[];
}

export type Action = 'add' | 'update' | 'remove' | 'keep';
export interface PlanItem {
	reference: string;
	action: Action;
	from: string | null;
	to: string | null;
	size: number | null;
}
export interface Plan {
	items: PlanItem[];
	unmanaged: string[];
	skipped: string[];
}
export interface SyncReport {
	applied: string[];
	failed: [string, string][];
}
export interface UpdateItem {
	reference: string;
	from: string | null;
	to: string | null;
	direct: boolean;
	ignored: boolean;
}
export interface ChangelogEntry {
	version: string;
	date: string | null;
	changelog: string;
}
export interface Discovered {
	path: string;
	launcher: string;
	info: GameInfo;
	is_server: boolean;
	added: boolean;
}
export interface ServerParams {
	host: string;
	port: number;
	user: string;
	auth: Auth;
	secret: string | null;
	host_key: string | null;
}
export interface RemoteDir {
	path: string;
	dirs: string[];
	is_server: boolean;
}
export interface Announcement {
	id: string;
	message: string;
	importance: 'Alert' | 'Fix' | 'Info' | 'Warning';
}
export interface Progress {
	install: string | null;
	phase: string;
	item: string | null;
	current: number;
	total: number;
}

export const api = {
	snapshot: () => call<Snapshot>('snapshot'),
	getIndex: () => call<ModIndex>('get_index'),
	refreshIndex: (force: boolean) => call<ModIndex>('refresh_index', { force }),
	modDetails: (reference: string) => call<ModDetails>('mod_details', { reference }),
	changelogs: (reference: string, from: string | null, to: string) =>
		call<ChangelogEntry[]>('changelogs', { reference, from, to }),
	announcements: () => call<Announcement[]>('announcements'),

	profileCreate: (name: string, copyFrom: string | null) => call<void>('profile_create', { name, copy_from: copyFrom }),
	profileRename: (old: string, name: string) => call<void>('profile_rename', { old, new: name }),
	profileDelete: (name: string) => call<void>('profile_delete', { name }),
	profileExport: (name: string, path: string) => call<void>('profile_export', { name, path }),
	profileImport: (path: string) => call<string>('profile_import', { path }),

	modInstall: (profile: string, reference: string, version: string | null) =>
		call<SyncReport>('mod_install', { profile, reference, version }),
	modRemove: (profile: string, reference: string) => call<SyncReport>('mod_remove', { profile, reference }),
	modSetEnabled: (profile: string, references: string[], enabled: boolean) =>
		call<SyncReport>('mod_set_enabled', { profile, references, enabled }),
	modSetConstraint: (profile: string, reference: string, constraint: string) =>
		call<SyncReport>('mod_set_constraint', { profile, reference, constraint }),

	discover: () => call<Discovered[]>('discover'),
	installAddLocal: (path: string) => call<string>('install_add_local', { path }),
	serverProbe: (host: string, port: number) => call<string>('server_probe', { host, port }),
	serverList: (params: ServerParams, installId: string | null, path: string) =>
		call<RemoteDir>('server_list', { params, install_id: installId, path }),
	serverSave: (id: string | null, name: string, params: ServerParams, root: string, shell: ShellOpts) =>
		call<string>('server_save', { id, name, params, root, shell }),
	installUpdate: (id: string, patch: { name?: string; link_mode?: LinkMode; launch_command?: string }) =>
		call<void>('install_update', { id, ...patch }),
	installRemove: (id: string) => call<void>('install_remove', { id }),
	installSelect: (id: string) => call<void>('install_select', { id }),
	installSetProfile: (id: string, profile: string) => call<SyncReport>('install_set_profile', { id, profile }),
	installSetVanilla: (id: string, vanilla: boolean) => call<void>('install_set_vanilla', { id, vanilla }),
	installRefresh: (id: string) => call<GameInfo>('install_refresh', { id }),
	plan: (id: string) => call<Plan>('plan', { id }),
	apply: (id: string, force: boolean) => call<Plan>('apply', { id, force }),
	launch: (id: string) => call<void>('launch', { id }),

	updatesCheck: (profile: string) => call<UpdateItem[]>('updates_check', { profile }),
	updatesApply: (profile: string, selected: string[]) => call<SyncReport>('updates_apply', { profile, selected }),
	updateIgnore: (reference: string, version: string | null) => call<void>('update_ignore', { reference, version }),

	favouriteToggle: (reference: string) => call<void>('favourite_toggle', { reference }),
	setConcurrency: (value: number) => call<void>('settings_set_concurrency', { value }),
	storage: () => call<[number, number]>('storage'),
	storageClean: () => call<number>('storage_clean'),
	smmAvailable: () => call<boolean>('smm_available'),
	smmImport: () => call<string[]>('smm_import'),
	smmDismiss: () => call<void>('smm_dismiss'),
	logDir: () => call<string>('log_dir'),
	debugInfo: () => call<string>('debug_info'),
	log: (level: 'info' | 'warn' | 'error', message: string) => call<void>('log_frontend', { level, message }),

	/** Calls `handler` for every progress update from the backend. */
	async onProgress(handler: (p: Progress) => void) {
		if (inApp) {
			const { listen } = await import('@tauri-apps/api/event');
			await listen<Progress>('progress', (e) => handler(e.payload));
		} else {
			setInterval(async () => {
				try {
					const events: Progress[] = await (await fetch('/__bridge/events')).json();
					events.forEach(handler);
				} catch {
					// bridge not running
				}
			}, 300);
		}
	}
};
