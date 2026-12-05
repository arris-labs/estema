---
name: contribute
description: Prepare a focused Estema fork contribution and a pull request draft with local verification evidence.
argument-hint: <change to contribute>
---

# /contribute

Identify the canonical base from the configured upstream or the user's
instructions. Prepare a focused branch and use the [project rules](../../rules/project.md)
and [git rules](../../rules/git.md). Include a replayable fixture with
expected caller IDs and outcomes if fixing a graph or reference regression.
Run the applicable local gate and focused checks on the final tip.

Draft a PR that names the user-visible change, public API or record
impact, fixtures and check results. Confirm the target and fork before
any authorized push or PR creation.

`$ARGUMENTS`
