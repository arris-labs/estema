# Changelog

## Unreleased

- Capture a historical generated entity as a persistent Rust reference recipe
  and replay it against current results with scoped reference diagnostics.
- Rebuild a fixed Rust feature graph with keyed evaluators, cached results,
  parameter edits and named inputs resolved from reference recipes.
- Report failed and blocked features alongside successful rebuilds. Read
  diagnostics through `RebuildReport::statuses` and retained outputs through
  `Runtime::stale_result`. An interrupted rebuild preserves the committed
  snapshot and leaves the pending changes ready to retry.
- Verify Rust reference replay claims independently with the workspace's
  `estema-check` crate, including candidate order and loss or ambiguity blame.

## 0.1.0

- Provide a deterministic regeneration planner in Rust and Python.
