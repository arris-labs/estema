# Architecture

## Ownership

The Rust `estema` crate owns feature dependencies, deterministic scheduling,
incremental evaluation, persistent reference recipes and diagnostics. The
consumer owns feature definitions and parameters, evaluator keys, geometry,
selection and the document format. Evaluators supply entity inventories
and ordered provenance and may return opaque geometry alongside those
facts. The geometry-free adapter supplies these records for the shared
replay sweep. [Shared Rust fixture](../tests/fixtures/first_referenced_fillet.rs)

The kernel-backed test adapters keep Arris bodies and handles, Laman
sketch coordinates and fixture ID maps in opaque evaluator outputs.
Their opt-in harness builds from pinned local Arris and Laman checkouts
and runs the installed wheels in a temporary environment. The core gate
runs independently, and the shipped library and wheel have no Arris or
Laman dependencies. [Wheel harness](../tools/check-consumer-adapters.sh) ·
[Consumer fixtures and verification](../tests/consumer/README.md)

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

## Structural edits and reference repair

Rust and Python runtimes expose `insert_feature`, `reorder_feature`,
`remove_feature` and `set_reference`. Positions are zero-based in the
resulting history. Moving a feature keeps the marker attached to its
feature ID, so a move can change effective activation. A changed named
input recipe marks the consumer dirty and retains the input's name and
caller reference ID. The runtime validates edited graphs and history
order before changing authored state.

Removal requires an unused feature and a marker selecting another
feature or the head. The accepted removal appears in authored getters
and saves immediately. Rebuild commit drops the removed feature from
result lookup and reports. An interrupted rebuild preserves the prior
snapshot for retry.
[Edit contract and errors](adr/0006-structural-edits-and-reference-repair.md)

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

## Python binding

The optional PyO3 module exposes the planner, runtime and reference replay
with unsigned 64-bit IDs, structured errors and typed records. It uses the
same Rust scheduler, staged rebuild and resolver. Python evaluators take the
feature ID, a copy of the JSON parameters, the resolved inputs and cached
upstream results. Evaluator outputs keep their Python object identity as
long as the runtime reuses them. Callback exceptions abort the staged run
and propagate to the caller. The binding guards reentrant access during
dispatch.

Python `Runtime.save()` and `Runtime.load()` use the Rust v1 authored graph
record as JSON text. The Python wheel targets Python 3.10+ abi3 and ships
type stubs. The Rust and installed-wheel suites use the same geometry-free
replay expectations with their own test evaluators. [Binding source](../src/python.rs) ·
[Python runtime contract](adr/0005-python-runtime.md) ·
[Replay expectations](../tests/fixtures/first_referenced_fillet.json)

## Native and Wasm replay verification

The gate builds the core for `wasm32-unknown-unknown`. A development-only
Cargo example runs the shared fillet sweep and consumer-gate replay on
native Rust and on `wasm32-wasip1` under Wasmtime. It compares reports
from ordered and shuffled feature storage and emits compact JSON with
sorted object keys and preserved array order. The reports include dirty features, dispatch
order, scoped reference claims and typed statuses with revisions. The
weak-provenance case includes ordered candidates `[83, 82]`, ambiguity at
pad 20 and a blocked fillet in both the incremental and fresh reports.
Only the incremental report carries a stale fillet revision. The host
parity check compares SHA-256 digests and prints a unified diff on a
mismatch. [Replay example](../examples/report_parity.rs) ·
[Parity check](../tools/check-report-parity.sh)

## Consumer-gate replay

The headless ArriX recorder exercises document commands and native
evaluation. It also records the client-owned pick, confirmation and
explicit repair. The geometry-free replay uses the recorded edits and
provenance projection in Rust and the installed Python wheel. Its
reports track affected features, evaluator dispatches, reference claims
and committed statuses through the diameter edit, loss, repair, regrowth
and structural and activation edits. The independent checker validates
claims against the portable facts. The ArriX source run stays outside the
shared gate and the shipped packages.
[Worked replay](DATA-MODEL.md#worked-consumer-replay) ·
[Fixture and reproduction](../tests/consumer/README.md#arrix-counterbore-replay)
