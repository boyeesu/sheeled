# Publishing Sheeled to npm

Sheeled ships to npm as **a single package**, `sheeled`, carrying every
platform's prebuilt native binary under `bin/<platform>/`. An npm user never
needs a Rust toolchain — the launcher picks their binary and execs it.

```
sheeled                     # the one published package
├── bin/sheeled.js          # the `sheeled` bin entry
├── bin/sheeled-server.js   # the `sheeled-server` bin entry
├── bin/darwin-arm64/       # sheeled, sheeled-server   (added by CI)
├── bin/darwin-x64/
├── bin/linux-x64/
├── bin/linux-arm64/
├── bin/windows-x64/
└── shim/                   # platform detection + spawn logic
```

`shim/platform.js` maps Node's `process.platform`-`process.arch` to the
directory. Windows maps `win32-x64` → `windows-x64`, which is the one name that
does not match its key, for readability.

### Why one package, not the usual family

The conventional shape for a tool with a native binary — esbuild, Biome, swc,
oxlint — is a meta-package plus one package per OS/architecture wired together
with `optionalDependencies`, so npm installs only the matching one. Sheeled
**deliberately does not** do that.

| | One package (this) | Meta + 5 platform packages |
|---|---|---|
| Download per install | **~26 MB** (all five binaries) | ~5 MB (one binary) |
| Packages to publish | **1** | 6 |
| Trusted Publishers to configure | **1** | 6 |
| Release moving parts | **1 publish** | 5 builds + 6 publishes |

The cost is real and deliberate: every user downloads ~21 MB more than they
need, in exchange for a release pipeline that is much harder to get wrong and
has no half-published failure mode (some platforms live, others missing). The
earlier split design did in fact ship in a half-published state — several
platforms absent — which is what motivated collapsing it.

**Reverting** is a contained change: `shim/platform.js` is the only file that
needs to know the layout, so restructure `bin/`, change its table, and restore
the per-platform `optionalDependencies`.

### A note on npm package-name filtering

An earlier iteration published `sheeled-darwin-arm64` and friends, and the
Windows one could not be named `sheeled-win32-x64` at all: npm's spam filter
refuses any new name pairing a `sheeled-` prefix with `win32` and `x64`
together. It reproduces on an empty `package.json` and never clears on retry,
while `sheeled-win32-…`, `sheeled-…-x64` and `sheeled-windows-x64` all publish
normally. That is moot now that there is one package named `sheeled`, but it is
recorded here because it will bite again if the family layout is ever restored.

## Why not WASM or a JS port?

Sheeled is a Rust engine with (optionally) an ONNX runtime. Shipping it as
native binaries keeps a single source of truth and avoids a second, drifting
implementation. The npm package is **only a distribution channel** — it does not
reimplement any detection logic.

## How resolution works

1. `npm install sheeled` installs the one package, which already contains every
   platform's binary under `bin/<platform>/`.
2. On run, `bin/sheeled.js` maps `process.platform`/`process.arch` to that
   directory (`shim/platform.js`) and `spawnSync`s the binary with
   `stdio: inherit`, forwarding argv and the exit code verbatim.
3. The launcher distinguishes its failure modes and says which occurred: an
   **unsupported platform** (lists what is supported, points at Docker), a
   **missing binary** (an incomplete install; prints the expected path), or a
   **non-executable binary** (should not happen; names the `chmod +x`). It never
   falls back to `cargo build` and never downloads anything outside the npm
   registry.

The Linux binaries are built on native Linux runners and are **glibc**-linked.
They run on any standard glibc distribution; they do **not** run on musl
(Alpine) images, where a glibc-linked binary fails in the dynamic loader before
`main`. There is no separate musl binary yet — that is a deliberate deferral (a
musl target needs its own runner and toolchain), not an oversight. An Alpine
deployment should use the container image or build from source.

## Versioning

The npm package version is kept in lockstep with the Cargo workspace version:

```sh
node packages/npm/set-version.js          # reads [workspace.package] version
node packages/npm/set-version.js 0.4.0    # or set explicitly
```

There is only one package, so there are no inter-package pins to keep aligned —
the failure mode where a launcher expects a binary version that was never
published does not exist here.

## Release pipeline

`.github/workflows/npm-publish.yml` runs on a `v*` tag (and on manual dispatch).
It is a two-job pipeline:

1. **build** — a matrix over the five targets builds `sheeled` and
   `sheeled-server` on a matching runner, stages each pair into
   `packages/npm/bin/<platform>/`, and uploads it as an artifact.
2. **publish** — downloads every artifact, places the binaries into the package,
   restores the executable bit, runs `set-version.js`, and publishes once.
   Re-running is idempotent: publishing a version already on the registry is
   treated as success.

A build leg that fails leaves its directory empty, so that platform is simply
absent from the release and the launcher reports it — the other platforms still
publish, and there is no half-published family to reason about.

### Publish status

`latest` is **0.4.2**, the single `sheeled` package.

| Version | What it is |
|---|---|
| `0.1.0` | first release; macOS arm64 only, and the POSIX binaries shipped non-executable |
| `0.2.0` | all five platforms, as a family of six packages; binaries still non-executable |
| `0.2.1` | the `chmod +x` fix, so the binaries actually run |
| `0.3.0` | **the single-package model**: one `sheeled`, all five platforms inside it |
| `0.3.1` | the server's OpenAI-compatible proxy also guards the model's reply (a credential or PII the model returned was not scanned in `0.3.0` and earlier) |
| `0.4.0` | detection-only. The residency feature is gone: no `--origin`/`--destination`, no `x-sheeled-*` headers, and no `sheeled check` subcommand |
| `0.4.1` | three fail-opens on the `--enforcement redact` path. `redact` did not redact through the OpenAI proxy (prompt and reply both kept their PII); the API reported `GUARDRAIL_INTERVENED` while returning the payload unchanged; and `redact` + `--mode report` is now refused at startup as self-contradictory |
| `0.4.2` | **current** — the same refusal moved onto `SheeledGuardrail` so library embedders get it too, and `GET /packs` now reports each pack's `entities` as documented (it previously returned only `code`). Detection is unchanged |

`0.1.0` and `0.2.0` install but fail with `EACCES` on macOS and Linux; use
`0.3.0` or later. **`0.4.0` is a breaking change**: if you set `--origin` or
`--destination` in a deployment, or sent the
`x-sheeled-destination`/`x-sheeled-origin` headers, those are gone. A payload is
now blocked purely on detection, and `--enforcement block` is the default. The
retired headers are ignored rather than rejected, so an upgrade does not start
erroring — it just stops having an effect.

`--enforcement` itself is unchanged and still selects `block`/`redact`/`observe`;
what went away is the policy mapping that once used it to pick a jurisdiction.
**`0.4.1` is a fix release for `0.4.0` only**: it changes nothing under the
default `--enforcement block`, but if you ran `0.4.0` with `--enforcement redact`,
upgrade — that deployment forwarded personal data unredacted and said nothing.
Running `0.4.1` with `--enforcement redact --mode report` now exits at startup
rather than serving traffic that is not redacted.

Before `0.3.1`, `sheeled-server`'s OpenAI-compatible proxy only scanned the
request, so a reply that contained PII or a credential was passed back to the
caller unchecked. The CLI (`sheeled scan`, `redact`) was never affected — only
the proxy. The registry has no way to republish a version, so each fix goes out
as a new one.

The difference is directly observable, against a stub upstream that returns PII
in its reply:

| Version | A reply containing `Customer NIN 13478900989, account 0123456785.` |
|---|---|
| `0.3.0` | **allowed** — the string is returned to the caller |
| `0.3.1` | **blocked** — the reply is scanned and the PII in it is caught |

The **packaging model changed at 0.3.0**: earlier versions were a family of six
`sheeled-<platform>` packages. Those five are deleted from the registry; the
single package supersedes them.

Two packaging traps are worth knowing, both hit during these releases and both
now guarded in CI:

- **The executable bit does not survive the build/publish boundary.**
  `actions/upload-artifact` does not preserve file modes, so the binaries arrive
  as `0644` and npm packs that mode; the package then installs cleanly and dies
  with `EACCES` before `main`. The publish job `chmod +x`es the POSIX binaries
  and then asserts mode `755`, failing the job otherwise.
- **npm's name filter blocks `sheeled-win32-x64`** (see above).

### Authentication: Trusted Publishing (OIDC)

CI publishes with **npm Trusted Publishing**, not a token. The publishing job
requests `id-token: write`; the npm CLI exchanges that short-lived OIDC token
for a publish credential. There is no long-lived secret in the repository and
nothing to rotate.

This replaced an `NPM_TOKEN` automation token, which npm **retires for direct
publishing in January 2027**. That token had two further drawbacks observed
here: a 2FA-bypass token **cannot unpublish or edit settings**, so it could do
nothing but publish.

Three gotchas, all of which cost a failed release here:

- The trust relationship lives on npmjs.com under the package's settings, and is
  **not** verified when saved. It must name this repository and the exact
  filename `npm-publish.yml`; every field is case-sensitive.
- npm requires **Node ≥ 22.14 AND npm ≥ 11.5.1**. Pinning Node alone is not
  enough: Node 22.14 bundles npm 10.x, which has no OIDC support, and the
  failure is a **bare `404 Not Found` on `PUT /sheeled`** — not an auth error,
  because npm falls back to requesting anonymously. The workflow installs
  `npm@^11.5.1` explicitly and asserts the version, so a future floor change
  fails with a clear message instead of that 404.
- A new connection must complete a real publish within **2 days** or it expires
  and cannot be edited. Ours showed "Status: Pending validation" until the first
  `v0.3.0` publish, then "Status: Valid".
- Because the repo and package are public, npm attaches a **provenance
  attestation** automatically. No `--provenance` flag is needed.

### A placeholder version may appear

A first publish through some npm versions records a `0.0.0-stage` placeholder
alongside the real version. It is inert — `latest` points at the real version,
so no consumer resolves it. Current versions carry none.

## Required setup

- A **Trusted Publisher** configured on npmjs.com for `sheeled`, naming this
  repository and `npm-publish.yml`. One package, so one publisher.
- The `sheeled` name claimed on the registry.

### Releasing

```sh
# 1. bump the workspace version in Cargo.toml
# 2. align the npm package to it and commit both
node packages/npm/set-version.js
git commit -am "chore(release): 0.4.2"
# 3. tag and push — the tag is what releases
git tag v0.4.2 && git push origin main v0.4.2
```

The tag triggers the binary release (GitHub Release + GHCR image) **and** the npm
publish together. The publish job runs `set-version.js` itself before packing, so
the npm version cannot drift from the workspace version even if step 2 is
skipped — committing it just keeps the repository consistent with what shipped.

Publishing is **asynchronous**: a green publish job means npm accepted the
upload, not that the package is installable. The tarball can 404 for several
minutes while it propagates, so verify by installing:

```sh
npm install sheeled@<version>     # the only check that proves it landed
```

## Local dry run

Before a real publish, validate the packaging without touching the registry:

```sh
cd packages/npm
node set-version.js
npm pack --dry-run            # lists exactly what would ship
```

`npm pack --dry-run` is the fastest way to catch a `files` mistake: it lists the
tarball contents and size. The package should contain `bin/` (the entry scripts,
the shim, and one directory per platform), `shim/` and `README.md` — and nothing
else. A `.gitkeep` appears in each platform directory; those are the
empty-directory placeholders and ship as zero-byte files, which is harmless.
Confirm the POSIX binaries would carry mode `755`.

## Testing locally

Build the binaries for your host, drop them into the package's platform
directory, pack, and install the tarball into a scratch project. Installing the
tarball (rather than running the launcher in place) is what actually exercises
the `files` list and the executable bit.

```sh
cargo build -p sheeled-cli -p sheeled-server
d=packages/npm/bin/$(node -p "process.platform==='win32'?'windows-x64':process.platform+'-'+process.arch")
mkdir -p "$d"
cp target/debug/sheeled target/debug/sheeled-server "$d/"
chmod +x "$d"/sheeled "$d"/sheeled-server

cd packages/npm && npm pack
cd /tmp && rm -rf sim && mkdir sim && cd sim
npm init -y >/dev/null
npm install "/path/to/packages/npm/sheeled-0.4.0.tgz"
npx --no-install sheeled scan "NIN 13478900989"
```

## What is *not* published

- The trained NER model (multi-GB). The npm binary runs with the gazetteer NER
  and rules out of the box; opt into an ONNX model at the server, per
  `docs/ner-and-content.md`.
- The Python validators — those go to PyPI as `sheeled-guardrails`, not npm.
