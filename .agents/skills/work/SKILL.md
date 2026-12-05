---
name: work
description: Execute numbered Estema plan steps in this session or conduct a whole active plan using its execution tiers.
disable-model-invocation: true
argument-hint: <plan slug> [step N or N-M]
---

# /work

Select the named active plan. With no slug, use the sole active plan or ask
which plan if several qualify. A step or range runs in this session and
leaves retirement to a separate invocation. An invocation without a step
conducts the remaining plan and then retires it.

## Execute a step

1. Read the step, design deltas, acceptance and applicable project rules.
   Establish the starting HEAD and preserve unrelated changes.
2. Implement the step and its fixture or check. When changing a Rust
   evaluator interface, compile one representative fixture call site and
   run Clippy on that test target with the applicable features before
   expanding the fixture. Run the step's focused verification and review
   the diff against the plan and [review checklist](../../review.md).
   Record settled implementation choices in the plan or cited ADR.
3. Tick the step after verification and commit the step and checkbox
   together using the [git rules](../../rules/git.md). Report the commit,
   results and any changed assumptions. A remote-only **[CI]** check or
   unresolved product decision can block completion. Preserve its unchecked
   state and report the evidence and required decision or authorization.

## Conduct a plan

- Run steps in dependency order, one fresh step agent at a time. Select
  the tier from the grade or override and set the model and effort using
  the [tiers file](../../tiers.md). Provide the repository, plan path,
  step number, step instructions, starting SHA, acceptance and focused
  verification commands. Point the agent to the relevant plan sections,
  rules and source entry points so it can start with those passages.
  The agent returns the commit, checks and any blocker.
- Wait for terminal agent handback. Verify the commit, checkbox and
  changed files before starting the next step. On an incomplete handback,
  inspect the checkout and any running checks. Give one retry a fresh
  agent with the prior evidence and the next tier, capped at tier 3.
- If the harness cannot delegate or select the mapped model or effort,
  disclose the actual configuration. Where the requested invocation
  permits it, keep working sequentially in the current session. If the
  user requires exact routing, give the next unchecked step and its mapped
  configuration for a fresh session.
- After the last step, run [/retire](../retire/SKILL.md). Use a fresh
  coordinator when the harness supports it, supplying the completed plan
  and commit list. Report step commits, tiers used and final acceptance.

`$ARGUMENTS`
