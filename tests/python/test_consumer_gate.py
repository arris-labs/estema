import gc
import json
import weakref
from copy import deepcopy
from pathlib import Path

import pytest

from estema import (
    BlockReason,
    EditError,
    EvaluationInterrupted,
    EvaluationSuccess,
    Feature,
    FeatureStatus,
    Generated,
    GraphError,
    NamedReference,
    RebuildError,
    ReferenceOutcome,
    ReferenceRecipe,
    RoleRef,
    Runtime,
    capture_reference,
)


RECORDING = json.loads(
    (Path(__file__).parent.parent / "fixtures" / "consumer_gate.json").read_text(
        encoding="utf-8"
    )
)
PORTABLE = RECORDING["portable"]
PROJECTION = RECORDING["projection"]
SOURCE = PROJECTION["source_feature"]
PATTERN = PROJECTION["pattern_feature"]
CUT = PROJECTION["cut_feature"]
DATUM = PROJECTION["datum_feature"]
INDEPENDENT = PROJECTION["independent_feature"]
INSERTED = PROJECTION["inserted_feature"]
LINEAGE = PROJECTION["lineage"]
ROOT = LINEAGE["root_role"]
STRIDE = LINEAGE["entity_id_stride"]


def copy_role(copy):
    return f"{LINEAGE['instance_role_prefix']}{copy}"


def copy_range(count):
    return range(LINEAGE["first_pattern_copy"], count)


def recipe_from_row(row):
    return ReferenceRecipe(
        row["expected_kind"], row["producer"], RoleRef(**row["path"]["source"])
    )


def recipe_row(recipe):
    assert recipe.signature is None
    return {
        "expected_kind": recipe.expected_kind,
        "producer": recipe.producer,
        "path": {"relation": "generated_from_role", "source": role_row(recipe.source)},
    }


def role_row(role):
    return {"feature": role.feature, "role": role.role}


def feature_from_row(row):
    references = {
        name: NamedReference(ref["id"], recipe_from_row(ref["recipe"]))
        for name, ref in row["references"].items()
    }
    return Feature(
        row["id"], row["evaluator"], row["parameters"], row["dependencies"], references
    )


def floor_pick(records, copy):
    pattern, cut = records[PATTERN], records[CUT]
    origin = pattern.scope.entity(pattern.roles[copy_role(copy)])
    generated = next(row for row in cut.generated if row.origin == origin)
    return cut.scope.entity(generated.outputs[0])


def retained_records(runtime):
    return {
        feature: runtime.current_result(feature).record
        for feature in (SOURCE, PATTERN, CUT)
    }


class Mock:
    def __init__(self):
        self.calls = []

    def rebuild(self, runtime):
        base = (runtime.revision + 1) * STRIDE

        def source(feature, parameters, inputs, upstream):
            self.calls.append(feature)
            assert not inputs and not upstream
            return EvaluationSuccess(
                parameters["counterbore_diameter_um"], {base: "face"}, {ROOT: base}
            )

        def pattern(feature, parameters, inputs, upstream):
            self.calls.append(feature)
            assert not inputs and list(upstream) == [SOURCE]
            source_record = upstream[SOURCE].record
            origin = source_record.scope.entity(source_record.roles[ROOT])
            count = parameters["count"]
            roles = {copy_role(copy): base + copy for copy in copy_range(count)}
            return EvaluationSuccess(
                count,
                {entity: "face" for entity in roles.values()},
                roles,
                [Generated(origin, list(roles.values()))],
            )

        def cut(feature, parameters, inputs, upstream):
            self.calls.append(feature)
            assert not inputs and list(upstream) == [SOURCE, PATTERN]
            pattern_record = upstream[PATTERN].record
            copies = copy_range(upstream[PATTERN].output)
            generated = [
                Generated(
                    pattern_record.scope.entity(pattern_record.roles[copy_role(copy)]),
                    [base + copy],
                )
                for copy in copies
            ]
            return EvaluationSuccess(
                upstream[SOURCE].output,
                {base + copy: "face" for copy in copies},
                generated=generated,
            )

        def datum(feature, parameters, inputs, upstream):
            self.calls.append(feature)
            assert list(inputs) == ["plane"] and CUT in upstream
            cut_result = upstream[CUT]
            floor = inputs["plane"]
            assert floor.result == cut_result.record.scope
            assert cut_result.record.inventory[floor.entity] == "face"
            return EvaluationSuccess((floor, cut_result.output))

        def independent(feature, parameters, inputs, upstream):
            self.calls.append(feature)
            assert not inputs and not upstream
            return EvaluationSuccess(object())

        self.calls.clear()
        return runtime.rebuild(
            {
                "source": source,
                "pattern": pattern,
                "cut": cut,
                "datum": datum,
                "independent": independent,
            }
        )


def scope_row(scope):
    return {"producer": scope.producer, "revision": scope.revision}


def entity_row(entity):
    if entity is None:
        return None
    return {"result": scope_row(entity.result), "entity": entity.entity}


def reference_row(consumer, name, claim):
    outcome = claim.outcome
    if isinstance(outcome, ReferenceOutcome.Resolved):
        row = {"kind": "resolved", "entity": entity_row(outcome.entity)}
    else:
        assert isinstance(outcome, ReferenceOutcome.Lost)
        row = {
            "kind": "lost",
            "at": outcome.at,
            "last_matched": entity_row(outcome.last_matched),
        }
    return {
        "consumer": consumer,
        "name": name,
        "reference": claim.reference,
        "producer": scope_row(claim.producer),
        "source": role_row(claim.source),
        "candidates": claim.candidates,
        "outcome": row,
    }


def status_row(runtime, feature, status):
    current = runtime.current_result(feature)
    stale = runtime.stale_result(feature)
    if isinstance(status, FeatureStatus.Current):
        assert current.record.scope.revision == status.revision
        assert stale is None
        return {"kind": "current", "revision": status.revision}
    assert current is None
    assert (stale.record.scope.revision if stale else None) == status.stale_revision
    row = {"stale_revision": status.stale_revision}
    if isinstance(status, FeatureStatus.Suppressed):
        return {**row, "kind": "suppressed"}
    if isinstance(status, FeatureStatus.BeyondRollback):
        return {**row, "kind": "beyond_rollback"}
    assert isinstance(status, FeatureStatus.Blocked)
    reason = status.reason
    if isinstance(reason, BlockReason.Upstream):
        reason_row = {"kind": "upstream", "features": reason.features}
    else:
        assert isinstance(reason, BlockReason.UnresolvedReference)
        reason_row = {"kind": "unresolved_reference", "name": reason.name}
    return {**row, "kind": "blocked", "reason": reason_row}


def assert_report(runtime, report, pending_dirty, calls, expected):
    expected = deepcopy(expected)
    # The Rust fixture uses numeric caller reference IDs. Python uses strings.
    for claim in expected["claims"]:
        claim["reference"] = str(claim["reference"])
    assert report.order == calls
    assert {
        "revision": runtime.revision,
        "authored_order": runtime.authored_order,
        "rollback_marker": runtime.rollback_marker,
        "suppressed": sorted(
            feature
            for feature in runtime.authored_order
            if runtime.is_suppressed(feature)
        ),
        "pending_dirty_roots": pending_dirty,
        "dirty_roots": runtime.dirty,
        "affected": report.dirty,
        "calls": calls,
        "statuses": {
            str(feature): status_row(runtime, feature, status)
            for feature, status in report.statuses.items()
        },
        "claims": [
            reference_row(feature, name, claim)
            for feature, references in report.references.items()
            for name, claim in references.items()
        ],
    } == expected


def result_views(runtime):
    return {
        feature: (runtime.current_result(feature), runtime.stale_result(feature))
        for feature in (*runtime.authored_order, INSERTED)
    }


def assert_same_result(actual, expected):
    if expected is None:
        assert actual is None
    else:
        assert actual.record == expected.record
        assert actual.output is expected.output


def assert_snapshot(runtime, revision, views):
    assert runtime.revision == revision
    for feature, (current, stale) in views.items():
        assert_same_result(runtime.current_result(feature), current)
        assert_same_result(runtime.stale_result(feature), stale)


def check_fresh_reload(runtime, mock):
    record = runtime.save()
    fresh = Runtime.load(record)
    assert fresh.save() == record
    assert fresh.revision == 0
    assert fresh.dirty == sorted(fresh.authored_order)
    assert all(
        current is None and stale is None
        for current, stale in result_views(fresh).values()
    )
    report = mock.rebuild(fresh)
    assert report.order == report.dirty == mock.calls == sorted(fresh.authored_order)
    assert fresh.revision == 1 and not fresh.dirty
    assert fresh.save() == record
    assert sorted(report.statuses) == sorted(fresh.authored_order)
    for feature, status in report.statuses.items():
        assert isinstance(status, FeatureStatus.Current) and status.revision == 1
        rebuilt = fresh.current_result(feature)
        incremental = runtime.current_result(feature)
        assert rebuilt.record.scope.revision == 1
        assert fresh.stale_result(feature) is None
        assert normalize_provenance(rebuilt.record) == normalize_provenance(
            incremental.record
        )
        if feature in (SOURCE, PATTERN, CUT):
            assert rebuilt.output == incremental.output

    named = runtime.feature(DATUM).references["plane"]
    incremental = runtime.resolve(named.id, named.recipe)
    reloaded = report.references[DATUM]["plane"]
    assert reloaded.reference == incremental.reference == named.id
    assert reloaded.source == incremental.source == RoleRef(PATTERN, copy_role(1))
    assert reloaded.producer.producer == incremental.producer.producer == CUT
    assert [entity % STRIDE for entity in reloaded.candidates] == [
        entity % STRIDE for entity in incremental.candidates
    ]
    for rebuilt in (fresh, runtime):
        floor, diameter = rebuilt.current_result(DATUM).output
        assert floor == floor_pick(retained_records(rebuilt), 1)
        assert diameter == runtime.feature(SOURCE).parameters["counterbore_diameter_um"]
    assert reloaded.outcome.entity == fresh.current_result(DATUM).output[0]
    assert incremental.outcome.entity == runtime.current_result(DATUM).output[0]


def normalize_provenance(record):
    return (
        record.scope.producer,
        {entity % STRIDE: kind for entity, kind in record.inventory.items()},
        {role: entity % STRIDE for role, entity in record.roles.items()},
        [
            (
                row.origin.result.producer,
                row.origin.entity % STRIDE,
                [entity % STRIDE for entity in row.outputs],
            )
            for row in record.generated
        ],
        record.signatures,
    )


def apply_edit(runtime, graph, action):
    kind = action["kind"]
    feature = action.get("feature")
    rows = graph["features"]
    if kind == "set_parameter":
        row = next(row for row in rows if row["id"] == feature)
        params = {**row["parameters"], action["parameter"]: action["value"]}
        runtime.set_parameters(feature, params)
        row["parameters"] = params
    elif kind == "set_reference":
        records = retained_records(runtime)
        recipe = capture_reference(floor_pick(records, action["copy"]), records)
        if "producer" in action:
            recipe = ReferenceRecipe(
                recipe.expected_kind, action["producer"], recipe.source
            )
        name = action["input"]
        runtime.set_reference(id=feature, name=name, recipe=recipe)
        row = next(row for row in rows if row["id"] == feature)
        row["references"][name]["recipe"] = recipe_row(recipe)
    elif kind == "insert":
        row = deepcopy(PORTABLE["inserted_feature"])
        assert row["id"] == feature
        row["dependencies"] = action.get("dependencies", row["dependencies"])
        runtime.insert_feature(index=action["index"], feature=feature_from_row(row))
        rows.insert(action["index"], row)
    elif kind == "reorder":
        runtime.reorder_feature(id=feature, index=action["index"])
        previous = next(index for index, row in enumerate(rows) if row["id"] == feature)
        rows.insert(action["index"], rows.pop(previous))
    elif kind == "remove":
        runtime.remove_feature(id=feature)
        rows[:] = [row for row in rows if row["id"] != feature]
        graph["suppressed"] = [id for id in graph["suppressed"] if id != feature]
    elif kind == "set_suppressed":
        runtime.set_suppressed(feature, action["suppressed"])
        suppressed = set(graph["suppressed"])
        if action["suppressed"]:
            suppressed.add(feature)
        else:
            suppressed.discard(feature)
        graph["suppressed"] = sorted(suppressed)
    else:
        assert kind == "set_rollback"
        runtime.set_rollback_marker(action["marker"])
        graph["rollback_marker"] = action["marker"]


def check_rejected_edit(runtime, graph, edit):
    original = deepcopy(graph)
    setup = edit.get("setup")
    if setup:
        apply_edit(runtime, graph, setup)
    assert json.loads(runtime.save()) == graph
    before = runtime.save(), runtime.dirty, runtime.revision
    snapshot = result_views(runtime)
    error = edit["error"]
    kind = error["kind"]
    fields = {
        "duplicate_feature": (GraphError, ("feature",)),
        "unknown_dependency": (GraphError, ("feature", "dependency")),
        "order_violation": (EditError, ("feature", "dependency")),
        "position_out_of_bounds": (EditError, ("index", "len")),
        "rollback_marker": (EditError, ("feature",)),
    }
    exception, keys = fields[kind]
    with pytest.raises(exception) as raised:
        apply_edit(runtime, graph, edit["action"])
    assert raised.value.args == (kind, *(error[key] for key in keys))
    assert (runtime.save(), runtime.dirty, runtime.revision) == before
    assert_snapshot(runtime, before[2], snapshot)
    if setup:
        feature = setup["feature"]
        index = [row["id"] for row in original["features"]].index(feature)
        apply_edit(runtime, graph, dict(kind="reorder", feature=feature, index=index))
        assert graph == original == json.loads(runtime.save())
        assert runtime.dirty == before[1]


def replay_through(last_transition):
    rows = deepcopy(PORTABLE["features"])
    for row in rows:
        for reference in row["references"].values():
            reference["id"] = str(reference["id"])
    graph = {"version": 1, "features": rows, "suppressed": [], "rollback_marker": None}
    runtime = Runtime([feature_from_row(row) for row in rows], ordered=True)
    mock = Mock()
    rejected = 0
    source_rows = RECORDING["source"]["transitions"]
    for transition, source in zip(PORTABLE["transitions"], source_rows, strict=True):
        name = transition["name"]
        assert source["name"] == name
        snapshot = result_views(runtime)
        revision = runtime.revision
        action = transition["action"]
        kind = action["kind"]
        if kind == "build":
            pass
        elif kind == "browse":
            assert action["through"] == CUT
            retained = retained_records(runtime)
        elif kind == "pick":
            copy = action["copy"]
            assert source["client"]["copy"] == copy
            native_name = RECORDING["source"]["historical_floors"][str(copy)]
            assert source["client"]["name"] == native_name
            assert {"copy": copy, "name": native_name, "role": copy_role(copy)} in (
                source_rows[0]["evaluation"]["floors"]
            )
            pick = floor_pick(retained, copy)
            captured = capture_reference(pick, retained)
            recipe = recipe_from_row(json.loads(json.dumps(recipe_row(captured))))
            named = runtime.feature(DATUM).references["plane"]
            assert recipe == captured == named.recipe
            del retained
        elif kind == "request_shared_edit":
            confirmation = source["client"]
            assert action["feature"] == SOURCE
            assert confirmation["comment"] == action["comment"]
            assert confirmation["confirmation"] == action["confirmation"]
            assert confirmation["pick"] == native_name
            pending = {**action, "kind": "set_parameter"}
        elif kind == "approve_shared_edit":
            assert source["command"] == confirmation["proposed_command"]
            apply_edit(runtime, graph, pending)
        elif kind == "save_reload":
            check_fresh_reload(runtime, Mock())
        else:
            apply_edit(runtime, graph, action)

        assert json.loads(runtime.save()) == graph
        assert_snapshot(runtime, revision, snapshot)
        if name == "insert_unused":
            duplicate = next(
                edit
                for edit in PORTABLE["invalid_edits"]
                if edit["error"]["kind"] == "duplicate_feature"
            )
            check_rejected_edit(runtime, graph, duplicate)
        if name == "remove_unused":
            fresh = Runtime.load(runtime.save())
            assert fresh.save() == runtime.save()
            assert fresh.feature(INSERTED) is None

        pending_dirty = runtime.dirty
        report = mock.rebuild(runtime)
        assert_report(
            runtime, report, pending_dirty, mock.calls, transition["expected"]
        )
        assert json.loads(runtime.save()) == graph
        for feature, (current, stale) in snapshot.items():
            if runtime.feature(feature) is None:
                assert runtime.current_result(feature) is None
                assert runtime.stale_result(feature) is None
            elif feature not in mock.calls:
                result = (
                    runtime.current_result(feature) or runtime.stale_result(feature)
                )
                assert_same_result(result, current or stale)

        if kind == "approve_shared_edit" or name == "remove_copy_3":
            named = runtime.feature(DATUM).references["plane"]
            claim = runtime.resolve(named.id, recipe)
            assert claim == report.references[DATUM]["plane"]
            if kind == "approve_shared_edit":
                floor, diameter = runtime.current_result(DATUM).output
                assert diameter == pending["value"]
                assert floor == claim.outcome.entity
                assert floor.entity != pick.entity
                assert floor.result.revision != pick.result.revision
            else:
                loss = PROJECTION["projected_loss"]
                assert claim.reference == str(loss["reference"])
                assert pick.entity % STRIDE == loss["copy"]
                assert role_row(claim.source) == loss["missing_role"]
                assert claim.candidates == loss["candidates"]
                assert claim.outcome.at == loss["at"]
                assert entity_row(claim.outcome.last_matched) == loss["last_matched"]
                roles = runtime.current_result(PATTERN).record.roles
                assert claim.source.role not in roles

        if name in {
            "repair_to_copy_1",
            "restore_copy_3",
            "restore_cut",
            "restore_head",
        }:
            records = retained_records(runtime)
            floor = floor_pick(records, 1)
            named = runtime.feature(DATUM).references["plane"]
            assert named.recipe == capture_reference(floor, records)
            assert report.references[DATUM]["plane"].outcome.entity == floor
            assert runtime.current_result(DATUM).output == (
                floor,
                runtime.feature(SOURCE).parameters["counterbore_diameter_um"],
            )

        for edit in PORTABLE["invalid_edits"]:
            if edit["at"] == name:
                check_rejected_edit(runtime, graph, edit)
                rejected += 1
        unchanged = PORTABLE["additional_cases"]["unchanged_recipe"]
        if name == unchanged["after"]:
            apply_edit(runtime, graph, unchanged["action"])
            pending_dirty = runtime.dirty
            report = mock.rebuild(runtime)
            assert_report(
                runtime, report, pending_dirty, mock.calls, unchanged["expected"]
            )
            assert json.loads(runtime.save()) == graph
        if name == last_transition:
            break

    if last_transition == "remove_unused":
        assert rejected == len(PORTABLE["invalid_edits"])
    assert name == last_transition
    return runtime, graph


def test_consumer_gate_recording():
    replay_through("remove_unused")


def test_consumer_gate_interrupted_removal():
    case = PORTABLE["additional_cases"]["interrupted_removal"]
    runtime, graph = replay_through(case["after"])
    interrupted = case["interrupted"]
    views = result_views(runtime)
    removed_revision = views[INSERTED][0].record.scope.revision
    assert removed_revision == interrupted["committed_result_95"]
    for action in case["actions"]:
        apply_edit(runtime, graph, action)
    assert runtime.feature(INSERTED) is None
    assert_snapshot(runtime, interrupted["revision"], views)

    calls = []

    def interrupt(feature, *_):
        calls.append(feature)
        return EvaluationInterrupted()

    with pytest.raises(RebuildError) as raised:
        runtime.rebuild({"independent": interrupt})
    assert raised.value.args == ("interrupted", interrupted["feature"])
    assert calls == interrupted["calls"]
    assert runtime.dirty == interrupted["pending_dirty_roots"]
    assert json.loads(runtime.save()) == graph
    assert_snapshot(runtime, interrupted["revision"], views)

    mock = Mock()
    pending_dirty = runtime.dirty
    report = mock.rebuild(runtime)
    assert_report(runtime, report, pending_dirty, mock.calls, case["retry"])
    assert runtime.current_result(INSERTED) is None
    assert runtime.stale_result(INSERTED) is None
    assert json.loads(runtime.save()) == graph
    for feature in runtime.authored_order:
        if feature not in mock.calls:
            assert_same_result(runtime.current_result(feature), views[feature][0])


def test_consumer_gate_unsigned_edit_errors():
    highest = 2**64 - 1
    source, datum = highest - 2, highest - 1
    recipe = ReferenceRecipe("face", source, RoleRef(source, "floor"))
    feat = Feature(source, "source", {})
    dependent = Feature(
        datum, "datum", {}, references={"plane": NamedReference("pick", recipe)}
    )
    runtime = Runtime([feat, dependent], ordered=True)
    runtime.set_rollback_marker(datum)
    before = runtime.save(), runtime.dirty, runtime.revision

    cases = [
        (
            GraphError,
            ("duplicate_feature", source),
            lambda: runtime.insert_feature(0, feat),
        ),
        (
            EditError,
            ("order_violation", datum, source),
            lambda: runtime.reorder_feature(datum, 0),
        ),
        (EditError, ("rollback_marker", datum), lambda: runtime.remove_feature(datum)),
        (
            GraphError,
            ("unknown_dependency", datum, source),
            lambda: runtime.remove_feature(source),
        ),
        (
            GraphError,
            ("unknown_change", highest),
            lambda: runtime.remove_feature(highest),
        ),
        (
            EditError,
            ("unknown_reference", datum, "missing"),
            lambda: runtime.set_reference(datum, "missing", recipe),
        ),
        (
            GraphError,
            ("unknown_change", highest),
            lambda: runtime.set_reference(highest, "plane", recipe),
        ),
        (
            GraphError,
            ("unknown_dependency", datum, highest),
            lambda: runtime.set_reference(
                datum, "plane", ReferenceRecipe("face", highest, recipe.source)
            ),
        ),
    ]
    for exception, args, edit in cases:
        with pytest.raises(exception) as raised:
            edit()
        assert raised.value.args == args
        assert (runtime.save(), runtime.dirty, runtime.revision) == before

    for id in (-1, highest + 1):
        for edit in (
            lambda: runtime.remove_feature(id),
            lambda: runtime.reorder_feature(id, 0),
            lambda: runtime.set_reference(id, "plane", recipe),
        ):
            with pytest.raises(OverflowError):
                edit()
    with pytest.raises(OverflowError):
        runtime.insert_feature(-1, feat)
    assert (runtime.save(), runtime.dirty, runtime.revision) == before

    # Valid edits also accept the upper end of the ID range and an append index.
    runtime.insert_feature(2, Feature(highest, "independent", {}))
    runtime.reorder_feature(highest, 0)
    assert runtime.authored_order == [highest, source, datum]
    assert runtime.rollback_marker == datum
    runtime.remove_feature(highest)
    assert runtime.authored_order == [source, datum]


def test_consumer_gate_pending_removal_visits_cyclic_output():
    class Output:
        pass

    runtime = Runtime([Feature(INSERTED, "independent", {})])
    output = Output()
    output.runtime = runtime
    ref = weakref.ref(output)
    runtime.rebuild({"independent": lambda *_: EvaluationSuccess(output)})
    runtime.remove_feature(INSERTED)
    assert runtime.current_result(INSERTED).output is output
    del output, runtime
    gc.collect()
    assert ref() is None
