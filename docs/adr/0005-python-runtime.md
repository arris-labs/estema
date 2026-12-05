# 0005 Python runtime and authored graph records

Accepted for the first Python runtime release in Cycle 1.

## Question

How can a Python caller rebuild, capture a historical pick and reload
an authored graph with its own evaluators using the installed wheel?

## Graph and evaluator contract

Construct `Runtime(features, *, ordered=False)` from a sequence of
`Feature(id, evaluator, parameters, dependencies=None, references=None)`.
The default constructor derives authored order from the planner. Pass
`ordered=True` to validate and retain the given order. Scheduling still
visits the lowest ready ID first. Feature and entity IDs and revisions
are unsigned 64-bit integers. Evaluator keys, role keys, entity kinds,
named input keys and caller reference IDs are strings.

Read `authored_order`, `revision`, sorted dirty roots in `dirty` and the
inclusive `rollback_marker`. `feature(id)` and `is_suppressed(id)`
read the authored state and return `None` for an unknown feature.
`set_parameters(id, parameters)`, `set_dependencies(id, dependencies)`,
`set_suppressed(id, suppressed)` and `set_rollback_marker(marker)` stage
edits. A marker of `None` selects the head. Parameter objects passed
from Python use `None`, booleans, integers within the signed or unsigned
64-bit range, finite floats, strings, lists and dictionaries with string
keys. The binding copies these values and rejects cyclic or excessively
nested containers. Parameter comparison uses the exact floating-point bits,
so changing the sign of a floating-point zero marks the feature dirty.

`insert_feature(index, feature)` inserts at a zero-based position and
accepts the current length to append. `reorder_feature(id, index)` moves
a feature to its zero-based position in the final order and keeps the
rollback marker on its existing feature. `remove_feature(id)` requires
that the feature have no authored dependants and that the rollback
marker select another feature or the head. `set_reference(id, name, recipe)`
replaces an existing named input's recipe and preserves its caller ID.
These operations validate the candidate graph and authored order before
applying the edit. The committed snapshot retains its outputs until the
next rebuild commits.

`rebuild(evaluators)` takes a mapping of saved evaluator keys to callbacks
with positional arguments `(feature, parameters, inputs, upstream)`.
The first argument is the feature ID. The next is a copy of the authored
parameters. `inputs` maps names to resolved `EntityRef` objects.
`upstream` maps feature IDs to `CachedResult` objects. These expose a
`record` and an opaque Python `output` that retains object identity across
cache reuse. `current_result(id)` and `stale_result(id)` return that same
kind of view, or `None` if no result is available in the requested state.

Callbacks return one of these records.

| Return | Meaning |
| --- | --- |
| `EvaluationSuccess(output, inventory=None, roles=None, generated=None, signatures=None)` | Commit the output and validated provenance if the run completes. |
| `EvaluationFailed(code, message)` | Report a feature failure. Both fields are strings. |
| `EvaluationInterrupted()` | Abort the staged run and keep the committed snapshot and pending edits. |

`RebuildReport` exposes `dirty` (affected features), `order` (dispatched
features), `references` (claims keyed by feature ID and input name) and
`statuses` (status keyed by feature ID). A partial rebuild reports failure,
unresolved references and blocked dependants while committing successful
independent branches. Callbacks and result conversions that raise Python
exceptions abort staging and propagate the original exception and
traceback. Reentrant access to the same runtime during dispatch raises
`RuntimeError`.

Status variants are classes under their respective family. The payload
names below are also their fields. A stale revision can be `None`.

| Family | Variants and payloads |
| --- | --- |
| `FeatureStatus` | `Current(revision)`, `Suppressed(stale_revision)`, `BeyondRollback(stale_revision)`, `Failed(stale_revision, failure)`, `Blocked(stale_revision, reason)` |
| `FeatureFailure` | `MissingEvaluator(key)`, `Evaluation(error)` with an `EvaluationFailed` payload, `InvalidResult(error)` with a `ReferenceProblem` payload |
| `BlockReason` | `Upstream(features)`, `InvalidReference(name, reference, error)` with a `ReferenceProblem` payload, `UnresolvedReference(name)` |

## Records, capture and replay

| Record | Constructor fields |
| --- | --- |
| `ResultScope` | `producer, revision`. Use `scope.entity(entity)` to scope an entity ID |
| `EntityRef` | `result, entity` |
| `Generated` | `origin, outputs`. The origin is a scoped entity and outputs retain the supplied entity order |
| `Signature` | `schema, value`. The measurement is a signed 64-bit integer |
| `ResultRecord` | `scope, inventory, roles=None, generated=None, signatures=None`. Inventory maps entity IDs to kinds, roles map keys to IDs, generated is a sequence of `Generated` and signatures map entity IDs to `Signature` |
| `RoleRef` | `feature, role` |
| `ReferenceRecipe` | `expected_kind, producer, source, signature=None`. The source is a `RoleRef` |
| `NamedReference` | `id, recipe`. The evaluator's input name is the key in `Feature.references` |

`capture_reference(pick, records)` takes an `EntityRef` and a dictionary
of retained `ResultRecord` objects keyed by producer. Supply the record
picked and the upstream records used to produce it. A feature may have
a cached result from an earlier rebuild, so use each record's own
`scope.revision`. Capture requires one generated role path and keeps the
pick's signature if the evaluator supplied one.
[Capture contract](0001-generated-reference.md)

`runtime.resolve(reference, recipe)` reads committed current results.
It returns a `ReferenceReport` with `reference` (caller ID), `producer`
(result scope), `source` (role), ordered `candidates` (entity IDs) and
`outcome`. Outcomes are `ReferenceOutcome.Resolved(entity)`,
`ReferenceOutcome.Ambiguous(at)` and
`ReferenceOutcome.Lost(at, last_matched)`. The `at` field identifies
the feature where the path could not continue. `last_matched` holds
an `EntityRef` or `None`. Capture and standalone resolve dispatch no
evaluators and preserve runtime state.
[Signature matching](0002-split-signature.md)

Invalid reference record operations raise
`ReferenceRecordError(problem)`. Its sole argument is one of
`ReferenceProblem.MissingResult(producer)`,
`WrongProducer(requested, available)`, `WrongRevision(pick, available)`,
`UnknownPick(pick)`, `UnsupportedCapture(pick)` or
`InconsistentProvenance(result, issue)`. The `available` and `result`
fields are result scopes. A `ProvenanceIssue` is one of
`UnknownSignatureEntity(entity)`, `UnknownRoleEntity(role, entity)`,
`InvalidOrigin(origin)`, `UnknownGeneratedEntity(origin, entity)` or
`EntityWithoutOrigin(entity)`.

## Saving, loading and exceptions

`runtime.save()` returns JSON text using the Rust v1 authored graph
record. Save includes pending edits, explicit dependencies in submitted
order, named references, suppression and the rollback marker. The
record contains only authored data. `Runtime.load(record)` takes a
string, decodes and validates the graph, and starts at revision zero
with all features dirty and empty result caches. Rebind the callbacks
by key when calling `rebuild`. JSON text written by `save()` preserves
the supported integer and finite binary64 parameter values on load.
[Authoring and activation](0003-authored-activation.md) ·
[v1 JSON contract](0004-authored-graph-persistence.md)

| Exception | `args` |
| --- | --- |
| `GraphError` (`ValueError`) | `("duplicate_feature", id)`, `("unknown_dependency", feature, dependency)`, `("unknown_change", id)` or `("cycle", blocked)` with sorted blocked IDs |
| `EditError` (`ValueError`) | `("order_violation", feature, dependency)`, `("position_out_of_bounds", index, len)`, `("rollback_marker", feature)` or `("unknown_reference", feature, name)` |
| `RebuildError` (`RuntimeError`) | `("interrupted", feature)` or `("revision_exhausted",)` |
| `ReferenceRecordError` (`ValueError`) | `(problem,)` with the typed `ReferenceProblem` payload |
| `GraphRecordError` (`ValueError`) | `("invalid_json", message)` for JSON syntax or shape errors, `("unsupported_version", version)` for an unsupported decoded version, or `("encode_error", message)` if serialization fails |

The loaded graph uses the same `GraphError` and `EditError` diagnostics
as in-memory construction and edits. Out-of-range IDs in direct
Python arguments raise `OverflowError`. Out-of-range IDs in serialized
records are JSON shape errors.

## Worked fixture

A retained pad result has edge 70 generated by sketch 10's circle role.
After the pad rebuilds with edge 81, Python captures the signed recipe
from the older records. Standalone replay finds 81 in the current
result. A further split lists candidates `[83, 82]`. The saved signature
selects 82. The unsigned recipe reports ambiguity with the same candidate
order and blame at the pad. Both recipes also survive a graph save
with pending activation and parameter edits. A fresh runtime starts
with empty caches, rebuilds using fresh Python callbacks, and resolves
both named inputs to edge 81.
[Installed-wheel fixture](../../tests/python/test_records.py)

The shared Cycle 1 sweep uses another fixture to exercise a unique split
with candidates `[82, 83]` and winner 83, a tied split, merged lineages and
loss beside a lookalike. The Rust and Python suites each apply the same
expectation table to their own mock evaluators. [Replay expectations](../../tests/fixtures/first_referenced_fillet.json) ·
[Python replay suite](../../tests/python/test_runtime.py)

The Cycle 2 replay uses the same edit recording as Rust. Python callers
use string reference IDs, so the installed-wheel replay represents the
recorded reference ID 403 as `"403"`. [Consumer gate](../../tests/python/test_consumer_gate.py)

## Alternatives and consequences

Using ordinary dictionaries throughout would give the caller more
conversion and validation work at each evaluator boundary. Typed records
preserve the Rust payload fields in Python and allow callers to branch
on explicit variants. The Python 3.10+ abi3 wheel provides `__init__.pyi`
and `py.typed`. Using the Rust authored graph format keeps the document
contract shared between Rust and Python. Consumers supply historical
records for capture and rebind evaluators after loading.
