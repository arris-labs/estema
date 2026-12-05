# Data model

An authored `Feature` holds the caller's ID, evaluator key, parameters,
explicit dependencies and named reference recipes. The runtime's result
cache holds evaluator output and geometry-free result records separately
from the authored features.

A result record pairs a feature ID with a revision and carries its entity
inventory, kinds, optional per-entity signatures, role bindings and ordered
`Generated` rows. Signature keys must name entities in that inventory.
Entity IDs are local to that result scope. Each row points to an entity in
another scoped result and lists its outputs in the producer's inventory.
To validate a record, the lookup supplies the upstream records named by
its rows. [Reference source](../src/reference.rs)

## Authored history and committed results

The runtime stores the authored order, suppression flags and optional
rollback marker alongside the feature records. Each dependency, including
both prerequisites from a named reference, must precede the consumer in
authored order. Replacing explicit dependencies validates the complete
candidate graph before applying the edit. The runtime keeps the submitted
dependency list and compares distinct edge sets for invalidation.

A marker includes its own feature in the prefix. `None` selects the head.
The authored getters reflect staged edits. A rebuild commits the new
result view with the new activation state. The report uses
`BeyondRollback` for the suffix and `Suppressed` for a suppressed feature
within the prefix. Each status carries the revision of the last successful
result when one exists. Active consumers with unavailable dependencies
report `Blocked` with the missing IDs. Inactive outputs remain accessible
through `stale_result` and reactivation evaluates the returning features
and affected consumers.

With authored order `[40, 10, 20, 30]`, moving the marker to 10 leaves
the sketch and independent feature current. The pad and fillet become
stale in a rebuild that dispatches no evaluator. Moving to 20 runs the
pad, then selecting the head runs the fillet with edge 81 in the new pad
scope. Suppressing 20 at the head blocks 30 on `[20]`. If 40 is also edited
and its evaluator interrupts the rebuild, the prior result view remains
current until retry commits the changes.
[Activation decision](adr/0003-authored-activation.md) ·
[Runtime tests](../tests/first_referenced_fillet.rs)

## Worked rebuild

1. The caller retains sketch 10's record and pad 20's record from the
   earlier result. Sketch 10 binds role `circle` to entity 7, and pad 20
   records that it generated edge 70 from that scoped entity.
2. The caller passes a pick of edge 70 with pad 20's revision and supplies
   the retained records. Capture finds a unique generated path to the
   sketch role and returns a recipe with kind `edge`, producer 20 and a
   `generated_from_role` path to feature 10's `circle` role. The recipe also
   copies edge 70's signature, with schema `pad.rim.centroid_x_um.v1` and
   value 0. The recipe round-trips through Serde and survives release of
   the retained records. [Path encoding](adr/0001-generated-reference.md#decision) ·
   [Signature encoding](adr/0002-split-signature.md#decision)
3. Replay against the current records follows the role to edge 81. The test
   consumer maps that role to sketch 10's diameter and changes it from
   10 mm to 12 mm. The runtime dispatches 10, 20 and 30 in that order.
   The recipe now resolves edge 91. Edge 92 has the same kind and a
   different origin. Fillet 30 consumes edge 91 and independent feature 40
   keeps its cached output.
4. The replay claim names the caller's reference ID, the producer's result
   scope, the source role, ordered candidate IDs and outcome. The checker
   reconstructs the claim from the recipe and both current result records.

## Split and lost continuations

Replay filters the selected role's descendants by kind and deduplicates
them in first-seen provenance order. One candidate resolves on lineage
alone. With several candidates, every signature must share the saved
schema and exactly one must equal the saved integer for replay to resolve.
Otherwise replay reports ambiguity at the producing feature. The report
preserves the full ordered candidate list in either case.

A pad-only edit from the cached 12 mm head gives candidates `[82, 83]` at
−600 µm and 0 µm. Replay chooses 83. The rebuild calls pad 20 and fillet
30 and reuses the results for sketch 10 and independent feature 40. A
fresh build produces the same winner and outputs. The independent checker
derives the winning entity and candidate order from the same records.

When both candidates measure 0 µm, replay reports ambiguity at 20. When
the selected role still exists and its continuation disappears, replay
reports loss at 20 with sketch entity 9 as the last match and an empty
candidate list. Unrelated edge 92 belongs to another role even though its
signature equals the saved signature. If the selected role disappears,
replay reports loss at sketch 10 with no last matched entity. A tied or
lost reference blocks the required fillet input. Replaying the pending
comment against either head reports the caller's comment ID and performs
zero parameter writes or evaluator calls. [Replay tests](../tests/first_referenced_fillet.rs)

## Merged continuations

At 12 mm, pad edges 91 and 92 each have one origin. The caller captures
and round-trips the two recipes from the retained records, then gives
fillet 30 a required named input and a distinct reference ID for each.
The recipe for edge 91 follows sketch 10's `circle` role. The recipe for
edge 92 follows its `other` role.

At 14 mm, those roles bind to current sketch entities 13 and 15. Pad 20
records both scoped origins with `Generated` outputs `[84, 84]` and
`[84]`, respectively. Replay deduplicates each candidate list to `[84]`.
Each claim keeps its caller ID and source role and resolves to edge 84 in
pad 20's current result scope. Edge 84 has no signature. Edge 85 has the
saved signature of edge 91 and descends from a different role. Fillet 30
receives both named inputs in one call, with the same scoped edge.

Removing the `other` origin row leaves `circle` resolved. The `other`
reference reports loss at pad 20, with no candidates and the current
scoped sketch entity 15 as its last match. The independent checker accepts
both updated claims and rejects the former resolved claim for `other`.
[Replay test](../tests/first_referenced_fillet.rs) ·
[Checker test](../crates/estema-check/tests/first_referenced_fillet.rs)

## Coarse origin history

When a pad's history lists several plausible sketch origins for an output,
the test adapter emits one `Generated` row per association in encounter
order. It scopes each origin to the current sketch result supplied to
the pad evaluator. After the pad height increases from 8 mm to 12 mm,
the mock associates edge 83 with both `other` (11) and `circle` (9), face
86 and edge 82 with `circle`, edge 83 again with `circle`, and edge 92
with `other`.

The saved edge 70 recipe follows `circle`. Replay filters out face 86
and deduplicates edge 83, leaving `[83, 82]`. Both edges have the saved
signature, so the claim reports ambiguity at pad 20 and blocks fillet 30
on `rim`. Edge 92 has the same signature and stays outside the selected
lineage. Removing the two associations between `circle` and edge 83
leaves the inventory and signatures intact and resolves edge 82 with
candidates `[82]`. The independent checker verifies both outcomes from
their corresponding records. [Replay test](../tests/first_referenced_fillet.rs) ·
[Checker test](../crates/estema-check/tests/first_referenced_fillet.rs)

## Authored graph persistence

`AuthoredGraph` version 1 requires the `version`, `features` and
`suppressed` fields. The feature sequence follows authored order and the
suppressed IDs serialize in ascending order. An absent or null
`rollback_marker` in JSON selects the head. Each feature keeps its caller
ID, evaluator key, parameters, submitted dependency list and named
references. Each named reference retains its map key, caller ID and recipe.
Recipes without a saved measurement omit the signature field.

`Runtime::authored_graph` includes accepted edits pending rebuild. Export
leaves the live revision, dirty roots and committed results intact. The
record holds authored inputs while evaluators, outputs, inventories,
provenance and revision state belong to the live runtime.

The saved graph fixture releases its prior runtime and rebinds fresh
evaluators after reload. The fresh builds reproduce the moved rim, the
diameter edit, unique and tied splits, merged lineages, loss and ambiguity
from coarse origin history. Each claim uses the rebuilt result scopes.
The independent checker verifies the claims and detects changed winners,
missing or reversed candidates and incorrect blame. Replaying the saved
comment on the reloaded moved-rim head still resolves edge 81 and rebuilds
`[10, 20, 30]` after the 12 mm diameter edit, with feature 40 reusing its
output.
[Persistence decision](adr/0004-authored-graph-persistence.md) ·
[Saved replay test](../crates/estema-check/tests/first_referenced_fillet.rs)

## Worked consumer replay

The ArriX recording projects plate 4 and source hole 7 to Estema
feature 10, the combined pattern and cut 8 to features 20 and 30,
and datum 9 to feature 40. The pattern count includes the source hole.
The revolve root and instance step bind the copy index on 20 as
`counterbore_floor.copy.<index>`. Feature 30's generation record links
that scoped role entity to the current floor face. Each rebuild can
allocate different entity IDs.

1. The client captures copy 3 from retained results and saves its
   recipe and comment. Browsing, picking and requesting confirmation
   leave the authored graph, revision, marker and dirty roots intact.
2. Confirmation changes the shared diameter on 10 to 8.5 mm. The
   rebuild calls `[10, 20, 30, 40]`, and the saved recipe still resolves
   copy 3. Independent feature 90 keeps its result and revision.
3. Reducing count from 5 to 2 removes the copy-3 role. The affected set
   is `[20, 30, 40]` and the calls are `[20, 30]`. The claim for
   reference 403 has empty candidates, loss at 20 and no last matched
   entity. Datum 40 is blocked and its prior result is stale. The native
   client records suggested picks separately from these lineage candidates.
4. The client captures copy 1 and replaces the datum's `plane` recipe.
   The name and reference ID survive. Repair calls `[40]`. Raising count
   to 4 calls `[20, 30, 40]`. Both claims resolve copy 1. Saving and loading
   v1 reproduces the authored recipe and output with fresh result scopes.
5. The structural sequence inserts, reorders and removes independent
   feature 95 with calls `[95]`, `[]` and `[]`. At rollback marker 20,
   features 30 and 40 are beyond the prefix, corresponding to ArriX's
   exclusive cutoff before 8. Suppressing 30 at the head instead blocks
   40 on 30. Each deactivation dispatches nobody, and each restoration
   calls `[30, 40]`. Feature 90 keeps its cached output throughout.

[Edit decision](adr/0006-structural-edits-and-reference-repair.md) ·
[Recorded edits and expectations](../tests/fixtures/consumer_gate.json)

## Planned work

Recipes for picks on split pieces, broader provenance relations and a
policy for deleting features with live dependants are open work.
[Open decisions](ideas/first-referenced-fillet.md#decision-for-the-human)
