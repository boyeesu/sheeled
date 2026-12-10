'use strict';

// Maps Node's (platform, arch) to the npm platform package that carries the
// native `sheeled` and `sheeled-server` binaries. Kept in one place so the
// launcher and the docs cannot drift.
//
// The keys are Node's own `process.platform`-`process.arch` (so Windows is
// `win32-x64`), while the values are npm package names. Windows is deliberately
// NOT `sheeled-win32-x64`: npm's spam filter refuses to create any new package
// name combining the `sheeled-` prefix with the tokens `win32` and `x64`
// together — it reproduces on an empty package.json and never clears on retry,
// while `sheeled-win32-x64…`-adjacent shapes (`sheeled-win32-…`,
// `sheeled-…-x64`, `sheeled-windows-x64`) publish normally. The target is still
// `win32`; only the published name changes.
//
// Linux binaries are built on native Linux runners and are glibc-linked, so
// they run on standard distributions but not on musl (Alpine) images. There is
// no separate `-musl` package yet.

const TABLE = {
  'darwin-arm64': 'sheeled-darwin-arm64',
  'darwin-x64': 'sheeled-darwin-x64',
  'linux-x64': 'sheeled-linux-x64',
  'linux-arm64': 'sheeled-linux-arm64',
  'win32-x64': 'sheeled-windows-x64',
};

/** The platform package for this machine, or null if unsupported. */
function platformPackage() {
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

module.exports = { platformPackage, supported, exeSuffix };
