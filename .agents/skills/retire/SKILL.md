---
name: retire
description: Review and verify an Estema plan whose steps have all landed, update durable docs and remove the completed plan.
disable-model-invocation: true
argument-hint: <plan slug>
---

# /retire

1. Confirm all boxes are checked and identify each plan commit by its
   `(plans/<slug> step N)` subject. Review those commits against the plan
   and [review checklist](../../review.md). Use a fresh tier 3 reviewer
   when available. Resolve scoped findings and run the affected focused
   checks. Record separately scoped findings in the backlog.
2. Verify the reviewed tip with the plan's acceptance commands and the
   applicable [gate](../../rules/git.md#git-and-verification). Record the
   SHA and results. A failed gate leaves the plan open until fixed.
3. Complete the docs checklist. Update the roadmap and `AGENTS.md` at
   milestones, record decisions in ADRs, and capture consumer-visible
   changes under `Unreleased`. Check the changed docs against the source.
4. Update any still-live references to the plan to point to a durable
   result. Delete the completed plan and commit the retirement and its
   docs together as `docs: retire plan <slug>`. Summarize the verification,
   durable records and next roadmap item.

`$ARGUMENTS`
