# Changelog

## Unreleased

- Build Python 3.10+ abi3 wheels for Linux x86_64 and ARM64
  (manylinux2014), macOS Intel and Apple Silicon (macOS 11+), and Windows
  x86_64.

## 0.2.0

- Rebuild feature graphs from Python with keyed evaluators, typed reports,
  parameter and dependency edits, suppression, and rollback. Read cached
  outputs and their provenance through current and stale result records.
- Capture references from retained results and resolve them against current
  results in Python. Save pending authored edits with `Runtime.save()` as
  Rust v1 authored graph JSON. `Runtime.load()` starts a fresh runtime with
  empty result caches. Rebind evaluators by key on rebuild. The wheel
  includes type stubs.
- Capture a historical generated entity as a persistent Rust reference recipe
  and replay it against current results with scoped reference diagnostics.
- Resolve split references in Rust when every surviving candidate has a signature
  in the saved schema and exactly one has the saved value. The report keeps
  all candidates in provenance order. Older recipe JSON still loads. For Rust
  struct literals without signature data, add `signatures: Default::default()`
  to `EvaluationOutput` and `ResultRecord` and `signature: None` to
  `ReferenceRecipe`.
- Rebuild a Rust feature graph with keyed evaluators, cached results,
  parameter edits and named inputs resolved from reference recipes.
- Supply the feature history order with `Runtime::new_ordered` and read it
  with `Runtime::authored_order`. `Runtime::new` derives history order from
  the planner. Ordered construction reports graph errors and precedence
  violations through `EditError`.
- Replace explicit dependencies with `Runtime::set_dependencies`. A change
  to the set of explicit edges schedules the feature and downstream
  dependents for rebuild. Graph or history order errors preserve pending
  edits and committed results.
- Insert, reorder and remove authored features and replace named input
  recipes from Python with the same staged edit semantics as Rust.
  Graph and edit errors expose their kind and relevant IDs or positions
  through `GraphError.args` and `EditError.args`. Existing v1 authored
  records and reference recipes continue to load.
- Replace an existing named input's recipe with `Runtime::set_reference`.
  The input keeps its name and caller reference ID. A changed recipe
  stages a rebuild of its feature and downstream dependents after graph
  and authored order validation. Rust code that matches `EditError`
  exhaustively must handle `EditError::UnknownReference`.
- Insert features with `Runtime::insert_feature` and move them with
  `Runtime::reorder_feature` using zero-based authored positions. Moving a
  feature preserves current cached results when activation stays the same.
  Rust code that matches `EditError` exhaustively must handle
  `EditError::PositionOutOfBounds`.
- Remove an unused feature with `Runtime::remove_feature`. Saving includes
  the pending removal, and the next committed rebuild drops its cached
  result without evaluating other features solely because of the removal.
  Rust code that matches `EditError` exhaustively must handle
  `EditError::RollbackMarker`. Move the marker before removing its feature.
- Stage feature suppression with `Runtime::set_suppressed` and read the authored
  flag with `Runtime::is_suppressed`. Rebuild commits retain inactive outputs for
  display through `Runtime::stale_result`. Rust code that matches
  `FeatureStatus` exhaustively must handle `FeatureStatus::Suppressed`.
- Select an inclusive rollback prefix with `Runtime::set_rollback_marker` and
  read the authored marker with `Runtime::rollback_marker`. Pass `None` to
  return to the head. Rust code that matches `FeatureStatus` exhaustively
  must handle `FeatureStatus::BeyondRollback`.
- Export a versioned Serde `runtime::AuthoredGraph` with
  `Runtime::authored_graph`, including pending edits, activation and saved
  references. `Runtime::from_authored_graph` validates the record and starts
  a fresh runtime. Supply evaluators by their saved keys on rebuild.
- Report failed and blocked features alongside successful rebuilds. Read
  diagnostics through `RebuildReport::statuses` and retained outputs through
  `Runtime::stale_result`. An interrupted rebuild preserves the committed
  snapshot and leaves the pending changes ready to retry.
- Verify Rust reference replay claims independently with the workspace's
  `estema-check` crate, including signature-based winners, candidate order and
  loss or ambiguity blame.

## 0.1.0

- Provide a deterministic regeneration planner in Rust and Python.
