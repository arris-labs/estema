# Plan: merged-lineage

- Started: 2026-12-05
- Milestone: [Cycle 1 incremental equivalence and reference checking](../ROADMAP.md#cycle-acceptance-progress)
- Origin: [Cycle 1 merge acceptance](../../SEED.md#cycle-1--rebuild-a-referenced-fillet) and the roadmap's next Rust sweep variant.

## Goal

Capture two rim picks while each has a unique sketch role, then replay
both saved recipes after a sketch edit merges their continuations into
pad edge 84. Each named input on fillet 30 gets the same current scoped
edge, with its own caller reference ID, source role and candidates
`[84]`. The independent checker accepts both claims.

## Non-goals

Capture from the merged edge, recipes for split-piece picks, general
multi-hop provenance, `Modified` and `Deleted` records, authored deletion,
and Python replay or native/wasm report digest parity.

## Design deltas

The evaluator expresses the merge with two ordered `Generated` rows
whose distinct scoped origins both list edge 84. The existing
`generated_from_role` recipe follows one origin per reference.
Kind filtering and first-seen deduplication apply per reference, and
one surviving descendant resolves on lineage alone. The evaluator
owns the provenance facts. [Capture and replay](../adr/0001-generated-reference.md#decision) ·
[Signature rule](../adr/0002-split-signature.md#decision)

This is fixture coverage of the existing Rust contract. Public types,
record formats and signed and unsigned recipe JSON require no changes or
migration. The fixture uses the existing runtime and independent checker
entry points. The existing ADRs cover the decision.

## Steps

- [x] Step 1 **[2]** — Extend the [shared mock](../../tests/fixtures/first_referenced_fillet.rs)
  with a merge variant of the two-rim `EDITED` result. Keep the existing
  variants intact. From retained 12 mm records, capture rim 91 from
  `circle` and rim 92 from `other`, round-trip both recipes, and release
  the retained records. Give fillet 30 the two recipes as required named
  inputs with distinct caller IDs. Edit sketch 10's diameter to 14 mm,
  returning new sketch entity IDs and pad edge 84 from both origins.
  Leave 84 unsigned, list it twice in one origin row, and give a third
  role an unrelated edge with the saved signature of rim 91. Assert that
  the mock fillet receives both scoped inputs in one dispatch. Cover the
  runtime expectations below in a `merged_lineage` test.
  Run `cargo test --locked -p estema --test first_referenced_fillet merged_lineage`.
- [x] Step 2 **[2]** — Add a `merged_lineage` test in the
  [checker suite](../../crates/estema-check/tests/first_referenced_fillet.rs).
  Check both runtime claims using the shared mock and the exact records
  used for replay. Exercise the claim corruptions and the one-origin
  control below. Derive checker verdicts through `check_reference`.
  Run `cargo test --locked -p estema-check --test first_referenced_fillet merged_lineage`.

## Acceptance

- Before the merge, the two recipes replay to 91 and 92 respectively.
  Capturing and round-tripping them invokes zero evaluators. After the
  edit, both claims retain their original reference ID and source role
  and name pad 20's current result scope. Each ordered candidate list is
  exactly `[84]`, and both outcomes resolve to that scope's edge 84.
- The edit dirties exactly `{10, 20, 30}` and calls `[10, 20, 30]`.
  Fillet 30 runs once with both inputs, feature 40 keeps its cached
  result, and a subsequent no-op calls nobody. A fresh build of the same
  authored graph calls `[10, 20, 30, 40]` and agrees on outputs,
  provenance and both claims after allowing for each build's result
  revisions. Assert each claim's scope against its own current pad record.
- The checker returns `Ok(())` for both claims. It returns
  `CheckError::Mismatch` with the correct per-reference claim for an
  unrelated winner, a duplicated candidate, or the other recipe's source
  role substituted into the report. The singleton has one possible
  order. The existing split sweep exercises multi-candidate order and
  swapped-order rejection.
- In a copy of the merged records, remove the `other` origin row while
  leaving its sketch role and the `circle` row intact. Replay for
  `other` gives `Lost` with no candidates, blame 20 and the current scoped
  `other` sketch entity as `last_matched`. Replay for `circle` still
  resolves with `[84]`. The checker accepts both updated claims and
  rejects the former resolved claim for `other` with the lost claim as
  its expected value.
- Run [`tools/check.sh`](../../tools/check.sh) for retirement. Its
  geometry-free gate includes the workspace tests, wasm core build and
  installed Python planner example.

## Docs to update on completion

- [Roadmap](../ROADMAP.md#cycle-acceptance-progress) — Record verified
  merge coverage and its commit, then advance the next item.
- [Data model](../DATA-MODEL.md#split-and-lost-continuations) — Add the
  worked example of two saved roles converging to one scoped pad edge.
- [AGENTS.md](../../AGENTS.md#current-state) — Add the completed Rust
  merge coverage to the current-state summary.

## Open questions

None for this plan. The
[first referenced-fillet idea](../ideas/first-referenced-fillet.md#decision-for-the-human)
remains open for split-piece capture and the behavior of authored
deletion when live dependants exist.
