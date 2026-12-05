import gc
import json
import weakref
from collections import UserDict
from dataclasses import dataclass
from pathlib import Path

import pytest

from estema import (
    BlockReason,
    EditError,
    EvaluationFailed,
    EvaluationInterrupted,
    EvaluationSuccess,
    Feature,
    FeatureFailure,
    FeatureStatus,
    Generated,
    GraphError,
    NamedReference,
    ProvenanceIssue,
    RebuildError,
    ReferenceOutcome,
    ReferenceProblem,
    ReferenceRecipe,
    ResultScope,
    RoleRef,
    Runtime,
    Signature,
    capture_reference,
    regeneration_order,
)


FEATURES = [10, 20, 30, 40]
RIM_SIGNATURE_SCHEMA = "pad.rim.centroid_x_um.v1"
REPLAY = json.loads(
    (Path(__file__).parent.parent / "fixtures" / "first_referenced_fillet.json").read_text(
        encoding="utf-8"
    )
)

# Ordered origin rows model the consumer's history, including duplicate outputs
# and a face among split edges. They are independent of the expectation table.
SKETCH_ROLES = {
    10: {"circle": 7},
    12: {"circle": 9, "other": 11},
    14: {"circle": 13, "other": 15, "lookalike": 17},
}
SPLIT_ORIGINS = [(9, [82, 82, 86]), (11, [92]), (9, [83, 82])]
PAD_HISTORY = {
    (10, 6): ([(7, [70])], {70: 0}),
    (10, 8): ([(7, [81])], {}),
    (12, 8): ([(9, [91]), (11, [92])], {91: -200}),
    (12, 9): ([(11, [92])], {92: 0}),
    (12, 10): (SPLIT_ORIGINS, {82: 0, 83: 0}),
    (12, 11): (SPLIT_ORIGINS, {82: -600, 83: 0}),
    (14, 8): ([(13, [84, 84]), (15, [84]), (17, [85])], {85: -200}),
}
# The coarse history lists each output and its plausible origins in order.
WEAK_PAD_HISTORY = [(83, [11, 9]), (86, [9]), (82, [9]), (83, [9]), (92, [11])]


def graph(diameter=10, height=8, references=None):
    if references is None:
        references = {
            "rim": NamedReference(
                "fillet rim",
                ReferenceRecipe(
                    "edge", 20, RoleRef(10, "circle"), Signature(RIM_SIGNATURE_SCHEMA, 0)
                ),
            )
        }
    return [
        Feature(10, "sketch", {"diameter_mm": diameter}),
        Feature(20, "pad", {"height_mm": height}, [10]),
        Feature(
            30,
            "fillet",
            {"radius_mm": 1},
            references=references,
        ),
        Feature(40, "independent", {"size_mm": 5}),
    ]


@dataclass
class Output:
    parameters: dict
    rim: int | None = None
    other_rim: int | None = None


class Mock:
    def __init__(self):
        self.calls = []
        self.outputs = {}
        self.pad_override = None

    def evaluators(self):
        return {
            "sketch": self.sketch,
            "pad": self.pad,
            "fillet": self.fillet,
            "independent": self.independent,
        }

    def take_calls(self):
        calls, self.calls = self.calls, []
        return calls

    def output(self, feature, parameters, **rims):
        output = Output(parameters, **rims)
        self.outputs[feature] = output
        return output

    def sketch(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        assert not inputs and not upstream
        roles = SKETCH_ROLES[parameters["diameter_mm"]]
        return EvaluationSuccess(
            self.output(feature, parameters),
            inventory={entity: "sketch_entity" for entity in roles.values()},
            roles=roles,
        )

    def pad(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        assert not inputs and list(upstream) == [10]
        if self.pad_override is not None:
            override, self.pad_override = self.pad_override, None
            return override()
        sketch = upstream[10]
        assert sketch.output is self.outputs[10]
        diameter = sketch.output.parameters["diameter_mm"]
        height = parameters["height_mm"]
        if (diameter, height) == (12, 12):
            origins = [
                (origin, [output])
                for output, plausible_origins in WEAK_PAD_HISTORY
                for origin in plausible_origins
            ]
            signatures = {83: 0, 82: 0, 92: 0}
        else:
            origins, signatures = PAD_HISTORY[diameter, height]
        return EvaluationSuccess(
            self.output(feature, {**sketch.output.parameters, **parameters}),
            inventory={
                entity: "face" if entity == 86 else "edge"
                for _, outputs in origins
                for entity in outputs
            },
            generated=[
                Generated(sketch.record.scope.entity(origin), outputs)
                for origin, outputs in origins
            ],
            signatures={
                entity: Signature(RIM_SIGNATURE_SCHEMA, value)
                for entity, value in signatures.items()
            },
        )

    def fillet(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        assert "rim" in inputs and list(upstream) == [10, 20]
        pad = upstream[20]
        assert pad.output is self.outputs[20]
        for rim in inputs.values():
            assert rim.result == pad.record.scope and pad.record.inventory[rim.entity] == "edge"
        rims = {name: rim.entity for name, rim in inputs.items()}
        return EvaluationSuccess(self.output(feature, parameters, **rims))

    def independent(self, feature, parameters, inputs, upstream):
        self.calls.append(feature)
        assert not inputs and not upstream
        return EvaluationSuccess(self.output(feature, parameters))


def assert_calls(mock, report, expected):
    assert mock.take_calls() == expected
    assert report.order == expected


def assert_current_snapshot(runtime, snapshot):
    for id, result in snapshot.items():
        current = runtime.current_result(id)
        assert runtime.stale_result(id) is None
        assert current.record == result.record
        assert current.output is result.output


def retained_records(runtime):
    return {feature: runtime.current_result(feature).record for feature in (10, 20)}


def replay_state(runtime):
    return runtime.revision, runtime.dirty, runtime.rollback_marker


def assert_replay_report(runtime, report, variant, stale_fillet=None):
    expected = variant["outcome"]
    records = retained_records(runtime)
    sketch, pad = records[10], records[20]
    if variant["name"] == "weak_provenance":
        assert sketch.roles == {"circle": 9, "other": 11}
        assert pad.inventory == {83: "edge", 86: "face", 82: "edge", 92: "edge"}
        assert pad.generated == [
            Generated(sketch.scope.entity(11), [83]),
            Generated(sketch.scope.entity(9), [83]),
            Generated(sketch.scope.entity(9), [86]),
            Generated(sketch.scope.entity(9), [82]),
            Generated(sketch.scope.entity(9), [83]),
            Generated(sketch.scope.entity(11), [92]),
        ]
        assert pad.signatures == {
            entity: Signature(RIM_SIGNATURE_SCHEMA, 0) for entity in (83, 82, 92)
        }
    if expected["kind"] == "resolved":
        outcome = ReferenceOutcome.Resolved(pad.scope.entity(expected["entity"]))
    elif expected["kind"] == "ambiguous":
        outcome = ReferenceOutcome.Ambiguous(expected["at"])
    else:
        assert expected["kind"] == "lost"
        outcome = ReferenceOutcome.Lost(
            expected["at"], sketch.scope.entity(expected["last_matched"])
        )

    sources = {"rim": ("fillet rim", "circle")}
    if variant["name"] == "merged":
        sources["other_rim"] = ("fillet other rim", "other")
    assert set(report.references) == {30}
    assert set(report.references[30]) == sources.keys()
    for name, (reference, role) in sources.items():
        claim = report.references[30][name]
        assert claim.reference == reference
        assert claim.producer == pad.scope
        assert claim.source == RoleRef(10, role)
        assert claim.candidates == variant["candidates"]
        assert claim.outcome == outcome

    assert list(report.statuses) == FEATURES
    outputs = {}
    for feature in FEATURES:
        result = runtime.current_result(feature)
        if feature == 30 and expected["kind"] != "resolved":
            stale = runtime.stale_result(feature)
            if stale_fillet is None:
                assert stale is None
            else:
                assert stale.record == stale_fillet.record
                assert stale.output is stale_fillet.output
            stale_revision = None if stale is None else stale.record.scope.revision
            assert report.statuses[feature] == FeatureStatus.Blocked(
                stale_revision, BlockReason.UnresolvedReference("rim")
            )
            assert result is None
        else:
            scope = result.record.scope
            assert scope.producer == feature
            assert report.statuses[feature] == FeatureStatus.Current(scope.revision)
            outputs[feature] = result.output
    if 30 in outputs:
        rims = dict.fromkeys(sources, expected["entity"])
        assert outputs[30] == Output({"radius_mm": 1}, **rims)
    return outputs


def replay_comment(runtime, recipe):
    claim = runtime.resolve("widen pad comment", recipe)
    if isinstance(claim.outcome, ReferenceOutcome.Resolved):
        assert claim.source == RoleRef(10, "circle")
        feature = claim.source.feature
        diameter = runtime.feature(feature).parameters["diameter_mm"]
        runtime.set_parameters(feature, {"diameter_mm": diameter + 2})
    return claim


def replay_historical_pick(mock, adapters):
    sketch, pad, fillet, independent = graph(height=6)
    runtime = Runtime([independent, fillet, sketch, pad])
    assert runtime.authored_order == FEATURES
    assert_calls(mock, runtime.rebuild(adapters), FEATURES)
    retained = retained_records(runtime)
    pick = retained[20].scope.entity(REPLAY["historical_pick"])

    runtime.set_parameters(20, {"height_mm": 8})
    report = runtime.rebuild(adapters)
    assert_calls(mock, report, [20, 30])

    state = replay_state(runtime)
    recipe = capture_reference(pick, retained)
    saved = runtime.resolve("widen pad comment", recipe)
    head_scope = runtime.current_result(20).record.scope
    assert saved.reference == "widen pad comment"
    assert saved.source == RoleRef(10, "circle")
    assert saved.producer == head_scope
    assert saved.candidates == [81]
    assert saved.outcome == ReferenceOutcome.Resolved(head_scope.entity(81))
    assert recipe == runtime.feature(30).references["rim"].recipe
    assert replay_state(runtime) == state and mock.take_calls() == []
    return runtime, report, recipe, saved


def prepare_merge(mock, adapters):
    producers = Runtime(graph(diameter=12)[:2])
    assert_calls(mock, producers.rebuild(adapters), [10, 20])
    retained = retained_records(producers)
    references = {}
    for key, reference, role, entity in [
        ("rim", "fillet rim", "circle", 91),
        ("other_rim", "fillet other rim", "other", 92),
    ]:
        recipe = capture_reference(retained[20].scope.entity(entity), retained)
        assert recipe.source == RoleRef(10, role)
        references[key] = NamedReference(reference, recipe)
    assert mock.take_calls() == []
    sketch, pad, fillet, independent = graph(diameter=12, references=references)
    runtime = Runtime([independent, sketch, pad, fillet], ordered=True)
    assert runtime.authored_order == [40, 10, 20, 30]
    assert_calls(mock, runtime.rebuild(adapters), FEATURES)
    assert runtime.current_result(30).output == Output({"radius_mm": 1}, 91, 92)
    return runtime


@pytest.mark.parametrize("variant", REPLAY["variants"], ids=lambda row: row["name"])
def test_runtime_replay_sweep(variant):
    name = variant["name"]
    mock = Mock()
    adapters = mock.evaluators()
    stale_fillet = None

    if name == "merged":
        runtime = prepare_merge(mock, adapters)
        independent_output = runtime.current_result(40).output
        runtime.set_parameters(10, {"diameter_mm": variant["diameter_mm"]})
        report = runtime.rebuild(adapters)
    else:
        runtime, report, recipe, saved = replay_historical_pick(mock, adapters)
        independent_output = runtime.current_result(40).output
        if name != "head":
            assert replay_comment(runtime, recipe) == saved
            assert runtime.feature(10).parameters == {"diameter_mm": 12}
            assert mock.take_calls() == []
            report = runtime.rebuild(adapters)
            if variant["height_mm"] != 8:
                assert_calls(mock, report, [10, 20, 30])
                cached = {feature: runtime.current_result(feature) for feature in (10, 40)}
                stale_fillet = runtime.current_result(30)
                assert stale_fillet.output.rim == 91
                runtime.set_parameters(20, {"height_mm": variant["height_mm"]})
                report = runtime.rebuild(adapters)
                assert report.dirty == [20, 30]
                assert_current_snapshot(runtime, cached)

    assert runtime.feature(10).parameters == {"diameter_mm": variant["diameter_mm"]}
    assert runtime.feature(20).parameters == {"height_mm": variant["height_mm"]}
    if name == "head":
        assert report.order == variant["incremental_calls"]
    else:
        assert_calls(mock, report, variant["incremental_calls"])
    assert runtime.current_result(40).output is independent_output
    incremental = assert_replay_report(runtime, report, variant, stale_fillet)

    if variant["outcome"]["kind"] != "resolved":
        state = replay_state(runtime)
        before = runtime.save()
        comment = replay_comment(runtime, recipe)
        claim = report.references[30]["rim"]
        assert comment.reference == "widen pad comment"
        assert (comment.producer, comment.source) == (claim.producer, claim.source)
        assert (comment.candidates, comment.outcome) == (claim.candidates, claim.outcome)
        assert replay_state(runtime) == state and runtime.save() == before
        assert mock.take_calls() == []
    if name == "lost":
        pad = runtime.current_result(20).record
        assert pad.inventory[92] == recipe.expected_kind
        assert pad.signatures[92] == recipe.signature

    record = runtime.save()
    fresh = Runtime.load(record)
    assert fresh.save() == record and fresh.authored_order == runtime.authored_order
    assert fresh.revision == 0 and fresh.dirty == FEATURES
    for feature in FEATURES:
        assert fresh.current_result(feature) is None
        assert fresh.stale_result(feature) is None
    fresh_mock = Mock()
    reloaded = fresh.rebuild(fresh_mock.evaluators())
    assert reloaded.dirty == FEATURES
    assert_calls(fresh_mock, reloaded, variant["fresh_calls"])
    outputs = assert_replay_report(fresh, reloaded, variant)
    assert outputs == incremental
    for feature, output in outputs.items():
        assert output is not incremental[feature]
        assert fresh.current_result(feature).record.scope == ResultScope(feature, 1)


@pytest.fixture
def built():
    runtime, mock = Runtime(graph()), Mock()
    assert_calls(mock, runtime.rebuild(mock.evaluators()), FEATURES)
    return runtime, mock


def test_runtime_replay_dispatch_and_cache():
    sketch, pad, fillet, independent = graph()
    runtime = Runtime([independent, fillet, sketch, pad])
    assert runtime.authored_order == FEATURES
    assert runtime.revision == 0 and runtime.dirty == FEATURES
    mock = Mock()
    report = runtime.rebuild(UserDict(mock.evaluators()))
    assert_calls(mock, report, FEATURES)
    assert report.dirty == FEATURES and runtime.dirty == []
    assert runtime.revision == 1
    assert report.statuses == {id: FeatureStatus.Current(1) for id in FEATURES}

    pad_result = runtime.current_result(20)
    claim = report.references[30]["rim"]
    assert claim.reference == "fillet rim"
    assert claim.producer == pad_result.record.scope == ResultScope(20, 1)
    assert claim.source == RoleRef(10, "circle")
    assert claim.candidates == [81]
    assert isinstance(claim.outcome, ReferenceOutcome.Resolved)
    assert claim.outcome.entity == claim.producer.entity(81)
    assert pad_result.record.generated == [Generated(ResultScope(10, 1).entity(7), [81])]

    independent_output = mock.outputs[40]
    runtime.set_parameters(10, {"diameter_mm": 12})
    assert runtime.dirty == [10]
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [10, 20, 30])
    assert runtime.current_result(30).output.rim == 91
    assert runtime.current_result(40).record.scope.revision == 1
    assert runtime.current_result(40).output is independent_output

    runtime.set_parameters(30, {"radius_mm": 2})
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [30])
    current_fillet = runtime.current_result(30).output
    assert current_fillet.parameters == {"radius_mm": 2}
    assert current_fillet.rim == 91

    runtime.set_parameters(30, {"radius_mm": 2})
    revision = runtime.revision
    assert_calls(mock, runtime.rebuild({}), [])
    assert runtime.revision == revision
    assert runtime.current_result(30).output is current_fillet


def test_runtime_replay_failed_pad_keeps_independent_progress_and_retries(built):
    runtime, mock = built
    old_pad, old_fillet = runtime.current_result(20), runtime.current_result(30)
    runtime.set_parameters(20, {"height_mm": 6})
    runtime.set_parameters(40, {"size_mm": 7})
    mock.pad_override = lambda: EvaluationFailed("pad_rejected", "pad did not converge")

    report = runtime.rebuild(mock.evaluators())
    assert_calls(mock, report, [20, 40])
    assert report.dirty == [20, 30, 40]
    assert runtime.dirty == [20, 30]
    failed = report.statuses[20]
    assert isinstance(failed, FeatureStatus.Failed)
    assert failed.stale_revision == old_pad.record.scope.revision
    assert isinstance(failed.failure, FeatureFailure.Evaluation)
    assert failed.failure.error == EvaluationFailed("pad_rejected", "pad did not converge")
    blocked = report.statuses[30]
    assert isinstance(blocked, FeatureStatus.Blocked)
    assert blocked.stale_revision == old_fillet.record.scope.revision
    assert isinstance(blocked.reason, BlockReason.Upstream)
    assert blocked.reason.features == [20]
    for id, old in [(20, old_pad), (30, old_fillet)]:
        assert runtime.current_result(id) is None
        assert runtime.stale_result(id).output is old.output
        assert runtime.stale_result(id).record == old.record
    assert report.statuses[40] == FeatureStatus.Current(2)
    assert runtime.current_result(40).output.parameters == {"size_mm": 7}

    assert_calls(mock, runtime.rebuild(mock.evaluators()), [20, 30])
    assert runtime.dirty == [] and runtime.stale_result(20) is None
    assert runtime.current_result(20).record.signatures == {70: Signature(RIM_SIGNATURE_SCHEMA, 0)}
    assert runtime.current_result(30).output.rim == 70


@pytest.mark.parametrize(
    "exit_mode",
    ["interrupt", "exception", "bad_return", "conversion_exception", "reentrant"],
)
def test_runtime_replay_incomplete_run_preserves_snapshot_and_retries(built, exit_mode):
    runtime, mock = built
    snapshot = {id: runtime.current_result(id) for id in FEATURES}
    runtime.set_parameters(10, {"diameter_mm": 12})
    callback_error = LookupError("original evaluator exception")

    class InvalidEntity:
        def __index__(self):
            raise callback_error

    def abort():
        assert mock.outputs[10] is not snapshot[10].output
        if exit_mode == "interrupt":
            return EvaluationInterrupted()
        if exit_mode == "exception":
            raise callback_error
        if exit_mode == "bad_return":
            return {"output": object()}
        if exit_mode == "conversion_exception":
            return EvaluationSuccess(None, inventory={InvalidEntity(): "edge"})
        runtime.set_parameters(40, {"size_mm": 50})

    mock.pad_override = abort
    expected = {
        "interrupt": RebuildError,
        "exception": LookupError,
        "bad_return": TypeError,
        "conversion_exception": LookupError,
        "reentrant": RuntimeError,
    }[exit_mode]
    with pytest.raises(expected) as raised:
        runtime.rebuild(mock.evaluators())
    if exit_mode == "interrupt":
        assert raised.value.args == ("interrupted", 20)
    if exit_mode == "exception":
        assert raised.value is callback_error
        assert raised.traceback[-1].name == "abort"
    if exit_mode == "conversion_exception":
        assert raised.value is callback_error
        assert raised.traceback[-1].name == "__index__"
    if exit_mode == "reentrant":
        assert "borrow" in str(raised.value)
    assert mock.take_calls() == [10, 20]
    assert runtime.revision == 1 and runtime.dirty == [10]
    assert runtime.rollback_marker is None
    assert runtime.feature(10).parameters == {"diameter_mm": 12}
    assert runtime.feature(40).parameters == {"size_mm": 5}
    assert_current_snapshot(runtime, snapshot)

    assert_calls(mock, runtime.rebuild(mock.evaluators()), [10, 20, 30])
    assert runtime.revision == 2 and runtime.dirty == []
    assert runtime.current_result(30).output.rim == 91
    assert runtime.current_result(40).output is snapshot[40].output


def test_runtime_reports_invalid_provenance_and_missing_evaluators(built):
    runtime, mock = built
    runtime.set_parameters(20, {"height_mm": 6})
    runtime.set_parameters(40, {"size_mm": 7})
    mock.pad_override = lambda: EvaluationSuccess(None, inventory={70: "edge"})
    evaluators = mock.evaluators()
    del evaluators["independent"]

    report = runtime.rebuild(evaluators)
    assert_calls(mock, report, [20])
    invalid = report.statuses[20].failure
    assert isinstance(invalid, FeatureFailure.InvalidResult)
    assert isinstance(invalid.error, ReferenceProblem.InconsistentProvenance)
    assert invalid.error.result == ResultScope(20, 2)
    assert invalid.error.issue == ProvenanceIssue.EntityWithoutOrigin(70)
    assert report.statuses[40].failure == FeatureFailure.MissingEvaluator("independent")
    assert report.statuses[30].reason == BlockReason.Upstream([20])


def test_runtime_replay_authored_activation_and_atomic_edits():
    sketch, pad, fillet, independent = graph()
    with pytest.raises(EditError) as raised:
        Runtime([independent, sketch, fillet, pad], ordered=True)
    assert raised.value.args == ("order_violation", 30, 20)
    runtime = Runtime([independent, sketch, pad, fillet], ordered=True)
    assert runtime.authored_order == [40, 10, 20, 30]

    mock = Mock()
    assert_calls(mock, runtime.rebuild(mock.evaluators()), FEATURES)
    previous = {id: runtime.current_result(id) for id in FEATURES}
    runtime.set_suppressed(20, True)
    assert runtime.is_suppressed(20)
    assert_current_snapshot(runtime, previous)
    report = runtime.rebuild(mock.evaluators())
    assert_calls(mock, report, [])
    assert report.statuses[20] == FeatureStatus.Suppressed(1)
    assert report.statuses[30] == FeatureStatus.Blocked(1, BlockReason.Upstream([20]))
    assert runtime.stale_result(20).output is previous[20].output

    runtime.set_suppressed(20, False)
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [20, 30])
    runtime.set_rollback_marker(10)
    assert runtime.rollback_marker == 10 and runtime.current_result(20) is not None
    report = runtime.rebuild(mock.evaluators())
    assert_calls(mock, report, [])
    assert report.statuses[20] == FeatureStatus.BeyondRollback(3)
    assert report.statuses[30] == FeatureStatus.BeyondRollback(3)

    runtime.set_parameters(40, {"size_mm": 7})
    with pytest.raises(GraphError) as raised:
        runtime.set_dependencies(10, [20])
    assert raised.value.args == ("cycle", [10, 20, 30])
    with pytest.raises(GraphError) as raised:
        runtime.set_dependencies(20, [10, 30])
    assert raised.value.args == ("cycle", [20, 30])
    with pytest.raises(EditError) as raised:
        runtime.set_dependencies(40, [10])
    assert raised.value.args == ("order_violation", 40, 10)
    assert runtime.feature(10).dependencies == runtime.feature(40).dependencies == []
    assert runtime.feature(20).dependencies == [10]
    assert runtime.revision == 4 and runtime.dirty == [40]
    assert runtime.rollback_marker == 10
    assert runtime.current_result(40).output is previous[40].output
    assert runtime.stale_result(20).record.scope == ResultScope(20, 3)

    # Repeating submitted edges preserves authored data without another dispatch.
    runtime.set_dependencies(20, [10, 10])
    assert runtime.feature(20).dependencies == [10, 10]
    assert runtime.dirty == [40]
    runtime.set_rollback_marker(20)
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [20, 40])
    assert runtime.current_result(30) is None
    runtime.set_rollback_marker(None)
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [30])
    assert runtime.current_result(30).output.rim == 81


def test_runtime_dependency_replacement_updates_upstream(built):
    runtime, mock = built
    sketch = runtime.current_result(10).output

    def read_sketch(feature, parameters, inputs, upstream):
        mock.calls.append(feature)
        assert not inputs and list(upstream) == [10]
        assert upstream[10].output is sketch
        return EvaluationSuccess(upstream[10].output)

    runtime.set_dependencies(40, [10])
    assert runtime.dirty == [40]
    assert_calls(mock, runtime.rebuild({"independent": read_sketch}), [40])
    assert runtime.current_result(40).output is sketch
    with pytest.raises(GraphError) as raised:
        runtime.set_dependencies(40, [50])
    assert raised.value.args == ("unknown_dependency", 40, 50)
    assert runtime.feature(40).dependencies == [10]
    assert runtime.dirty == []

    runtime.set_dependencies(40, [])
    assert_calls(mock, runtime.rebuild(mock.evaluators()), [40])
    assert runtime.current_result(40).output is not sketch


def test_runtime_parameters_are_json_values_and_copied():
    parameters = {"p": [None, False, 2**64 - 1, -(2**63), 2.5, "ok"]}
    runtime = Runtime([Feature(10, "test", parameters)])
    original = {"p": parameters["p"].copy()}
    parameters["p"].append("caller edit")
    readback = runtime.feature(10).parameters
    assert readback == original
    assert readback["p"][1] is False
    readback["p"].append("readback edit")

    def callback(id, authored, inputs, upstream):
        assert authored == original
        authored["p"].append("callback edit")
        return EvaluationSuccess(None)

    runtime.rebuild({"test": callback})
    assert runtime.feature(10).parameters == original
    cyclic = []
    cyclic.append(cyclic)
    for value, error in [
        (cyclic, ValueError),
        (float("nan"), ValueError),
        (float("inf"), ValueError),
        (2**64, OverflowError),
        (-(2**63) - 1, OverflowError),
        ({1: "not a string key"}, TypeError),
        (object(), TypeError),
    ]:
        with pytest.raises(error):
            runtime.set_parameters(10, value)
    assert runtime.dirty == [] and runtime.feature(10).parameters == original


def test_runtime_parameter_signed_zero_edit_rebuilds_and_persists():
    runtime = Runtime([Feature(10, "test", {"values": [0.0]})])

    def callback(id, authored, inputs, upstream):
        return EvaluationSuccess(authored["values"][0].hex())

    evaluators = {"test": callback}
    assert runtime.rebuild(evaluators).order == [10]
    assert runtime.current_result(10).output == 0.0.hex()

    runtime.set_parameters(10, {"values": [-0.0]})
    assert runtime.dirty == [10]
    assert runtime.current_result(10).output == 0.0.hex()
    assert runtime.rebuild(evaluators).order == [10]
    assert runtime.current_result(10).output == (-0.0).hex()

    runtime.set_parameters(10, {"values": [-0.0]})
    assert runtime.rebuild(evaluators).order == []
    fresh = Runtime.load(runtime.save())
    assert fresh.rebuild(evaluators).order == [10]
    assert fresh.current_result(10).output == (-0.0).hex()


@pytest.mark.parametrize("invalid", [-1, 2**64])
def test_runtime_replay_rejects_ids_outside_u64(built, invalid):
    runtime, _ = built
    for use_id in [
        lambda: Feature(invalid, "x", None),
        lambda: Feature(10, "x", None, [invalid]),
        lambda: runtime.feature(invalid),
        lambda: runtime.current_result(invalid),
        lambda: runtime.stale_result(invalid),
        lambda: runtime.set_parameters(invalid, None),
        lambda: runtime.set_dependencies(10, [invalid]),
        lambda: runtime.set_suppressed(invalid, True),
        lambda: runtime.set_rollback_marker(invalid),
        lambda: ResultScope(invalid, 1),
        lambda: ResultScope(10, invalid),
        lambda: ResultScope(10, 1).entity(invalid),
        lambda: ReferenceRecipe("edge", invalid, RoleRef(10, "circle")),
        lambda: EvaluationSuccess(None, inventory={invalid: "edge"}),
        lambda: regeneration_order([(invalid, [])], []),
    ]:
        with pytest.raises(OverflowError):
            use_id()
    assert runtime.revision == 1 and runtime.dirty == []
    with pytest.raises(GraphError) as raised:
        runtime.set_rollback_marker(99)
    assert raised.value.args == ("unknown_change", 99)


def test_runtime_accepts_maximum_u64_ids():
    id = 2**64 - 1
    runtime = Runtime([Feature(id, "test", None)])

    def callback(feature, parameters, inputs, upstream):
        assert feature == id
        inventory = {}

        class IndexedEntity:
            def __index__(self):
                inventory[0] = "entity added during conversion"
                return id

        inventory[IndexedEntity()] = "edge"
        result = EvaluationSuccess(None, inventory=inventory, roles={"edge": id})
        assert len(inventory) == 2
        return result

    assert runtime.rebuild({"test": callback}).order == [id]
    record = runtime.current_result(id).record
    assert record.scope == ResultScope(id, 1)
    assert record.scope.entity(id).entity == id
    assert record.inventory == {id: "edge"}


def test_runtime_releases_replaced_outputs_and_collects_cycles():
    runtime = Runtime([Feature(10, "test", None)])
    output = Output({})
    ref = weakref.ref(output)
    runtime.rebuild({"test": lambda *_: EvaluationSuccess(output)})
    retained = runtime.current_result(10)
    del output

    runtime.set_parameters(10, 1)
    runtime.rebuild({"test": lambda *_: EvaluationSuccess(None)})
    assert ref() is retained.output
    del retained
    assert ref() is None

    # Both the runtime and a pulled result can participate in real Python cycles.
    output = Output({"runtime": runtime})
    ref = weakref.ref(output)
    runtime.set_parameters(10, 2)
    runtime.rebuild({"test": lambda *_: EvaluationSuccess(output)})
    output.parameters["cached"] = runtime.current_result(10)
    del output, runtime
    gc.collect()
    assert ref() is None
