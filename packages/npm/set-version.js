#!/usr/bin/env node
'use strict';

// Keep the npm package version in lockstep with the Cargo workspace.
//
// There is now a single `sheeled` package (all platform binaries ship inside
// it), so this only has to align one field — but it stays a script, and stays
// derived from Cargo.toml, so the two cannot drift:
//
//   - packages/npm/package.json   (the published package)
//
// Usage:  node packages/npm/set-version.js        # read version from Cargo.toml
//         node packages/npm/set-version.js 0.3.0  # or set it explicitly
//
// Run from anywhere; paths are resolved relative to this file.

const fs = require('node:fs');
const path = require('node:path');

const root = __dirname;
const repo = path.resolve(root, '..', '..');

function cargoVersion() {
  const toml = fs.readFileSync(path.join(repo, 'Cargo.toml'), 'utf8');
  // First `version = "..."` under [workspace.package].
  const m = toml.match(/\[workspace\.package\][\s\S]*?\nversion\s*=\s*"([^"]+)"/);
  if (!m) throw new Error('could not find [workspace.package] version in Cargo.toml');
  return m[1];
}

const version = process.argv[2] || cargoVersion();
if (!/^\d+\.\d+\.\d+/.test(version)) {
  throw new Error(`refusing to set a non-semver version: ${version}`);
}

const pkgPath = path.join(root, 'package.json');
const pkg = JSON.parse(fs.readFileSync(pkgPath, 'utf8'));
pkg.version = version;
fs.writeFileSync(pkgPath, JSON.stringify(pkg, null, 2) + '\n');

console.log(`npm package set to ${version}`);
