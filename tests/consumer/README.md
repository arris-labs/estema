# Consumer adapter checks

From the Estema root, create detached worktrees from local Arris and Laman
repositories that contain the pinned commits. The paths in this example
assume sibling clones.

```sh
consumer_sources=$(mktemp -d)
git -C ../arris worktree add --detach "$consumer_sources/arris" f13c1f8513e0f177adc7463d321636e7fc304951
git -C ../laman worktree add --detach "$consumer_sources/laman" 7daa51ddbd62d5e28ea6bacd3d2141ca54dabaed
tools/check-consumer-adapters.sh "$consumer_sources/arris" "$consumer_sources/laman"
tools/check.sh
```

The consumer harness checks that both worktrees are clean at those revisions
(Laman `v0.4.0`). It builds and installs all three wheels into a temporary
environment and runs pytest with isolated imports from outside the source
trees. The full run passed all five consumer tests. The core gate also
passed, including 28 installed-wheel Python tests and native/Wasm
report parity.

## Arris bolt pattern

The [bolt replay](test_bolt_pattern.py) starts from Arris's
`tests/fixtures/provenance/bolt-pattern-rebuild/fixture.json`. It builds a
100 × 100 mm plate and cuts it with eight cylindrical tools spaced 45°
apart. Capture identifies the eight default walls by cylinder centre.

| Recipe variant | Plate thickness (mm) | Hole radius (mm) | Pitch radius (mm) | Matches on bound graph | Matches after save and reload |
| --- | ---: | ---: | ---: | ---: | ---: |
| `default` | 10 | 3 | 35 | 8/8 | 8/8 |
| `thicker-wider` | 12 | 3.5 | 35 | 8/8 | 8/8 |
| `tighter` | 10 | 3 | 30 | 8/8 | 8/8 |

Capture called evaluators `[10, 20]`. Each build on the bound graph and
each fresh reload called `[10, 20, 30]`. The Arris full body check passed
on all six results. Each claim matched one distinct current face with
the expected originating tool. The measured cylinder centre and radius
matched within an absolute tolerance of 1e-9 mm.

## Laman and Arris vase

The [vase replay](test_vase.py) uses the `body` and `base_round` stages
from Arris's `crates/arris-py/corpus/vase/part.py`. Both source stages
reported `ok`. The unique edge selected by the script's base-rim
predicate matched the loft's `Role("loft", "StartEdge", 0, 0, 0)`.

The ruled loft uses sections at heights 0, 20, 50 and 80 mm, with default
radii 18, 26, 14 and 20 mm. Laman starts sketch entity 7 at 17 mm and
solves it at the authored 18 or 19 mm radius within solver tolerance.
The constraint and profile checks passed for both radii, with one closed
circle and no holes.

| Operation | Base radius (mm) | Round radius (mm) | Evaluator calls | Rim matches |
| --- | ---: | ---: | --- | --- |
| Capture | 18 | | `[10, 20]` | 1/1 |
| Default build | 18 | 1 | `[10, 20, 30]` | 1/1 |
| Sketch edit | 19 | 1 | `[10, 20, 30]` | 1/1 |
| Round edit | 19 | 1.25 | `[30]` | 1/1 |
| No-op rebuild | 19 | 1.25 | `[]` | |
| Fresh reload | 19 | 1.25 | `[10, 20, 30]` | 1/1 |

Each fillet received the resolved base-plane edge. The round edit reused
the current loft and rim. The Arris full body checks passed, and the
default graph body and fillet matched the source stages' Euler counts
and volumes. The edited fillet matched the fresh reload by the same
checks, with a relative volume tolerance of 1e-9.
