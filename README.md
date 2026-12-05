# Estema

Estema is a Rust library with Python bindings for parametric CAD history. It
works with caller-supplied feature IDs and dependencies, independently of any
geometry kernel or sketch solver.

Version 0.1.0 plans incremental regeneration in Rust and Python. Given a
feature graph and a set of changed features, it returns the changed features
and their transitive dependents in deterministic dependency order.

The unreleased Rust and Python runtimes capture picks from retained results,
replay their references against current results, and rebuild feature graphs
after parameter changes. They report failed or blocked features alongside
successful results. The [worked fixture](docs/DATA-MODEL.md#worked-rebuild)
shows how a historical pad pick leads to a sketch edit and a rebuilt fillet.

Install with `cargo add estema` or `pip install estema`.

```python
from estema import regeneration_order

# Each pair contains a feature ID and its direct dependencies.
assert regeneration_order([(10, []), (20, [10]), (30, [])], [10]) == [10, 20]
```

## Python runtime (unreleased)

Bind callbacks by evaluator key. `save()` includes pending authored edits
in the v1 JSON graph record. `load()` starts with empty result caches, so
supply the callbacks again on rebuild. [Python runtime contract](docs/adr/0005-python-runtime.md)

```python
from estema import EvaluationSuccess, Feature, Runtime


def sketch(feature, parameters, inputs, upstream):
    return EvaluationSuccess({"diameter_mm": parameters})


evaluators = {"sketch": sketch}
runtime = Runtime([Feature(10, "sketch", 10)])
assert runtime.rebuild(evaluators).order == [10]

runtime.set_parameters(10, 12)
loaded = Runtime.load(runtime.save())
assert loaded.rebuild(evaluators).order == [10]
result = loaded.current_result(10)
assert result is not None
assert result.output == {"diameter_mm": 12}
```

Licensed under MIT OR Apache-2.0.
