# 0002 Compare signatures on a surviving split

Accepted for Cycle 1 and implemented in the Rust runtime and checker.

## Question

When a previously unique rim splits, what evidence allows replay to choose a descendant?

## Decision

An adapter may attach a schema key and a signed 64-bit measurement to an
entity. The key identifies its field, frame, unit and quantization rule.
Changing any of these requires a new key. Capture copies the picked
entity's optional signature into its recipe. Older recipes load with the
signature absent, and serialization omits the field when absent. Capture
still requires a unique path at the inspected revision. An evaluator
record with a signature for an entity outside its inventory produces a
diagnostic scoped to its owning feature. [Capture contract](0001-generated-reference.md)

For the saved rim, the recipe includes this field.

```json
{
  "signature": {
    "schema": "pad.rim.centroid_x_um.v1",
    "value": 0
  }
}
```

Replay follows provenance, filters by kind and deduplicates in first-seen
order. Zero candidates give loss and one resolves directly. With several
candidates, the saved signature and every candidate signature must exist
and share a schema key. Exactly one equal integer selects the winner.
Every other case reports ambiguity at the producer. The report retains
the entire ordered candidate list, including on success. The checker
derives the same claims independently from the recipe and current records.

## Worked fixture

The adapter supplies `pad.rim.centroid_x_um.v1`, the edge centroid's x
coordinate in the originating sketch frame, rounded to the nearest
micrometre with halfway values rounded away from zero. The saved edge 70
has value 0. For split candidates [82, 83], values [−600, 0] select 83.
Values [0, 0] tie. A missing or differently keyed value on 82 also leaves
both candidates ambiguous, even if 83 matches. When the rim is deleted,
edge 92 with value 0 on another lineage cannot resolve the pick.
[Runtime fixture](../../tests/first_referenced_fillet.rs) ·
[Checker fixture](../../crates/estema-check/tests/first_referenced_fillet.rs)

## Alternatives and consequences

A tolerance band could accommodate drift, but would require a justified
width and reproducible boundary rules. Always requesting a choice would
leave the unique split unresolved. Exact matching keeps comparison
geometry-free and can require a user choice after a small displacement.
The [idea](../ideas/first-referenced-fillet.md) retains the separate
question of how to persist a user's choice of an already split piece.
