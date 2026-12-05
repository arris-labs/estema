---
name: retro
description: Review an Estema plan or session for workflow friction and propose evidence-backed improvements.
disable-model-invocation: true
argument-hint: <plan slug or session ID>
---

# /retro

With no argument, find the newest numbered plan-step commit on the
current branch using the [git rules](../../rules/git.md) subject format
`(plans/<slug> step N)`. Use its slug even if the plan has been retired.
Run [session-digest](session-digest) with `--slug <slug>` and identify the
implementation session from the work invocation and the matching step
commits. If several sessions implemented the plan, start with the one
that landed the newest step and include earlier sessions where relevant.
Include delegated step and retirement sessions when the digest finds
them. If no numbered step commit exists, use this conversation. If the
plan exists in history but its implementation transcript is unavailable,
say so and review what the commits establish.

An explicit slug or session ID overrides the default. Run the digest
with `--slug <slug>` or `--session <id>` when local transcripts are
available. Check plan commits and inspect relevant transcript excerpts
only where the digest suggests friction. Keep private transcript content
and machine paths out of tracked docs.

Identify repeated corrections, slow or repeated checks, unclear routing
and rework. Consider whether a step's grade or harness mapping was wrong.
Rank the candidates by impact, give the evidence and the smallest change
or check that would fix the issue. Apply changes the user accepts.

`$ARGUMENTS`
