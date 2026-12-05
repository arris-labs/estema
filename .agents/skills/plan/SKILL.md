---
name: plan
description: Write a graded, executable Estema plan for an agreed feature, refactor or milestone when asked to plan.
argument-hint: <slug, milestone or accepted idea>
---

# /plan

1. Read the relevant SEED.md contract and acceptance, roadmap, ADRs and
   source. Check active plans for overlapping files or decisions. Use
   [/idea](../idea/SKILL.md) when a product or public contract choice is open.
2. Write `docs/plans/<slug>.md` from the [template](../../../docs/plans/TEMPLATE.md).
   Capture the agreed goal, scope, public API and compatibility deltas,
   ADRs, executable acceptance and docs to update. Carry forward accepted
   decisions from the idea. Remove a fully absorbed idea and keep any
   outstanding portions, with their status.
3. Aim for roughly ten steps or fewer. Make each a commit-sized unit with
   an observable result and focused check. Work through the riskiest
   unknown first. Grade every step **[1]**, **[2]** or **[3]** using the
   [tiers file](../../tiers.md). Add an explicit override when warranted,
   such as **[1, tier 3]**, and **[CI]** when acceptance needs a remote runner.
4. Choose the acceptance that reaches the changed contract. For DAG
   changes, name ordering, validation and affected-set assertions. For
   regeneration, name call counts, failure and retry cases. For lineage
   changes, name candidates, order, blame and expected checker verdicts.
   Where relevant, include installed-wheel or wasm checks and preserve the
   geometry-free fixture path.
5. Confirm named files and commands exist or are delivered by a step.
   Present the graded steps, acceptance and open decisions. If an idea
   remains, link to it and name the outstanding decisions that keep it
   open. A planning request ends with the plan.

`$ARGUMENTS`
