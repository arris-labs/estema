# Plan: First referenced-fillet rebuild

- Started: 2026-12-05
- Milestone: [Cycle 1 historical-pick acceptance, successful variant](../ROADMAP.md#acceptance-fixture--comment-on-an-earlier-operation)
- Origin: [First referenced-fillet idea, option A](../ideas/first-referenced-fillet.md#decision)

## Goal

Through the Rust API, a test consumer can capture an earlier pad rim,
round-trip its reference recipe, and replay it against the current model.
The consumer uses the recovered sketch circle role to change a diameter
from 10 mm to 12 mm. Estema regenerates the affected features, resolves
the fillet's required input to the rebuilt rim, and emits the reference
facts an independent checker needs to verify the result.

## Non-goals

Signature matching, split-piece capture and repair, the full provenance
sweep, graph save/load, graph structure and activation edits, Python
bindings for the new APIs, native/wasm report digest parity, and
kernel-backed adapter fixtures remain in later work. The fixture
consumer owns the comment and the role-to-parameter mapping.

## Design deltas

- Add Rust entry points for capturing a pick from a retained result,
  resolving a recipe against current results, and evaluating a validated
  graph after a parameter edit. Keep the existing planner API, Rust
  `Copy + Ord` IDs, Python unsigned 64-bit IDs, and
  `GraphError.args` conventions. Reuse the planner's full-graph
  validation and deterministic scheduling for the new runtime.
- The caller supplies feature IDs, evaluator keys, parameters and
  ordered provenance. A named reference contributes a dependency on
  its producer. The runtime keeps inventories, revisions and cached
  results outside the authored graph. General-purpose evaluators
  receive parameters, resolved named inputs and required current
  upstream results. The test adapter owns the meanings of sketch, pad,
  fillet and circle.
- A capture identifies the producing feature, inspected result revision
  and picked entity. The caller retains sufficient provenance to walk
  back to a role in that historical result. The recipe stores the
  expected kind, producer and durable path from a sketch-local role
  through the pad's `Generated` relation. Serde round-trips the recipe
  without requiring the historical result, its entity IDs or a live
  result handle. The first recipe encoding covers the worked path.
- Add `estema-check` as a workspace crate. It can read the Rust record
  types. It reconstructs the reference outcome from the recipe,
  inventories and ordered provenance, then compares it to the report
  without using the production resolver or evaluator. The report
  associates the claim with the caller reference, producer and result
  revision so a checker can distinguish reused entity IDs.
- Record the capture contract and minimal recipe and report fields in
  an ADR before settling their Rust or serialized representation.
  [Evaluator and reference contracts](../../SEED.md#5-the-evaluator-and-reference-contracts)

## Steps

- [x] Step 1 **[1]** — Add a geometry-free input and expectation table
  under `tests/fixtures/` and a replay test target
  `tests/first_referenced_fillet.rs`. Record the authored graph,
  historical and current inventories and the ordered provenance from the
  sketch circle to each pad rim. Keep expected winners and call counts
  explicit and separate from evaluator data. Include a same-kind edge
  with no link to the circle in the edited result. First exercise the
  existing planner with the fixture, including shuffled graph storage
  order, duplicate edges and duplicate changes. Check
  `cargo test --locked --test first_referenced_fillet fixture_schedule`.
  The fixture uses Rust tables so the test can replay it without adding a
  parsing dependency. Edge 92 comes from a second sketch role in the
  edited result.
- [x] Step 2 **[3]** — Implement capture and replay for the worked path
  against supplied result records. Use the fixture to settle and write
  the capture ADR, including required historical provenance, recipe
  fields and the minimum facts the checker needs. Round-trip a recipe
  captured from edge 70, drop the inspected result and resolve edge 81
  and the sketch circle role from the head records. Reject a pick
  scoped to the wrong revision and reject inconsistent provenance with
  the offending producer in the diagnostic. Exercise the same path
  with the continuation absent and with two compatible candidates.
  Report lost at 20 with the last matched origin, or ambiguous at 20
  with candidates `[82, 83]` in provenance order after deduplication.
  Include the caller reference ID in both outcomes. Check
  `cargo test --locked --test first_referenced_fillet capture_and_resolve`.
  [ADR 0001](../adr/0001-generated-reference.md) records the historical
  scope checks, tagged recipe encoding and replay claims.
- [x] Step 3 **[3]** — Connect the replay to keyed evaluators and cached
  results. Validate the graph before dispatch, including implied
  dependencies from references. Reject a disconnected cycle with no
  evaluator calls. Exercise a clean head with cached results and the
  retained pad step. Browse, capture and serialize the recipe without
  mutating runtime state. Resolve the saved comment and apply the 12 mm
  diameter via the mock consumer. Give fillet 30 a separately identified
  named reference to the same lineage and assert it receives edge 91.
  Compare current outputs and reference outcomes with a fresh build of
  the same graph. Assert the radius-only and no-op call counts. Check
  `cargo test --locked --test first_referenced_fillet rebuild`.
  The runtime schedules both the named reference's producer and the
  role source as required inputs and validates each new result against
  the upstream records the evaluator received. It assigns one revision
  to the rebuilt results on commit. Reused results retain their original
  revisions. The fixed graph evaluates at the head, with an empty
  rollback marker. The caller retains historical result records for
  browsing and capture.
- [x] Step 4 **[2]** — Exercise failure and retry on the same runtime.
  Fail 20 while also changing 40. Mark 20 failed and 30 blocked, retain
  their prior successful outputs as stale with their revisions, allow
  40 to update, and verify 30 receives no stale input. With an
  independent interruption injected after 10 finishes, verify the
  committed snapshot stays intact and a retry without interruption
  produces the same current outputs and reference outcome as a fresh
  build. Verify that an unresolved required reference blocks dispatch
  of 30 and preserves the reference diagnostic. Check
  `cargo test --locked --test first_referenced_fillet partial_results`.
  The report gives every feature a committed status and records actual
  callback dispatches, including failed calls. Failed and blocked features
  stay dirty. Their retained outputs are available through `stale_result`.
  A blocked status names the unavailable direct dependencies or the
  required input. Lost and ambiguous input claims remain in the report's
  reference map under the consuming feature and input name. An interrupted
  run returns the interrupting feature ID and preserves the previous
  revision, result availability and pending edits.
- [x] Step 5 **[3]** — Add the independent `estema-check` crate, update
  the root workspace manifest and lockfile, and test against the same
  fixture. Feed the checker a trace from the public Rust replay, with
  the recipe, revision-scoped inventory, ordered origins, claimed
  candidates and winner. Include a readable trace in the test failure
  output with the dirty set, evaluation order and feature statuses.
  Accept the real 12 mm report. Change its winner from 91 to the
  same-kind edge outside the lineage and require a mismatch for the
  claimed reference. Check `cargo test --locked -p estema-check` and
  `cargo test --locked --workspace`.
  The checker takes the caller's reference ID, recipe and a lookup of the
  records available during replay. It validates the provenance endpoints,
  derives the full claim and returns the expected report on a mismatch.
  The checker tests and the Estema integration test run the same historical
  pick replay with a test-only adapter.

## Acceptance

Run `cargo test --locked --test first_referenced_fillet`,
`cargo test --locked -p estema-check`, and `tools/check.sh`. The gate
includes the wasm core build and the installed-wheel planner example.

- Changing 10 schedules `[10, 20, 30]` with the original or shuffled
  graph storage order and repeated dependencies and changes. Reject a
  disconnected cycle before dispatch and preserve the planner's sorted
  blocked IDs, including features downstream of the cycle.
- Pick edge 70 from the saved pad result. Round-trip the recipe, release
  the retained result and resolve to edge 81 and the original sketch
  circle. Browsing and capture invoke zero evaluators and leave the
  head revision, rollback marker and dirty set unchanged.
- Applying the comment sets 10's diameter to 12 mm and invokes
  `[10, 20, 30]` exactly. Fillet 30 receives 91 from the current pad
  result and 40 reuses its cached output. A radius-only edit invokes
  `[30]` and a no-op rebuild invokes nobody. Compare incremental and
  fresh current outputs and reference outcomes for equivalent authored
  state, comparing entity IDs within their respective result scopes.
- A same-kind edge outside the lineage cannot resolve a lost recipe.
  Unranked survivors retain their recorded order after deduplication.
  Failure and interruption satisfy the status, snapshot and retry
  assertions in step 4.
- The independent checker accepts the actual report and rejects the
  corrupted winner using the same recorded inputs.

## Docs to update on completion

- Record the historical capture contract under [ADRs](../adr/README.md)
  during step 2. At retirement, link the worked example from the
  [roadmap](../ROADMAP.md) and mark which Cycle 1 assertions landed.
- Update the architecture and data model docs listed in
  [SEED §10](../../SEED.md#10-directives-for-the-scaffolding-session) with
  the implemented boundary and the worked path. Mark later contracts as
  planned. Update the [glossary](../../GLOSSARY.md) if the ADR introduces
  a distinct term for the retained result.
- Update the [README](../../README.md), the current state in
  [AGENTS.md](../../AGENTS.md), and the Unreleased
  [changelog](../../CHANGELOG.md). Retarget the accepted idea's plan link
  to the durable record at retirement.

## Open questions

- The maintainer's later decisions on split signatures, split-piece
  recipes and authored deletion remain in the
  [idea](../ideas/first-referenced-fillet.md#decision-for-the-human).
