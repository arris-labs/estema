# Project rules

- Keep graph scheduling deterministic. Preserve full-graph validation,
  duplicate edge and change deduplication, lowest-ready-ID scheduling,
  and sorted IDs on or downstream of a cycle. Preserve Rust's `Copy + Ord`
  IDs and Python's unsigned 64-bit IDs and structured `GraphError.args`.
- Estema owns the feature DAG, regeneration, persistent references and
  diagnostics. Evaluators own geometry and supply ordered provenance.
  Kernel objects and result caches stay out of the authored graph record.
  Family libraries are fixture producers or development dependencies.
- For evaluator work, distinguish current, stale and blocked outputs. Check
  invalid edits atomically, independent branch progress on failure, and
  snapshot preservation and dirty retry on interruption.
- Preserve split order and deduplicate candidates before resolving. Use
  signatures within surviving lineage and preserve lost or ambiguous
  outcomes with caller IDs and blame. Keep `estema-check` independent of the
  production resolver when it lands.
- Use replayable fixtures with explicit expected outcomes. Compare
  incremental and fresh results, and check Rust, installed Python and
  native/wasm report parity where the feature supports them. Kernel-backed
  integration fixtures live apart from the geometry-free gate.
- Maintain Rust 1.85, Python 3.10+ abi3 and a wasm-capable core. Forbid
  unsafe core code and panicking shortcuts on input paths.
