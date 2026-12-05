# Idea: Authored activation

- Status: Accepted (A) and implemented in Rust. The [authored activation ADR](../adr/0003-authored-activation.md) records the contract.
- Raised: 2026-12-05
- Prompt (verbatim from the human) — “$plan next thing”

## Problem

A CAD caller needs to suppress pad 20, inspect the model before the pad
using the rollback marker, then restore the required input to fillet 30.
Before this change, the Rust runtime validated and scheduled a fixed DAG.
Its rollback getter always returned `None`, and the runtime lacked an edit
entry point to validate a new edge against a live graph with cached results.

## Constraints it runs into

The marker activates a prefix of a dependency-valid authored order.
Suppression makes a feature unavailable and blocks active consumers with
required inputs. Structural edits validate the whole graph before
commit. Interrupted rebuilds preserve the committed snapshot and leave
pending work available to retry. The planner schedules the lowest ready
ID, and the Rust runtime already accepts shuffled constructor input.
Historical browsing and pick capture do not move the marker. [Charter §§5–6](../../SEED.md#5-the-evaluator-and-reference-contracts) ·
[Historical capture](../adr/0001-generated-reference.md) ·
[Shuffled-input fixture](../../tests/fixtures/first_referenced_fillet.rs)

## Options

### A — Preserve the existing constructor and commit activation with results

Keep `Runtime::new` accepting unordered input and derive its authored
order from a full deterministic schedule. Add an ordered constructor for
consumers with an existing history. Treat a marker ID as the inclusive
end of the prefix and `None` as the head. Validate the order independently
of evaluator dispatch, including edges from named references. An explicit
dependency edit preserves the order and is rejected if the candidate DAG
or order is invalid.

Expose accepted edits through the authored getters immediately. Apply
activation to current and stale result visibility and to the rebuild
report when the rebuild commits, including deactivation-only rebuilds.
An interrupted run therefore leaves the previous result view intact.
Rebuild reactivated features and affected consumers, retaining previous
outputs for stale display. Use separate report states for suppression and
the suffix beyond rollback. When both apply, the suffix state takes
precedence until it re-enters the prefix. This is roughly four plan
steps, including an ADR.

### B — Apply activation to result visibility at edit time

Keep the ordered constructor and validation from A. Hide outputs as soon
as an activation edit is accepted, and rebuild newly eligible features
on the next run. This gives a caller immediate result visibility changes
without calling rebuild. It also makes activation an independent
snapshot transition. If evaluation is interrupted afterward, callers see
the post-edit visibility with the previous outputs retained for display.
The ADR would need to distinguish edit-time and rebuild-time revisions
and specify how both transitions are reported. This is roughly four to
five plan steps.

### Keep the current behavior

The runtime remains a fixed graph with no activation edits. Consumers
can build a separate runtime for each view and manage result continuity
themselves. The Cycle 1 edit acceptance stays open. Zero plan steps.

## Recommendation

Choose A. It gives the caller a history order without reinterpreting
existing constructor input and uses the existing rebuild commit boundary
for activation. Exercise the distinction with authored order
`[40, 10, 20, 30]`. At marker 10, features 40 and 10 stay active.
At the head, suppressing 20 keeps 30 in the active set but blocks its
required input. Interrupt a run with suppression and an independent
parameter edit to show exactly when the result view changes.

## Decision for the human

### Round 1

1. **Q1 — Authored order.** Use an additive ordered constructor and keep
   the legacy constructor's accepted inputs, deriving its default order
   from the planner? **Preferred answer** is yes under option A.
2. **Q2 — Result visibility.** Commit activation with rebuild results,
   keep inactive outputs stale for display and evaluate them again when
   reactivated? **Preferred answer** is yes under option A. Option B
   changes visibility at edit time.

Record the accepted contract in an ADR with the two-prefix,
suppression and interruption fixtures. Split-piece capture and deletion
with live dependants remain in the [first referenced-fillet idea](first-referenced-fillet.md#decision-for-the-human).

## Decision

The maintainer accepted option A and answered yes to Q1 and Q2. The
[authored activation ADR](../adr/0003-authored-activation.md) records the
order and result visibility contracts.
