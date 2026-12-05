---
name: map
description: Map Estema's implemented crate, module and data-flow boundaries from source when asked to explain its architecture.
argument-hint: <workspace, module or pipeline>
---

# /map

Use `cargo metadata --no-deps --format-version 1` for current workspace
members and manifests, and `rg` for modules, imports and entry points.
Follow the actual data path for the requested flow. Annotate cfg-dependent
edges such as the Python module and distinguish shipped dependencies from
fixture and dev-only edges.

Show a small diagram or table grounded in paths and symbols. For planned
boundaries such as evaluator dispatch or `estema-check`, cite the design
and label their status. Compare ownership with SEED.md and flag drift or a
dependency that could couple a consumer, fixture or checker to production.

`$ARGUMENTS`
