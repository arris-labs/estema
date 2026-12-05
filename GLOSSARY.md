# Glossary

| Term | Meaning |
| --- | --- |
| Feature | A node in the authored DAG with a stable caller ID. |
| Dirty feature | An active feature eligible for regeneration after an edit or invalidation. |
| Role | A stable creator-local key for an output's origin, such as a sketch segment ID. |
| Provenance | The recorded relation between origins and outputs. The current record supports generation. Modification and deletion records are planned. |
| Reference recipe | The producing feature, expected kind and path saved for replay. An optional signature is planned. |
| Retained result | A caller-kept result record from an earlier revision. Historical capture also uses the retained upstream records for the pick's provenance. |
| Stale output | A previous successful result retained for display after the current result becomes unavailable. |
| Blocked feature | A feature whose required input is unavailable and whose evaluator cannot run. |
