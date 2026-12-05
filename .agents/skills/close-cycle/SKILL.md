---
name: close-cycle
description: Verify Estema's shared acceptance for a finished cycle and record the result in the roadmap.
disable-model-invocation: true
argument-hint: <cycle>
---

# /close-cycle

Read the roadmap and the selected cycle's SEED.md assertions. Match each
assertion to commands and fixtures, including separate consumer adapters
where required. Run the shared gate and acceptance against a recorded
commit. Verify any applicable parity across Rust, installed Python and
native/wasm, independent checker corruption cases and incremental versus
fresh results. Use the actual cycle assertions to decide what applies.

Keep the cycle open if evidence is missing or a required check fails.
Otherwise reconcile backlog findings and retired plans, check glossary
and public doc drift, and reduce the roadmap section to the result and
evidence. Update the current state in AGENTS.md and commit the closure.
Record any follow-up cycle decision separately.

`$ARGUMENTS`
