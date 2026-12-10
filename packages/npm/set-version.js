#!/usr/bin/env node
'use strict';

// Keep every version in the npm family in lockstep with the Cargo workspace:
//   - packages/npm/package.json               (the meta-package)
//   - packages/npm/platform/*/package.json    (each platform package)
//   - the meta-package's optionalDependencies pins
//
// Usage:  node packages/npm/set-version.js        # read version from Cargo.toml
//         node packages/npm/set-version.js 0.2.0  # or set it explicitly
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

function rewrite(file, fn) {
  const p = path.join(root, file);
  const json = JSON.parse(fs.readFileSync(p, 'utf8'));
  fn(json);
  fs.writeFileSync(p, JSON.stringify(json, null, 2) + '\n');
}

// The meta-package: its own version and every optionalDependency pin.
rewrite('package.json', (pkg) => {
  pkg.version = version;
  for (const dep of Object.keys(pkg.optionalDependencies)) {
    pkg.optionalDependencies[dep] = version;
  }
});

// Every platform package.
const platformDir = path.join(root, 'platform');
for (const entry of fs.readdirSync(platformDir)) {
  const pj = path.join(platformDir, entry, 'package.json');
  if (!fs.existsSync(pj)) continue;
  const json = JSON.parse(fs.readFileSync(pj, 'utf8'));
  json.version = version;
  fs.writeFileSync(pj, JSON.stringify(json, null, 2) + '\n');
}

console.log(`npm family set to ${version}`);
