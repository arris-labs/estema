"""Replay the Arris vase's base-rim selection through Estema."""

import importlib.util
import json
import os
from dataclasses import dataclass
from itertools import count
from pathlib import Path

import arris
import laman
import pytest
from estema import (
    EvaluationSuccess,
    Feature,
    Generated,
    NamedReference,
    ReferenceOutcome,
    RoleRef,
    Runtime,
    capture_reference,
)
from laman.check import check, check_profiles
from laman.profile import profiles


BASE_CIRCLE_ID = 7
BASE_CIRCLE_ROLE = "base_circle"
BASE_RIM_ROLE = arris.Role("loft", "StartEdge", 0, 0, 0)
RIM_REFERENCE_ID = "vase base rim"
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
    return harness, script, run, outcomes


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
    assert not (
        found.open_chains or found.dangling or found.bridges
        or found.degenerate or found.unjoined
    )

    solved_radius = coordinates[BASE_CIRCLE_ID, "r"]
    assert solved_radius == pytest.approx(radius, rel=LENGTH_RELATIVE, abs=0)
    return (coordinates[centre.id, "x"], coordinates[centre.id, "y"]), solved_radius


def test_vase_source_stages_and_rim(vase_source):
    _, script, run, outcomes = vase_source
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


@dataclass
class Loft:
    run: object
    body: arris.Body
    rims: dict[int, arris.Edge]


@dataclass
class Rounded:
    body: arris.Body
    edges: list[arris.Edge]
    radius: float


class VaseEvaluators:
    def __init__(self, harness):
        self.harness = harness
        self.calls = []
        self.edge_ids = count(100)

    def rebuild(self, runtime, expected):
        self.calls.clear()
        report = runtime.rebuild(
            {"sketch": self.sketch, "loft": self.loft, "fillet": self.fillet}
        )
        assert report.dirty == report.order == self.calls == expected, report.statuses
        return report

    def sketch(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        solved = solve_base_circle(parameters["radius_mm"])
        return EvaluationSuccess(
            solved,
            inventory={BASE_CIRCLE_ID: "sketch_entity"},
            roles={BASE_CIRCLE_ROLE: BASE_CIRCLE_ID},
        )

    def loft(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        sketch = upstream[10]
        centre, radius = sketch.output
        sections = [(centre, parameters["base_height"], radius)]
        sections.extend(((0.0, 0.0), z, r) for z, r in parameters["upper_sections"])
        circles = [
            arris.Profile(
                arris.Loop.circle(xy, r),
                origin=(0, 0, z),
                normal=(0, 0, 1),
                x_axis=(1, 0, 0),
            )
            for xy, z, r in sections
        ]
        run = self.harness.Run(("body",))
        body, provenance = run.stage("body", lambda: run.model.loft(circles, "ruled"))
        rims = {
            next(self.edge_ids): edge
            for edge in provenance.generated_from(BASE_RIM_ROLE)
        }
        return EvaluationSuccess(
            Loft(run, body, rims),
            inventory=dict.fromkeys(rims, "edge"),
            generated=[Generated(sketch.record.scope.entity(BASE_CIRCLE_ID), list(rims))],
        )

    def fillet(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        cached_loft = upstream[20]
        loft = cached_loft.output
        rim = inputs["base_rim"]
        assert rim.result == cached_loft.record.scope
        edges = [loft.rims[rim.entity]]
        radius = parameters["radius_mm"]
        body, _ = loft.run.model.fillet(loft.body, edges, radius)
        return EvaluationSuccess(Rounded(body, edges, radius))


def assert_same_body(model, body, expected_model, expected_body):
    report = model.check(body, "full")
    expected_report = expected_model.check(expected_body, "full")
    assert report.ok, report.violations
    assert expected_report.ok, expected_report.violations
    assert report.euler is not None and report.euler == expected_report.euler
    assert model.mass_properties(body).volume == pytest.approx(
        expected_model.mass_properties(expected_body).volume, rel=1e-9, abs=0
    )


def assert_vase_rim(runtime, report, sketch_radius, round_radius):
    current_loft = runtime.current_result(20)
    loft = current_loft.output
    rounded = runtime.current_result(30).output
    _, solved_radius = runtime.current_result(10).output
    assert solved_radius == pytest.approx(sketch_radius, rel=LENGTH_RELATIVE, abs=0)
    assert rounded.radius == round_radius

    claim = report.references[30]["base_rim"]
    assert claim.reference == RIM_REFERENCE_ID
    assert claim.producer == current_loft.record.scope
    assert claim.source == RoleRef(10, BASE_CIRCLE_ROLE)
    (entity,) = claim.candidates
    assert claim.outcome == ReferenceOutcome.Resolved(claim.producer.entity(entity))
    (expected_rim,) = base_rims(loft.run.edge_points(loft.body), solved_radius)
    assert rounded.edges == [expected_rim]
    assert rounded.edges[0] is loft.rims[entity]
    checked = loft.run.model.check(rounded.body, "full")
    assert checked.ok, checked.violations
    return claim.outcome.entity


def test_vase_base_rim_replay(vase_source):
    harness, script, source, outcomes = vase_source
    base_height, base_radius = script.SECTIONS[0]
    producers = [
        Feature(10, "sketch", {"radius_mm": base_radius}),
        Feature(
            20,
            "loft",
            {
                "base_height": base_height,
                "upper_sections": [list(section) for section in script.SECTIONS[1:]],
            },
            [10],
        ),
    ]
    evaluators = VaseEvaluators(harness)
    capture = Runtime(producers)
    evaluators.rebuild(capture, [10, 20])
    records = {feature: capture.current_result(feature).record for feature in (10, 20)}
    loft = capture.current_result(20).output
    (picked_edge,) = base_rims(loft.run.edge_points(loft.body), base_radius)
    (picked_id,) = [entity for entity, edge in loft.rims.items() if edge == picked_edge]
    recipe = capture_reference(records[20].scope.entity(picked_id), records)
    assert recipe.source == RoleRef(10, BASE_CIRCLE_ROLE)

    rim = NamedReference(RIM_REFERENCE_ID, recipe)
    runtime = Runtime(
        [
            *producers,
            Feature(
                30,
                "fillet",
                {"radius_mm": script.BASE_ROUND},
                references={"base_rim": rim},
            ),
        ]
    )
    default = evaluators.rebuild(runtime, [10, 20, 30])
    original_rim = assert_vase_rim(runtime, default, base_radius, script.BASE_ROUND)
    assert original_rim.entity != picked_id
    default_loft = runtime.current_result(20).output
    default_rounded = runtime.current_result(30).output
    assert default_loft.run.outcome["body"] == source.outcome["body"] == outcomes["body"] == "ok"
    assert source.outcome["base_round"] == outcomes["base_round"] == "ok"
    for stage, body in (("body", default_loft.body), ("base_round", default_rounded.body)):
        assert_same_body(default_loft.run.model, body, source.model, source.bodies[stage])

    runtime.set_parameters(10, {"radius_mm": 19.0})
    sketch_edit = evaluators.rebuild(runtime, [10, 20, 30])
    edited_rim = assert_vase_rim(runtime, sketch_edit, 19.0, script.BASE_ROUND)
    assert edited_rim.entity != original_rim.entity
    cached_loft = runtime.current_result(20)

    runtime.set_parameters(30, {"radius_mm": 1.25})
    round_edit = evaluators.rebuild(runtime, [30])
    assert assert_vase_rim(runtime, round_edit, 19.0, 1.25) == edited_rim
    assert runtime.current_result(20).output is cached_loft.output
    assert runtime.current_result(20).record == cached_loft.record
    rounded = runtime.current_result(30).output
    evaluators.rebuild(runtime, [])
    assert runtime.current_result(30).output is rounded
    assert runtime.feature(30).references == {"base_rim": rim}

    fresh = Runtime.load(runtime.save())
    assert fresh.feature(30).references == {"base_rim": rim}
    fresh_report = VaseEvaluators(harness).rebuild(fresh, [10, 20, 30])
    assert_vase_rim(fresh, fresh_report, 19.0, 1.25)
    assert_same_body(
        cached_loft.output.run.model,
        rounded.body,
        fresh.current_result(20).output.run.model,
        fresh.current_result(30).output.body,
    )
