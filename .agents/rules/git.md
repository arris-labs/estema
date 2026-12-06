# Git and verification

- Stage only the current change. For planned work, make one commit per
  checked step with subject `type(scope): summary (plans/<slug> step N)`.
  Keep the history linear. Push, publish and land only with authorization.
- Run the step's focused checks before ticking it. Run `tools/check.sh`
  for code retirement and release preparation, plus the plan's acceptance.
  For tooling and docs, exercise the affected entry points and links.
- The gate checks Rust formatting, Clippy, workspace tests and doctests,
  the Wasm core build, and native/Wasm replay report parity. It also runs
  the README example and Python tests against an installed wheel.
- Optional per-clone setup is `git config core.hooksPath .githooks`.
  The gate needs `uv`, Clippy, rustfmt, `wasmtime` and `sha256sum` on
  `PATH`. Install both Rust targets with
  `rustup target add wasm32-unknown-unknown wasm32-wasip1`.
  The commit hook checks staged whitespace and Rust formatting when staged
  Rust files change. The push hook runs the gate against each distinct
  outgoing commit tip in a temporary detached worktree.
- Record consumer-visible changes in `CHANGELOG.md` under `Unreleased`
  and explain any breaking API or stored-data change and its migration.
  Release preparation verifies the package artifacts. Confirm the
  repository's publication mechanism before using a tag to publish.
- The [release workflow](../../.github/workflows/release.yml) runs on
  `v*` tags. Configure GitHub Trusted Publishing for `estema` on both
  registries with owner `arris-labs`, repository `estema`, and workflow
  filename `release.yml`. Use the `crates-io` environment on crates.io and
  `pypi` on PyPI. Each requires maintainer approval after verification.
  To retry an existing tag, dispatch the workflow from `main` with that
  tag and select the registries still pending.
