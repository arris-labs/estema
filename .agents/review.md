# Review checklist

- Check the plan against its commits and public entry points. Confirm
  each acceptance assertion has executable evidence.
- Check caller IDs, stable order, typed errors and preservation of old
  planner behavior. Exercise the Python boundary when Rust changes reach it.
- For regeneration, review atomicity, snapshot state, blocked dependants,
  independent branches, and interruption and retry behavior.
- For references, check lineage, candidate deduplication, split order,
  deterministic tie handling and blame. Check that the independent checker
  can catch a corrupt record without calling the production resolver.
- Look for fixture assertions weakened by the implementation, undocumented
  format changes, and dependency edges that make a test adapter part of the
  shipped library.
