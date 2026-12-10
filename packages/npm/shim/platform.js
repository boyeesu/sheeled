'use strict';

// Maps Node's (platform, arch) to the npm platform package that carries the
// native `sheeled` and `sheeled-server` binaries. Kept in one place so the
// launcher and the docs cannot drift.
//
// Linux binaries are built statically (musl target) on purpose, so the same
// package runs on glibc and musl (Alpine) images alike. That is why there is no
// separate `-musl` package and no libc detection here: the one Linux binary
// covers both.

const TABLE = {
  'darwin-arm64': 'sheeled-darwin-arm64',
  'darwin-x64': 'sheeled-darwin-x64',
  'linux-x64': 'sheeled-linux-x64',
  'linux-arm64': 'sheeled-linux-arm64',
  'win32-x64': 'sheeled-win32-x64',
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
