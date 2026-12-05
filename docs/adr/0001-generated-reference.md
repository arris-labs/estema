# 0001 Capture and replay a generated reference

## Question

What must a caller retain to capture a historical pick, and what must
Estema record to replay and independently check the reference later?

## Worked fixture

The caller picks edge 70 from pad 20 at revision 1. Its `Generated`
origin is sketch 10's entity 7, bound to the `circle` role. At the head,
the role leads to edge 81. After the diameter edit, the role binds to
entity 9 and leads to edge 91. Edge 92 has the same kind and comes from a
different role. [Fixture inputs](../../tests/fixtures/first_referenced_fillet.rs)

## Decision

A pick contains a producer ID, that producer's result revision and an
entity ID. Feature IDs use the caller's type. Entity IDs and revisions
are unsigned 64-bit values, and kinds and role keys are strings. For
capture, retain the producer's inventory and ordered
`Generated` rows with revision-scoped origin entities, plus the
inventories and role bindings of those upstream results. The caller
supplies those records by feature ID. The pad and sketch can have
different revisions. The origin in each `Generated` row must match the
scope of the supplied upstream record. Capture checks the pick revision
before inspecting the selected entity or its provenance.

Each result groups its entity kinds, local role bindings and ordered
`Generated` rows. A role binds to an entity in the same inventory. Every
row refers to an entity in another supplied result and lists its outputs
in the producer's inventory. Every inventory entity has a local role or
a `Generated` origin. These checks report inconsistent provenance at the
producer that owns the record. Repeated `Generated` outputs are accepted
and collapse during replay, preserving the first occurrence across rows.

Capture requires one distinct direct origin, one local role binding for
that origin and one compatible output along the path at the inspected
step. This gives a recipe whose original replay uniquely selects the
pick. Other historical selections return an unsupported capture error.

The Serde recipe stores the expected kind, the producing feature ID and
a tagged path. The first path is `generated_from_role` with the source
feature ID and local role key. The JSON form for the fixture is

```json
{
  "expected_kind": "edge",
  "producer": 20,
  "path": {
    "relation": "generated_from_role",
    "source": { "feature": 10, "role": "circle" }
  }
}
```

The recipe survives release of the historical records. Replay reads
the supplied current results, finds the role binding and follows its
`Generated` rows. Kind matching filters those descendants. Exactly one
candidate resolves. Zero candidates report loss at the feature where the
path stopped, with the last matched scoped entity when one exists. More
than one candidate reports ambiguity at the producer, with candidates
in provenance order after deduplication.

## Alternatives and consequences

Persisting edge 70 or a result handle would tie the selection to the
historical result. Searching the current inventory for an edge of the
same kind could select edge 92. A stable role and explicit relation
describe the lineage across both the head rebuild and the diameter edit.

To check a replay, retain the recipe and the exact result records used,
including inventories, role bindings and ordered provenance. The public
report associates the caller's reference ID with the producer's result
scope, the source role, ordered candidate IDs and the outcome. A resolved
outcome claims a scoped winner. Loss and ambiguity claim the responsible
feature, and loss includes the last matched origin when present. A
checker can derive these claims without a historical result, evaluator or
production resolver. This decision specifies the recipe encoding only.

[ADR 0002](0002-split-signature.md) establishes the optional signature
field for pre-split picks.

⚠ OPEN: The maintainer will settle split-piece recipes with the repair
fixture and authored deletion with the deletion fixture.
[Idea](../ideas/first-referenced-fillet.md#decision-for-the-human)
