export function bytes(n: number | null | undefined): string {
	if (!n) return '—';
	const units = ['B', 'kB', 'MB', 'GB'];
	let i = 0;
	let v = n;
	while (v >= 1000 && i < units.length - 1) {
		v /= 1000;
		i++;
	}
	return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export function compact(n: number): string {
	if (n >= 1_000_000) return (n / 1_000_000).toFixed(1) + 'M';
	if (n >= 10_000) return Math.round(n / 1000) + 'k';
	if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
	return String(n);
}

export function ago(iso: string | null | undefined): string {
	if (!iso) return '';
	const s = (Date.now() - new Date(iso).getTime()) / 1000;
	if (s < 3600) return `${Math.max(1, Math.round(s / 60))} min ago`;
	if (s < 86400) return `${Math.round(s / 3600)} h ago`;
	if (s < 86400 * 30) return `${Math.round(s / 86400)} d ago`;
	if (s < 86400 * 365) return `${Math.round(s / 86400 / 30)} mo ago`;
	return `${(s / 86400 / 365).toFixed(1)} y ago`;
}

export function date(iso: string | null | undefined): string {
	return iso ? new Date(iso).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '';
}

export const TARGET_LABEL: Record<string, string> = {
	Windows: 'Game client',
	WindowsServer: 'Windows server',
	LinuxServer: 'Linux server'
};
