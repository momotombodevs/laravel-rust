import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { parse } from 'yaml';
import packagePages from './package-pages.mjs';

const repository = 'https://github.com/momotombodevs/laravel-rust';

const pageUrl = (dir) => `https://example.github.io/laravel-rust/packages/${dir}/`;

let workspace;

beforeEach(() => {
	workspace = mkdtempSync(join(tmpdir(), 'package-pages-'));
	mkdirSync(join(workspace, 'website/src/packages'), { recursive: true });
});

afterEach(() => {
	rmSync(workspace, { recursive: true, force: true });
});

function addCrate(dir, { readme, manifest = `[package]\nname = "laravel-${dir}"\nversion = "0.3.1"\nhomepage = "${pageUrl(dir)}"\n` }) {
	mkdirSync(join(workspace, 'crates', dir), { recursive: true });
	writeFileSync(join(workspace, 'crates', dir, 'README.md'), readme);
	writeFileSync(join(workspace, 'crates', dir, 'Cargo.toml'), manifest);
}

function addPage(dir, page) {
	writeFileSync(join(workspace, 'website/src/packages', `${dir}.md`), page);
}

const page = `---
title: Do things with laravel-demo
description: A demo package.
order: 2
ports: someone/laravel-demo
portsUrl: https://github.com/someone/laravel-demo
---

Use it to do things.

{{readme}}

## Frequently asked questions

### Does it work?

Yes.
`;

function build() {
	const watched = [];
	packagePages({ repository }).hooks['astro:config:setup']({
		config: {
			root: pathToFileURL(join(workspace, 'website/')),
			site: 'https://example.github.io',
			base: '/laravel-rust',
		},
		addWatchFile: (file) => watched.push(file),
		logger: { info() {} },
	});
	return watched;
}

function generated(dir) {
	const output = readFileSync(join(workspace, 'website/src/content/docs/packages', `${dir}.md`), 'utf8');
	const [, frontmatter, body] = output.match(/^---\n([\s\S]*?)\n---\n([\s\S]*)$/);
	return { frontmatter: parse(frontmatter), body };
}

test('builds a page from the website part and the crate README', () => {
	addCrate('demo', {
		readme: [
			'# laravel-demo',
			'',
			'[![crates.io](https://img.shields.io/crates/v/laravel-demo.svg)](https://crates.io/crates/laravel-demo)',
			'[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE.md)',
			'',
			'Does things in Laravel Rust.',
			'',
			'## Installation',
			'',
			'See [the changelog](CHANGELOG.md), [Laravel Rust](https://laravel.com/rust) and [below](#installation).',
		].join('\n'),
	});
	addPage('demo', page);

	build();
	const { frontmatter, body } = generated('demo');

	assert.equal(frontmatter.title, 'Do things with laravel-demo');
	assert.equal(frontmatter.description, 'A demo package.');
	assert.deepEqual(frontmatter.sidebar, { label: 'laravel-demo', order: 2 });
	assert.equal(frontmatter.editUrl, `${repository}/edit/main/crates/demo/README.md`);

	const structuredData = JSON.parse(frontmatter.head[0].content);
	assert.equal(structuredData['@type'], 'SoftwareSourceCode');
	assert.equal(structuredData.name, 'laravel-demo');
	assert.equal(structuredData.version, '0.3.1');
	assert.equal(structuredData.url, 'https://example.github.io/laravel-rust/packages/demo/');

	assert.ok(body.trimStart().startsWith('Use it to do things.'));
	assert.ok(body.includes('- **Crate:** [`laravel-demo`](https://crates.io/crates/laravel-demo) 0.3.1'));
	assert.ok(body.includes('- **Ports:** [`someone/laravel-demo`](https://github.com/someone/laravel-demo)'));
	assert.ok(!body.includes('# laravel-demo\n'));
	assert.ok(!body.includes('img.shields.io'));
	assert.ok(body.includes(`[the changelog](${repository}/blob/main/crates/demo/CHANGELOG.md)`));
	assert.ok(body.includes('[Laravel Rust](https://laravel.com/rust)'));
	assert.ok(body.includes('[below](#installation)'));
	assert.ok(body.trimEnd().endsWith('Yes.'));
	assert.ok(!body.includes('{{readme}}'));
});

test('turns GitHub alerts into Starlight asides', () => {
	addCrate('demo', {
		readme: [
			'# laravel-demo',
			'',
			'> [!CAUTION]',
			'> **Never** in production.',
			'> Really.',
			'',
			'> A plain quote stays a quote.',
			'',
			'> [!IMPORTANT]',
			'> Throttle your login route.',
			'',
			'> [!NOTE]',
			'> A note.',
			'',
			'> [!TIP]',
			'> A tip.',
			'',
			'> [!WARNING]',
			'> A warning.',
		].join('\n'),
	});
	addPage('demo', page);

	build();
	const { body } = generated('demo');

	assert.ok(body.includes(':::danger\n**Never** in production.\nReally.\n:::'));
	assert.ok(body.includes(':::note[Important]\nThrottle your login route.\n:::'));
	assert.ok(body.includes(':::note\nA note.\n:::'));
	assert.ok(body.includes(':::tip\nA tip.\n:::'));
	assert.ok(body.includes(':::caution\nA warning.\n:::'));
	assert.ok(body.includes('> A plain quote stays a quote.'));
});

test('leaves links inside code alone and points images at raw files', () => {
	addCrate('demo', {
		readme: [
			'# laravel-demo',
			'',
			'![Diagram](docs/diagram.png) and `handlers[i](request)` inline.',
			'',
			'```rust',
			'let response = handlers[0](request);',
			'```',
			'',
			'See [the license](LICENSE.md).',
		].join('\n'),
	});
	addPage('demo', page);

	build();
	const { body } = generated('demo');

	assert.ok(body.includes(`![Diagram](${repository}/raw/main/crates/demo/docs/diagram.png)`));
	assert.ok(body.includes('`handlers[i](request)` inline.'));
	assert.ok(body.includes('let response = handlers[0](request);'));
	assert.ok(body.includes(`[the license](${repository}/blob/main/crates/demo/LICENSE.md)`));
});

test('keeps dollar signs in the README as written', () => {
	addCrate('demo', { readme: "# laravel-demo\n\n```shell\necho $$ $' $& $`\n```\n" });
	addPage('demo', page);

	build();

	assert.ok(generated('demo').body.includes("echo $$ $' $& $`"));
});

test('renders a README with only a title and badges as the lead and FAQ', () => {
	addCrate('demo', {
		readme: '# laravel-demo\n\n[![crates.io](https://img.shields.io/crates/v/laravel-demo.svg)](https://crates.io/crates/laravel-demo)',
	});
	addPage('demo', page);

	build();
	const { body } = generated('demo');

	assert.ok(!body.includes('img.shields.io'));
	assert.ok(body.includes('- **Ports:**'));
	assert.ok(body.trimEnd().endsWith('Yes.'));
});

test('reads the crate name and version from the [package] section', () => {
	addCrate('demo', {
		readme: '# laravel-demo\n\nText.\n',
		manifest: '[[test]]\nname = "package"\nversion = "9.9.9"\n\n[package]\nname = "laravel-demo"\nversion = "1.2.3"\nhomepage = "https://example.github.io/laravel-rust/packages/demo/"\n\n[dependencies]\nname = "other"\n',
	});
	addPage('demo', page);

	build();
	const { frontmatter } = generated('demo');

	assert.equal(frontmatter.sidebar.label, 'laravel-demo');
	assert.equal(JSON.parse(frontmatter.head[0].content).version, '1.2.3');
});

test('fails when a crate has no README', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page);
	mkdirSync(join(workspace, 'crates', 'bare'));
	addPage('bare', page);

	assert.throws(build, /crates\/bare has no README\.md/);
});

test('fails when a meta description is longer than 160 characters', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page.replace('description: A demo package.', `description: ${'x'.repeat(161)}`));

	assert.throws(build, /description has 161 characters/);
});

test('fails when a crate has no website page', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addCrate('other', { readme: '# laravel-other\n' });
	addPage('demo', page);

	assert.throws(build, /crates\/other.*website\/src\/packages\/<directory>\.md/);
});

test('fails when a website page has no crate', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page);
	addPage('gone', page);

	assert.throws(build, /website\/src\/packages\/gone\.md/);
});

test('fails when a page has no {{readme}} line', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page.replace('{{readme}}', ''));

	assert.throws(build, /must contain a \{\{readme\}\} line/);
});

test('fails when a page misses a frontmatter field', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page.replace('ports: someone/laravel-demo\n', ''));

	assert.throws(build, /missing `ports`/);
});

test('watches every input so the dev server rebuilds on change', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page);

	const watched = build().map((file) => file.pathname);

	assert.ok(watched.some((file) => file.endsWith('/crates/demo/README.md')));
	assert.ok(watched.some((file) => file.endsWith('/crates/demo/Cargo.toml')));
	assert.ok(watched.some((file) => file.endsWith('/website/src/packages/demo.md')));
});

test('fails when a crate does not name its website page as its homepage', () => {
	addCrate('demo', { readme: '# laravel-demo\n' });
	addPage('demo', page);
	addCrate('other', {
		readme: '# laravel-other\n',
		manifest: '[package]\nname = "laravel-other"\nversion = "0.1.0"\nhomepage = "https://github.com/someone/other"\n',
	});
	addPage('other', page);

	assert.throws(build, /crates\/other\/Cargo\.toml needs `homepage = "https:\/\/example\.github\.io\/laravel-rust\/packages\/other\/"`/);
});
