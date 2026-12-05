# Docs lifecycle

1. **Charter.** `SEED.md` records the kickoff. Later decisions go in ADRs.
2. **Living docs.** The roadmap tracks cycle acceptance. Architecture,
   data model and glossary describe the implemented or agreed contract.
   Mark proposals and unimplemented sections explicitly. Record prior art
   by the design question it informed in `PROVENANCE.md` or an ADR.
3. **Working docs.** Keep raw items in `docs/BACKLOG.md`, decisions under
   `docs/ideas/` and executable work under `docs/plans/`. Use the templates.
   An idea can be rejected or parked. A plan captures the decisions it
   absorbs and leaves any unresolved portion in the idea. Retirement
   transfers durable facts to living docs and deletes the completed plan.
   Git preserves its history.

Record non-obvious public design choices with a fixture and consequences in
`docs/adr/`. Mark deferred choices with `⚠ OPEN:` and name the decision
owner and the step or evidence that will settle them. Update the roadmap
and the short current-state section in `AGENTS.md` when a milestone lands.
