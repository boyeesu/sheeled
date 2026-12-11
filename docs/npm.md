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
sheeled-windows-x64
```

### Why the Windows package is `windows-x64`, not `win32-x64`

Node calls the platform `win32`, so the obvious package name would be
`sheeled-win32-x64`. **npm's spam filter refuses to create any new name with
that shape** — the `sheeled-` prefix with `win32` and `x64` together. The
rejection is real, deterministic and not a rate limit:

- it reproduces on an isolated first publish, and never clears on retry;
- it reproduces with a minimal `package.json` and **no files at all**, so it is
  the name and not the two multi-megabyte binaries;
- `sheeled-win32-…`, `sheeled-…-x64`, `sheeled-x64` and `sheeled-windows-x64`
  all publish normally — only the `win32`+`x64` pairing is refused.

The heuristic almost certainly exists to catch fake `*-win32-x64` binary
packages, and `sheeled-…` is an unlucky collision with it. Rather than wait on a
support ticket, the package is simply named `sheeled-windows-x64`.

Nothing else changes: the target is still `x86_64-pc-windows-msvc`, the
manifest still declares `"os": ["win32"], "cpu": ["x64"]` (those are Node's own
values), and `shim/platform.js` still keys off Node's `win32-x64` — only the
published npm name differs.

```js
// shim/platform.js
'win32-x64': 'sheeled-windows-x64',
```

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

All five platform packages and the meta-package are published; `latest` is
**0.2.1**.

| Version | What it is |
|---|---|
| `0.1.0` | first release; macOS arm64 only, and the POSIX binaries shipped non-executable |
| `0.2.0` | all five platforms, including the renamed `sheeled-windows-x64`; binaries still non-executable |
| `0.2.1` | **current** — the `chmod +x` fix, so the binaries actually run |

`0.1.0` and `0.2.0` install but fail with `EACCES` on macOS and Linux; use
`0.2.1` or later. The registry has no way to republish a version, so the fix
went out as a new one.

`npm install sheeled` works on macOS (arm64/x64), Linux (x64/arm64) and Windows
x64 — npm installs the one package matching your `os`/`cpu`.

Two packaging traps are worth knowing, both hit during these releases and both
now guarded in CI:

- **The executable bit does not survive the build/publish boundary.**
  `actions/upload-artifact` does not preserve file modes, so the binaries arrive
  as `0644` and npm packs that mode; the package then installs cleanly and dies
  with `EACCES` before `main`. The publish job `chmod +x`es the POSIX binaries
  and then asserts mode `755`, failing the job otherwise.
- **The Windows package must not be named `win32-x64`** (see above).

### Authentication: Trusted Publishing (OIDC)

CI publishes with **npm Trusted Publishing**, not a token. The publishing job
requests `id-token: write`; the npm CLI exchanges that short-lived OIDC token
for a publish credential. There is no long-lived secret in the repository and
nothing to rotate.

This replaced an `NPM_TOKEN` automation token, which npm **retires for direct
publishing in January 2027**. That token had two further drawbacks observed
here: a 2FA-bypass token **cannot unpublish or edit settings**, so it could do
nothing but publish.

Two gotchas if this is ever re-created:

- The trust relationship lives on npmjs.com under each package's settings, and
  is **not** verified when saved. It must name this repository and the exact
  filename `npm-publish.yml`; every field is case-sensitive, and a mismatch only
  shows up as an `ENEEDAUTH` failure at publish time.
- npm requires **Node ≥ 22.14 and npm ≥ 11.5.1** for OIDC. The workflow pins
  22.14 for that reason; a lower version silently has no OIDC support.
- Because the repo and packages are public, npm attaches a **provenance
  attestation** automatically. No `--provenance` flag is needed.

### A placeholder version may appear

A first publish through some npm versions records a `0.0.0-stage` placeholder
alongside the real version. It is inert — `latest` points at the real version,
so no consumer resolves it. Current versions carry none.

## Required setup

- A **Trusted Publisher** configured on npmjs.com for each of the six packages,
  naming this repository and `npm-publish.yml`.
- The `sheeled` name (and the five `sheeled-*` names) claimed on the npm
  registry.

### Releasing

```sh
# 1. bump the workspace version in Cargo.toml, commit
# 2. tag and push
git tag v0.2.2 && git push origin v0.2.2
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
