# Plan: cycle-1-consumer-adapters

- Started: 2026-12-05
- Milestone: [Cycle 1 assertion 5](../../SEED.md#6-core-features-and-acceptance) and the [consumer adapters row](../ROADMAP.md#cycle-acceptance-progress)
- Origin: Maintainer request to plan the remaining Cycle 1 consumer fixtures.

## Goal

Through the installed Estema wheel, capture eight wall selections on the
default Arris bolt pattern and replay them by hole of origin on all three
recipe variants. Re-express the vase corpus's base-rim selection as a
Laman sketch, an Arris loft and a fillet that receives its edge from
Estema after a sketch edit.

## Non-goals

Production adapters, general kernel-history translation, split-piece
capture, deletion and repair, and Cycle 2 consumer session replay.

## Design deltas

- Use the existing Python runtime, capture, named reference and v1
  authored record APIs. The tests act as the consumer. Arris models,
  handles, Laman coordinates and fixture ID maps live in opaque evaluator
  outputs. There are no public API, record, manifest or shipped dependency
  changes and no new ADR. [Capture contract](../adr/0001-generated-reference.md) ·
  [Authored records](../adr/0004-authored-graph-persistence.md) ·
  [Python runtime](../adr/0005-python-runtime.md)
- Publish the fixture entities required for each selection. Capture
  expects one upstream role and one compatible descendant. For the bolt
  pattern, compose the eight cut records up to the final body and project
  each tool wall's ordered generated faces into its own Estema
  `Generated` row. Query by the tool's entity handle before projecting.
  All eight primitives use Arris's cylinder-wall role, so composing the
  primitives down to that shared role would discard the hole distinction.
  For the vase, map the base circle's stable sketch ID to the loft's
  first-section rim via the Arris role. Keep entity IDs revision-scoped,
  and issue different selectable IDs on successive builds so replay
  exercises the recipe. Preserve source output order in each row.
  [Arris split order](../../../arris/docs/adr/0009-no-name-grammar-a-guaranteed-split-order.md) ·
  [Estema reference implementation](../../src/reference.rs)
- Translate the bolt recipe's box and cylinder expressions into Python and
  use the recipe's named targets and tools for the cuts. Check cylindrical
  centres and radii to an absolute tolerance of `1e-9` mm.
- Build wheels from pinned source checkouts supplied to the opt-in
  harness. Use Arris `f13c1f8513e0f177adc7463d321636e7fc304951` and
  Laman `7daa51ddbd62d5e28ea6bacd3d2141ca54dabaed` (`v0.4.0`).
  Read the bolt recipe and vase expectations from that Arris checkout.
  Keep the tests under `tests/consumer/`, separate from
  [the installed-wheel core suite](../../tools/check-python.sh).
- Load the Arris corpus harness by file path and retain the provenance
  returned by the source script's `body` stage. Use that record to compare
  the role's output with the script's geometric selection. Seed the Laman
  circle at 17 mm so the radius constraint must move it in both builds.
- Give each vase loft evaluation new edge IDs in Arris provenance order.
  Compare the default graph bodies with the script and the edited fillet
  with the fresh build using Arris Euler counts and a relative volume
  tolerance of `1e-9`.

## Steps

- [x] Step 1 **[2]** — Deliver `tools/check-consumer-adapters.sh` and the
  vase source check in `tests/consumer/test_vase.py`. Accept Arris and
  Laman checkout paths as the first two arguments and pytest filters
  after them. Verify the pinned sources, build the three wheels with
  `uv build --wheel`, and install them with pytest in a temporary
  environment. Run from outside all three source trees with isolated
  imports. An unavailable checkout, build failure or import failure
  fails the check. Run the pinned vase script through Arris's corpus
  harness at default parameters and check `body` and `base_round`
  against the recorded outcomes. Probe the loft's
  `Role("loft", "StartEdge", 0, 0, 0)` against the script's base-rim
  geometry, and confirm the Laman radius constraint yields a checked
  circle profile at 18 and 19 mm. Run the consumer command below with
  `-k vase_source`.
- [x] Step 2 **[2]** — Add the vase graph and replay to the same test
  module. Feature 10 solves and extracts the base circle profile with
  stable sketch entity ID 7. Feature 20 uses those solved coordinates
  to build the base section of the ruled loft. Other sections retain the
  source script's heights and radii. Capture the base rim from the
  default loft and its upstream record, then bind that recipe as
  feature 30's required `base_rim` input. Seed the consumer graph with
  that recipe before testing edits. Pass the resolved handle to
  `Model.fillet` and verify the input against the script's geometric
  selection criterion in the test. Exercise the vase acceptance below
  with `-k vase`.
- [x] Step 3 **[2]** — Add `tests/consumer/test_bolt_pattern.py`. Read
  the pinned recipe's base parameters and variant overrides. Follow its
  box, eight cylinders and eight sequential cuts. Feature 10 builds
  the plate and tools in one Arris model and gives each tool wall a
  distinct stable role `h0.wall` through `h7.wall`. Feature 20 performs
  the cuts and projects the composed records. Feature 30 consumes the
  eight captured named inputs and records what was dispatched. Exercise
  the bolt acceptance below with `-k bolt_pattern`. Include the source
  hole and variant in mismatch output.
- [x] Step 4 **[1]** — Run the complete consumer command and
  `tools/check.sh`. Record the checkout SHAs, fixture parameters,
  selected corpus stage, evaluator calls and match counts in
  `tests/consumer/README.md`. Include the invocation from pinned clean
  worktrees and the observed kernel and sketch checks. Record the
  verification commit in the roadmap during retirement.

## Acceptance

Run from the Estema root. Supply existing clean checkouts at the two
source revisions above. The opt-in script is delivered in step 1.

```sh
tools/check-consumer-adapters.sh /path/to/arris /path/to/laman
tools/check.sh
```

### Bolt pattern

Use Arris's
[bolt-pattern-rebuild fixture](../../../arris/tests/fixtures/provenance/bolt-pattern-rebuild/fixture.json).
The tuples below are plate thickness, hole radius and pitch radius in mm.

| Build | Parameters | Expected hole identities |
| --- | --- | --- |
| Default | `(10, 3, 35)` | 8 of 8 |
| Thicker/wider | `(12, 3.5, 35)` | 8 of 8 |
| Tighter | `(10, 3, 30)` | 8 of 8 |

- Capture the eight recipes once from the default, with the original
  picks identified independently by cylinder centres on the pitch
  circle. Compare each recipe's source to the expected `hN.wall`.
- Run default, thicker/wider and tighter on the same bound graph,
  applying each override to the default parameter set. Both edits
  report affected IDs `{10, 20, 30}` and call order `[10, 20, 30]`.
  Each named claim has a singleton candidate list and resolves to a
  distinct current face on the final body. The eight composed Arris
  origins name their individual tools. Independently query each
  resolved cylindrical face and verify the expected hole centre and
  radius from the recipe. A wall swap fails even if the body still has
  eight holes. Require Arris's body checker to report success.
- Save and reload each authored variant with fresh evaluators. Compare
  caller reference IDs, source roles, outcome, and measured hole
  geometry with the incremental build. Compare current entity IDs
  within each build's own result scope.

### Vase base rim

Use the `body` and `base_round` stages of
[vase/part.py](../../../arris/crates/arris-py/corpus/vase/part.py).
The `hollow` stage is outside the graph. Use the script's original
18 mm base radius and 1 mm round at capture. Change the sketch radius
to 19 mm, then the round radius to 1.25 mm.

- Use Laman's solver and profile extraction. Require clean constraint
  and profile checker results, one closed circle from sketch entity 7,
  and the authored radius within solver tolerance. The loft receives
  the solved profile through feature 10's output.
- The fixed `base_rim` recipe resolves to a singleton current edge on
  the base plane at the solved radius. Require the exact resolved
  handle to reach the Arris fillet and the resulting body to pass the
  Arris checker. The default stage outcomes agree with the source
  script. Compare the edited fillet's topology counts and volume
  within tolerance to a fresh build loaded with the saved recipe.
- Assert affected IDs and evaluator calls `[10, 20, 30]` on the sketch
  edit, `[30]` on the round edit, and empty on a no-op rebuild. The
  round edit uses the cached loft and consumes its current rim.

The existing core gate still verifies the geometry-free fixtures,
independent Estema checker including corrupt claims, installed Python,
and native/Wasm parity. The consumer suite verifies live native wheels.

## Docs to update on completion

- [Roadmap](../ROADMAP.md#cycle-acceptance-progress) consumer-adapters
  row and [architecture ownership](../ARCHITECTURE.md#ownership) with
  the opt-in harness and verification evidence.
- [AGENTS.md current state](../../AGENTS.md#current-state) with the
  verified fixtures. Record shared Cycle 1 closure through
  [/close-cycle](../../.agents/skills/close-cycle/SKILL.md) after retirement.

## Open questions

There are no product decisions required for these fixtures. The
[first referenced-fillet idea](../ideas/first-referenced-fillet.md#decision-for-the-human)
retains split-piece capture and deletion with live dependants.
