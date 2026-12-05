# Data model

An authored `Feature` holds the caller's ID, evaluator key, parameters,
explicit dependencies and named reference recipes. The runtime's result
cache holds evaluator output and geometry-free result records separately
from the authored features.

A result record pairs a feature ID with a revision and carries its
entity inventory, kinds, role bindings and ordered `Generated` rows.
Entity IDs are local to that result scope. Each row points to an entity in
another scoped result and lists its outputs in the producer's inventory.
To validate a record, the lookup supplies the upstream records named by
its rows. [Reference source](../src/reference.rs)

## Worked rebuild

1. The caller retains sketch 10's record and pad 20's record from the
   earlier result. Sketch 10 binds role `circle` to entity 7, and pad 20
   records that it generated edge 70 from that scoped entity.
2. The caller passes a pick of edge 70 with pad 20's revision and supplies
   the retained records. Capture finds a unique generated path to the
   sketch role and returns a recipe with kind `edge`, producer 20 and a
   `generated_from_role` path to feature 10's `circle` role. The recipe
   round-trips through Serde and survives release of the retained records.
   The [ADR](adr/0001-generated-reference.md#decision) gives the JSON form.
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
them in first-seen provenance order. In the split fixture it reports
ambiguity at pad 20 with candidates `[82, 83]`. If the role still exists
but its compatible continuation is gone, replay reports loss at 20 with
the last matched sketch entity. The unrelated edge cannot supply a
continuation. If the role is gone, replay reports loss at sketch 10 with
no last matched entity. Either outcome blocks an evaluator that requires
the reference. [Replay tests](../tests/first_referenced_fillet.rs)

## Planned representation

Only the reference recipe has a Serde representation in this slice.
The versioned authored graph format and serialized replay reports are
planned. Signature ranking, recipes for picks on split pieces, broader
provenance relations and the authored deletion policy are open work.
[Open decisions](ideas/first-referenced-fillet.md#decision-for-the-human)
