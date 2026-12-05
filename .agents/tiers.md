# Plan step tiers

| Grade | Difficulty | Estema example |
| --- | --- | --- |
| **[1]** | Routine. The design and expected result are settled and the checks are mechanical. | Document a settled planner rule and add a doctest for its existing output. |
| **[2]** | Careful. The contract is known and applying it requires reasoning about interactions or edge cases. | Bind a typed report to Python and verify that caller IDs and candidate order survive the conversion. |
| **[3]** | Unproven. The step establishes a new algorithm, invariant or correctness argument. | Determine how a saved selection traverses split and merged lineages and establish the result with fixtures. |

The grade selects the tier by default. Write **[1, tier 3]** when a step
keeps grade 1 but needs tier 3 reasoning. Put model IDs and effort settings
in this file so changing a harness mapping leaves existing plans valid.

## Claude Code

| Tier | Model | Effort |
| --- | --- | --- |
| 1 | `haiku 5.5` | `medium` |
| 2 | `sonnet 5.5` | `medium` |
| 3 | `opus 5.5` | `medium` |

Use the harness's corresponding `haiku`, `sonnet` or `opus` selector when
it accepts family aliases. If a selector cannot guarantee the pinned model
or effort, surface that and use a fresh session configured for the row
when exact routing is required.

## Codex

| Tier | Model | Reasoning effort |
| --- | --- | --- |
| 1 | `gpt-6.2-sol` | `low` |
| 2 | `gpt-6.2-sol` | `medium` |
| 3 | `gpt-6.2-sol` | `high` |

Set both fields on each step agent where the harness supports overrides.
In Codex, a model override uses `fork_turns="none"`. Include the plan,
numbered step, relevant paths and verification commands in the prompt.
When delegation or model selection is unavailable, see
[Work](skills/work/SKILL.md) for the execution fallback.
