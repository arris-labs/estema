# Plan: native-wasm-report-parity

- Started: 2026-12-05
- Milestone: [Cycle 1 runtime parity](../ROADMAP.md#cycle-acceptance-progress)
- Origin: Maintainer request

## Goal

Run the shared geometry-free fillet replay on native Rust and wasm32 and
require identical canonical report digests.

## Non-goals

The weak-provenance adapter and kernel-backed consumer fixtures are separate
milestones.

## Design deltas

A dev-only Cargo example uses the existing Rust fixture and shared JSON
expectations. It emits compact JSON with stable object keys and preserves
array order. Run the same executable source on native and wasm32-wasip1
under Wasmtime. Hash the emitted bytes on the host. The public API, stored
graph format and wasm32-unknown-unknown core target stay as they are.

The checker test and example share the incremental sweep and JSON
expectation checks. Report JSON includes dispatch, dirty features,
reference claims with result scopes, and typed statuses with revisions.

## Steps

- [x] Step 1 **[2]** — Implement the replay and canonical report example.
  Run it on native and wasm32-wasip1 and compare its output.
- [x] Step 2 **[1]** — Add the digest comparison to the local gate with a
  report diff on mismatch. Run the standalone parity script and full gate.

## Acceptance

Replay all shared JSON variants incrementally and fresh, check dispatch and
ordered candidates, and compare reports with shuffled feature storage.
Include reversed split provenance, lost-reference blame and last origin,
and typed failed/blocked statuses including stale revisions. Verify that
`tools/check-report-parity.sh` prints a matching SHA-256 digest and
`tools/check.sh` succeeds.

## Docs to update on completion

Update the roadmap, architecture, contributor gate prerequisites and
AGENTS.md with the verified parity and outstanding weak-provenance work.

## Open questions

None.
