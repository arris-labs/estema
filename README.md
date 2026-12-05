# Estema

Estema is a Rust library with Python bindings for parametric CAD history. It
works with caller-supplied feature IDs and dependencies, independently of any
geometry kernel or sketch solver.

Version 0.1.0 plans incremental regeneration. Given a feature graph and a set
of changed features, it returns the changed features and their transitive
dependents in deterministic dependency order. A provenance-based reference
resolver is planned for a later release.

Install with `cargo add estema` or `pip install estema`.

```python
from estema import regeneration_order

# Each pair contains a feature ID and its direct dependencies.
assert regeneration_order([(10, []), (20, [10]), (30, [])], [10]) == [10, 20]
```

Licensed under MIT OR Apache-2.0.
