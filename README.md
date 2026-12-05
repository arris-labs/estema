# Estema

Estema is a Rust library with Python bindings for parametric CAD history. It
works with caller-supplied feature IDs and dependencies, independently of any
geometry kernel or sketch solver.

Version 0.1.0 plans incremental regeneration in Rust and Python. Given a
feature graph and a set of changed features, it returns the changed features
and their transitive dependents in deterministic dependency order.

The unreleased Rust API also captures a pick from a retained result, replays
its reference against current results, and rebuilds a fixed feature graph
after parameter changes. It reports failed or blocked features alongside
successful results. The [worked fixture](docs/DATA-MODEL.md#worked-rebuild)
shows how a historical pad pick leads to a sketch edit and a rebuilt fillet.

Install with `cargo add estema` or `pip install estema`.

```python
from estema import regeneration_order

# Each pair contains a feature ID and its direct dependencies.
assert regeneration_order([(10, []), (20, [10]), (30, [])], [10]) == [10, 20]
```

Licensed under MIT OR Apache-2.0.
