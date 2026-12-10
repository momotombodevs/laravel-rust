import { readFileSync, readdirSync } from 'node:fs';
import { parse } from 'smol-toml';

export function readCompatibility(workspaceRoot) {
	const { workspace } = parse(readFileSync(new URL('Cargo.toml', workspaceRoot), 'utf8'));
	const cratesDir = new URL('crates/', workspaceRoot);
	const packages = new Set();

	for (const entry of readdirSync(cratesDir, { withFileTypes: true }).filter((entry) => entry.isDirectory())) {
		const manifest = parse(readFileSync(new URL(`${entry.name}/Cargo.toml`, cratesDir), 'utf8'));
		if (manifest.package['rust-version']?.workspace !== true || manifest.dependencies?.['laravel-rust']?.workspace !== true) {
			throw new Error(
				`crates/${entry.name}/Cargo.toml must inherit rust-version and laravel-rust from the workspace, or the website's compatibility table is wrong for it.`,
			);
		}
		packages.add(manifest.package.version.split('.').slice(0, 2).join('.'));
	}

	const laravelRust = workspace.dependencies['laravel-rust'];
	return {
		packages: [...packages].sort((a, b) => a.localeCompare(b, 'en', { numeric: true })),
		laravelRust: typeof laravelRust === 'string' ? laravelRust : laravelRust.version,
		rust: workspace.package['rust-version'],
	};
}
