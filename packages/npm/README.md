# sheeled (npm)

<p align="center">
  <img src="https://raw.githubusercontent.com/boyeesu/sheeled/main/assets/sheeled-logo.png" alt="Sheeled — a guardrail for AI in Africa" width="360">
</p>

> A guardrail for AI in Africa — detect African PII and leaked secrets in front
> of any AI gateway.

This package installs the prebuilt **`sheeled`** CLI and **`sheeled-server`**
binary for your platform. It is a thin launcher: the real work is the Rust
binary, compiled for your OS and architecture and shipped as an optional
dependency. No Rust toolchain, no compilation.

## Install

```sh
npm install -g sheeled        # global: gives you `sheeled` and `sheeled-server`
npx sheeled --help            # or run without installing
```

## Use

```sh
# Detect African PII
sheeled scan "Customer NIN 13478900989, account 0123456785, phone +2348021234567."

# Redact it
sheeled redact "NIN 13478900989 account 0123456785"

# Detect a credential — matched on format, any surface
sheeled scan "key sk-proj-AbCd1234EfGh5678IjKl9012MnOp"

# Run the guardrail server
sheeled-server --bind 0.0.0.0:8081 --enforcement block
```

See the [main README](https://github.com/boyeesu/sheeled#readme) for the full
surface — the HTTP API, the LiteLLM Generic Guardrail contract, the
OpenAI-compatible proxy, the Envoy `ext_proc` service, and the country packs.

## Use as a library

The binary is also a server. To guard a Node app, point it at `sheeled-server`:

```js
// Start once: `sheeled-server --bind 0.0.0.0:8081`
const res = await fetch('http://localhost:8081/evaluate', {
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify({ text: userInput }),
});
const decision = await res.json();      // { count, findings: [...] }
```

Or proxy your model calls through it as an OpenAI-compatible gateway
(`POST http://localhost:8081/v1/chat/completions`), and it guards both the
request and the response.

## Supported platforms

| OS | Architecture | Binary in the package |
|---|---|---|
| macOS | arm64 (Apple silicon) | `bin/darwin-arm64/` |
| macOS | x64 (Intel) | `bin/darwin-x64/` |
| Linux | x64 | `bin/linux-x64/` |
| Linux | arm64 | `bin/linux-arm64/` |
| Windows | x64 | `bin/windows-x64/` |

All five ship **in this one package**. The launcher picks the one matching your
machine (`bin/sheeled.js` → `shim/platform.js`) and execs it, forwarding args,
stdio and the exit code. The directory is named `windows-x64` rather than
`win32-x64` for readability; the key it maps from is still Node's own
`process.platform`, i.e. `win32-x64`.

The Linux binaries are built on native Linux runners and are **glibc**-linked.
They run on any standard glibc distribution (Debian, Ubuntu, RHEL, and the
official `node:*` images). They do **not** run on musl-based images such as
Alpine — a glibc-linked binary fails in the dynamic loader there, before `main`.
If you deploy on Alpine, use the container image (`ghcr.io/boyeesu/sheeled`)
or build from source. On an unsupported platform the launcher prints a clear
message and exits non-zero.

## Why one package, not one per platform

The conventional shape for a tool with a native binary (esbuild, Biome, swc) is
a meta-package plus one package per platform, wired together with
`optionalDependencies`, so npm installs only the matching one. **This package
deliberately does not do that.** Everything ships in `sheeled` itself.

The trade:

| | One package (this) | Meta + 5 platform packages |
|---|---|---|
| Download per install | **~26 MB** (all platforms) | ~5 MB (one platform) |
| Packages to publish | **1** | 6 |
| Trusted Publishers to configure | **1** | 6 |
| Release moving parts | **1 publish step** | 5 builds + 6 publishes |

So it costs every user roughly 21 MB of download to save the maintainer a
one-time setup and a more complex release. That was chosen on purpose: one
package is much harder to get wrong, and a half-published family (some platforms
live, others missing) is not a failure mode that exists here.

If per-platform downloads matter, reverting to the split is a contained change —
`shim/platform.js` is the only file that needs to know the difference.

## Broken installs

Because the binary ships inside the package, the launcher can tell the failure
modes apart and say which one happened:

- **Unsupported platform** — lists what is supported and points at Docker.
- **Binary missing** — an incomplete install; tells you to reinstall, and prints
  the path it expected.
- **Binary not executable** — should not happen (the published tarball sets mode
  `755`), but names the `chmod +x` that fixes it rather than surfacing a bare
  `EACCES`.

## License

Apache-2.0. See [LICENSE](https://github.com/boyeesu/sheeled/blob/main/LICENSE).
