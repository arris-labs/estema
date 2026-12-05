import ast
import json
from importlib.metadata import distribution
from importlib.resources import files

import estema
import pytest

from estema import (
    EditError,
    EvaluationSuccess,
    Feature,
    FeatureStatus,
    Generated,
    GraphError,
    GraphRecordError,
    NamedReference,
    ProvenanceIssue,
    ReferenceOutcome,
    ReferenceProblem,
    ReferenceRecipe,
    ReferenceRecordError,
    ResultRecord,
    ResultScope,
    RoleRef,
    Runtime,
    Signature,
    capture_reference,
)


SCHEMA = "pad.rim.centroid_x_um.v1"
CIRCLE = RoleRef(10, "circle")
EDGE = 70


def evaluators(calls):
    def sketch(feature, parameters, inputs, upstream):
        calls.append(feature)
        return EvaluationSuccess(
            object(), inventory={7: "sketch_entity"}, roles={"circle": 7}
        )

    def pad(feature, parameters, inputs, upstream):
        calls.append(feature)
        origin = upstream[10].record.scope.entity(7)
        entities = {"signed": [EDGE], "unsigned": [81], "split": [83, 82]}[parameters]
        signatures = {
            "signed": {EDGE: Signature(SCHEMA, 0)},
            "unsigned": None,
            "split": {83: Signature(SCHEMA, 1), 82: Signature(SCHEMA, 0)},
        }[parameters]
        return EvaluationSuccess(
            object(),
            inventory={entity: "edge" for entity in entities},
            generated=[Generated(origin, entities)],
            signatures=signatures,
        )

    def fillet(feature, parameters, inputs, upstream):
        calls.append(feature)
        return EvaluationSuccess({name: ref.entity for name, ref in inputs.items()})

    def independent(feature, parameters, inputs, upstream):
        calls.append(feature)
        return EvaluationSuccess(object())

    return {"sketch": sketch, "pad": pad, "fillet": fillet, "independent": independent}


def test_records_capture_retained_picks_and_resolve_current():
    calls = []
    adapters = evaluators(calls)
    runtime = Runtime([Feature(10, "sketch", None), Feature(20, "pad", "signed", [10])])
    runtime.rebuild(adapters)

    historical = {id: runtime.current_result(id).record for id in (10, 20)}
    pick = historical[20].scope.entity(EDGE)
    runtime.set_parameters(20, "unsigned")
    runtime.rebuild(adapters)
    current = {id: runtime.current_result(id).record for id in (10, 20)}

    runtime.set_parameters(20, "split")
    runtime.set_rollback_marker(10)
    calls.clear()
    snapshot = runtime.revision, runtime.dirty, runtime.rollback_marker
    signed = capture_reference(pick, historical)
    unsigned = capture_reference(current[20].scope.entity(81), current)
    assert signed == ReferenceRecipe("edge", 20, CIRCLE, Signature(SCHEMA, 0))
    assert unsigned == ReferenceRecipe("edge", 20, CIRCLE)
    claim = runtime.resolve("saved rim", signed)
    assert claim.reference == "saved rim"
    assert claim.producer == current[20].scope
    assert claim.source == CIRCLE
    assert claim.candidates == [81]
    assert claim.outcome == ReferenceOutcome.Resolved(current[20].scope.entity(81))
    assert calls == []
    assert (runtime.revision, runtime.dirty, runtime.rollback_marker) == snapshot

    runtime.set_rollback_marker(None)
    runtime.rebuild(adapters)
    assert calls == [20]
    scope = runtime.current_result(20).record.scope
    signed_claim = runtime.resolve("saved rim", signed)
    unsigned_claim = runtime.resolve("unsigned rim", unsigned)
    assert signed_claim.candidates == unsigned_claim.candidates == [83, 82]
    assert signed_claim.outcome == ReferenceOutcome.Resolved(scope.entity(82))
    assert unsigned_claim.outcome == ReferenceOutcome.Ambiguous(20)

    runtime.set_suppressed(20, True)
    runtime.rebuild(adapters)
    assert runtime.stale_result(20).record.scope == scope
    with pytest.raises(ReferenceRecordError) as raised:
        runtime.resolve("saved rim", signed)
    assert raised.value.args == (ReferenceProblem.MissingResult(20),)


def test_records_capture_rejects_malformed_or_wrong_scope():
    sketch = ResultScope(10, 1)
    pad = ResultScope(20, 2)
    pick = pad.entity(EDGE)
    upstream = ResultRecord(sketch, {7: "sketch_entity"}, roles={"circle": 7})
    produced = ResultRecord(
        pad, {EDGE: "edge"}, generated=[Generated(sketch.entity(7), [EDGE])]
    )
    wrong_origin = ResultScope(10, 2).entity(7)
    invalid = ResultRecord(
        pad, {EDGE: "edge"}, generated=[Generated(wrong_origin, [EDGE])]
    )
    split = ResultRecord(
        pad,
        {EDGE: "edge", 80: "edge"},
        generated=[Generated(sketch.entity(7), [EDGE, 80])],
    )
    for requested, records, problem in [
        (pick, {10: upstream}, ReferenceProblem.MissingResult(20)),
        (pick, {20: upstream}, ReferenceProblem.WrongProducer(20, sketch)),
        (
            pad.entity(69),
            {10: upstream, 20: produced},
            ReferenceProblem.UnknownPick(pad.entity(69)),
        ),
        (
            ResultScope(20, 1).entity(EDGE),
            {10: upstream, 20: produced},
            ReferenceProblem.WrongRevision(ResultScope(20, 1).entity(EDGE), pad),
        ),
        (
            pick,
            {10: upstream, 20: invalid},
            ReferenceProblem.InconsistentProvenance(
                pad, ProvenanceIssue.InvalidOrigin(wrong_origin)
            ),
        ),
        (pick, {10: upstream, 20: split}, ReferenceProblem.UnsupportedCapture(pick)),
    ]:
        with pytest.raises(ReferenceRecordError) as raised:
            capture_reference(requested, records)
        assert raised.value.args == (problem,)

    for invalid_id in [-1, 2**64]:
        with pytest.raises(OverflowError):
            capture_reference(pick, {invalid_id: upstream})
    with pytest.raises(TypeError):
        capture_reference(pick, {20: object()})


def test_records_save_pending_graph_and_bind_fresh_evaluators():
    # The floats exercise lossless JSON round trips. The nested lists exercise
    # the maximum Python parameter depth inside the graph envelope.
    nested = None
    for _ in range(120):
        nested = [nested]
    parameters = [
        None,
        {"values": [-(2**63), 2**64 - 1, -0.0, 1.2345678901234567, 5e-324]},
    ]
    signed = ReferenceRecipe("edge", 20, CIRCLE, Signature(SCHEMA, 0))
    unsigned = ReferenceRecipe("edge", 20, CIRCLE)
    references = {
        "signed": NamedReference("signed rim", signed),
        "unsigned": NamedReference("unsigned rim", unsigned),
    }
    source = Runtime(
        [
            Feature(40, "independent", nested),
            Feature(10, "sketch", parameters),
            Feature(20, "pad", "signed", [10, 10]),
            Feature(30, "fillet", {"radius_mm": 1}, references=references),
        ],
        ordered=True,
    )
    source_calls = []
    source.rebuild(evaluators(source_calls))
    assert source_calls == [10, 20, 30, 40]
    old = source.current_result(30)

    source_calls.clear()
    source.set_parameters(20, "unsigned")
    source.set_parameters(30, {"radius_mm": 2})
    source.set_suppressed(40, True)
    source.set_rollback_marker(20)
    snapshot = source.revision, source.dirty, source.rollback_marker
    record = source.save()
    assert source_calls == []
    assert (source.revision, source.dirty, source.rollback_marker) == snapshot
    assert source.current_result(30).output is old.output
    assert source.current_result(30).record == old.record

    exported = json.loads(record)
    assert set(exported) == {"version", "features", "suppressed", "rollback_marker"}
    assert exported["version"] == 1
    assert exported["suppressed"] == [40] and exported["rollback_marker"] == 20
    features = exported["features"]
    assert [feature["id"] for feature in features] == [40, 10, 20, 30]
    assert features[2]["dependencies"] == [10, 10]
    assert features[2]["parameters"] == "unsigned"
    assert features[3]["parameters"] == {"radius_mm": 2}
    assert features[3]["references"]["signed"]["recipe"]["signature"] == {
        "schema": SCHEMA,
        "value": 0,
    }
    assert "signature" not in features[3]["references"]["unsigned"]["recipe"]

    fresh = Runtime.load(record)
    assert fresh.save() == record
    assert fresh.authored_order == [40, 10, 20, 30]
    assert fresh.revision == 0 and fresh.dirty == [10, 20, 30, 40]
    assert fresh.rollback_marker == 20 and fresh.is_suppressed(40)
    for id in fresh.authored_order:
        assert fresh.current_result(id) is None and fresh.stale_result(id) is None
        assert fresh.feature(id) == source.feature(id)
    values = fresh.feature(10).parameters[1]["values"]
    assert [value.hex() for value in values[2:]] == [
        value.hex() for value in parameters[1]["values"][2:]
    ]

    fresh_calls = []
    adapters = evaluators(fresh_calls)
    report = fresh.rebuild(adapters)
    assert report.order == fresh_calls == [10, 20]
    assert report.statuses[30] == FeatureStatus.BeyondRollback(None)
    assert report.statuses[40] == FeatureStatus.Suppressed(None)
    assert fresh.current_result(20).output is not source.current_result(20).output
    fresh.set_rollback_marker(None)
    fresh.set_suppressed(40, False)
    fresh_calls.clear()
    report = fresh.rebuild(adapters)
    assert report.order == fresh_calls == [30, 40]
    assert fresh.current_result(30).output == {"signed": 81, "unsigned": 81}


def test_records_replay_load_rejects_invalid_json_versions_and_graphs():
    wire = json.loads(
        Runtime([Feature(10, "a", None), Feature(20, "b", None, [10])]).save()
    )

    for invalid in (
        "{",
        "null",
        json.dumps({**wire, "version": "1"}),
        json.dumps({**wire, "version": -1}),
        json.dumps({**wire, "version": 2**32}),
        json.dumps({**wire, "features": [{"id": 10}]}),
        json.dumps({**wire, "features": [{**wire["features"][0], "id": -1}]}),
        json.dumps({**wire, "rollback_marker": 2**64}),
    ):
        with pytest.raises(GraphRecordError) as raised:
            Runtime.load(invalid)
        assert raised.value.args[0] == "invalid_json" and raised.value.args[1]

    with pytest.raises(GraphRecordError) as raised:
        Runtime.load(json.dumps({**wire, "version": 2, "suppressed": [99]}))
    assert raised.value.args == ("unsupported_version", 2)
    with pytest.raises(GraphError) as raised:
        Runtime.load(json.dumps({**wire, "suppressed": [99]}))
    assert raised.value.args == ("unknown_change", 99)
    with pytest.raises(GraphError) as raised:
        Runtime.load(json.dumps({**wire, "rollback_marker": 99}))
    assert raised.value.args == ("unknown_change", 99)
    with pytest.raises(EditError) as raised:
        Runtime.load(json.dumps({**wire, "features": wire["features"][::-1]}))
    assert raised.value.args == ("order_violation", 20, 10)
    wire["features"][0]["dependencies"] = [20]
    with pytest.raises(GraphError) as raised:
        Runtime.load(json.dumps({**wire, "rollback_marker": 10}))
    assert raised.value.args == ("cycle", [10, 20])


def test_records_installed_wheel_includes_stubs():
    package = files("estema")
    stub = package.joinpath("__init__.pyi")
    assert stub.is_file()
    assert package.joinpath("py.typed").is_file()
    declared = {
        node.name for node in ast.parse(stub.read_text()).body if hasattr(node, "name")
    }
    assert set(estema.__all__) <= declared
    wheel_metadata = distribution("estema").read_text("WHEEL")
    assert any(
        line.startswith("Tag: cp310-abi3-") for line in wheel_metadata.splitlines()
    )
