"""Replay all eight wall selections of Arris's bolt-pattern rebuild fixture."""

import json
import os
from dataclasses import dataclass
from functools import reduce
from itertools import count
from math import cos, radians, sin
from pathlib import Path

import arris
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


HOLES = tuple(f"h{i}" for i in range(8))
CYLINDER_WALL = arris.Role("cylinder", "Wall")
GEOMETRY_TOLERANCE = 1e-9


def hole_centre(hole, pitch_radius):
    angle = radians(45 * HOLES.index(hole))
    return 50 + pitch_radius * cos(angle), 50 + pitch_radius * sin(angle)


def faces(shapes):
    return [shape for shape in shapes if isinstance(shape, arris.Face)]


@dataclass
class Primitives:
    model: arris.Model
    bodies: dict[str, arris.Body]
    tool_walls: dict[str, arris.Face]


@dataclass
class Drilled:
    body: arris.Body
    cuts: arris.Provenance
    walls: dict[int, arris.Face]


class BoltEvaluators:
    def __init__(self, source, first_face_id=100):
        self.source = source
        self.calls = []
        self.face_ids = count(first_face_id)

    def rebuild(self, runtime, expected_order, variant):
        self.calls.clear()
        report = runtime.rebuild(
            {"primitives": self.primitives, "cuts": self.cuts, "walls": self.walls}
        )
        assert report.dirty == report.order == self.calls == expected_order, (
            variant,
            report.dirty,
            report.order,
            self.calls,
            report.statuses,
            {name: claim.candidates for name, claim in report.references.get(30, {}).items()},
        )
        return report

    def primitives(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        model = arris.Model()
        thickness, radius, pitch = (parameters[key] for key in ("t", "r", "R"))
        # Translate the pinned recipe's box and cylinder expressions to Python.
        plate, _ = model.primitive_box((0, 0, 0), (100, 100, thickness))
        bodies = {"plate": plate}
        tool_walls = {}
        for hole in HOLES:
            x, y = hole_centre(hole, pitch)
            tool, made = model.primitive_cylinder((x, y, -1), (0, 0, 1), radius, thickness + 2)
            (tool_walls[hole],) = faces(made.generated_from(CYLINDER_WALL))
            bodies[hole] = tool

        roles = {f"{hole}.wall": entity for entity, hole in enumerate(HOLES, 1)}
        return EvaluationSuccess(
            Primitives(model, bodies, tool_walls),
            inventory=dict.fromkeys(roles.values(), "face"),
            roles=roles,
        )

    def cuts(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        upstream_result = upstream[10]
        primitives = upstream_result.output
        bodies = primitives.bodies.copy()
        cut_records = []
        for step in self.source["steps"]:
            if step["op"] == "cut":
                bodies[step["name"]], cut = primitives.model.cut(
                    bodies[step["target"]], bodies[step["tool"]]
                )
                cut_records.append(cut)
        cuts = reduce(arris.Provenance.then, cut_records)

        # Query the composed cuts by each tool handle. Composing with the
        # primitive records would collapse all eight walls under one role.
        ids_by_face = {}
        generated = []
        source = upstream_result.record
        for hole, tool_wall in primitives.tool_walls.items():
            descendants = []
            for face in faces(cuts.generated_from(tool_wall)):
                if face not in ids_by_face:
                    ids_by_face[face] = next(self.face_ids)
                descendants.append(ids_by_face[face])
            origin = source.scope.entity(source.roles[f"{hole}.wall"])
            generated.append(Generated(origin, descendants))

        walls = {entity: face for face, entity in ids_by_face.items()}
        return EvaluationSuccess(
            Drilled(bodies[self.source["result"]], cuts, walls),
            inventory=dict.fromkeys(walls, "face"),
            generated=generated,
        )

    def walls(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        walls = upstream[20].output.walls
        return EvaluationSuccess({name: (ref, walls[ref.entity]) for name, ref in inputs.items()})


def capture_walls(runtime, parameters):
    records = {feature: runtime.current_result(feature).record for feature in (10, 20)}
    model = runtime.current_result(10).output.model
    drilled = runtime.current_result(20).output
    cylinders = {}
    for face in model.faces(drilled.body):
        surface = model.surface(face)
        if surface.kind == "cylinder":
            cylinders[face] = surface.origin[:2]

    references = {}
    for hole in HOLES:
        mismatch = f"default capture, source hole {hole}"
        centre = pytest.approx(hole_centre(hole, parameters["R"]), abs=GEOMETRY_TOLERANCE, rel=0)
        picks = [face for face, xy in cylinders.items() if xy == centre]
        assert len(picks) == 1, (mismatch, picks, cylinders)
        picked = [entity for entity, face in drilled.walls.items() if face == picks[0]]
        assert len(picked) == 1, (mismatch, picked, picks)
        recipe = capture_reference(records[20].scope.entity(picked[0]), records)
        assert recipe.source == RoleRef(10, f"{hole}.wall"), (mismatch, recipe.source)
        references[hole] = NamedReference(f"bolt-pattern {hole} wall", recipe)
    return references


def assert_bolt_walls(runtime, report, parameters, variant):
    primitives = runtime.current_result(10).output
    current = runtime.current_result(20)
    drilled = current.output
    dispatched = runtime.current_result(30).output
    claims = report.references[30]
    assert set(dispatched) == set(claims) == set(HOLES), (variant, dispatched, claims)

    checked = primitives.model.check(drilled.body, "full")
    assert checked.ok, (variant, checked.violations)
    body_faces = set(primitives.model.faces(drilled.body))
    distinct = set()
    observed = {}
    for hole in HOLES:
        mismatch = f"{variant}, source hole {hole}"
        claim = claims[hole]
        assert claim.reference == f"bolt-pattern {hole} wall", (mismatch, claim.reference)
        assert claim.source == RoleRef(10, f"{hole}.wall"), (mismatch, claim.source)
        assert claim.producer == current.record.scope, (mismatch, claim.producer)
        assert len(claim.candidates) == 1, (mismatch, claim.candidates)
        (entity,) = claim.candidates
        assert claim.outcome == ReferenceOutcome.Resolved(current.record.scope.entity(entity)), (
            mismatch, claim.outcome
        )
        ref, wall = dispatched[hole]
        assert ref == claim.outcome.entity, (mismatch, ref)
        assert wall is drilled.walls[entity], (mismatch, wall)
        assert wall in body_faces, (mismatch, wall)
        assert wall not in distinct, (mismatch, wall)
        distinct.add(wall)

        surface = primitives.model.surface(wall)
        assert surface.kind == "cylinder", (mismatch, surface.kind)
        geometry = (*surface.origin[:2], surface.radius)
        expected = (*hole_centre(hole, parameters["R"]), parameters["r"])
        assert geometry == pytest.approx(expected, abs=GEOMETRY_TOLERANCE, rel=0), (
            mismatch, geometry, expected
        )
        origins = drilled.cuts.origins(wall)
        assert origins == [("generated", primitives.tool_walls[hole])], (mismatch, origins)
        observed[hole] = (claim.reference, claim.source, type(claim.outcome), geometry)
    return observed


def test_bolt_pattern_wall_replay():
    fixture = (
        Path(os.environ["ESTEMA_ARRIS_SOURCE"])
        / "tests/fixtures/provenance/bolt-pattern-rebuild/fixture.json"
    )
    source = json.loads(fixture.read_text())
    base = source["params"]
    variants = {"default": base}
    variants.update(
        (variant, base | overrides) for variant, overrides in source["variants"].items()
    )
    assert {
        variant: tuple(parameters[key] for key in ("t", "r", "R"))
        for variant, parameters in variants.items()
    } == {
        "default": (10, 3, 35),
        "thicker-wider": (12, 3.5, 35),
        "tighter": (10, 3, 30),
    }

    producers = [Feature(10, "primitives", base), Feature(20, "cuts", {}, [10])]
    evaluators = BoltEvaluators(source)
    capture = Runtime(producers)
    evaluators.rebuild(capture, [10, 20], "default capture")
    references = capture_walls(capture, base)
    runtime = Runtime([*producers, Feature(30, "walls", {}, references=references)])

    prior_ids = set(capture.current_result(20).record.inventory)
    for variant, parameters in variants.items():
        runtime.set_parameters(10, parameters)
        report = evaluators.rebuild(runtime, [10, 20, 30], variant)
        incremental = assert_bolt_walls(runtime, report, parameters, variant)
        current_ids = set(runtime.current_result(20).record.inventory)
        assert prior_ids.isdisjoint(current_ids), (variant, prior_ids, current_ids)
        prior_ids.update(current_ids)

        fresh = Runtime.load(runtime.save())
        assert fresh.feature(30).references == references, variant
        fresh_variant = f"{variant} reloaded"
        fresh_report = BoltEvaluators(source, first_face_id=1000).rebuild(
            fresh, [10, 20, 30], fresh_variant
        )
        reloaded = assert_bolt_walls(fresh, fresh_report, parameters, fresh_variant)
        for hole in HOLES:
            assert reloaded[hole] == incremental[hole], (variant, hole)
