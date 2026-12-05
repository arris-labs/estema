# Plan: cycle-1-weak-provenance-adapter

- Started: 2026-12-05
- Milestone: [Cycle 1 runtime parity](../ROADMAP.md#cycle-acceptance-progress)
- Origin: [SEED §5 provenance and §6 acceptance item 4](../../SEED.md#5-the-evaluator-and-reference-contracts), and the maintainer's plan request

## Goal

Replay the saved edge 70 pick against a pad rebuilt with coarse origin
history. Rust and the installed Python wheel report ordered alternatives
`[83, 82]` with blame on pad 20 and block fillet 30. The independent
checker verifies the claim, and the native and Wasm replay reports include
the case in a matching digest.

## Non-goals

Kernel-backed Arris and Laman fixtures, public `Modified` and `Deleted`
relations, generalized adapter APIs, and capture or repair of a pick made
on the ambiguous result.

## Design deltas

Add a test-only converter for a mock pad history that supplies ordered
outputs and lists the plausible sketch origins of each output. Use the
existing `Generated` relation for this pad because its edges and faces
are generated from sketch entities. For each history entry, emit one row
per listed origin in encounter order, with the origin scoped to the
actual current sketch result supplied to the evaluator. Preserve output
order across rows and let replay deduplicate. The converter uses only
the mock's history and never infers an origin from kind or signature.
[Generated records](../adr/0001-generated-reference.md#decision)

The fixture uses the existing historical capture and exact signature
comparison. Rust and Python construct the adapter records independently
and consume the same expected reports. The fixture lives with the
consumer-side mock. Public Rust and Python API delta, authored v1 graph
and recipe format delta, production resolver and checker algorithm delta,
and package dependency delta are all zero. The existing ADRs cover the
behavior, so this plan adds a worked example without a new ADR.
[Signatures](../adr/0002-split-signature.md#decision) ·
[Persistence](../adr/0004-authored-graph-persistence.md#decision) ·
[Python evaluator records](../adr/0005-python-runtime.md#records-capture-and-replay)

### Fixture

Capture the existing signed pick on pad edge 70. Prepare the 12 mm
diameter, 8 mm pad height head with fillet 30 current on edge 91. Change
only the pad height to 12 mm for the `weak_provenance` variant. Sketch
10's cached `circle` and `other` roles bind entities 9 and 11 respectively.
The inventory contains these four distinct outputs. The history supplies
the following entries in order.

| Pad output | Kind | Plausible sketch origins | Signature |
| --- | --- | --- | --- |
| 83 | edge | [11, 9] | 0 |
| 86 | face | [9] | — |
| 82 | edge | [9] | 0 |
| 83 (repeated history entry) | edge | [9] | 0 |
| 92 | edge | [11] | 0 |

Use the existing `pad.rim.centroid_x_um.v1` schema. The additional
plausible association puts 83 on the selected lineage, where it ties
with 82. Face 86 fails the kind filter, repeated edge 83 appears once,
and the matching signature on edge 92 is outside the selected lineage.
For a control, remove only the associations of 83 with origin 9 from
the recorded facts. The records still account for every output, and
the same recipe resolves 82 with candidates `[82]`.

The Rust mock retains its origin-first tables for the existing variants.
The weak variant uses an output-first table, and the precise control
copies its emitted record and removes the two `9 → 83` rows.
The Python mock expands its output-first table into singleton output
lists and passes these through the existing typed `Generated` construction.

## Steps

- [x] Step 1 **[2]** — Add the ordered mock history converter in
  `tests/fixtures/first_referenced_fillet.rs` and the `weak_provenance`
  expectation in `tests/fixtures/first_referenced_fillet.json`. Use the
  existing `tests/fixtures/fillet_replay.rs` harness for a focused Rust
  test in `tests/first_referenced_fillet.rs`. Assert the emitted ordered
  rows and their cached sketch scope, the runtime outcome and stale
  result, and the precise-origin control from the same inventory and
  signatures. Restore the pad height and verify dispatch `[20, 30]` and
  resolution to edge 91. Run
  `cargo test --locked --test first_referenced_fillet weak_provenance`.
- [x] Step 2 **[2]** — Extend the persistence sweep in
  `crates/estema-check/tests/first_referenced_fillet.rs` to verify the
  weak claims on the incremental and reloaded graphs. Require
  `CheckError::Mismatch` with the original derived claim for a false
  winner (83), an omitted candidate, reversed order, and wrong blame
  (10). Confirm that the checker accepts the precise-origin control
  against its own records. Run
  `cargo test --locked -p estema-check --test first_referenced_fillet persistence_replay`.
- [x] Step 3 **[2]** — In `tests/python/test_runtime.py`, implement the
  coarse-history conversion with the installed wheel's typed
  `Generated` records. Let the shared sweep drive the incremental
  rebuild, standalone comment replay, and save/load with fresh callbacks.
  Check emitted row order and scopes as well as the shared outcomes.
  Run `tools/check-python.sh -k weak_provenance`.
- [x] Step 4 **[1]** — Verify that the shared variant loop in
  `examples/report_parity.rs` includes the weak case for incremental and
  fresh rebuilds with both ordinary and shuffled feature input. Inspect
  the native report for the expected case and run
  `tools/check-report-parity.sh` and `tools/check.sh`. Record the shared
  digest as verification evidence for retirement.

The parity example runs the shared sweep with ordinary and shuffled feature
input and compares the full reports. The native `weak_provenance` case
dispatches `[20]` incrementally and `[10, 20, 40]` on a fresh rebuild.
Both claims carry pad 20's current scope, source `(10, circle)`, ordered
candidates `[83, 82]` and ambiguity at pad 20. Fillet 30 is blocked on
`rim`, with a stale revision only in the incremental run.
`tools/check-report-parity.sh` and `tools/check.sh` passed with matching
native and Wasm report SHA-256
`985257d7729c6cb8e155ca015b2763a3f0869d423123e5b6274a925befdda11f`.

## Acceptance

- For the height edit, the affected set is `[20, 30]`. The report and
  callback log show `[20]`. Pad 20 is current, sketch 10 and feature 40
  reuse their current results, and fillet 30 is blocked on unresolved
  input `rim`. Its previous output and revision are visible as stale.
- The claim carries caller ID `fillet rim`, the current pad result
  scope, source `(10, circle)`, candidates `[83, 82]` and
  `Ambiguous { at: 20 }`. Standalone replay of the pending comment
  reports the same scope, source, candidates and blame under
  `widen pad comment`, with zero parameter writes and callback calls.
- Save and reload with fresh evaluators. The authored recipe round-trips,
  the fresh affected set is `[10, 20, 30, 40]`, and the report and callback
  log show `[10, 20, 40]`. Compare current outputs and the claim apart
  from run-local revisions. The fresh fillet is blocked with no stale
  revision. The checker accepts both claims and the control, and rejects
  each corrupted claim in step 2.
- The installed wheel reproduces the shared expectations. Native and
  Wasm reports agree across ordered and shuffled graph input and have
  matching digests including the weak case's dispatch order, scoped
  claim and blocked status. The existing geometry-free gate passes.

## Docs to update on completion

- [Roadmap](../ROADMAP.md#cycle-acceptance-progress) and
  [AGENTS.md](../../AGENTS.md#current-state) record the completed weak
  replay, verified commit and matching digest where applicable, and
  point to the remaining kernel-backed consumer fixtures.
- [Architecture](../ARCHITECTURE.md#native-and-wasm-replay-verification)
  records coverage of the weak case. [Data model](../DATA-MODEL.md)
  explains the coarse origin mapping and resulting ambiguity beside the
  existing lineage examples.

## Open questions

None for this plan. The
[first referenced fillet idea](../ideas/first-referenced-fillet.md#decision-for-the-human)
retains the open split-piece capture and authored deletion decisions.
