---
name: review-pr
description: Review an Estema pull request at its recorded head or land it when explicitly authorized.
disable-model-invocation: true
argument-hint: <pull request or URL> [--land]
---

# /review-pr

Identify the repository, base, head SHA and author intent. Read the
base-to-head diff and relevant discussion. Apply the
[review checklist](../../review.md) and check acceptance on the exact
reviewed head in an isolated checkout. Inspect changes to executable
tooling and workflows before running the relevant checks.

Report findings by severity with path, failing case or contract, and
suggested fix. Include what ran and what could not be verified. For
authorized landing, confirm the head has not moved, verify the resulting
tip after any rebase, and follow the repository's configured merge rules.

`$ARGUMENTS`
