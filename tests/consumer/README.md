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

## ArriX counterbore replay

From the Estema root, give the source script a local ArriX clone
containing `72b6d4495e48f9fbb0e2962377d05734237c109d`. It runs the
headless document tests in an isolated checkout and checks the generated
source observations against the committed recording. The portable tests
use the same recording without ArriX. The full gate also runs the
existing Cycle 1 portable checks.
[Source recorder](../../tools/check-cycle-2-source.sh) ·
[Recording](../fixtures/consumer_gate.json) ·
[Worked replay](../../docs/DATA-MODEL.md#worked-consumer-replay)

```sh
tools/check-cycle-2-source.sh ../arrix
cargo test --locked --test consumer_gate
cargo test --locked -p estema-check --test consumer_gate
tools/check-python.sh -k consumer_gate
tools/check-report-parity.sh
cargo test --locked --release --lib consumer_gate_timing -- --ignored --nocapture
tools/check.sh
```

All seven commands passed on the reviewed Estema tip
`34ec3a2ee294230274e5194e942346165b49bd70`. The ArriX source suite
passed seven tests, including the recorder. The portable runtime replay
passed five Rust tests and four installed-wheel Python tests. The
independent checker replay passed its test, including rejection of
incorrect loss blame and a substituted winner. The full gate passed
formatting, Clippy, 45 Rust workspace tests, the Rust doctest, the Wasm
core build, native/Wasm parity, the README example and all 32
installed-wheel tests.

| Record | SHA-256 |
| --- | --- |
| Canonical JSON of the ArriX source observations | `c475977aeb5ec67a83b0a18d6d9a87d39b4bac8c5145e2cad086c74a205cbdd2` |
| Full native and Wasm reports | `fe12dcf6fca8cba2c7db5564c0de6fb828caf3d2f8ba300c5935c3e87250c31b` |

The acceptance timing rerun used an AMD Ryzen 9 7950X on x86_64 Linux
7.0.0-44-generic, rustc 1.99.0 and Cargo's optimized release profile.
Each value is the median of 1,000 wall-clock measurements after 100
warm-up replays. The five dependency edges include the two implied by the
datum recipe. Suppression runs after insertion of independent feature 95.

| Recorded transition | Authored features | Evaluator calls | Planning (ns) | Regeneration (ns) |
| --- | ---: | --- | ---: | ---: |
| Approve shared diameter | 5 | `[10, 20, 30, 40]` | 900 | 3,670 |
| Lose copy 3 | 5 | `[20, 30]` | 880 | 1,830 |
| Repair to copy 1 | 5 | `[40]` | 840 | 930 |
| Suppress the cut | 6 | `[]` | 1,040 | 700 |

Planning covers graph validation, activation and affected-order
construction. Regeneration covers report construction, reference
resolution, mock evaluation and commit. The test stages edits, sets up
evaluators and asserts reports and call counts outside the timed interval.
