# 0006 Structural edits and reference repair

Accepted for Cycle 2 and implemented in Rust and Python.
[Activation](0003-authored-activation.md) ·
[Persistence](0004-authored-graph-persistence.md) ·
[Python runtime](0005-python-runtime.md)

## Question

How can a consumer edit authored history and explicitly repair a named
input while preserving the committed result view until rebuild?

## Decision

| Runtime method | Authored effect |
| --- | --- |
| `insert_feature(index, feature)` | Insert at a zero-based position in `0..=len` and mark the new feature dirty. Index `len` appends. |
| `reorder_feature(id, index)` | Move an existing feature to its zero-based position in the final order, in `0..len`. The rollback marker stays attached to its feature. Rebuild uses the resulting activation changes and reuses current results when activation and inputs are unchanged. |
| `remove_feature(id)` | Remove an unused feature and clear its authored suppression flag and dirty root. Move the rollback marker first if it names this feature. |
| `set_reference(id, name, recipe)` | Replace an existing named input's recipe, retaining its map key and caller reference ID. A changed recipe marks the consumer dirty even if its prerequisite IDs are unchanged. An equal recipe leaves pending work intact. |

Each edit that changes the graph validates the full candidate DAG and
authored precedence, including explicit dependencies and both recipe
prerequisites in suppressed features and beyond the rollback marker.
Rejected edits preserve authored state, pending work and the committed
snapshot. Structural and graph errors retain caller IDs.

| Condition | Rust error | Python exception arguments |
| --- | --- | --- |
| Duplicate feature | `EditError::Graph(GraphError::DuplicateFeature(id))` | `GraphError("duplicate_feature", id)` |
| Unknown edited feature | `EditError::Graph(GraphError::UnknownChange(id))` | `GraphError("unknown_change", id)` |
| Missing prerequisite, including removal of a required feature | `EditError::Graph(GraphError::UnknownDependency { feature, dependency })` | `GraphError("unknown_dependency", feature, dependency)` |
| Cycle | `EditError::Graph(GraphError::Cycle { blocked })` | `GraphError("cycle", blocked)` |
| Invalid position | `EditError::PositionOutOfBounds { index, len }` | `EditError("position_out_of_bounds", index, len)` |
| Prerequisite after its consumer | `EditError::OrderViolation { feature, dependency }` | `EditError("order_violation", feature, dependency)` |
| Removal of marker feature | `EditError::RollbackMarker { feature }` | `EditError("rollback_marker", feature)` |
| Unknown named input | `EditError::UnknownReference { feature, name }` | `EditError("unknown_reference", feature, name)` |

Authored getters and saves include pending edits immediately in the
existing v1 format. A pending removal keeps its previous result readable
in the committed snapshot. When rebuild commits it, result lookup and
reports drop the removed feature. A removal by itself dispatches no
evaluators and keeps the result revision. Removing and reinserting the
same ID before commit starts a new result history for that ID.
An interrupted rebuild preserves the prior snapshot for retry.

## Worked fixture

The consumer's historical pick binds copy 3 through feature 20's
`counterbore_floor.copy.3` role and feature 30's generated face. Approval
of the shared diameter edit changes feature 10 and preserves the pick's
lineage. Reducing the pattern to count 2 removes the role. The claim for
datum 40's `plane` input keeps reference ID 403, has no candidates or last
matched entity, and reports loss at 20. The previous datum result becomes
stale. The consumer captures copy 1 and calls
`set_reference(40, "plane", recipe)`. Only 40 dispatches for the repair.
Count 4 restores copy 3 while the repaired datum stays on copy 1, including
after save and reload.

Inserting independent feature 95 dispatches just 95. Reordering it across
the pattern within the active prefix reuses current results. Moving it
across the rollback marker changes activation. Removing 95 commits with
zero dispatches. Moving the datum before an authored prerequisite or
removing a prerequisite fails validation.
[Worked replay](../DATA-MODEL.md#worked-consumer-replay) ·
[Rust replay](../../tests/consumer_gate.rs) ·
[Installed-wheel replay](../../tests/python/test_consumer_gate.py)

## Alternatives and consequences

A delete-and-rewire or cascade operation would need a consumer decision
about each affected input or feature. The single-feature removal keeps
all remaining prerequisites valid and leaves that policy open. Explicit
recipe replacement lets the consumer choose a new input while preserving
the diagnostic ID. A surviving recipe continues to follow its own lineage
until the caller changes it.
