'use strict';

// Maps this machine to the directory inside the package that carries the native
// `sheeled` and `sheeled-server` binaries.
//
// Every platform's binaries ship in the one `sheeled` package, under
// `bin/<platform>-<arch>/`. npm tarballs cannot contain files conditionally, so
// this is how a single install ends up with only the binary it needs to run —
// see the README for why that is preferable to several packages.
//
// The keys are Node's own `process.platform`-`process.arch`, so Windows is
// `win32-x64` even though the directory is named `windows-x64` for readability
// (see the table).

const TABLE = {
  'darwin-arm64': 'darwin-arm64',
  'darwin-x64': 'darwin-x64',
  'linux-x64': 'linux-x64',
  'linux-arm64': 'linux-arm64',
  'win32-x64': 'windows-x64',
};

/** The directory for this machine, or null if this platform has no binary. */
function platformDir() {
  return TABLE[`${process.platform}-${process.arch}`] || null;
}

/** Human-readable list for the "unsupported platform" error. */
function supported() {
  return [
    'macOS arm64 (Apple silicon)',
    'macOS x64 (Intel)',
    'Linux x64',
    'Linux arm64',
    'Windows x64',
  ];
}

/** '' on POSIX, '.exe' on Windows. */
function exeSuffix() {
  return process.platform === 'win32' ? '.exe' : '';
}

module.exports = { platformDir, supported, exeSuffix };
