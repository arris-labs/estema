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
baseline. Cycle 1 is closed. The unreleased Rust and Python runtimes
replay historical picks, rebuild incrementally, support suppression and
rollback, and save pending edits for reload. Acceptance includes
independent reference checking, matching native and Wasm report digests,
and the separate Arris bolt-pattern and Laman-driven vase tests.
[Cycle 1 evidence](docs/ROADMAP.md#cycle-1--rebuild-a-referenced-fillet)

The unreleased runtimes also support authored insertion, reorder, removal
of unused features and replacement of named reference recipes. The Cycle 2
consumer-gate replay has passed its acceptance checks, including explicit
repair of a lost pattern pick. Cycle 2 closure is tracked separately.
[Cycle 2 replay evidence](docs/ROADMAP.md#evidence-from-the-consumer-gate-replay)
