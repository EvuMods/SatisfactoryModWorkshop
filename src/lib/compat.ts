import type { GameInfo, Mod, Version } from './api';

export type CompatLevel = 'ok' | 'warn' | 'bad' | 'unknown';
export interface Compat {
	level: CompatLevel;
	label: string;
	detail: string;
}

/** Evaluates a ficsit `game_version` range (e.g. `>=520140`, `>=264901 <273254`) for a changelist. */
export function gameMatches(range: string, changelist: number): boolean {
	const r = range.trim();
	if (!r) return true;
	return r.split('||').some((group) =>
		group
			.replace(/,/g, ' ')
			.replace(/([<>=^~]+)\s+/g, '$1')
			.split(/\s+/)
			.filter(Boolean)
			.every((c) => {
				const m = /^(>=|<=|>|<|=|\^|~)?v?(\d+)/.exec(c);
				if (!m) return false;
				const n = Number(m[2]);
				switch (m[1]) {
					case '>=':
					case '^':
					case '~':
						return changelist >= n;
					case '>':
						return changelist > n;
					case '<=':
						return changelist <= n;
					case '<':
						return changelist < n;
					default:
						return changelist === n;
				}
			})
	);
}

export function versionFits(v: Version, info: GameInfo): { game: boolean; target: boolean } {
	return {
		game: gameMatches(v.game_version, info.changelist),
		target: v.targets.some((t) => t.targetName === info.target)
	};
}

/** How a mod stands for the given install: reported state on ficsit.app plus what its versions support. */
export function compat(mod: Mod | undefined, info: GameInfo | null | undefined): Compat {
	if (!mod) return { level: 'unknown', label: 'Unknown', detail: 'This mod is not in the catalogue.' };
	const reported = info?.branch === 'experimental' ? mod.compatibility?.EXP : mod.compatibility?.EA;
	const branch = info?.branch === 'experimental' ? 'Experimental' : 'Stable';
	if (reported?.state === 'Broken') {
		return { level: 'bad', label: 'Broken', detail: reported.note || `Reported broken on ${branch}.` };
	}
	if (info) {
		const fits = mod.versions.map((v) => versionFits(v, info));
		if (mod.versions.length && !fits.some((f) => f.game)) {
			return {
				level: 'bad',
				label: 'Wrong game version',
				detail: `No recent version supports game version ${info.changelist}.`
			};
		}
		const serverSide = info.target !== 'Windows';
		if (mod.versions.length && !fits.some((f) => f.game && f.target)) {
			const required = mod.versions[0].required_on_remote;
			return serverSide && !required
				? { level: 'unknown', label: 'Client only', detail: 'Not needed on servers; it is skipped there.' }
				: { level: 'bad', label: 'No build', detail: `No build for ${info.target}.` };
		}
	}
	if (reported?.state === 'Damaged') {
		return { level: 'warn', label: 'Damaged', detail: reported.note || `Reported partly working on ${branch}.` };
	}
	if (reported?.state === 'Works') {
		return { level: 'ok', label: 'Works', detail: reported.note || `Reported working on ${branch}.` };
	}
	return { level: 'unknown', label: 'Untested', detail: 'No compatibility report yet.' };
}
