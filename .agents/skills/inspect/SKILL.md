---
name: inspect
description: Inspect an Estema graph, regeneration trace or failing reference replay and reduce it to a reproducible fixture.
argument-hint: <fixture, edit sequence or failing check>
---

# /inspect

Reproduce the reported result at the public entry point and identify the
first divergence. Capture caller IDs, dependency or authored order, dirty
set, evaluator calls, revision and status, and the lineage and candidate
order relevant to the failure. Use the trace or checker when available.
For a planner-only case, run the focused Rust or installed Python entry
point and capture its output or typed error.

Reduce the graph or edit sequence while preserving the divergence. Compare
against a stated expectation from the contract, fresh evaluation, or an
independent checker as appropriate. For a kernel-backed input, record its
adapter and variant and keep the reduction separate from the core fixture
if it still needs that kernel. Report the first wrong result, expected
result and exact replay command.

`$ARGUMENTS`
