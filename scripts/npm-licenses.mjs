// Writes the licence notices of the npm packages that ship inside the app (production
// dependencies only) to the file given as the first argument.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const out = process.argv[2];
if (!out) throw new Error('usage: npm-licenses.mjs <output file>');

// Licences that may ship in an Apache-2.0 application. Anything else fails the build.
const ALLOWED = /^(MIT|ISC|Apache-2\.0|BSD-2-Clause|BSD-3-Clause|0BSD|MPL-2\.0|BlueOak-1\.0\.0|CC0-1\.0|Unlicense)$/;
const allowed = (expr) =>
	expr
		.replace(/[()]/g, '')
		.split(/\s+OR\s+/i)
		.some((alt) => alt.split(/\s+AND\s+/i).every((id) => ALLOWED.test(id.trim())));

const listed = JSON.parse(execFileSync('pnpm', ['licenses', 'list', '--prod', '--json'], {
	encoding: 'utf8',
	shell: process.platform === 'win32',
	maxBuffer: 64 * 1024 * 1024
}));
const packages = Object.values(listed)
	.flat()
	.sort((a, b) => a.name.localeCompare(b.name));
if (packages.length === 0) throw new Error('pnpm reported no production dependencies; run pnpm install first');

const bad = packages.filter((p) => !allowed(p.license ?? ''));
if (bad.length) {
	throw new Error('licence not on the allow list:\n' + bad.map((p) => `  ${p.name}: ${p.license}`).join('\n'));
}

const parts = [
	'Third-party licences: npm packages',
	'===================================',
	'',
	'Satisfactory Mod Workshop includes the following npm packages in its user interface.',
	''
];
for (const p of packages) {
	const dir = p.paths?.[0] ?? p.path;
	const file = dir && existsSync(dir) ? readdirSync(dir).find((f) => /^(licen[cs]e|copying|notice)/i.test(f)) : undefined;
	const versions = (p.versions ?? [p.version]).join(', ');
	parts.push('-'.repeat(78), `${p.name} ${versions}`, `Licence: ${p.license}`);
	if (p.author) parts.push(`Author: ${p.author}`);
	if (p.homepage) parts.push(`Homepage: ${p.homepage}`);
	parts.push('', file ? readFileSync(join(dir, file), 'utf8').trim() : `(no licence file in the package; see ${p.homepage ?? 'the package on npmjs.com'})`, '');
}
writeFileSync(out, parts.join('\n'));
console.log(`${packages.length} npm packages -> ${out}`);
