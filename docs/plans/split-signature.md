# Plan for split signature replay

- Started 2026-12-05
- Milestone — [Cycle 1 referenced fillet](../ROADMAP.md#cycle-1--rebuild-a-referenced-fillet)
- Origin — [round 2, option A](../ideas/first-referenced-fillet.md#decision) and [ADR 0002](../adr/0002-split-signature.md)

## Goal and scope

Capture a signature from a unique historical rim, serialize its recipe
and use it to resolve a later split in the Rust runtime. Exercise the
pending comment and the fillet's required input against the same heads.
Other Cycle 1 work includes merged lineages, authored graph persistence,
Python replay and cross-runtime digests.

## Design deltas

Add a public `Signature` with a string `schema` key and an `i64` `value`.
Carry signatures keyed by entity ID from `EvaluationOutput` into
`ResultRecord`. Reject keys outside the inventory with a diagnostic at
the owning producer. Add an optional `signature` to `ReferenceRecipe`,
default it on deserialization and omit it when absent. Existing Rust
struct literals need an empty map or `None` when the caller supplies no
signature. Keep the report's ordered candidate list and scoped winner.
The mock owns measurement and rounding. The resolver and checker compare
the recorded integers according to ADR 0002.

## Steps

- [x] Step 1 **[2]** — Carry signature evidence through evaluator output,
  record validation, historical capture and recipe Serde. Update Rust
  construction sites and fixtures. Exercise old recipe JSON, signed value
  round-trip, a signature for an unknown entity, and capture on an already
  split rim (still unsupported). Check with
  `cargo test --locked --workspace`.
- [x] Step 2 **[2]** — Apply the rule after kind filtering and deduplication
  in the resolver. Extend the geometry-free fixture and its test consumer
  to replay the same captured recipe against prepared unique, tied and
  deleted heads. Exercise the outcomes and call counts below through
  `Runtime::resolve` and rebuild. Check with
  `cargo test --locked -p estema --test first_referenced_fillet`.
- [x] Step 3 **[2]** — Extend independent reconstruction and record
  validation in `estema-check`. Accept the fixture claims and reject the
  corruptions below without calling the production resolver. Record the
  new Rust behavior and struct-literal migration in the Unreleased
  changelog. Check with `cargo test --locked -p estema-check`.

## Acceptance

Use the [shared fixture](../../tests/fixtures/first_referenced_fillet.rs)
with the saved historical measurement 0. The pad sweep starts from the
cached 12 mm head, keeping sketch entity 9 current. A pad-only edit that
produces the unique split must call [20, 30]. Fillet
30 consumes 83, feature 40 reuses its result, and the winner and outputs
agree with a fresh build of the same graph.

| Head or evidence | Required outcome |
| --- | --- |
| 82 at −600, 83 at 0 in the saved schema | Candidates [82, 83], winner 83 |
| Both at 0, neither at 0, absent saved signature, or any missing or incompatible candidate signature | Ambiguous at 20 with [82, 83] |
| Deleted continuation, unrelated 92 at 0 | Lost at 20 with last matched sketch entity 9 and empty candidates |
| One compatible descendant with a different measurement | Resolve that descendant |

Count calls for pending comment replay separately from building the head.
On the tied and deleted heads require the comment ID, zero parameter
writes and zero evaluator calls. During a rebuild that requires the same
rim, fillet 30 must be blocked in both cases. The checker must reject a
winner of 82 on the unique head, a winner of 83 on the tied head, swapped
candidates and incorrect loss blame. Run `tools/check.sh` at retirement
for the workspace gate, wasm build and installed-wheel planner smoke test.

## Docs to update on completion

Update the worked split in the data model, Cycle 1 progress in the
roadmap, the glossary's implementation status and the current-state
paragraph in AGENTS.md. Mark ADR 0002 implemented and replace active
plan links at retirement.

## Open questions

The maintainer will decide split-piece capture with the repair fixture
and authored deletion with the live-dependant deletion fixture. Both
are tracked in the [idea](../ideas/first-referenced-fillet.md#decision-for-the-human)
and can follow this plan.
