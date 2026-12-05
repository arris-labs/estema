---
name: retro
description: Review an Estema plan or session for workflow friction and propose evidence-backed improvements.
disable-model-invocation: true
argument-hint: <plan slug or session ID>
---

# /retro

Run [session-digest](session-digest) with `--slug <slug>` or
`--session <id>` when local transcripts are available. With no argument
use this conversation. Check plan commits and inspect relevant transcript
excerpts only where the digest suggests friction. Keep private transcript
content and machine paths out of tracked docs.

Identify repeated corrections, slow or repeated checks, unclear routing
and rework. Consider whether a step's grade or harness mapping was wrong.
Rank the candidates by impact, give the evidence and the smallest change
or check that would fix the issue. Apply changes the user accepts.

`$ARGUMENTS`
