# Roadmap

The shipped baseline is the deterministic feature-graph regeneration
planner in Rust and Python.

## Cycle 1 — rebuild a referenced fillet

The first slice takes a parameter edit through evaluator dispatch, persistent
reference resolution and independent checking. Use the geometry-free
sketch → pad → fillet fixture with an independent branch.

Completion requires the [Cycle 1 assertions](../SEED.md#6-core-features-and-acceptance)
for incremental and fresh equivalence, partial results and interruption,
serialized replay and checker corruption detection, Rust/Python and
native/wasm parity, and separate consumer adapter fixtures.

## Cycle 2 — the consumer gate

Replay a real consumer edit sequence, including repair, with report and
evaluator call-count assertions. Measure planning and regeneration
separately before revisiting invalidation or scheduling.
