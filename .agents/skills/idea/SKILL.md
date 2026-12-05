---
name: idea
description: Turn an Estema proposal or unresolved design question into an idea for decision under docs/ideas.
argument-hint: <idea or backlog entry>
---

# /idea

Read the relevant SEED.md rules, roadmap, ADRs, glossary and implementation.
Create or extend `docs/ideas/<slug>.md` using the
[idea template](../../../docs/ideas/TEMPLATE.md). Explain who hits the
problem, show a concrete edit sequence or fixture where possible, and
compare viable options, including keeping current behavior. State which
public contracts or ownership boundaries each option touches and estimate
effort in plan steps.

Recommend one option. Present the decisions whose prerequisites are ready
as a numbered round and list dependent questions under *Later*. Record
answers in the idea and propose glossary or ADR changes when they follow
from the decision. Remove a backlog line when the idea captures it fully.
Use [/plan](../plan/SKILL.md) once the design is settled.

`$ARGUMENTS`
