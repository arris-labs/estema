# Estema

Estema is a Rust library with Python bindings for parametric CAD history. It
works with caller-supplied feature IDs and dependencies, independently of any
geometry kernel or sketch solver.

## Install

- Rust 1.85+ — `cargo add estema`
- Python 3.10+ — `python -m pip install estema`

## Plan a rebuild

Version 0.1.0 returns the changed features and their transitive dependents
in deterministic dependency order. Changing feature 10 schedules features
10 and 20.

```rust
use estema::regeneration_order;

let features = [(10, vec![]), (20, vec![10]), (30, vec![])];
assert_eq!(regeneration_order(features, [10]), Ok(vec![10, 20]));
```

```python
from estema import regeneration_order

# Each pair contains a feature ID and its direct dependencies.
assert regeneration_order([(10, []), (20, [10]), (30, [])], [10]) == [10, 20]
```

## Python runtime (unreleased)

The Rust and Python runtimes on `main` rebuild feature graphs, replay
historical picks, and support explicit reference repair.
Run `python -m pip install .` from a checkout with Rust 1.85+ to try
the Python runtime.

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

## License

Available under either the [MIT License](LICENSE-MIT) or the
[Apache License, Version 2.0](LICENSE-APACHE), at your option.
