# 0003 Authored order and activation

Accepted for Cycle 1 and implemented in the Rust runtime.
[Maintainer decision](../ideas/authored-activation.md#decision)

## Question

How does a CAD caller select an authored prefix and suppress its features
while keeping rebuild dispatch deterministic and results consistent?

## Decision

`Runtime::new_ordered` keeps the supplied feature order, and
`Runtime::authored_order` exposes it. `Runtime::new` still accepts shuffled
input and derives its authored order from the full planner schedule.
Evaluator dispatch in both cases chooses the lowest ready ID.

Each explicit dependency and each named reference's producer and source
must precede the consumer in authored order. Ordered construction and
explicit dependency replacement validate the entire candidate DAG,
including implied edges, before checking precedence. `EditError::Graph`
retains the planner's `GraphError`. `EditError::OrderViolation` identifies
the feature and its dependency by caller ID. A rejected edit leaves the
authored graph, pending edits and committed results intact. An accepted
edge-set change dirties the edited feature and affects its transitive
dependants. The feature retains the submitted dependency list. Duplicates
and reordering count as the same edge set for scheduling and invalidation.

The rollback marker selects an inclusive prefix ending at the specified
feature. An empty marker selects the head. Suppression takes a feature
out of the active set within that prefix. An unavailable dependency
blocks its active consumers. Reports distinguish features beyond rollback
from suppressed features, with the suffix status taking precedence when
both conditions apply.

Accepted edits are visible immediately through authored getters. Result
visibility changes at the rebuild commit, including commits that only
deactivate features and dispatch no evaluator. Inactive outputs remain
available through `Runtime::stale_result` and are unavailable to evaluators
and standalone replay. Reactivation rebuilds the returning features and
affected consumers. Interruption preserves the prior committed visibility
and revision and keeps authored changes pending for retry.

`Runtime::set_suppressed` stages the flag and reports an unknown feature
with `GraphError::UnknownChange`. `Runtime::is_suppressed` returns the
authored flag for a known feature. `Runtime::set_rollback_marker` stages the
marker and reports an unknown marker with the same error.
`Runtime::rollback_marker` returns the authored marker. Rebuilds add changes
in effective activation since the committed snapshot to the roots reported
by `Runtime::dirty`. An unchanged inactive feature is only affected if it
already has a dirty root. Changing its suppression flag in the suffix
leaves its effective activation unchanged until it returns to the prefix.

## Worked fixture

The fillet graph accepts `[40, 10, 20, 30]` as authored order and first
dispatches `[10, 20, 30, 40]`. Moving 30 before 20 violates the named
input's producer precedence. Removing 20's explicit dependency on 10 and
putting 10 last still violates 30's named input source precedence.

At marker 10, the active prefix is `[40, 10]`. The cached pad and fillet
become stale when that rebuild commits, with no evaluator calls. Marker
20 brings the pad back and the head brings back the fillet, which resolves
edge 81 in the new pad scope. At the head, suppressing pad 20 blocks fillet
30 on `[20]`. If feature 40 is also edited and interrupts evaluation, the
previous pad and fillet outputs remain current until retry commits the
suppression together with the new result for 40.
[Rust fixture](../../tests/first_referenced_fillet.rs)

## Alternatives and consequences

Changing result visibility at edit time would give callers immediate
feedback and require a separate snapshot transition before rebuild. The
maintainer chose to commit visibility and results together, so a caller
can inspect pending authored changes while continuing to read the last
committed result view. Existing runtime callers keep their constructor
and dispatch behavior. Consumers that store history order can supply it
explicitly. Feature struct literals and saved reference recipes continue
to work with the same fields.
