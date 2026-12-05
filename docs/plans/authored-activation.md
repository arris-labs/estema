# Plan: Authored activation

- Started: 2026-12-05
- Milestone: [Cycle 1 partial results and edits](../ROADMAP.md#cycle-acceptance-progress)
- Origin: [Cycle 1 edit acceptance](../../SEED.md#cycle-1--rebuild-a-referenced-fillet) and the request to plan the next roadmap item.
- Status: Active. The maintainer accepted [option A](../ideas/authored-activation.md#decision), including yes to Q1 and Q2. The [ADR](../adr/0003-authored-activation.md) records both decisions.

## Goal

A Rust caller can suppress and restore a producer, move the rollback
marker before and across it, and reject a cyclic dependency edit without
disturbing pending work or committed results. Rebuilds report why outputs
are unavailable and dispatch only eligible features. The fillet consumes
the current pad result when the branch returns.

## Non-goals

Feature insertion, deletion and reorder, changes to named reference
recipes, graph serialization, Python runtime bindings and report digest
parity. Historical browsing continues to use retained records.

## Design deltas

Proposed Rust surface in [`src/runtime.rs`](../../src/runtime.rs):

- `Runtime::new_ordered(features)` takes features in authored order.
  `authored_order(&self) -> &[Id]` exposes the validated sequence.
  `Runtime::new` keeps its existing signature and accepts shuffled
  input, deriving the default authored order from the full schedule.
  Evaluator dispatch still chooses the lowest ready ID in both cases.
- `set_dependencies(id, Vec<Id>)` replaces explicit dependencies.
  For ordered construction and dependency replacement, a runtime edit
  error `EditError<Id>` wraps the existing `GraphError<Id>` and carries a
  separate `OrderViolation { feature, dependency }` variant. Validate the
  complete candidate DAG, including implied reference edges, before
  checking precedence in the authored order. Rejected edits change
  neither authored nor cached state. A successful edge-set change dirties
  the edited feature and affects its transitive dependants. Repeated
  edges count once and equivalent dependency sets need no evaluation.
- `set_suppressed(id, bool)` and `set_rollback_marker(Option<Id>)` stage
  authored activation changes and reject unknown IDs with a typed error.
  The marker getter returns the authored marker. `Some(id)` includes
  that feature in the prefix and `None` selects the head. Expose the
  authored suppression flag through a runtime getter.
- Extend `FeatureStatus` with suppressed and beyond-rollback states
  carrying an optional stale revision. Active consumers of an
  unavailable producer keep the existing `Blocked` upstream diagnostic.
  Inactive results are unavailable to evaluators and standalone replay
  after commit, and retained results remain accessible via
  `stale_result`. A deactivation-only transition commits even when
  no evaluator runs. An interruption preserves committed visibility and
  revision and leaves authored edits pending for retry.
- Keep `Feature` struct literals, recipes, planner errors, Python and
  persisted formats compatible. Document the two new status variants
  for exhaustive Rust matches. Record the accepted order and snapshot
  choices in `docs/adr/0003-authored-activation.md`.

## Steps

- [x] Step 1 **[2]** — Record the accepted design in the ADR. Implement
  explicit authored order and its validation, keeping the legacy
  constructor compatible. Add `authored_order` tests in
  [the Rust integration target](../../tests/first_referenced_fillet.rs)
  for shuffled input, dispatch order and reference-implied precedence.
  Run `cargo test --locked -p estema --test first_referenced_fillet authored_order`.
- [x] Step 2 **[2]** — Add atomic explicit dependency replacement.
  Validate the whole prospective graph, including inactive features once
  activation is available, before mutating dependencies or pending work.
  Exercise successful replacement, duplicate edges and the error cases
  below with `authored_dependencies` tests. Run
  `cargo test --locked -p estema --test first_referenced_fillet authored_dependencies`.
- [ ] Step 3 **[3]** — Apply suppression through the staged rebuild.
  Introduce separate authored activation and committed result visibility,
  keep prior results stale for display and propagate changes through
  required dependencies. Exercise suppression, restoration, an
  independent edit and interruption/retry in `activation_suppression`
  tests. Run
  `cargo test --locked -p estema --test first_referenced_fillet activation_suppression`.
- [ ] Step 4 **[2]** — Reuse the activation path for the inclusive
  rollback prefix. Cross the pad in both directions, combine rollback
  with suppression, and validate a dependency edit inside the inactive
  suffix. Add `activation_rollback` tests. Run
  `cargo test --locked -p estema --test first_referenced_fillet activation_rollback`.

## Acceptance

Use the [geometry-free fillet adapter](../../tests/fixtures/first_referenced_fillet.rs)
at the 10 mm head, where the fillet recipe resolves to edge 81.

- **Order.** Explicit order `[40, 10, 20, 30]` is retained. A fresh
  build dispatches `[10, 20, 30, 40]`. Explicit order
  `[40, 10, 30, 20]` yields a precedence error for 30 depending on 20
  via its named input. The same shuffled feature input through
  `Runtime::new` derives `[10, 20, 30, 40]` and builds as before. An
  order-only variant removes pad 20's explicit dependency on 10 and
  supplies `[40, 20, 30, 10]`. It fails for 30 depending on reference
  source 10. This variant needs no evaluator calls.
- **Atomic edits.** Add 40 as an explicit dependency of 30 and assert
  the next affected set and calls are both `[30]`, with the other
  results reused. Adding duplicate copies of that edge dispatches
  nobody. In a separate runtime with the original dependencies,
  replacing pad dependencies with `[10, 30]` yields
  `GraphError::Cycle { blocked: [20, 30] }` through the edit error,
  including while pad and fillet are beyond rollback. Adding 20 as a
  dependency of 40 is acyclic but violates authored order. An unknown
  dependency yields its typed graph error. Assert zero callbacks during
  rejection and equality of authored values, order, marker, revision,
  dirty roots and current/stale results. Include a pending valid edit
  of 40 in the rejection fixture and assert its next rebuild calls
  only `[40]`.
- **Suppression and restoration.** With all results current, suppress
  20 and change 40's size. The affected set is `{20, 30, 40}` and
  only 40 runs. Pad 20 is suppressed, fillet 30 is blocked on
  `[20]`, their previous results are stale at their original
  revisions, and the standalone fillet recipe returns
  `ReferenceError::MissingResult { producer: 20 }`. Restore 20 and
  expect affected set `{20, 30}`, calls `[20, 30]`, current
  edge 81 in the new pad scope, and reuse of 10 and 40. Compare outputs
  and the restored reference claim with a fresh head build after
  accounting for result revisions. Repeating an already-committed
  activation setting with a clean head invokes nobody.
- **Interruption.** Repeat the suppression and independent edit with
  an interrupt from 40. Assert `RebuildError::Interrupted { feature: 40 }`,
  the same committed revision and result visibility as before the run,
  and unchanged pending authored edits and dirty roots across the
  interruption. Retry and expect the suppression result above, with
  only 40 called. Existing failed-pad and independent-branch retry
  tests continue to pass.
- **Rollback.** Move the marker from the head to 10. Only 20 and 30
  leave the active prefix, no evaluator runs, and the visibility-only
  rebuild commits. The next rebuild at that marker has empty affected
  set and call order. Move to marker 20 and verify inclusive activation
  with affected set `{20}` and calls `[20]`. Move to the head and
  verify affected set `{30}` and calls `[30]` with the newly scoped
  edge 81. In a separate pass, suppress 20 in the suffix before moving
  to the head. Pad 20 stays unavailable and fillet 30 is blocked on
  `[20]` until 20 is unsuppressed. Invalid marker and suppression IDs
  leave the authored and committed state intact.
- Run all four focused filters above and [`tools/check.sh`](../../tools/check.sh)
  for retirement. The gate covers workspace tests, wasm core compilation
  and the installed Python planner example.

## Docs to update on completion

- Add the accepted ADR to the [ADR index](../adr/README.md).
- Document authored order, activation, result visibility and edit
  validation in [architecture](../ARCHITECTURE.md#scheduling-and-evaluation),
  the [data model](../DATA-MODEL.md) and the [glossary](../../GLOSSARY.md).
- Record the Rust API additions and exhaustive match migration in
  [Unreleased](../../CHANGELOG.md#unreleased).
- Record verified Cycle 1 edit coverage in the
  [roadmap](../ROADMAP.md#cycle-acceptance-progress) and update
  [AGENTS.md](../../AGENTS.md#current-state).

## Open questions

The maintainer resolved Q1 and Q2 by accepting option A. There are no
remaining open questions for this plan.
