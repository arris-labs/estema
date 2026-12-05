"""Check the inputs and reference geometry of the Arris vase fixture."""

import importlib.util
import json
import os
from pathlib import Path

import arris
import laman
import pytest
from laman.check import check, check_profiles
from laman.profile import profiles


BASE_CIRCLE_ID = 7
BASE_RIM_ROLE = arris.Role("loft", "StartEdge", 0, 0, 0)
LENGTH_RELATIVE = 1e-11  # Laman's length tolerance at the scale of this sketch.


@pytest.fixture(scope="module")
def vase_source():
    corpus = Path(os.environ["ESTEMA_ARRIS_SOURCE"]) / "crates/arris-py/corpus"
    spec = importlib.util.spec_from_file_location("arris_vase_harness", corpus / "harness.py")
    harness = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(harness)
    script, stages = harness.load("vase")

    class Run(harness.Run):
        def stage(self, name, op, finish=False):
            made = super().stage(name, op, finish)
            if name == "body":
                self.loft_provenance = made[1]
            return made

    run = Run(stages)
    try:
        script.build(run)
    except harness.Ended:
        pass

    outcomes = json.loads((corpus / "vase/outcome.json").read_text())
    return script, run, outcomes


def base_rims(edge_points, radius):
    # Match the selection predicate in the pinned vase script.
    return [
        edge
        for edge, points in edge_points.items()
        if all(abs(point[2]) < 1e-6 for point in points)
        and abs(points[0][0] ** 2 + points[0][1] ** 2 - radius**2) < 1e-3
    ]


def solve_base_circle(radius):
    sketch = laman.Sketch()
    centre = sketch.point(0.0, 0.0, fixed=True)
    circle = sketch.circle(centre, 17.0, id=BASE_CIRCLE_ID)
    sketch.radius(circle, radius)

    solution = sketch.solve()
    assert solution.status == laman.Status.FullyConstrained
    coordinates = solution.coordinates
    constraints = check(sketch, coordinates)
    assert constraints.is_clean(), constraints.violations

    found = profiles(sketch, coordinates)
    profile_report = check_profiles(sketch, coordinates, found)
    assert profile_report.is_clean(), profile_report.violations
    (profile,) = found.profiles
    assert [edge.entity for edge in profile.outer.edges] == [BASE_CIRCLE_ID]
    assert not profile.holes
    assert not (found.open_chains or found.dangling or found.bridges or found.degenerate or found.unjoined)

    solved_radius = coordinates[BASE_CIRCLE_ID, "r"]
    assert solved_radius == pytest.approx(radius, rel=LENGTH_RELATIVE, abs=0)
    return (coordinates[centre.id, "x"], coordinates[centre.id, "y"]), solved_radius


def test_vase_source_stages_and_rim(vase_source):
    script, run, outcomes = vase_source
    for stage in ("body", "base_round"):
        assert run.outcome[stage] == outcomes[stage] == "ok", stage

    base_height, base_radius = script.SECTIONS[0]
    assert (base_height, base_radius, script.BASE_ROUND) == (0.0, 18.0, 1.0)
    expected_rims = base_rims(run.edge_points(run.bodies["body"]), base_radius)
    (expected_rim,) = expected_rims
    assert run.loft_provenance.generated_from(BASE_RIM_ROLE) == [expected_rim]


@pytest.mark.parametrize("radius", [18.0, 19.0])
def test_vase_source_laman_profile(radius):
    solve_base_circle(radius)
