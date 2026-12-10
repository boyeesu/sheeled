# sheeled (npm)

> A guardrail for AI in Africa — detect African PII and enforce per-country
> data-protection and cross-border transfer rules in front of any AI gateway.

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

# Evaluate a cross-border transfer (offline Rego policy)
sheeled check --from NG --to KE
# -> { "decision": "BLOCK", "reason": "no lawful basis for transfer" }

# Run the guardrail server
sheeled-server --bind 0.0.0.0:8081 --origin NG
```

See the [main README](https://github.com/boyeesu/sheeled#readme) for the full
surface — the HTTP API, the LiteLLM Generic Guardrail contract, the
OpenAI-compatible proxy, the Envoy `ext_proc` service, and the country packs.

## Use as a library

The binary is also a server. To guard a Node app, point it at `sheeled-server`:

```js
// Start once: `sheeled-server --origin NG --destination KE`
const res = await fetch('http://localhost:8081/evaluate', {
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify({ text: userInput, destination: 'KE' }),
});
const decision = await res.json();      // { count, findings: [...] }
```

Or proxy your model calls through it as an OpenAI-compatible gateway
(`POST http://localhost:8081/v1/chat/completions`), and it guards both the
request and the response.

## Supported platforms

| OS | Architecture | Package |
|---|---|---|
| macOS | arm64 (Apple silicon) | `sheeled-darwin-arm64` |
| macOS | x64 (Intel) | `sheeled-darwin-x64` |
| Linux | x64 | `sheeled-linux-x64` |
| Linux | arm64 | `sheeled-linux-arm64` |
| Windows | x64 | `sheeled-windows-x64` |

> **Why `windows-x64` and not `win32-x64`?** npm's spam filter refuses to create
> any new name pairing the `sheeled-` prefix with `win32` and `x64` together — it
> reproduces on an empty `package.json` and never clears on retry, while
> `sheeled-win32-…`, `sheeled-…-x64` and `sheeled-windows-x64` all publish
> normally. So the package is named `sheeled-windows-x64`. Nothing else changes:
> the manifest still declares `"os": ["win32"]`, and the launcher still keys off
> Node's `win32-x64`.

The Linux binaries are built on native Linux runners and are **glibc**-linked.
They run on any standard glibc distribution (Debian, Ubuntu, RHEL, and the
official `node:*` images). They do **not** run on musl-based images such as
Alpine — a glibc-linked binary fails in the dynamic loader there, before `main`.
If you deploy on Alpine, use the container image (`ghcr.io/boyeesu/sheeled`)
or build from source. On an unsupported platform the launcher prints a clear
message and exits non-zero.

## How the platform packages work

`npm install sheeled` pulls in the platform packages as
`optionalDependencies`; npm installs **only the one matching your `os`/`cpu`**
and silently skips the rest. The `bin/sheeled.js` launcher resolves the
installed package and execs its binary, forwarding args, stdio and the exit
code. This is the same distribution shape as esbuild, Biome and swc.

If your install disabled optional dependencies (`--no-optional` / `--omit=optional`),
the platform package is missing and the launcher tells you to reinstall.

## License

Apache-2.0. See [LICENSE](https://github.com/boyeesu/sheeled/blob/main/LICENSE).
