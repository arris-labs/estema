# Architecture

## Ownership

The Rust `estema` crate owns feature dependencies, deterministic scheduling,
incremental evaluation, persistent reference recipes and diagnostics. The
consumer owns feature definitions and parameters, evaluator keys, geometry,
selection and the document format. Evaluators supply entity inventories
and ordered provenance and may return opaque geometry alongside those
facts. The test adapter lives in the [fixture](../tests/fixtures/first_referenced_fillet.rs).

## Scheduling and evaluation

`regeneration_order` validates the whole graph. It deduplicates dependency
edges and changed IDs, visits the lowest ready ID first and emits changed
features and their transitive dependents. Cycle diagnostics include sorted
IDs on or downstream of the cycle. Rust feature IDs implement `Copy + Ord`.

`Runtime::new` uses the full planner schedule as authored order.
`Runtime::new_ordered` preserves the caller's order. Each explicit
dependency and each named reference's producer and source must precede
the consumer in that order. Ordered construction and `set_dependencies`
validate the whole candidate DAG before checking precedence, including
features outside the active set. Rejected edits preserve authored values,
pending work and committed results.

A parameter change or a change to the set of explicit edges marks its
feature dirty. The rollback marker selects an inclusive prefix of the
authored order. Suppression makes a feature in that prefix inactive. The
rebuild combines dirty roots with changes in effective activation and
propagates them through dependencies. Each eligible dispatch still follows
the lowest-ready-ID schedule. It receives feature parameters, resolved
named inputs and required current upstream results. The runtime validates
returned provenance against those upstream results before staging the output.

Authored getters expose accepted edits immediately. Rebuild commits apply
activation and result visibility together, including deactivation with
zero dispatches. Successful staged results share a new revision and reused
results keep their revisions. Failed or blocked active features stay dirty.
Active consumers of an unavailable dependency report the missing upstream
IDs. Independent branches can commit successful outputs in the same run.
Evaluators and standalone runtime replay read current results. Stale
outputs remain available for display. An interruption discards staged
runtime results, preserves the last committed snapshot and leaves authored
edits pending for retry. Evaluator callback side effects belong to the
consumer. [Activation decision](adr/0003-authored-activation.md) ·
[Runtime source](../src/runtime.rs)

## Save and reload

`Runtime::authored_graph` exports a versioned Serde record of the authored
history, including edits pending rebuild. The consumer embeds the record
in its document format and supplies evaluator callbacks by their saved
keys when rebuilding. Callbacks and result caches belong to the runtime.

`Runtime::from_authored_graph` checks the decoded version before validating
the full dependency graph, authored order and activation.
`AuthoredGraphLoadError` distinguishes an unsupported version from an
invalid edit. A successful load starts at revision zero with empty result
caches and every feature dirty. If a key has no bound evaluator, the
rebuild reports `MissingEvaluator` for that feature and can still commit
independent work. Binding the missing key allows that feature and its
blocked dependents to retry. [Persistence decision](adr/0004-authored-graph-persistence.md) ·
[Runtime source](../src/runtime.rs)

## Reference replay and checking

`capture_reference` reads caller-retained result records for the inspected
revision. `resolve_reference` reads the supplied current records and derives
a claim under the caller's reference ID. The
[data model](DATA-MODEL.md#worked-rebuild) follows one recipe through an edit.

The workspace crate `estema-check` reads the public Rust record types.
It validates recorded endpoints and independently reconstructs candidate
order, scope and outcome from the recipe and exact records used during
replay. The checker compares that reconstruction to the supplied claim.
[Checker source](../crates/estema-check/src/lib.rs)

## Bindings and planned work

The optional PyO3 module exposes the planner with unsigned 64-bit feature
IDs and structured `GraphError.args`. The wheel targets Python 3.10+ abi3.
The core builds for wasm32. Runtime and reference bindings for Python,
native/wasm report parity, feature insertion, deletion and reorder, and
kernel-backed integration fixtures are planned.
[Binding source](../src/python.rs)
