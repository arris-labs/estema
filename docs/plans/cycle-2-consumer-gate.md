# Plan: Cycle 2 consumer-gate replay

- Started: 2026-12-06
- Milestone: [Cycle 2 — the consumer gate](../ROADMAP.md#cycle-2--the-consumer-gate)
- Origin: [Consumer-gate idea, option A and Round 1](../ideas/cycle-2-consumer-gate.md#decision)

## Goal

Record a headless edit sequence through ArriX's document command and
evaluation boundary. Replay its authored edits and selection facts through
Estema's Rust runtime and installed Python wheel. A historical pick of
counterbore floor 3 must keep its instance identity while the client seeks
confirmation for a shared diameter edit. Removing copy 3 blocks its datum.
Explicitly repairing the datum to copy 1 keeps it on copy 1 through regrowth
and save and reload. The same replay exercises insertion, reorder,
suppression, deletion and rollback, with checked reports and call counts.
[Charter acceptance](../../SEED.md#6-core-features-and-acceptance)

## Non-goals

Client UI and chat model integration, publication, scheduler changes,
per-instance diameter overrides, a policy for deleting referenced producers,
and new recipe encoding for particular pieces of a split.

## Design deltas

- The client records the historical pick, confirmation, parameter target and
  explicit replacement. Estema receives authored edits and scoped recipes.
  Keep the source recorder and ArriX geometry outside the Estema package
  and keep the committed replay fixture geometry-free.
- Start with `GeneratedFromRole`. Feature 10 supplies the source hole and
  plate, 20 binds stable instance roles, 30 produces the floors, 40 consumes
  a floor for its datum, and independent feature 90 is cached. Start with
  authored order `[90, 10, 20, 30, 40]` so 90 stays in the active prefix
  at marker 20. Use the
  source recording to verify that this projection preserves the instance
  identity. Record the mapping and the exact missing role, candidates and
  blame in the fixture. The projected example has no copy-3 role at count 2,
  so loss blames 20 with an empty candidate list and no last matched entity.
- The [source recording](../../tests/fixtures/consumer_gate.json) projects
  ArriX's hole 7 and plate 4 to 10, and its combined pattern-and-cut 8 to
  20 and 30. The floor's revolve root and instance step supply role
  `counterbore_floor.copy.<index>` on 20. The boolean generation step
  supplies its generated face on 30. Count includes the source hole and
  ArriX numbers the copies from 1 to count minus 1. Rolling back to 20 in
  Estema corresponds to ArriX's exclusive cutoff before 8. The native
  diagnostic records suggested re-picks separately from Estema's lineage
  candidates. The datum remains on role `counterbore_floor.copy.1` after
  copy 3 returns and after reloading the saved document.
- Add Rust runtime methods and equivalent Python bindings for positional
  insertion, moving an existing feature to a position in the final authored
  order, removal of an unused feature and replacing the recipe of an
  existing named input. The intended entry points are
  `insert_feature(index, feature)`, `reorder_feature(id, index)`,
  `remove_feature(id)` and `set_reference(id, name, recipe)`. The last
  method retains the input's map key and caller reference ID.
- Use typed edit errors with caller IDs and structured Python payloads.
  Validate the complete candidate graph and authored order before mutating
  authored state. Preserve the committed snapshot on interruption and
  invalid edits. Keep the existing planner and evaluator entry points.
  Preserve v1 authored graph and existing recipe compatibility. A save
  captures pending edits, and current and stale results stay in the
  committed runtime snapshot.
- Document the settled structural edit and named-input replacement contract
  in an ADR with the recorded cases. Deleting a feature that an authored
  dependency or recipe still requires would leave an invalid graph, so
  the narrow removal operation rejects it. A future delete-and-rewire or
  cascade policy remains a separate decision. Require the caller to move
  the rollback marker before removing the feature it names. Check the
  applicable [activation](../adr/0003-authored-activation.md),
  [persistence](../adr/0004-authored-graph-persistence.md) and
  [Python runtime](../adr/0005-python-runtime.md) contracts.

## Steps

- [x] Step 1 **[3]** — Record the source edit sequence and establish the
  provenance projection. Start with ArriX revision
  `72b6d4495e48f9fbb0e2962377d05734237c109d` and its
  [counterbore fixture](../../../arrix/crates/arrix-doc/tests/core_pattern.rs).
  Extend that fixture in an isolated checkout with a test-only companion
  carried by Estema. Use actual document commands and evaluation to capture
  count 5, a valid shared diameter change, loss at count 2, the explicit
  datum input edit to floor 1, regrowth to count 4 and the accepted
  structural and activation edits. Record the source's native observations
  and check Estema's invalid-edit cases in the portable replay. Record
  source geometry checks and structured client
  actions for pick and confirmation. Deliver
  `tools/check-cycle-2-source.sh` and `tests/fixtures/consumer_gate.json`
  with source revision, typed edit sequence, explicit expected results and
  the mapping to Estema IDs and roles. Verify the source run and check that
  a second run produces the same portable recording.
  Both isolated runs passed all seven ArriX `core_pattern` tests and
  produced source recording SHA-256
  `c475977aeb5ec67a83b0a18d6d9a87d39b4bac8c5145e2cad086c74a205cbdd2`.
- [x] Step 2 **[2]** — Start the geometry-free replay in
  `tests/consumer_gate.rs`. Capture copy 3 from retained records and
  discard those records after the recipe round-trip. Check the unchanged
  graph and zero calls before confirmation, the shared source change and
  independent cache after confirmation, and loss and stale datum after
  reducing the count. Exercise distinct result revisions and changing
  entity IDs. Check the loss and surviving claims with
  `estema-check` against the same recorded inputs. Run
  `cargo test --locked --test consumer_gate` and
  `cargo test --locked -p estema-check --test consumer_gate`.
  Both test targets passed. The shared test adapter allocates floor IDs by
  adding the copy index to the next revision times the recorded stride.
  The checker accepts the runtime claims and rejects a different surviving
  floor and loss blamed on the cut.
- [x] Step 3 **[3]** — Add insertion and reorder to Rust. Insert feature
  95 and run only its evaluator. Move it across the pattern within the
  active prefix and retain current results. Exercise crossing the rollback
  marker and reject a move of the datum before its producer, including
  in the inactive suffix. Cover duplicate IDs, invalid positions and
  unknown prerequisites. Check pending edits, the committed snapshot and
  dirty roots after invalid edits. Run `cargo test --locked --test consumer_gate`
  and `cargo clippy --locked --all-features --test consumer_gate -- -D warnings`.
  Both checks passed. Insertion accepts `0..=len`. A move accepts `0..len`
  in the final order and keeps the rollback marker attached to its feature.
  The structural fixture uses the recorded edits after a first rebuild so
  it can check committed revisions before reference replacement is available.
- [x] Step 4 **[3]** — Add removal of unused feature 95 to Rust. Save the
  pending removal, then commit it with zero dispatches, removing the feature
  from committed result lookup and reports while keeping other results
  current. Exercise interrupted commit with an independent pending edit,
  retry, and cleanup of dirty and activation state for a removed feature.
  Invalid removal cases include the marker and a producer with an explicit
  or recipe-implied dependent. Check that the candidate graph errors name the
  relevant IDs and preserve authored and committed state. Run
  `cargo test --locked --test consumer_gate`.
  The focused replay, all-feature Clippy for that target, and all-feature
  workspace tests passed. A removal-only commit keeps the result revision.
  Reinserting the same ID before commit starts a new result history for it.
- [x] Step 5 **[3]** — Add Rust named-reference replacement and finish the
  structural and activation replay. Capture copy 1 at the current revision
  and replace the datum's existing input recipe. Preserve its reference
  ID and check the recorded loss followed by the resolved claim. Rebuild
  40, regrow the pattern, and compare the repaired datum and claims with a
  fresh reload. Check equal-recipe no-op, invalid prerequisites, dependency
  changes that affect ordering, and suppression and rollback of 30 across
  the producer. Run both Rust replay commands from step 2.
  Both replays, Clippy on both targets and the all-feature workspace
  tests passed. A changed recipe stages the consumer as a dirty root even
  when its implied edges stay the same. An unknown input returns
  `EditError::UnknownReference { feature, name }`. Reload comparison
  keeps the authored graph and lineage and accounts for the fresh run's
  result revisions and entity allocations.
- [x] Step 6 **[2]** — Bind the four operations in Python and update
  `estema.pyi`. Exercise the same recording with installed-wheel tests
  in `tests/python/test_consumer_gate.py`. Check the same affected features,
  dispatch order, reference IDs and status details, structured errors with
  unsigned IDs, and fresh loads of authored records. Run
  `tools/check-python.sh -k consumer_gate`.
  The focused replay passed four tests and the full installed-wheel
  suite passed 32. The replay uses the existing Python string form
  `"403"` for caller reference ID 403. Python garbage collection visits
  every committed output, including outputs of pending removals.
- [x] Step 7 **[2]** — Add the portable Rust replay reports to the existing
  parity example. Emit stable feature and reference IDs, ordered candidates,
  statuses and dispatch order for each edit. Check that ordered and shuffled
  source storage yield the same reports when the authored history is the
  same. Run `tools/check-report-parity.sh` and record the full report
  digest with the source record revision.
  The parity example checks all 18 recorded transitions, the fresh reload
  and the unchanged recipe. The shuffled run restores the recorded authored
  order before its first rebuild. Both Rust replay targets and Clippy on the
  parity example and runtime replay passed. For ArriX source revision
  `72b6d4495e48f9fbb0e2962377d05734237c109d`, the full native and Wasm
  report SHA-256 is
  `fe12dcf6fca8cba2c7db5564c0de6fb828caf3d2f8ba300c5935c3e87250c31b`.
- [x] Step 8 **[2]** — Measure planning and regeneration on the recorded
  graph. Use a dev-only timing entry point around the existing runtime
  phases. Measure validation, activation and affected-order construction
  as planning, then reference resolution, evaluation and commit as
  regeneration. Use the same path as `Runtime::rebuild` and check its reports
  and evaluator call counts alongside timings. Deliver an ignored Rust
  timing test invocable with
  `cargo test --locked --release --lib consumer_gate_timing -- --ignored --nocapture`.
  Record machine, profile, graph size, repetitions and results for a shared
  diameter edit, loss, repair and a zero-dispatch operation.

  The local baseline used an AMD Ryzen 9 7950X on x86_64 Linux
  7.0.0-44-generic, with rustc 1.99.0 and Cargo's optimized release
  profile. Each transition reports the median of 1,000 wall-clock
  measurements after 100 warm-up replays. The graph has five dependency
  edges, including the two implied by the datum reference. Suppression
  runs after inserting independent feature 95.

  | Recorded transition | Authored features | Evaluator calls | Planning (ns) | Regeneration (ns) |
  | --- | ---: | --- | ---: | ---: |
  | Approve shared diameter | 5 | `[10, 20, 30, 40]` | 900 | 3,590 |
  | Lose copy 3 | 5 | `[20, 30]` | 840 | 1,760 |
  | Repair to copy 1 | 5 | `[40]` | 830 | 930 |
  | Suppress the cut | 6 | `[]` | 1,010 | 680 |

  The timer splits `Runtime::rebuild` after activation, full graph
  validation and affected-order construction. Regeneration includes
  report construction, reference resolution, mock evaluation and commit.
  Staging edits, setting up the evaluators and checking the recorded
  reports and calls happen outside the measured interval.
- [x] Step 9 **[1]** — Write the public edit contract and worked replay,
  verify the source recording and full shared gate, and record commands,
  source and Estema revisions, timing evidence and report digest for
  retirement and cycle closure. Review old v1 records, Python stubs
  and caller-visible errors against the ADR. Run the acceptance below.
  All seven commands passed on Estema
  `7e7b8093f2d65e4cb457089c8d134b2382519476` against ArriX
  `72b6d4495e48f9fbb0e2962377d05734237c109d`. The results, digests
  and timing rerun are in the
  [consumer fixture instructions](../../tests/consumer/README.md#arrix-counterbore-replay).
  The full gate covers the existing v1 round trips, while the
  replay checks the new methods and structured exceptions against the
  installed wheel. The [edit ADR](../adr/0006-structural-edits-and-reference-repair.md)
  records the contract reviewed against the Rust methods and Python stubs.

## Acceptance

From the Estema root, run the source script with the path to a local ArriX
clone that contains the pinned commit. The script runs the source test in
isolation and checks the committed recording. The shared gate runs the
portable replay and continues to run the Cycle 1 checks.

```sh
tools/check-cycle-2-source.sh ../arrix
cargo test --locked --test consumer_gate
cargo test --locked -p estema-check --test consumer_gate
tools/check-python.sh -k consumer_gate
tools/check-report-parity.sh
cargo test --locked --release --lib consumer_gate_timing -- --ignored --nocapture
tools/check.sh
```

| Transition | Required result |
| --- | --- |
| Browse, pick and pending confirmation | Retain copy 3 in the recipe and comment. Keep authored state, revision, rollback marker and dirty roots intact and call nobody. |
| Approve shared diameter | Only feature 10's parameter changes. Affected features and calls are `[10, 20, 30, 40]`. Feature 90 stays current with the same revision. The current floor has the same instance role as the saved pick. |
| Reduce count from 5 to 2 | Affected features are `[20, 30, 40]`, with calls `[20, 30]`. The claim uses the original reference ID, no candidates and the recorded loss blame. Datum 40 is blocked and its original successful result is stale. |
| Repair and regrow from 2 to 4 | Repair affects and calls `[40]`. Regrowth affects and calls `[20, 30, 40]`. Both claims resolve copy 1. The checker accepts the actual claims and rejects a substituted copy-3 winner after regrowth or incorrect loss blame. Fresh reload reproduces the authored state, roles and current outputs. |
| Insert, move, remove | Calls are `[95]`, `[]`, `[]`. The valid move keeps cached results. Committed removal clears the result and status for 95. Rejected edits preserve authored and committed state, and an interrupted removal commits on retry. |
| Suppression and rollback | Deactivating the cut by suppression or by moving the marker to 20 dispatches `[]`. Suppression blocks 40 on 30. Rollback puts both beyond the prefix. Each restoration dispatches `[30, 40]`, and 90 retains its cached result throughout. |

Keep exact dirty sets, calls, statuses, revisions and claims in the committed
fixture for each transition. Compare the portable outcomes across Rust and
installed Python, and compare full native and Wasm report digests. Native
geometry checks reproduce the named source floors and repaired datum. Timing
evidence includes the planning and regeneration phases and their call counts.

## Docs to update on completion

- Add the structural edit and repair ADR and index it in `docs/adr/README.md`.
- Describe the public edits and recorded replay in `docs/ARCHITECTURE.md`,
  `docs/DATA-MODEL.md` and `CHANGELOG.md`. Document source reproduction
  alongside the consumer fixture instructions.
- Add evidence links to the Cycle 2 roadmap section at retirement. Record
  shared cycle closure through `/close-cycle Cycle 2` after verification.

## Open questions

- ⚠ OPEN: What durable distinction does a pick on a particular split piece
  require, and what policy should handle deleting a producer with live
  dependants beyond rejecting an invalid single edit? The maintainer will
  use the later split and paired-deletion fixtures in the
  [retained idea](../ideas/cycle-2-consumer-gate.md#later). The agreed
  Cycle 2 replay exercises loss by removing a pattern instance and deletes
  an unused feature.
