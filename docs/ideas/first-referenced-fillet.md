# Idea: First referenced-fillet rebuild

- Status: Accepted (A). The first slice landed. See the [worked rebuild](../DATA-MODEL.md#worked-rebuild) and [capture ADR](../adr/0001-generated-reference.md).
- Raised: 2026-12-05
- Prompt (verbatim from the human): “This is greenfield project, $idea what to start implementation from”

## Problem

A CAD user can pick the rim of a pad in an earlier history step and ask
to make it 2 mm wider. The application needs to connect that old pick to
the current model before it can apply the change. Today the Rust and
Python planners can schedule the affected features once the application
knows what to edit. They cannot tell it whether the chosen rim survived
or which sketch role produced it. A consumer that reuses a saved edge ID
can silently edit the wrong geometry after a rebuild.
[Rust planner](../../src/lib.rs) · [Python binding](../../src/python.rs)

## Constraints it runs into

- SEED §§4–5 put feature history, reference replay and diagnostics in
  Estema. The consumer owns geometry, the evaluator vocabulary and the
  mapping from a sketch role to a diameter edit. The authored graph
  stores the recipe and parameters. Kernel handles and cached outputs
  live outside it. [Ownership and evaluator contracts](../../SEED.md#4-prior-art-and-scope)
- SEED §§6–7 and the roadmap require a geometry-free fixture, an
  independent checker and eventual Rust, Python and native/wasm parity.
  Keep the existing planner's ordering and error semantics.
  [Acceptance and stack](../../SEED.md#6-core-features-and-acceptance) ·
  [Roadmap](../ROADMAP.md) · [Project rules](../../.agents/rules/project.md)
- SEED §9 makes roles and provenance paths durable, and scopes dirty
  tracking to features and their transitive dependants. The signature
  rule, split-piece representation and deletion semantics are still open.
  [Kickoff decisions](../../SEED.md#9-decisions-at-kickoff)

## Options

### A — Rebuild one referenced fillet end to end

Start with a table-driven mock and one Rust replay of the successful
historical-pick scenario:

1. Build sketch 10 with a 10 mm diameter, pad 20 from the sketch, fillet 30
   using the pad rim, and independent feature 40. Retain the pad step with
   edge 70 and the provenance that connects it to the sketch circle role.
   At the current head a pad-height edit has rebuilt the rim as edge 81.
2. Capture the old pick from the retained result, using producer 20,
   the inspected result revision and edge 70. Save and reload the recipe
   and release the inspected result. Assert that browsing and capture make
   zero evaluator calls and leave the head revision, rollback marker and
   dirty set unchanged.
3. Resolve the saved recipe at the head. Expect edge 81 and the sketch
   circle role. Have the test consumer map that role to sketch 10's
   diameter and write 12 mm. Regeneration calls exactly [10, 20, 30].
   The mock gives the rebuilt rim a new ID, edge 91, to show that
   fillet 30 consumes the current rim. Verify 40 reuses its cached output
   and compare the incremental outputs and reference outcome with a
   fresh build of the 12 mm graph.
4. Have `estema-check` reconstruct the reference outcome from the recipe,
   inventories and ordered provenance in the replay record. Confirm it
   accepts the correct report and rejects a deliberately wrong winner.
   Keep the checker traversal independent of the production resolver.

About four plan steps. This exercises the authored record and runtime
result boundary, evaluator dispatch, recipe capture and replay, and the
report facts shared with the checker. A single surviving lineage keeps the
signature and split-piece decisions open. The rest of the Cycle 1 sweep,
failure and interruption handling, full graph persistence, cross-runtime
parity and consumer adapter fixtures follow within Cycle 1.

### B — Build the regeneration runtime first

Start with authored features, parameter edits, dispatch and cached results.
Use explicit dependencies to verify edit call order, no-op rebuilds,
failure and retry before adding provenance and historical selection.
About three to four steps for this first milestone. It establishes the
evaluator, cache and diagnostic contracts early and exercises existing
scheduling. It delays testing whether evaluator results carry the
provenance needed for a historical pick, so the first resolver and checker
may require changes to those contracts.

### Do nothing

Keep the planner as the only public behavior. Zero implementation steps
and no change to the contracts. Consumers can schedule regeneration but
still need to build their own evaluator runtime and reference replay to
support edits on older selections.

## Recommendation

Choose A. Start implementation by recording the sketch role, its
generated pad rim in each revision, and the expected calls and reference
outcomes in the mock fixture. Let that replay drive the smallest evaluator
and reference contracts that support the edit. Choose B if a concrete
first consumer needs cache and retry behavior before it can supply
provenance or a recorded pick.

## Decision for the human

### Round 1

1. **Q1 — First implementation slice.** Should we start with A, the
   single historical-pick replay in Rust that carries a parameter edit
   through evaluation, reference replay and independent checking?
   **Preferred answer:** Yes. B prioritizes the runtime and retry
   behavior. Doing nothing keeps the planner-only baseline.

Record an ADR for the historical capture contract when the worked fixture
settles which facts the caller must retain and which the recipe must
carry across revisions. Update the glossary if the agreed contract
introduces a distinct term for the retained result.

*Later*

- ⚠ OPEN: What signature fields, units and tie rule distinguish split
  candidates, and how does a recipe encode a pick on a particular
  split piece? The maintainer can settle these with the split and repair
  fixtures before freezing their public representation.
- ⚠ OPEN: What does deletion do when a producer has live dependants?
  The maintainer can settle this with the authored deletion fixture
  before exposing that edit.

## Decision

- Q1 — Accepted option A. “$plan it” authorizes planning the first Rust
  replay. [ADR 0001](../adr/0001-generated-reference.md) records the
  capture schema for that slice. The maintainer's later decisions above
  cover signatures, split-piece recipes and authored deletion.
