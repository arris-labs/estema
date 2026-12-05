# Roadmap

The shipped baseline is the deterministic feature-graph regeneration
planner in Rust and Python.

The first consumer is a chat-and-3D CAD. A user can scroll back to an
operation, pick geometry visible at that step and attach an edit request.
The application owns the history view, picking, comments and the feature
catalogue that gives an instruction like “2 mm wider” its meaning. Estema
uses evaluator-supplied provenance to resolve the pick in the current
model and reports the effects of the edit.

## Cycle 1 — rebuild a referenced fillet

The first Rust slice is implemented and verified at `edddfe73d1ef`. Its
geometry-free fixture takes a historical pick through a parameter edit,
reference replay and independent checking. The [worked rebuild](DATA-MODEL.md#worked-rebuild)
and [capture decision](adr/0001-generated-reference.md) record the example.

Rust split signature replay and independent checking were verified at
`903ecd83c73cfa748c2a67c4f7916b5c7b3d3cde` with the focused runtime and
checker tests and `tools/check.sh`. The [worked split](DATA-MODEL.md#split-and-lost-continuations)
and [signature decision](adr/0002-split-signature.md) record the rule and
fixture outcomes.

Rust merged-lineage replay and independent checking were verified at
`753a4cabeeb4f8c8ca7daca5413c829365ba6a71` with both focused
`merged_lineage` tests and `tools/check.sh`. Formatting, Clippy, workspace
tests and doctests, the wasm core build and the installed-wheel README
example passed. The [worked merge](DATA-MODEL.md#merged-continuations)
records both saved references resolving to edge 84.

Rust authored order, explicit dependency edits, suppression and inclusive
rollback were verified at `d533fe089cfdbff610252df08b876a71415e48db`.
The `authored_order`, `authored_dependencies`, `activation_suppression`
and `activation_rollback` filters and `tools/check.sh` passed. The
[worked activation](DATA-MODEL.md#authored-history-and-committed-results)
and [activation decision](adr/0003-authored-activation.md) record the
snapshot and edit behavior.

Rust authored graph persistence and the saved reference sweep were
verified at `baa3abb06dda32f9037abdc03092b491c734566c`. The
`persistence_record`, `persistence_reload` and `persistence_replay`
filters and `tools/check.sh` passed. The
[persistence decision](adr/0004-authored-graph-persistence.md) and
[saved replay](DATA-MODEL.md#authored-graph-persistence) record the
storage contract and rebuilt outcomes.

Python replay was verified at `7ef4a673eb6a9e4e60fdb2747aa023efec487d5f`.
The focused `runtime`, `records` and `replay` pytest filters and
`tools/check.sh` passed. The full installed-wheel suite also passed on
Python 3.10. The shared expectation table covers the moved rim, the
diameter edit, unique and tied splits, merged lineages and loss. Each
language rebuilds with its own mock evaluator. [Python runtime decision](adr/0005-python-runtime.md) ·
[Replay expectations](../tests/fixtures/first_referenced_fillet.json)

Native and Wasm report parity was verified at
`aa1cf4995d40dcfce3ba817896850977bf27eeed`. The standalone parity check
and full gate passed with matching SHA-256
`c13fdbbd1d3c089677a933e79ee8ffe695b916ecfcbb5424ac9c93241725cb37`.
The sweep includes incremental and fresh replay, shuffled feature
storage, reversed split candidates, loss blame and last matched origin,
and failed and blocked statuses with stale revisions. [Replay verification](ARCHITECTURE.md#native-and-wasm-replay-verification)

Weak-provenance replay was verified at
`0bad4ca4e067b88683ada82f2ab2aa266b694609`. The focused Rust runtime,
checker and installed-wheel tests, standalone parity check and full gate
passed. The updated native and Wasm reports matched at SHA-256
`985257d7729c6cb8e155ca015b2763a3f0869d423123e5b6274a925befdda11f`.
The geometry-free adapter yields ordered candidates `[83, 82]` and
ambiguity at pad 20. Both rebuilds block fillet 30, and only the
incremental run retains its stale result. The checker verifies the
ambiguous claims and the precise-origin control. [Worked replay](DATA-MODEL.md#coarse-origin-history)

Kernel-backed consumer replay was verified at
`399b5cc5fd05ea9613e88dd4343932f59df9a9ce`. The opt-in installed-wheel
suite passed all five tests against pinned Arris and Laman checkouts.
The geometry-free gate, `tools/check.sh`, also passed, including 28
installed-wheel Python tests and native/Wasm report parity.
[Consumer fixtures and verification](../tests/consumer/README.md)

### Acceptance fixture — comment on an earlier operation

1. In the mock, sketch 10 defines a 10 mm diameter, pad 20 produces its
   rim, and fillet 30 consumes the rim. Keep a result from the pad step
   for inspection. At the current head, the fillet is active and the pad
   has been regenerated with new entity IDs.
2. Browse to the saved step and pick its rim. Given the producer, result
   revision and picked entity ID, capture a reference recipe from that
   result's provenance. Have the test consumer attach the recipe to
   “make this 2 mm wider.” Release the inspected result and round-trip
   the recipe. Browsing and capture leave the head revision, rollback
   marker and dirty set unchanged and invoke zero evaluators.
3. Resolve the recipe at the current head. Assert the current pad rim is
   edge 81 and its lineage leads to the selected sketch circle. The test
   consumer maps that role to the diameter parameter on 10 and applies
   the edit to the current graph. Assert a 12 mm diameter, evaluator
   calls [10, 20, 30], and the same result as a fresh build. Independent
   feature 40 keeps its cached output.
4. Replay the same comment against two other heads. With a tied split,
   report candidates [82, 83] and blame feature 20. With the rim deleted,
   report the lost reference and blame 20 even if a lookalike exists.
   In both cases the consumer can explain what happened using caller IDs,
   and the pending comment causes no parameter write or evaluator call.

All four steps run in the Rust and installed-wheel Python fixtures. The
split sweep also checks that a unique signature selects edge 83, a tied
split or deleted rim blocks fillet dispatch, and a pending comment on
either unresolved head performs zero parameter writes and evaluator calls.

### Cycle acceptance progress

| [Cycle 1 assertion](../SEED.md#6-core-features-and-acceptance) | Verified so far | Remaining evidence |
| --- | --- | --- |
| Incremental equivalence | Diameter, radius-only, pad-only and no-op call counts. Incremental and fresh builds agree for the moved rim, the unique split and the merge of two rims into edge 84. Tied signatures and a deleted continuation block the fillet. | — |
| Partial results and edits | A failed or suppressed pad blocks the fillet while the independent feature updates. The runtime exposes stale outputs, preserves the snapshot on interruption and retries. Restoration and inclusive rollback dispatch only eligible features. Cyclic authored edits are rejected atomically at the head and in the inactive suffix. | — |
| Persistence and checking | The versioned authored graph preserves pending edits and activation. Fresh evaluators reproduce the moved rim, diameter edit, unique and tied splits, merge, loss and weak-provenance ambiguity after reload. The independent checker rejects false winners, missing or reversed candidates and incorrect blame. It also rejects a formerly resolved merge claim after removal of its origin row. | — |
| Runtime parity | Rust and the installed Python wheel reproduce the shared replay expectations, including the weak-provenance adapter. Native and Wasm reports have matching digests, including call order, ordered candidates, statuses and blame. The replay checks cover shuffled graph input. | — |
| Consumer adapters | The geometry-free adapter covers the shared replay. The native wheel suite matches 8 of 8 Arris bolt-pattern wall identities on each of three variants and their fresh reloads. A named base-rim selection on an Arris vase driven by a Laman sketch survives a sketch radius edit and a round radius edit, with the edited fillet matching a fresh reload. | — |

All five Cycle 1 assertions have recorded evidence. Shared cycle acceptance
is pending.

## Cycle 2 — the consumer gate

Replay a recorded consumer session from historical pick through comment,
edit and rebuild. Include a patterned hole: selecting instance 3 must
preserve its instance role. If the catalogue exposes only a shared source
diameter, the consumer can ask whether to change all instances before
issuing an edit. Assert the selected role, affected feature IDs and
evaluator calls so that a silently broadened edit fails the replay.

Cover insertion, reorder, suppression, deletion and an explicit rollback
marker move. For a split, replay the user's choice of a candidate and
verify that the repaired reference survives the next regeneration. Check
reports and evaluator call counts at each edit. Measure planning and
regeneration separately before revisiting invalidation or scheduling.
