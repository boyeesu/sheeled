'use strict';

// Shared launcher: finds the installed platform package, then execs the native
// binary with our own argv, stdio and exit code forwarded verbatim. No
// compilation, no network, no fallback — the platform package is the mechanism.

const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { platformPackage, supported, exeSuffix } = require('./platform');

function unsupported(binary) {
  const pkg = platformPackage();
  const lines = [
    `sheeled: no prebuilt binary for ${process.platform}-${process.arch}.`,
    '',
    'Supported platforms:',
    ...supported().map((s) => `  - ${s}`),
    '',
    'You can still run Sheeled via Docker or by building from source:',
    '  https://github.com/boyeesu/sheeled#readme',
  ];
  console.error(lines.join('\n'));
  process.exit(1);
}

function run(binary) {
  const pkg = platformPackage();
  if (!pkg) return unsupported(binary);

  let dir;
  try {
    dir = path.dirname(require.resolve(`${pkg}/package.json`));
  } catch {
    // The optional dependency did not install (offline, --no-optional, or a
    // lockfile pinned against another platform). Say so plainly.
    console.error(
      [
        `sheeled: the platform package "${pkg}" is not installed.`,
        '',
        'This usually means the install was run with --no-optional or --omit=optional,',
        'or a lockfile from another platform was reused. Reinstall with optional',
        'dependencies enabled:',
        '  npm install sheeled',
      ].join('\n'),
    );
    process.exit(1);
  }

  const binPath = path.join(dir, 'bin', `${binary}${exeSuffix()}`);
  const result = spawnSync(binPath, process.argv.slice(2), { stdio: 'inherit' });

  if (result.error) {
    console.error(`sheeled: failed to launch ${binPath}: ${result.error.message}`);
    process.exit(1);
  }
  // Mirror the child's exit code; a signal-terminated child becomes 1.
  process.exit(result.status === null ? 1 : result.status);
}

module.exports = { run };
