# Publishing Sheeled to npm

Sheeled ships to npm as a **platform-package family**: one small meta-package
(`sheeled`) that users install, plus one package per OS/architecture that carries
the actual compiled binary. This is the same shape esbuild, Biome, swc and
oxlint use, and it means an npm user never needs a Rust toolchain — they get a
prebuilt native binary for their machine.

```
sheeled                     # meta-package: launcher + optionalDependencies
├── bin/sheeled.js          # the `sheeled` bin entry
├── bin/sheeled-server.js   # the `sheeled-server` bin entry
└── shim/                   # platform detection + spawn logic
sheeled-darwin-arm64        # platform package: bin/sheeled, bin/sheeled-server
sheeled-darwin-x64
sheeled-linux-x64
sheeled-linux-arm64
sheeled-win32-x64           # built and staged by CI; not yet on the registry
```

Windows is the one gap. npm's spam detection refuses to create the
`sheeled-win32-x64` name, and this is **not** a transient rate limit — it
reproduces on an isolated first publish, and repeated retries change nothing.
It is also not about the binaries, or that specific name: with a minimal
`package.json` and no files at all, every new name combining the `sheeled-`
prefix with a platform token (`win32`, `x64`) is refused, while `sheeled-x64`
alone, `win32-x64-…` alone and `sheeled-win32-probe` all succeed. The name
pattern, not the payload, is what trips the heuristic — plausible, given the
volume of fake `*-win32-x64` binary packages the filter exists to catch.

The outcome is the same: **only npm support can lift it** (the error itself
points at `https://npmjs.com/support`, and a support request raised while
signed in under the package owner is the route). The other four published
normally. A 2FA-bypass token cannot unpublish, so any cleanup also needs an
interactive session. Until the block is lifted, `npm install sheeled` on Windows
resolves no matching optional dependency and the launcher reports it clearly.

## Why not WASM or a JS port?

Sheeled is a Rust engine with an embedded Rego policy engine and (optionally) an
ONNX runtime. Shipping it as native binaries keeps a single source of truth and
avoids a second, drifting implementation. The npm package is **only a
distribution channel** — it does not reimplement any detection or policy logic.

## How resolution works

1. `npm install sheeled` reads the meta-package's `optionalDependencies` and
   installs **only** the platform package whose `os`/`cpu` fields match the
   machine. The other four are silently skipped — you download one binary, not
   five.
2. On run, `bin/sheeled.js` maps `process.platform`/`process.arch` to a package
   name (`shim/platform.js`), resolves it, and `spawnSync`s its binary with
   `stdio: inherit`, forwarding argv and the exit code verbatim.
3. If the platform is unsupported, or the optional dependency was skipped
   (`--no-optional`, or a lockfile pinned from another platform), the launcher
   prints a specific message and exits non-zero. It never falls back to
   `cargo build` and never downloads anything outside the npm registry.

The Linux binaries are built on native Linux runners and are **glibc**-linked.
They run on any standard glibc distribution; they do **not** run on musl
(Alpine) images, where a glibc-linked binary fails in the dynamic loader before
`main`. There is no separate `-musl` package yet — that is a deliberate
deferral (a musl target needs its own runner and toolchain), not an oversight.
An Alpine deployment should use the container image or build from source.

## Versioning

Every version in the family is kept in lockstep — the meta-package, its
`optionalDependencies` pins, and all five platform packages — with the Cargo
workspace version:

```sh
node packages/npm/set-version.js          # reads [workspace.package] version
node packages/npm/set-version.js 0.2.0    # or set explicitly
```

A platform package built at `0.1.0` is only guaranteed compatible with the
meta-package's launcher at `0.1.0`, so the pins are **exact**, not ranges.

## Release pipeline

`.github/workflows/npm-publish.yml` runs on a `v*` tag (and on manual dispatch).
It is a two-job pipeline:

1. **build** — a matrix over the five targets cross-compiles `sheeled` and
   `sheeled-server`, stages each pair into its platform package's `bin/`, and
   uploads it as an artifact.
2. **publish** — downloads every artifact, places the binaries, runs
   `set-version.js`, then publishes the **platform packages first** and the
   **meta-package last**. If a platform publish fails, the meta-package is never
   published, so users never resolve to a half-populated family. Re-running is
   idempotent: a platform package already at the version is skipped.

### Publish status

`0.1.0` is published: the meta-package `sheeled` and the **`sheeled-darwin-arm64`**
platform package (the only target buildable on the author's machine). The
remaining four platform packages are published on the next `v*` tag by the CI
matrix. Until then, `npm install sheeled` works on **macOS arm64** and reports a
clear "platform package not installed" message elsewhere.

### Note on 2FA and staged publishing

Two things to expect on npm today, both observed during the first publish:

- **2FA is enforced for publishing.** A granular token with *Bypass two-factor
  authentication* enabled is needed for a non-interactive publish. npm is
  **retiring 2FA-bypass tokens for direct publishing in January 2027** — the
  token is automatically revoked then. CI should use **Trusted Publishing**
  (OIDC) instead, which needs no token at all; wire that before the deadline.
- **A placeholder version may appear.** A first publish through some npm
  versions records a `0.0.0-stage` placeholder alongside the real version. It is
  inert — `latest` points at the real version, so no consumer resolves it — but a
  2FA-bypass token cannot unpublish it. Publish from a token that can, or ignore
  it.

## Required setup

- An npm **automation token** with publish rights to the `sheeled` name, stored
  as the repository secret **`NPM_TOKEN`**.
- The `sheeled` name (and the five `sheeled-*` names) unclaimed on the npm
  registry. First publish claims them.

### Releasing

```sh
# 1. bump the workspace version in Cargo.toml, commit
# 2. tag and push
git tag v0.1.0 && git push origin v0.1.0
```

The tag triggers the binary release (GitHub Release + GHCR image) **and** the npm
publish together.

## Local dry run

Before the first real publish, validate the packaging without touching the
registry:

```sh
cd packages/npm
node set-version.js
npm pack --dry-run            # shows exactly what the meta-package would ship
(cd platform/linux-x64 && npm pack --dry-run)
```

`npm pack --dry-run` is the fastest way to catch a `files` mistake: it lists the
tarball contents and size. The meta-package should contain only `bin/`, `shim/`
and `README.md`; a platform package only `bin/` and `package.json`.

## Testing the family locally

Simulate an install without publishing: build the binaries for your host, drop
them into a platform package's `bin/`, point `node_modules` at the meta-package,
and run the launcher.

```sh
cargo build -p sheeled-cli -p sheeled-server
mkdir -p /tmp/sim/node_modules/sheeled-darwin-arm64/bin
cp target/debug/sheeled target/debug/sheeled-server /tmp/sim/node_modules/sheeled-darwin-arm64/bin/
printf '{"name":"sheeled-darwin-arm64","version":"0.1.0"}' > /tmp/sim/node_modules/sheeled-darwin-arm64/package.json
cp -r packages/npm /tmp/sim/node_modules/sheeled
node /tmp/sim/node_modules/sheeled/bin/sheeled.js scan "NIN 13478900989"
```

(Use your own `process.platform`-`process.arch` for the directory name.)

## What is *not* published

- The trained NER model (multi-GB). The npm binary runs with the gazetteer NER
  and rules out of the box; opt into an ONNX model at the server, per
  `docs/ner-and-content.md`.
- The Python validators — those go to PyPI as `sheeled-guardrails`, not npm.
