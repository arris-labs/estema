# Plan for Python replay

- Started 2026-12-05
- Milestone [Cycle 1 runtime parity](../ROADMAP.md#cycle-acceptance-progress)
- Origin [SEED §5 evaluator contract and §6 Python replay](../../SEED.md#5-the-evaluator-and-reference-contracts)

## Goal

A consumer using the installed Python wheel can capture an earlier pick,
replay it against current results, apply an edit, and rebuild or reload
the authored graph using Python evaluators. Compare the geometry-free
Cycle 1 fixture with the Rust runtime.

## Non-goals

Canonical native/wasm digest parity, weak-provenance and kernel adapters,
a Python checker API, split-piece repair and authored deletion have
separate acceptance.

## Design deltas

- Bind the existing Rust runtime through PyO3. Preserve the planner,
  its unsigned 64-bit feature IDs, and existing GraphError args. Use u64
  for feature/entity IDs and revisions, strings for named reference IDs,
  JSON-compatible authored parameters, and opaque Python evaluator outputs.
- Expose ordered and planner-default construction, authored edits and
  state, current and stale results, rebuild, capture from retained result
  records, and standalone resolve. Use typed Python records for provenance,
  reference claims and status payloads. Scope picks and provenance origins
  by feature and revision. Preserve Rust entity order and blame.
- Pass evaluator mappings by key to rebuild. A callback receives its
  feature ID, parameters, resolved named inputs and upstream results.
  Use tagged success, failure and interruption returns. Unexpected
  callback or result-conversion exceptions interrupt the staged run and
  propagate the original Python exception. Guard reentrant access to the
  same runtime, and preserve output identity across cache reuse.
- Save and load via the Rust v1 authored graph record in JSON. Rebind
  evaluators after load. The wheel ships typed stubs for new APIs. Record
  exact Python names, payload fields, exception shapes, callback and
  loading contracts in ADR 0005 once exercised. The binding choices above
  are scoped to this first Python runtime release.
  [Capture](../adr/0001-generated-reference.md) ·
  [Signatures](../adr/0002-split-signature.md) ·
  [Activation](../adr/0003-authored-activation.md) ·
  [Persistence](../adr/0004-authored-graph-persistence.md)

## Steps

- [x] Step 1 **[3]** — Implement the PyO3 runtime bridge in
  [src/python.rs](../../src/python.rs) or its submodules. Prove Python
  evaluator dispatch and output lifetimes on the four-feature graph,
  including dependent reads, a failing pad with independent progress,
  interruption and Python exceptions with snapshot preservation, retry,
  and a reentrant callback. Expose parameter/dependency and activation
  edits with typed diagnostics. Deliver an isolated installed-wheel pytest
  runner at `tools/check-python.sh` and tests at
  `tests/python/test_runtime.py`. Run `tools/check-python.sh -k runtime`
  and `cargo clippy --locked -p estema --all-targets --features python -- -D warnings`.
- [x] Step 2 **[2]** — Bind historical capture, standalone replay and
  v1 graph save/load. Exercise signed and unsigned recipes, malformed
  records, and fresh evaluator binding. Add Python stubs and check their
  presence in the installed distribution. Write
  `docs/adr/0005-python-runtime.md` and register it in the
  [ADR index](../adr/README.md). Run `tools/check-python.sh -k records`.
- [x] Step 3 **[2]** — Run the complete Python replay against a shared
  geometry-free expectation table consumed by the existing Rust fixture
  and the Python suite. Wire the installed-wheel runner into
  [tools/check.sh](../../tools/check.sh), reusing its isolated install and
  retaining the planner README smoke test. Run
  `cargo test --locked --workspace`, `tools/check-python.sh -k replay`,
  and `tools/check.sh`.

The Rust persistence sweep and installed-wheel Python tests read the six
variants in [the expectation table](../../tests/fixtures/first_referenced_fillet.json).
Each language exercises its own mock evaluator. The Python runner executes
the planner README example and pytest with one isolated wheel installation.

## Acceptance

- Historical browsing and capture make zero evaluator calls and preserve
  revision, dirty roots and marker. The saved edge 70 resolves to 81
  through sketch 10's circle role. Applying the comment sets diameter
  12 and calls [10, 20, 30], selecting 91 while preserving feature 40's
  cached output. Radius-only calls [30], pad-only calls [20, 30] in a
  resolvable variant, and a no-op calls nobody. Exercise shuffled feature
  storage and explicit authored order with unchanged lowest-ready dispatch.
- Compare fresh reload with incremental outputs, status kinds and claims,
  checking result scopes against each run. Fresh successful variants call
  [10, 20, 30, 40]. Unique split picks 83 from [82, 83]. Tie keeps that
  order, blames 20 and blocks fillet 30. Both merge references resolve to
  [84] with distinct source roles. Loss has empty candidates, blames 20
  and keeps sketch entity 9 as the last match despite lookalike 92. Fresh
  tie and loss call [10, 20, 40]. The pending comment makes no edits or
  calls in tie and loss. Keep the existing independent Rust checker
  corruption checks for wrong winners, altered candidates and loss blame.
- A failing pad during an independent edit calls [20, 40], marks the old
  pad and fillet stale, and blocks 30 on 20. Retry calls [20, 30].
  Interrupt after 10 finishes, preserve the prior committed snapshot and
  pending dirty work, then retry [10, 20, 30]. Verify Python exception
  propagation and the same retry behavior on that path. Suppress 20,
  restore it with calls [20, 30], roll back to the prefix ending at 10,
  and advance across 20 to the head. Reject a cyclic edit atomically,
  including in an inactive suffix. Check malformed graph versions and
  invalid IDs at the public Python entry points.
- Gate runs pytest against an isolated installed abi3 wheel, checks the
  shipped stubs and runs the existing geometry-free Rust suite and wasm
  core build. Keep replay records and mock adapters in test code.

## Step 1 binding contract

- Construct `Runtime(features, *, ordered=False)` from `Feature` records.
  Read `authored_order`, `revision`, sorted `dirty` roots and
  `rollback_marker` as properties. Inspect staged features with
  `feature(id)` and `is_suppressed(id)`. Apply edits with
  `set_parameters`, `set_dependencies`, `set_suppressed` and
  `set_rollback_marker`. Preserve existing `GraphError.args`.
  Authored precedence uses `EditError("order_violation", feature, dependency)`.
- Pass a mapping of evaluator keys to callbacks taking
  `(feature, parameters, inputs, upstream)`. Inputs are named
  `EntityRef` records and upstream maps feature IDs to `CachedResult`.
  Return `EvaluationSuccess(output, inventory=None, roles=None,
  generated=None, signatures=None)`, `EvaluationFailed(code, message)` or
  `EvaluationInterrupted()`. Interruption raises
  `RebuildError("interrupted", feature)`. Python callback and conversion
  exceptions retain their identity and traceback. Access to the same runtime
  during dispatch raises `RuntimeError`.
- `CachedResult.output` retains object identity. Both current and stale
  results expose a `ResultRecord` with `ResultScope(producer, revision)`.
  Create an `EntityRef` with `scope.entity(id)` and provenance with
  `Generated(origin, outputs)`. Supply named inputs using
  `NamedReference(id, ReferenceRecipe(expected_kind, producer, source,
  signature=None))`, with `RoleRef(feature, role)` and optional
  `Signature(schema, value)`. Diagnostic and outcome variants are nested
  classes such as `FeatureStatus.Blocked` and `ReferenceOutcome.Resolved`.
- Authored parameters use copied JSON values. Integer parameters fit in
  signed or unsigned 64-bit, float parameters are finite, and dict keys
  are strings. Cyclic and excessively nested containers are rejected.

## Step 2 binding contract

The [Python runtime ADR](../adr/0005-python-runtime.md) records the
public API and record fields. Use `capture_reference(pick, records)`
with retained records keyed by producer and `runtime.resolve(reference,
recipe)` with committed current results. `runtime.save()` returns v1 JSON
text and `Runtime.load(record)` starts with empty caches.

## Docs to update on completion

Update [roadmap evidence](../ROADMAP.md#cycle-acceptance-progress),
[current state](../../AGENTS.md#current-state),
[architecture](../ARCHITECTURE.md), the [README](../../README.md) and
[Unreleased](../../CHANGELOG.md#unreleased). Document a callback, save/load
and the scope of the record contract.

## Open questions

Split-piece capture and deletion with live dependants remain in the
[referenced-fillet idea](../ideas/first-referenced-fillet.md#decision-for-the-human).
