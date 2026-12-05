# Plan for authored graph persistence

- Started 2026-12-05
- Milestone [Cycle 1 persistence and checking](../ROADMAP.md#cycle-acceptance-progress)
- Origin [SEED §5 persistence and §6 acceptance](../../SEED.md#5-the-evaluator-and-reference-contracts)

## Goal

A Rust caller can export the current authored graph as a versioned Serde
record, load it into a fresh runtime, bind fresh evaluators by key and
reproduce the referenced-fillet sweep. The same record carries the authored
order, saved recipes and activation state a consumer needs to rebuild a
history prefix.

## Non-goals

Python runtime bindings, serialized replay reports and native/wasm digest
parity belong to later milestones. Feature insertion, reorder, authored
deletion and repair of a pick on a particular split piece have separate
contracts.

## Design deltas

- Add `runtime::AuthoredGraph<Id, Parameters, RefId>`, a Serde record with a
  numeric `version` (initially 1), a `features` sequence in authored order,
  a `suppressed` set of feature IDs and an optional `rollback_marker`.
  Require the version, features and suppression fields. An absent or null
  marker selects the head in JSON. Reuse `Feature` and `NamedReference` as
  the entries, preserving submitted dependency lists, name keys, caller
  reference IDs and the existing recipe encoding. Emit suppression IDs in
  sorted ID order. The consumer chooses the document container, Serde
  format and encodings of its generic values. JSON exercises the record
  contract in the fixture.
- Add `Runtime::authored_graph(&self)` to export the authored view,
  including accepted edits pending rebuild. Require `Clone` on parameters
  and reference IDs only for this method. The record carries authored data
  only. Evaluator callbacks, outputs, inventories, provenance, revisions,
  dirty roots and committed visibility belong to the runtime.
- Add `Runtime::from_authored_graph(record)` and
  `AuthoredGraphLoadError<Id>`. Deserialization handles record shape.
  Construction rejects a decoded unsupported version before graph
  validation and wraps existing `EditError` diagnostics for invalid graph
  or activation state. Use ordered construction to validate explicit
  dependencies and both implied reference edges across the full graph,
  including inactive features. Validate suppression IDs and the inclusive
  marker using the existing activation rules. A successful load starts
  at revision zero with every feature dirty and empty result caches.
- The APIs are additive. Existing constructors, struct literals, planner
  behavior and standalone recipe payloads remain compatible. Recipe
  payloads without a signature still load and serialize with the field
  omitted. Serde bounds apply to encoding and decoding, so in-memory
  callers can continue using their existing ID and parameter types.
  Record the graph envelope and load semantics in
  [ADR 0004](../adr/0004-authored-graph-persistence.md) using the reference
  and activation decisions in ADRs 0001–0003.
  [Capture](../adr/0001-generated-reference.md) ·
  [Signatures](../adr/0002-split-signature.md) ·
  [Activation](../adr/0003-authored-activation.md)

## Steps

- [x] Step 1 **[2]** — Implement the record and a validated runtime export
  and load in [runtime.rs](../../src/runtime.rs). In
  [the Rust integration tests](../../tests/first_referenced_fillet.rs), pin
  the v1 JSON shape and round-trip a signed and an unsigned input recipe.
  Put independent feature 40 first in authored order and include
  a repeated explicit dependency. Cover malformed and unsupported records
  with exact errors for typed load failures as listed below. Add
  `docs/adr/0004-authored-graph-persistence.md` and register it in the
  [ADR index](../adr/README.md). Run
  `cargo test --locked -p estema --test first_referenced_fillet persistence_record`.
- [x] Step 2 **[2]** — Exercise export from a warm runtime with pending
  parameter, dependency and activation edits, and reload before rebuild.
  Check restored edits, empty caches and activation dispatch, including
  return to the head and restoration. Exercise missing evaluator binding
  and retry in a fresh loaded runtime. Use fresh mock callbacks and verify
  actual callback logs alongside report order. Run
  `cargo test --locked -p estema --test first_referenced_fillet persistence_reload`.
- [x] Step 3 **[2]** — Reuse the
  [geometry-free fixture](../../tests/fixtures/first_referenced_fillet.rs)
  and add the saved-graph sweep to
  [the checker integration tests](../../crates/estema-check/tests/first_referenced_fillet.rs).
  Save each variant with its authored named inputs, release the saving
  runtime and historical records, decode using owned reference IDs, and
  bind a new mock. Compare with the corresponding incremental result and
  independently check each rebuilt claim. Verify corruption cases against
  the fresh replay records. Run
  `cargo test --locked -p estema-check --test first_referenced_fillet persistence_replay`.

## Acceptance

Run all three focused commands above and `tools/check.sh`. The latter
includes the geometry-free workspace tests, wasm core build and installed
Python planner smoke test.

**Record and validation.** Round-trip authored order `[40, 10, 20, 30]`,
parameters, evaluator keys, a duplicate dependency list and named reference
IDs. Export without dispatch or changes to the saving runtime's revision,
dirty roots or committed results. Missing version or malformed payload
fails Serde decoding. An unsupported version on a decodable record fails
with a typed version error even when the graph is invalid. With v1,
assert existing caller-ID diagnostics for duplicate features, unknown
explicit and implied dependencies, and a cycle with sorted blocked IDs
`[10, 20, 30]` when 10 requires 20. Exercise an invalid inactive suffix
and show graph errors precede authored order errors. Test both producer
and role-source precedence and unknown suppression and rollback IDs.

**Activation and binding.** From a committed head in authored order
`[40, 10, 20, 30]`, change 40's size, give 30 an explicit dependency on
40, suppress 20 and 30, and set marker 20. Reload with no current or stale
results and all four IDs dirty. The first rebuild calls `[10, 40]`,
observes the edited size, and reports 20 suppressed and 30 beyond rollback,
each with no stale revision. Moving to the head keeps both suppressed,
affects only 30 and calls nobody. Unsuppress 30 and assert it is blocked
on 20 with zero calls. Restore 20 and assert the affected set and calls
are `[20, 30]`, with a current fillet consuming the newly built rim.
In a separate loaded head, omit the pad key. Calls are `[10, 40]`, 20
reports `MissingEvaluator` naming its saved key, and 30 is blocked on
`[20]`. Supply the key and assert retry touches only `[20, 30]`, followed
by a no-op rebuild with zero calls.

**Reference sweep.** Compare outputs, status kinds and reference outcomes
against the corresponding incremental variants, checking scopes against
each run's own result records. Use the same captured original-rim recipe
for head, diameter edit, split and loss. For merge, retain the two recipes
captured before the merge.

| Reloaded variant | Expected claim | Fresh calls |
| --- | --- | --- |
| Moved rim at the head | Candidates `[81]`, winner 81 | `[10, 20, 30, 40]` |
| Diameter edit | Candidates `[91]`, winner 91 | `[10, 20, 30, 40]` |
| Unique split | Candidates `[82, 83]` in order, winner 83 | `[10, 20, 30, 40]` |
| Tied split | Candidates `[82, 83]` in order, ambiguous at 20 | `[10, 20, 40]` |
| Merged lineages | Both original roles and reference IDs survive, each with candidates `[84]` and winner 84 | `[10, 20, 30, 40]` |
| Deleted continuation | Empty candidates, lost at 20 after sketch 10's entity 9, despite lookalike 92 | `[10, 20, 40]` |

For tie and loss, fillet 30 has no current result and is blocked on its
named rim input. Replaying the saved comment on either head keeps the
sketch parameter and dirty roots intact and calls zero evaluators. On the
reloaded moved-rim head, the saved comment resolves edge 81, edits the
diameter to 12 mm, and rebuilds `[10, 20, 30]` while reusing 40. Feature 40
finishes in every fresh build. The checker
accepts all genuine claims and returns `CheckError::Mismatch` for a
wrong unique-split winner, a winner on the tie, a missing or swapped split
candidate, and incorrect loss blame.

## Docs to update on completion

- Record verified save/reload evidence and remaining Cycle 1 acceptance in
  the [roadmap](../ROADMAP.md#cycle-acceptance-progress). Update
  [current state](../../AGENTS.md#current-state).
- Document the record and pending-edit export in the
  [data model](../DATA-MODEL.md#planned-representation) and the load and
  evaluator binding boundary in the [architecture](../ARCHITECTURE.md).
- Add the consumer-visible Rust API to
  [Unreleased](../../CHANGELOG.md#unreleased).

## Open questions

The milestone uses the existing capture and activation contracts. The
maintainer's choices about split-piece capture and deletion with live
dependants remain in the first referenced-fillet idea, where their repair
and authored deletion fixtures will supply the acceptance evidence.
[Outstanding decisions](../ideas/first-referenced-fillet.md#decision-for-the-human)
