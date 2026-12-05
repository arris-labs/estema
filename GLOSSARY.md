# Glossary

| Term | Meaning |
| --- | --- |
| Feature | A node in the authored DAG with a stable caller ID. |
| Authored order | The runtime's validated history sequence, with every dependency before its consumer. |
| Rollback marker | The caller ID of the last feature in the selected history prefix. An absent marker selects the head. |
| Suppressed feature | A feature in the selected prefix whose authored flag makes its result unavailable on rebuild commit. |
| Dirty root | A feature marked for its first build or queued after a parameter or dependency change or an active failure or block. Rebuild also considers changes in effective activation. |
| Affected feature | A feature in the rebuild's dirty set after dependency propagation and activation filtering. An inactive feature can be affected without an evaluator call. |
| Role | A stable creator-local key for an output's origin, such as a sketch segment ID. |
| Provenance | The recorded relation between origins and outputs. Local role bindings identify origins within a result. Ordered `Generated` rows connect scoped upstream entities to the producer's outputs. Replay reports loss when the saved lineage has no surviving compatible output. |
| Reference recipe | The producing feature, expected kind, path and optional signature saved for replay. |
| Signature | An optional adapter-defined measurement for distinguishing surviving descendants. Signatures are comparable when their schema keys match. The [split rule](docs/adr/0002-split-signature.md) compares their signed integer values exactly. |
| Retained result | A caller-kept result record from an earlier revision. Historical capture also uses the retained upstream records for the pick's provenance. |
| Stale output | A previous successful result retained at its original revision for display after a rebuild commits its unavailability. |
| Blocked feature | An active feature whose required input is unavailable and whose evaluator cannot run. |
