# Estema

Estema is a Rust library with Python bindings for parametric CAD history.
Read [SEED.md](SEED.md) §§1, 4 and 9 for the charter, ownership boundary and
kickoff decisions. Read §6 for cycle acceptance and §7 for stack constraints.
[The docs index](docs/README.md) points to current decisions and active work.

## Working in this repo

- Use [project rules](.agents/rules/project.md) for graph behavior, reference
  resolution, partial results and verification.
- Use the [docs lifecycle](.agents/rules/docs-lifecycle.md) for design and
  planning and the [git rules](.agents/rules/git.md) for checks and commits.
- The maintainer workflow is `/idea` → `/plan` → `/work` → `/retire`. Use
  `/close-cycle` when the shared roadmap acceptance is ready. Ordinary scoped
  edits can proceed directly when the user asks for them.
- Grade each plan step **[1]**, **[2]** or **[3]**. Its grade selects the
  execution tier unless it carries an override such as **[1, tier 3]**.
  [.agents/tiers.md](.agents/tiers.md) owns the model and effort mappings.
  Explicit `/work <slug>` conducts the plan using tiered agents where available.
- Use `/inspect` for failing replays, `/map` for architecture and `/refactor`
  for a structural review. `/next`, `/handoff` and `/retro` support session
  continuity. `/contribute`, `/review-pr` and `/release` cover external changes
  and release preparation. Skills live in `.agents/skills/` and are shared
  with Claude Code through symlinks.

## Current state

The 0.1.0 regeneration planner and its Python binding are the shipped
baseline. Cycle 1 Rust work implements historical pick capture, incremental
rebuild, split and merged-lineage replay, and independent checking. The
runtime supports authored order, atomic explicit dependency replacement,
suppression and inclusive rollback with committed result visibility. Rust
and Python callers can replay historical picks, save pending authored edits
and reload the graph with fresh evaluators. The installed Python wheel runs
the shared replay sweep, and native Rust and Wasm produce matching report
digests for that sweep, including the weak-provenance adapter. The opt-in
consumer suite verifies eight Arris bolt-pattern walls across all three
variants and a vase rim driven by a Laman sketch. All Cycle 1 assertions
have recorded evidence. Shared acceptance is pending.
[Roadmap](docs/ROADMAP.md#cycle-acceptance-progress)
