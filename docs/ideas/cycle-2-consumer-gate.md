# Idea: Cycle 2 consumer-gate replay

- Status: Accepted (A), with a verified [ArriX recording and replay](../../tests/consumer/README.md#arrix-counterbore-replay). Split-piece recipe encoding and deletion with live dependants remain open.
- Raised: 2026-12-06
- Prompt (verbatim from the human) — “$idea that”

## Problem

A CAD user picks the floor of hole copy 3 in earlier history and asks to
widen that hole. The feature catalogue may expose one diameter shared by
the source and every copy. The client must preserve which copy the user
picked and ask before broadening the edit. If another edit removes copy 3,
a dependent feature needs an actionable diagnostic and a way to accept a
replacement the user chose.

Cycle 1 proves historical pick replay and tracks eight bolt-pattern walls
across parameter variants. Cycle 2 needs a recorded consumer edit sequence
that also exercises structural edits and repair on a live graph.
[Cycle 1 adapter](../../tests/consumer/README.md#arris-bolt-pattern) ·
[Cycle 2 acceptance](../ROADMAP.md#cycle-2--the-consumer-gate)

## Constraints it runs into

- The client owns history browsing, picks, comments, confirmation and the
  mapping from a selected role to an authored edit. The adapter supplies
  stable roles and ordered provenance. Estema owns the DAG, invalidation,
  reference replay and diagnostics. Keep document commands and kernel
  handles at the consumer boundary. [Charter §§4–6](../../SEED.md#4-prior-art-and-scope)
- Capture uses retained scoped records. Instance identity needs a stable
  role or path that survives changes to entity IDs. The signature rule
  can choose among descendants of that lineage. It cannot recover an
  absent copy. Explicit repair should retain the caller's reference ID
  and preserve the original diagnostic in the recorded sequence.
  [Capture contract](../adr/0001-generated-reference.md) ·
  [Split rule](../adr/0002-split-signature.md) · [Glossary](../../GLOSSARY.md)
- The runtime already stages parameter and explicit dependency edits,
  suppression and inclusive rollback. Validate the whole candidate DAG
  before committing structural changes, including references in the
  inactive suffix. Preserve pending work and the committed snapshot on
  rejection or interruption. The current public runtime has no live
  insertion, reorder, deletion or replacement of named references.
  [Activation contract](../adr/0003-authored-activation.md) ·
  [Rust runtime](../../src/runtime.rs) · [Python surface](../../estema.pyi)
- The v1 record preserves authored inputs and can rebuild with fresh
  evaluators. Compare the repaired incremental result with a fresh reload.
  Keep the deterministic replay independent of a geometry kernel and use
  the consumer's geometry for the source recording and native checks.
  [Persistence contract](../adr/0004-authored-graph-persistence.md) ·
  [Python runtime](../adr/0005-python-runtime.md)

## Decision for the human

### Later

- ⚠ OPEN: How should a recipe distinguish a pick on a particular split
  piece from a pre-split pick? After the lost-copy repair works, the
  maintainer can decide using a fixture with two candidates of one lineage.
  Capture the user's choice and verify it after IDs and candidate order
  change and after reload. Use this evidence to decide whether available
  stable roles suffice, whether a path extension is needed, and how the
  independent checker verifies it. [Open capture decision](../adr/0001-generated-reference.md)
- ⚠ OPEN: What does deletion do when the producer has live dependants?
  The maintainer can decide using a paired deletion fixture. Exercise
  removal of an unused feature and an attempt to delete the cut with the
  datum still referring to it. Compare atomic rejection with a validated
  multi-feature edit that removes or rewires dependants explicitly.
  Assert the resulting graph, affected features and caller IDs, and cover
  a removed rollback marker and any retained results before committing to
  a public policy. [Open deletion decision](../adr/0001-generated-reference.md)

## Decision

The maintainer said “$plan it” on 2026-12-06. The plan carries that
instruction as acceptance of option A and the two Round 1 recommendations.

1. **Q1 — Recording source.** Use the existing ArriX linear counterbore
   pattern and named floor for a headless document command recording. Its
   tests establish which floor names survive the count changes. A full
   chat-client recording can follow when the client supports the same
   history and repair actions.
2. **Q2 — Edit and repair scenario.** Pick copy 3 at count 5. Confirm the
   shared diameter edit, reduce the count to 2, explicitly repair the
   datum to copy 1, then grow the count to 4. Check that the datum still
   uses copy 1 when copy 3 returns.

[ArriX document fixture](../../../arrix/crates/arrix-doc/tests/core_pattern.rs) ·
[ArriX instance contract](../../../arrix/docs/adr/0013-a-pattern-of-features-copies-their-tools.md)
