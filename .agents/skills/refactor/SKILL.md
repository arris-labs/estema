---
name: refactor
description: Review Estema for behavior-preserving structural improvements and write one refactor idea when asked to assess code structure or debt.
argument-hint: <focus or comparison point>
---

# /refactor

Start with the prior refactor idea or its history if available. Use
`git diff --stat <base> HEAD`, `rg --files` and source reads to find
growth, duplication and awkward seams. Confirm each candidate against the
code. Keep legitimate repetition between the production resolver and
independent checker where consolidation would compromise verification.

Write one `docs/ideas/refactor-<topic>.md` using the
[idea template](../../../docs/ideas/TEMPLATE.md). Group findings into
small potential plans, name the affected functions, and distinguish
observed issues from hypotheses. Tie each proposed plan to observable
behavior to preserve, such as planner order, caller IDs, report digests,
Python error payloads or persisted record semantics. Record any public
contract change as a separate design decision. Route suspected wrong
behavior through [/inspect](../inspect/SKILL.md) for reproduction.
Present the recommendation and decision round.

`$ARGUMENTS`
