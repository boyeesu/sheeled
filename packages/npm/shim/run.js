'use strict';

// Shared launcher: resolves the native binary for this machine inside the
// package, then execs it with our own argv, stdio and exit code forwarded
// verbatim. No compilation, no network, no fallback — the shipped binary is the
// mechanism.

const path = require('node:path');
const fs = require('node:fs');
const { spawnSync } = require('node:child_process');
const { platformDir, supported, exeSuffix } = require('./platform');

const binRoot = path.join(__dirname, '..', 'bin');

function unsupported() {
  console.error(
    [
      `sheeled: no prebuilt binary for ${process.platform}-${process.arch}.`,
      '',
      'Supported platforms:',
      ...supported().map((s) => `  - ${s}`),
      '',
      'You can still run Sheeled via Docker or by building from source:',
      '  https://github.com/boyeesu/sheeled#readme',
    ].join('\n'),
  );
  process.exit(1);
}

function run(binary) {
  const dir = platformDir();
  if (!dir) return unsupported();

  const binPath = path.join(binRoot, dir, `${binary}${exeSuffix()}`);

  // The binary ships in the package, so a missing file means a broken or
  // partial install rather than a platform mismatch. Say which, and how to fix.
  if (!fs.existsSync(binPath)) {
    console.error(
      [
        `sheeled: the binary for ${dir} is missing from the package.`,
        '',
        'This means the install is incomplete — usually a partial download, or a',
        'tool that stripped the package contents. Reinstall:',
        '',
        '  npm install sheeled',
        '',
        `Expected at: ${binPath}`,
      ].join('\n'),
    );
    process.exit(1);
  }

  const result = spawnSync(binPath, process.argv.slice(2), { stdio: 'inherit' });

  if (result.error) {
    // The most common failure here is a lost executable bit, which is worth
    // naming rather than printing a bare errno.
    if (result.error.code === 'EACCES') {
      console.error(
        [
          `sheeled: ${binPath} is not executable.`,
          '',
          'This should not happen — the published package sets the executable bit.',
          'Restoring it will fix this install:',
          '',
          `  chmod +x "${binPath}"`,
        ].join('\n'),
      );
      process.exit(1);
    }
    console.error(`sheeled: failed to launch ${binPath}: ${result.error.message}`);
    process.exit(1);
  }

  // Mirror the child's exit code; a signal-terminated child becomes 1.
  process.exit(result.status === null ? 1 : result.status);
}

module.exports = { run };
