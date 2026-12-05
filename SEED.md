# Project Seed Document: Estema

## 1. Project overview

Estema is a Rust library with Python bindings for parametric CAD history. A caller gives it a graph of features, their parameters and the evaluators that implement them. When a dimension changes, Estema regenerates the affected features in dependency order. When a downstream fillet asks for the edge it used yesterday, Estema either finds its successor or reports where the reference broke and what choices remain.

The intended consumers are a feature-tree CAD editor and code-CAD or agent workflows that edit an existing model. Both need the same answer to “what did this edit change?” The answer must be inspectable from a test, including when regeneration only partly succeeds.

## 2. Name and starting point

The existing crate and Python package use `estema`. Pair the name with “parametric CAD history” in documentation. The repository starts with a working 0.1.0 regeneration **planner**. The evaluator, persistent references and checker described below are the next development cycle.

The planner already defines observable behaviour. It validates the whole graph, treats duplicate dependency edges and repeated changes as one, visits ready features lowest ID first and emits the changed features and their transitive dependants. Rust accepts caller IDs implementing `Copy + Ord`. Python accepts unsigned 64-bit IDs and exposes the error kind and relevant IDs through `GraphError.args`. For a cycle, the reported IDs include the features blocked downstream of it. Keep these entry points and their semantics through scaffolding. [Rust implementation](src/lib.rs) · [Python binding](src/python.rs)

## 3. The problem

Suppose a fillet consumes the rim of a pad made from sketch segment 7. After an edit, the evaluator happens to enumerate a different edge in the old rim's slot. Reusing the slot can produce a valid solid with the fillet on the wrong edge. A centroid alone can fail just as quietly when two rims exchange positions.

The durable fact is how the rim was made. The sketch identifies segment 7, the pad records which rim came from it, and each later operation records what happened to that rim. The hard case is a split. Selecting the original rim did not establish which half the author would want after a notch cuts it in two. Ambiguity is a result the caller must be able to act on.

## 4. Prior art and scope

| Reference | Question it helps Estema answer |
|---|---|
| FreeCAD element maps | How can names be carried through a sequence of modelling operations? [Topological naming algorithm](https://github.com/realthunder/FreeCAD_assembly3/wiki/Topological-Naming-Algorithm) |
| Onshape FeatureScript queries | What can a selection record about how an entity was created, and how many entities can that selection match after an edit? [FeatureScript modeling guide](https://cad.onshape.com/FsDoc/modeling.html) |
| Open CASCADE history | Which input shapes generated outputs, which were modified, and which disappeared? [BRepTools_History](https://occt3d.com/dev/doc/refman/html/class_b_rep_tools___history.html) |
| Arris provenance | Which ordering can a consumer rely on when an origin has several descendants? [Arris ADR-0009](../arris/docs/adr/0009-no-name-grammar-a-guaranteed-split-order.md) |

Estema owns the feature DAG, incremental regeneration, persistent references and the diagnostics that explain their resolution. The consumer owns geometry, sketch solving, feature definitions, selection, rendering, undo/redo, collaboration and its document file format. Assembly mates and placements belong to a separate solver. Adapters live with the consumer. The shipped Rust library and Python wheel have no dependency on another Arris Labs library.

## 5. The evaluator and reference contracts

**Authoring and evaluation.** A feature has a stable caller ID, a consumer-defined evaluator key and parameters, dependencies and named input references. The graph supports insertion, parameter edits, reorder, suppression, deletion and a rollback marker. A reference implies a dependency on its producer. A valid authored order places each producer before its consumers. A marker activates a prefix of that order. Suppression makes a feature unavailable and blocks consumers that require it. Moving the marker forward or unsuppressing a feature makes its newly active branch eligible for regeneration.

The evaluator boundary is one call, regardless of feature vocabulary:

```text
evaluate(parameters, resolved inputs, upstream results)
    → outputs and provenance | typed feature failure | interrupted
```

The consumer can keep an opaque kernel result alongside the entity inventory. Estema reads only evaluator-supplied IDs, extensible kinds (edge, face, body, sketch entity, etc.), optional signatures and provenance. Entity IDs are scoped to a producer and result revision. Feature IDs and role keys survive regeneration. A role can include a stable caller key such as a sketch segment ID.

**Provenance.** Each output traces to an input entity or to a role local to the feature that created it. The adapter records `Generated` and `Modified` with deterministically ordered outputs per origin, and `Deleted` when an input has no surviving continuation. Several origins may lead to one output. The evaluator must account for carried-through entities as well. A kernel with coarse history can report all plausible inputs as origins of a modified output. The same contract then naturally produces more ambiguous references. Reject inconsistent records with a diagnostic naming the producer.

**Persistent selection.** At selection time store the expected kind, the producing feature, a path through roles and provenance relations, and the optional signature at creation. Replay the path against the current results. Preserve the adapter's promised split order, and collapse multiple paths to the same entity before counting candidates. A single compatible descendant resolves. When several survive, a signature may distinguish one among those descendants under a documented tie rule. An absent, incomparable or tied signature leaves the choice with the caller. A nearby entity outside the lineage cannot revive a deleted reference.

| Outcome | What the caller gets |
|---|---|
| Resolved | Current entity ID and producing feature. The evaluator can consume this input. |
| Ambiguous | Reference ID, feature at the unresolved step and ordered candidate IDs. The caller can present a repair choice. |
| Lost | Reference ID, responsible feature and last matching origin or role. The caller can locate the edit that removed it. |

**Partial results.** Validate structural edits before committing them. An invalid graph produces a typed graph error. In a valid graph, a failed evaluation or unresolved required input produces a regeneration report. It names the failed feature or reference and the dependants blocked by it. Independent branches finish. Retain the last successful output for display, marked stale with its revision. Downstream evaluation uses only current inputs. An interrupted run discards its staged evaluation results, preserves the last committed snapshot and leaves the edit dirty for retry.

**Persistence.** A versioned serde representation carries authored graph order, IDs, dependencies, evaluator keys, parameters, activation state and reference recipes. After loading, the consumer binds evaluators by key and can rebuild from scratch. Evaluator code, live kernel handles and result caches stay outside that representation.

## 6. Core features and acceptance

### Cycle 1 — rebuild a referenced fillet

Build a vertical slice from a parameter edit through evaluator dispatch, reference resolution and the independent checker. Use a table-driven mock with compact IDs, its own role vocabulary and a many-to-many history table. Its adapter converts that table to the public contract. Deliberately change the entity IDs between parameter variants to expose accidental reliance on old handles.

The fixture graph has sketch 10, pad 20 depending on 10, fillet 30 selecting an edge of 20, and independent feature 40. Start with one selected rim. Keep its saved recipe fixed while sweeping the sketch parameter. The following IDs are fixture expectations local to each result.

| Rebuild variant | Expected fillet input and behaviour |
|---|---|
| Rim survives under a new ID | Resolve edge 81 and evaluate 30 once. |
| Rim splits, one signature matches uniquely | Of edges 82 and 83, resolve 83 even though 82 is listed first. |
| Same split with equal signatures | Ambiguous with candidates [82, 83], blame 20. Do not call evaluator 30. |
| Two lineages merge into edge 84 | References from either original rim resolve to 84. |
| Rim deleted, unrelated lookalike created | Lost at 20, even when the new edge has the saved signature. |

Cycle 1 closes when all of the following hold:

1. With current results cached, changing 10 in the successful variant invokes exactly [10, 20, 30]. Changing only the fillet radius invokes [30]. A no-op rebuild invokes nobody. Compare incremental outputs and reference outcomes to a fresh evaluation of the same authored graph.
2. Fail feature 20 while also editing 40. Assert 30 is blocked, the stale result is identified, and 40 updates. Interrupt a separate run after 10 finishes, verify the prior snapshot, then retry. Exercise suppression, restoration and rollback across the producer. Reject a cyclic edit atomically.
3. Save and reload a graph containing the reference, supply fresh evaluators, and reproduce the sweep. The checker independently reconstructs candidate sets and blame from the recorded facts. Deliberately corrupt a reported winner and a candidate list and require the checker to catch both.
4. Run the same fixtures through Rust and Python. Compare canonical report digests on native and wasm32, including candidate order and diagnostics. Include an input with shuffled graph storage order and a weak-provenance adapter. Evaluator inputs and records must themselves be deterministic for these comparisons.
5. Exercise a test-only consumer adapter on the Arris eight-hole bolt pattern. Track each wall by its hole of origin through the default, thicker/wider and tighter variants. Match all eight identities in each build. Re-express a named selection from the Arris script corpus as a graph that consumes a Laman sketch, and record which scripts and parameter edits were exercised. Keep these integration fixtures separate from the mock so the core gate can run without a geometry kernel. [Bolt-pattern recipe](../arris/tests/fixtures/provenance/bolt-pattern-rebuild/fixture.json) · [Script corpus](../arris/crates/arris-py/corpus)

### Cycle 2 — the consumer gate

Turn an actual consumer edit sequence into a replayable fixture. Include insertion, reorder, suppression, deletion, movement of the rollback marker, and explicit repair of a lost or ambiguous reference. Check the report and evaluator call counts at every edit. Measure planning and regeneration separately on the recorded graph before choosing finer invalidation or a different scheduler. Further cycles follow measured naming failures or consumer examples.

## 7. Stack and workspace

| Component | Scaffolding direction |
|---|---|
| Core | Keep the existing root `estema` crate, Rust 2024, Rust 1.85 baseline and MIT OR Apache-2.0. Ordered collections and explicit traversal order throughout. The core builds for wasm32. |
| Python | Keep the existing optional PyO3 feature, maturin packaging and Python 3.10+ abi3 wheel. Exercise the installed package with pytest and add typed stubs for new public APIs. |
| Data | Serde for graph and reference records. Use a canonical representation for digest inputs, including finite signature values, stable key order and no process-local addresses. |
| Verification | Add `estema-check` as a separate crate. It may read public record types. Its path traversal, candidate selection and verdict must be independent of the production resolver. Keep fixture construction, adapters and dump tools dev-only. |
| Harness | Unit and property tests for graphs and provenance, serde round trips, fuzz targets for malformed records and edits. Emit a diffable text trace showing the dirty set, evaluation order, origins, candidates and feature statuses. |

## 8. Heritage

Arris supplies the distinction between an entity origin and a feature role, and the requirement that a split's order be meaningful to the adapter. Laman supplies the precedent for usable partial results, blame in the caller's IDs and an independent checker. The mock supplies the counterexample to coupling the contract to either library. Use family libraries only as development dependencies or external fixture producers.

For the design review, read the persistent naming work of Kripac, Marcheix and Pierra, and Bidarra and colleagues alongside the systems in §4 and OCCT's `TNaming`. Record the specific design question each source informed in `PROVENANCE.md` or the relevant ADR. Implement Estema's model from its own contract and fixtures.

## 9. Decisions at kickoff

| Question | Decision |
|---|---|
| What survives a rebuild? | Caller feature IDs, stable roles and structural reference paths. Signatures can break a tie within a lineage. |
| Can a sketch expose individual entities? | Yes. A consumer may expose a tagged segment or publish the sketch as one opaque output. Both use the same evaluator interface. |
| Where does a graph end? | Cycle 1 has one graph per part, with any number of bodies per result. Cross-part references await a concrete multi-part consumer. |
| What becomes dirty? | A feature is the unit of evaluation. Track changed features and their transitive dependants. |
| How are cycles and runtime failures reported? | The existing planner rejects malformed graphs. Regeneration returns statuses, partial results and caller IDs for evaluation failures. |

Open decisions for the first ADRs are the signature fields, units and tie tolerance for the split fixture, how the serialized path distinguishes a selection made before a split from one made on a particular split piece, and the edit semantics for deleting a feature with live dependants. Preserve the original caller IDs in repair diagnostics. Each ADR should settle its question against a worked fixture before the corresponding public type is frozen.

## 10. Directives for the scaffolding session

1. Start in this repository. Read the manifests, planner and binding, run the existing Rust doctest and exercise the README example from an installed wheel. Establish this baseline before rearranging the workspace.
2. Adapt Laman's three-tier documentation and work cycle. Scaffold `AGENTS.md` and `CLAUDE.md`, the docs index, `docs/adr/`, `docs/ideas/`, `docs/plans/`, `docs/BACKLOG.md`, glossary and provenance record. Adapt the idea, plan, work, retire-plan and close-cycle workflows, hooks and gate to Estema's commands. Keep the charter stable after kickoff and record later decisions in ADRs. [Laman docs lifecycle](../laman/docs/README.md)
3. Write `docs/ARCHITECTURE.md` for ownership, staging, binding and checker boundaries. In `docs/DATA-MODEL.md`, trace one recorded selection through a successful rebuild, a split and a deletion. Specify the versioned representation and close the open choices in §9 as their fixtures land.
4. Write `docs/ROADMAP.md` around the assertions in §6, with the existing planner marked as the baseline. Keep sourced comparisons in `docs/COMPARISON.md`. Make the first implementation plan the smallest edit that crosses the model, evaluator, resolver and checker.
5. Build the mock, golden records, checker and trace before expanding graph operations. Gate formatting, lint, tests, Python behaviour and native/wasm digest parity. Forbid unsafe code in the core and panicking shortcuts on input paths. Shrink every reproduced failure to a replayable fixture with its expected outcome.
