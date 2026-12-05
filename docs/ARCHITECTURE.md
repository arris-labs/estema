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

`Runtime::new` validates a fixed graph with the same planner. Each named
reference adds dependencies on its producer and source feature. A parameter
change marks its feature dirty. A rebuild evaluates the resulting dirty
subgraph, reusing current results for clean dependencies. A dispatch receives
the feature parameters, resolved named inputs and required current upstream
results. The runtime validates returned provenance against those upstream
results before staging the output.

On commit, successful staged results share a new revision. Cached results
for clean features keep their revisions. Failed or blocked features stay
dirty and expose their previous successful output as stale, if present.
Independent branches can commit successful outputs in the same run.
Evaluation reads current results, so stale outputs are available only for
display. An interruption discards staged runtime results, preserves the
last committed snapshot and keeps pending parameter changes for retry.
Evaluator callback side effects belong to the consumer.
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
native/wasm report parity, structural and activation edits, graph
persistence and kernel-backed integration fixtures are planned.
[Binding source](../src/python.rs)
