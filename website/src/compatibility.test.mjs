import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { readCompatibility } from './compatibility.mjs';

let workspace;

beforeEach(() => {
	workspace = mkdtempSync(join(tmpdir(), 'compatibility-'));
	mkdirSync(join(workspace, 'crates'));
});

afterEach(() => {
	rmSync(workspace, { recursive: true, force: true });
});

function writeWorkspace(laravelRust) {
	writeFileSync(
		join(workspace, 'Cargo.toml'),
		`[workspace]\nmembers = ["crates/*"]\n\n[workspace.package]\nrust-version = "1.99"\n\n[workspace.dependencies]\nlaravel-rust = ${laravelRust}\n`,
	);
}

function addCrate(dir, version, laravelRust = '{ workspace = true, features = ["database"] }') {
	mkdirSync(join(workspace, 'crates', dir));
	writeFileSync(
		join(workspace, 'crates', dir, 'Cargo.toml'),
		`[package]\nname = "laravel-${dir}"\nversion = "${version}"\nrust-version.workspace = true\n\n[dependencies]\nlaravel-rust = ${laravelRust}\n`,
	);
}

const read = () => readCompatibility(pathToFileURL(`${workspace}/`));

test('reads the Laravel Rust and Rust versions every crate inherits from the workspace', () => {
	writeWorkspace('{ version = "0.2", default-features = false }');
	addCrate('demo', '0.1.0');
	addCrate('other', '0.1.4');

	assert.deepEqual(read(), { packages: ['0.1'], laravelRust: '0.2', rust: '1.99' });
});

test('lists each package minor version once, in version order', () => {
	writeWorkspace('"0.2"');
	addCrate('demo', '0.10.0');
	addCrate('other', '0.9.1');
	addCrate('third', '0.9.0');

	assert.deepEqual(read().packages, ['0.9', '0.10']);
	assert.equal(read().laravelRust, '0.2');
});

test('fails when a crate pins its own Laravel Rust version', () => {
	writeWorkspace('{ version = "0.2" }');
	addCrate('demo', '0.1.0');
	addCrate('pinned', '0.1.0', '{ version = "0.3" }');

	assert.throws(read, /crates\/pinned\/Cargo\.toml must inherit/);
});
