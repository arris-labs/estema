---
name: next
description: Summarize the current Estema cycle, plans and blockers and identify the next workflow command.
disable-model-invocation: true
---

# /next

Read AGENTS.md, the roadmap, active plans and idea status, relevant backlog
findings, the Unreleased changelog and local Git status. Report the cycle,
next unchecked steps with grades and overrides, unresolved decisions and
any checkout changes that affect the next operation. If reporting a model
or effort, take it from [tiers](../../tiers.md) for the applicable harness.

End with one command suited to the evidence, such as `/work <slug> step N`,
`/retire <slug>`, or `/close-cycle <cycle>`. This status workflow is read-only.
