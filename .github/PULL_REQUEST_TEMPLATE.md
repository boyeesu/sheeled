<!--
Thanks for the PR. Keep the description honest and specific — reviewers read
the "why" far more carefully than the "what". Delete sections that do not apply.
-->

## What this changes

<!-- One or two sentences. What does it do, in the imperative? -->

## Why

<!-- The problem, the bug, or the legal/technical reason. Link an issue if there is one. -->

Closes #

## How it was tested

<!--
Which gate did you run, and what does the new test prove? Paste the commands.
-->

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p sheeled-ner --features onnx
```

## Checklist

- [ ] One idea per PR; no unrelated refactor.
- [ ] Tests added or updated, and they fail without this change.
- [ ] `cargo fmt`, `clippy -D warnings`, and `cargo test` all pass locally.
- [ ] New detection logic has **positive *and* negative** fixtures.
- [ ] Each identifier format and legal rule cites a **named source**.
- [ ] No **real** personal data in code, tests, or fixtures (synthetic only).
- [ ] Docs updated if behaviour or coverage changed (README, `docs/`).
- [ ] No new heavyweight dependency without justification above.

## Notes for the reviewer

<!--
Trade-offs rejected, follow-ups you deliberately left out, anything you are
unsure about. Telling a reviewer where you are uncertain is a strength.
-->
