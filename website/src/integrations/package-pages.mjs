import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { parse, stringify } from 'yaml';

const README_MARKER = '{{readme}}';

const MAX_DESCRIPTION_LENGTH = 160;

const ALERT_ASIDES = {
	NOTE: 'note',
	TIP: 'tip',
	IMPORTANT: 'note[Important]',
	WARNING: 'caution',
	CAUTION: 'danger',
};

export default function packagePages({ repository }) {
	return {
		name: 'package-pages',
		hooks: {
			'astro:config:setup': ({ config, addWatchFile, logger }) => {
				const cratesDir = new URL('../crates/', config.root);
				const sourcesDir = new URL('src/packages/', config.root);
				const outputDir = new URL('src/content/docs/packages/', config.root);

				const crates = readdirSync(cratesDir, { withFileTypes: true })
					.filter((entry) => entry.isDirectory())
					.map((entry) => entry.name);
				const sources = readdirSync(sourcesDir)
					.filter((file) => file.endsWith('.md'))
					.map((file) => file.slice(0, -'.md'.length));

				const undocumented = crates.filter((dir) => !sources.includes(dir));
				if (undocumented.length > 0) {
					throw new Error(
						`These crates have no website page: ${undocumented.map((dir) => `crates/${dir}`).join(', ')}. Add website/src/packages/<directory>.md for each.`,
					);
				}
				const orphaned = sources.filter((dir) => !crates.includes(dir));
				if (orphaned.length > 0) {
					throw new Error(
						`These website pages have no crate: ${orphaned.map((dir) => `website/src/packages/${dir}.md`).join(', ')}.`,
					);
				}

				const withoutReadme = crates.filter((dir) => !existsSync(new URL(`${dir}/README.md`, cratesDir)));
				if (withoutReadme.length > 0) {
					throw new Error(
						`${withoutReadme.map((dir) => `crates/${dir}`).join(', ')} has no README.md, which its website page is built from.`,
					);
				}

				rmSync(outputDir, { recursive: true, force: true });
				mkdirSync(outputDir, { recursive: true });

				for (const dir of crates) {
					const sourceUrl = new URL(`${dir}.md`, sourcesDir);
					const readmeUrl = new URL(`${dir}/README.md`, cratesDir);
					const manifestUrl = new URL(`${dir}/Cargo.toml`, cratesDir);
					addWatchFile(sourceUrl);
					addWatchFile(readmeUrl);
					addWatchFile(manifestUrl);

					const page = renderPage({
						dir,
						source: readFileSync(sourceUrl, 'utf8'),
						readme: readFileSync(readmeUrl, 'utf8'),
						manifest: readFileSync(manifestUrl, 'utf8'),
						lastUpdated: lastCommitDate([fileURLToPath(sourceUrl), fileURLToPath(readmeUrl)]),
						pageUrl: new URL(`${config.base.replace(/\/?$/, '/')}packages/${dir}/`, config.site).href,
						repository,
					});
					writeFileSync(new URL(`${dir}.md`, outputDir), page);
				}

				logger.info(`Generated ${crates.length} package pages from crates/*/README.md`);
			},
		},
	};
}

function renderPage({ dir, source, readme, manifest, lastUpdated, pageUrl, repository }) {
	const { frontmatter, body } = splitFrontmatter(source, `website/src/packages/${dir}.md`);
	if (!body.includes(README_MARKER)) {
		throw new Error(`website/src/packages/${dir}.md must contain a ${README_MARKER} line where the README goes.`);
	}

	const crate = packageField(manifest, 'name', dir);
	const version = packageField(manifest, 'version', dir);
	const crateUrl = `https://crates.io/crates/${crate}`;
	const docsUrl = `https://docs.rs/${crate}`;
	const sourceUrl = `${repository}/tree/main/crates/${dir}`;

	const structuredData = {
		'@context': 'https://schema.org',
		'@type': 'SoftwareSourceCode',
		name: crate,
		description: frontmatter.description,
		url: pageUrl,
		codeRepository: sourceUrl,
		programmingLanguage: 'Rust',
		runtimePlatform: 'Laravel Rust',
		version,
		license: 'https://opensource.org/licenses/MIT',
		sameAs: [crateUrl, docsUrl],
		author: { '@type': 'Organization', name: 'Momotombo Devs', url: 'https://github.com/momotombodevs' },
	};

	const pageFrontmatter = {
		title: frontmatter.title,
		description: frontmatter.description,
		editUrl: `${repository}/edit/main/crates/${dir}/README.md`,
		...(lastUpdated ? { lastUpdated } : {}),
		sidebar: { label: crate, order: frontmatter.order },
		head: [{ tag: 'script', attrs: { type: 'application/ld+json' }, content: JSON.stringify(structuredData) }],
	};

	const glance = [
		`- **Crate:** [\`${crate}\`](${crateUrl}) ${version} · [API reference](${docsUrl}) · [Source](${sourceUrl})`,
		`- **Ports:** [\`${frontmatter.ports}\`](${frontmatter.portsUrl})`,
	].join('\n');

	const readmeContent = adaptReadme(readme, {
		blobUrl: `${repository}/blob/main/crates/${dir}/`,
		rawUrl: `${repository}/raw/main/crates/${dir}/`,
	});
	const content = body.replace(README_MARKER, () => `${glance}\n\n${readmeContent}`);

	return `---\n${stringify(pageFrontmatter)}---\n\n${content.trim()}\n`;
}

function splitFrontmatter(source, path) {
	const match = source.match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
	if (!match) {
		throw new Error(`${path} must start with YAML frontmatter.`);
	}
	const frontmatter = parse(match[1]);
	for (const key of ['title', 'description', 'order', 'ports', 'portsUrl']) {
		if (frontmatter[key] === undefined) {
			throw new Error(`${path} is missing \`${key}\` in its frontmatter.`);
		}
	}
	if (frontmatter.description.length > MAX_DESCRIPTION_LENGTH) {
		throw new Error(
			`${path}: the description has ${frontmatter.description.length} characters. Search results cut it after about ${MAX_DESCRIPTION_LENGTH}.`,
		);
	}
	return { frontmatter, body: match[2] };
}

function packageField(manifest, field, dir) {
	const section = manifest.split(/^(?=\[)/m).find((chunk) => /^\[package\]\s*$/.test(chunk.split('\n')[0])) ?? '';
	const match = section.match(new RegExp(`^${field}\\s*=\\s*"([^"]+)"`, 'm'));
	if (!match) {
		throw new Error(`crates/${dir}/Cargo.toml needs \`${field} = "..."\` written out in its [package] section.`);
	}
	return match[1];
}

function adaptReadme(readme, urls) {
	const lines = readme.split('\n');
	const firstContent = lines.findIndex((line) => line.trim() !== '' && !line.startsWith('# ') && !isBadgeLine(line));
	if (firstContent < 0) {
		return '';
	}

	let inFence = false;
	return convertAlerts(lines.slice(firstContent))
		.map((line) => {
			if (/^\s*(```|~~~)/.test(line)) {
				inFence = !inFence;
				return line;
			}
			return inFence ? line : rewriteRelativeLinks(line, urls);
		})
		.join('\n');
}

function rewriteRelativeLinks(line, { blobUrl, rawUrl }) {
	return line
		.split('`')
		.map((part, index) =>
			index % 2 === 1
				? part
				: part.replace(
						/(!?)(\[[^\]]*\])\((?![a-z][a-z0-9+.-]*:|#|\/)([^)\s]+)\)/gi,
						(_, image, label, target) => `${image}${label}(${image ? rawUrl : blobUrl}${target})`,
					),
		)
		.join('`');
}

function isBadgeLine(line) {
	return /^(\s*\[?!\[[^\]]*\]\([^)]*\)(\]\([^)]*\))?)+\s*$/.test(line);
}

function convertAlerts(lines) {
	const output = [];
	for (let index = 0; index < lines.length; index++) {
		const alert = lines[index].match(/^> \[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\s*$/);
		if (!alert) {
			output.push(lines[index]);
			continue;
		}
		output.push(`:::${ALERT_ASIDES[alert[1]]}`);
		while (index + 1 < lines.length && lines[index + 1].startsWith('>')) {
			index++;
			output.push(lines[index].replace(/^> ?/, ''));
		}
		output.push(':::');
	}
	return output;
}

function lastCommitDate(paths) {
	try {
		const date = execFileSync('git', ['log', '-1', '--format=%cI', '--', ...paths], { encoding: 'utf8' }).trim();
		return date === '' ? undefined : date.slice(0, 10);
	} catch {
		return undefined;
	}
}
