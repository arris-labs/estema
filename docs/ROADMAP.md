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

Closed. All five [acceptance assertions](../SEED.md#6-core-features-and-acceptance)
passed at `b84962299d01ed5b20577f917f6d4b73ece039f2`. The
[shared gate](../tools/check.sh) passed formatting, Clippy, 39 Rust tests,
the Rust doctest, the Wasm core build and 28 installed-wheel Python tests.
Both README examples and the same Python suite also passed on Python 3.10.

### Acceptance fixture — comment on an earlier operation

Rust and the installed Python wheel replay the historical pad pick and
resolve the saved recipe at the head to edge 81 from sketch 10's circle.
Capture leaves the head revision, rollback marker and dirty set intact
and makes zero evaluator calls. The recipe survives release of the
retained records and save and reload. The comment changes the diameter
from 10 mm to 12 mm, dispatches `[10, 20, 30]` and keeps feature 40 cached.
At tied-split and lost heads the comment reports blame at pad 20 and
performs zero parameter writes and evaluator calls.
[Worked rebuild](DATA-MODEL.md#worked-rebuild) ·
[Split and loss](DATA-MODEL.md#split-and-lost-continuations)

| Assertion | Verified evidence |
| --- | --- |
| Incremental equivalence | Sketch, fillet-radius and no-op edits call `[10, 20, 30]`, `[30]` and `[]` respectively. The sweep matches fresh outputs and reference outcomes. A unique split selects 83, a tied split keeps `[82, 83]` and blocks the fillet, both merged references select 84, and a deleted rim stays lost despite a lookalike. [Rust runtime tests](../tests/first_referenced_fillet.rs) · [Shared expectations](../tests/fixtures/first_referenced_fillet.json) |
| Partial results and edits | A failed pad leaves stale results and blocks the fillet while feature 40 updates. Interruption after sketch evaluation preserves the snapshot and allows retry. Suppression, restoration and rollback across the pad pass, as does atomic rejection of cyclic edits. [Rust runtime tests](../tests/first_referenced_fillet.rs) · [Python runtime tests](../tests/python/test_runtime.py) |
| Persistence and checking | Fresh evaluators reproduce the saved sweep. The independent checker reconstructs candidates and blame and rejects false winners, missing or reversed candidates and incorrect blame. [Saved replay and corruption tests](../crates/estema-check/tests/first_referenced_fillet.rs) |
| Runtime parity | Rust and the installed Python wheel agree on the shared expectations. Native and Wasm reports match at SHA-256 `985257d7729c6cb8e155ca015b2763a3f0869d423123e5b6274a925befdda11f` with shuffled storage, ordered candidates, blame and statuses. The weak-provenance adapter reports `[83, 82]` and ambiguity at pad 20. [Replay verification](ARCHITECTURE.md#native-and-wasm-replay-verification) |
| Consumer adapters | The separate pinned-wheel suite passed all five tests. All eight Arris bolt-pattern walls matched their hole of origin in the default, thicker-wider and tighter builds and their fresh reloads. The Laman-driven Arris vase replays the named base rim from the corpus `body` and `base_round` stages through a sketch radius edit from 18 to 19 mm and a round radius edit from 1 to 1.25 mm. The edited fillet matches a fresh reload. [Pinned sources, commands and fixture results](../tests/consumer/README.md) |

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

### Evidence from the consumer-gate replay

The seven replay acceptance commands passed at Estema
`34ec3a2ee294230274e5194e942346165b49bd70` against the pinned
ArriX revision `72b6d4495e48f9fbb0e2962377d05734237c109d`. The
headless recorder observed the copy-3 pick and confirmation of the
shared edit. Rust and the installed Python wheel replay loss of copy 3
and explicit repair to copy 1, which remains selected through regrowth
and save and reload. The same replay checks structural and activation
edits, report details and evaluator calls. The independent checker
rejects a substituted winner and incorrect loss blame. The shared gate
passed, including matching native and Wasm reports. The timing run
measured planning and regeneration separately for four transitions.
[Commands, digests and timings](../tests/consumer/README.md#arrix-counterbore-replay) ·
[Worked replay](DATA-MODEL.md#worked-consumer-replay) ·
[Structural edit and repair contract](adr/0006-structural-edits-and-reference-repair.md)

This replay exercises loss after removing a pattern instance. Capture of
a particular split piece and removal of a producer with live dependants
remain open. Cycle 2 closure is tracked separately.
[Open design work](DATA-MODEL.md#planned-work)
