#[path = "fixtures/consumer_replay.rs"]
mod replay;

use std::collections::BTreeMap;
use std::convert::Infallible;

use estema::GraphError;
use estema::runtime::{
    CachedResult, EditError, EvaluationError, Evaluators, Feature, FeatureStatus, RebuildError,
};
use serde::Deserialize;
use serde_json::{Value, json};

type AuthoredFeature = Feature<u64, BTreeMap<String, u64>, u64>;
type ResultViews = BTreeMap<
    u64,
    (
        Option<CachedResult<u64, replay::Output>>,
        Option<CachedResult<u64, replay::Output>>,
    ),
>;

#[test]
fn historical_copy_survives_shared_edit_then_blocks_its_datum_when_removed() {
    replay::replay_through_loss(|_, _, _| {});
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum StructuralEdit {
    Insert {
        feature: u64,
        index: usize,
        dependencies: Option<Vec<u64>>,
    },
    Reorder {
        feature: u64,
        index: usize,
    },
    Remove {
        feature: u64,
    },
    SetRollback {
        marker: Option<u64>,
    },
    SetParameter {
        feature: u64,
        parameter: String,
        value: u64,
    },
}

impl StructuralEdit {
    fn apply(
        self,
        runtime: &mut replay::Runtime,
        inserted: &AuthoredFeature,
    ) -> Result<(), EditError<u64>> {
        match self {
            Self::Insert {
                feature,
                index,
                dependencies,
            } => {
                assert_eq!(feature, inserted.id);
                let mut feature = inserted.clone();
                if let Some(dependencies) = dependencies {
                    feature.dependencies = dependencies;
                }
                runtime.insert_feature(index, feature)
            }
            Self::Reorder { feature, index } => runtime.reorder_feature(feature, index),
            Self::Remove { feature } => runtime.remove_feature(feature),
            Self::SetRollback { marker } => runtime
                .set_rollback_marker(marker)
                .map_err(EditError::Graph),
            Self::SetParameter {
                feature,
                parameter,
                value,
            } => {
                let mut parameters = runtime.feature(feature).unwrap().parameters.clone();
                parameters.insert(parameter, value);
                runtime
                    .set_parameters(feature, parameters)
                    .map_err(EditError::Graph)
            }
        }
    }
}

fn transition<'a>(portable: &'a Value, name: &str) -> &'a Value {
    portable["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == name)
        .unwrap()
}

fn result_views(runtime: &replay::Runtime, ids: &[u64]) -> ResultViews {
    ids.iter()
        .map(|&id| {
            (
                id,
                (
                    runtime.current_result(id).cloned(),
                    runtime.stale_result(id).cloned(),
                ),
            )
        })
        .collect()
}

fn structural_error(error: EditError<u64>) -> Value {
    match error {
        EditError::Graph(GraphError::DuplicateFeature(feature)) => {
            json!({"kind": "duplicate_feature", "feature": feature})
        }
        EditError::Graph(GraphError::UnknownDependency {
            feature,
            dependency,
        }) => json!({"kind": "unknown_dependency", "feature": feature, "dependency": dependency}),
        EditError::OrderViolation {
            feature,
            dependency,
        } => json!({"kind": "order_violation", "feature": feature, "dependency": dependency}),
        EditError::PositionOutOfBounds { index, len } => {
            json!({"kind": "position_out_of_bounds", "index": index, "len": len})
        }
        EditError::RollbackMarker { feature } => {
            json!({"kind": "rollback_marker", "feature": feature})
        }
        _ => panic!("unexpected structural edit error {error:?}"),
    }
}

fn check_rejected_edit(
    runtime: &mut replay::Runtime,
    edit: &Value,
    inserted: &AuthoredFeature,
    ids: &[u64],
) {
    let graph = runtime.authored_graph();
    let dirty = runtime.dirty().clone();
    let revision = runtime.revision();
    let results = result_views(runtime, ids);
    let action: StructuralEdit = serde_json::from_value(edit["action"].clone()).unwrap();
    let error = action.apply(runtime, inserted).unwrap_err();
    assert_eq!(structural_error(error), edit["error"]);
    assert_eq!(runtime.authored_graph(), graph);
    assert_eq!(runtime.dirty(), &dirty);
    assert_eq!(runtime.revision(), revision);
    assert_eq!(result_views(runtime, ids), results);
}

fn check_rejected_edits(
    runtime: &mut replay::Runtime,
    invalid_edits: &[Value],
    at: &str,
    inserted: &AuthoredFeature,
    ids: &[u64],
) -> usize {
    let mut checked = 0;
    for edit in invalid_edits.iter().filter(|edit| {
        edit["at"] == at
            && matches!(
                edit["action"]["kind"].as_str(),
                Some("insert" | "reorder" | "remove")
            )
    }) {
        check_rejected_edit(runtime, edit, inserted, ids);
        checked += 1;
    }
    checked
}

#[test]
fn structural_edits_preserve_cached_results_until_rebuild_commits() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/consumer_gate.json")).unwrap();
    let portable = &fixture["portable"];
    let features: Vec<_> = serde_json::from_value(portable["features"].clone()).unwrap();
    let mut runtime = replay::Runtime::new_ordered(features).unwrap();
    let projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    let mock = replay::Mock {
        projection: &projection,
        calls: Default::default(),
    };
    mock.rebuild(&mut runtime);
    mock.calls.take();
    let initial_graph = runtime.authored_graph();

    let inserted: AuthoredFeature =
        serde_json::from_value(portable["inserted_feature"].clone()).unwrap();
    let mut ids = runtime.authored_order().to_vec();
    ids.push(inserted.id);
    let invalid_edits = portable["invalid_edits"].as_array().unwrap();
    let mut checked = check_rejected_edits(
        &mut runtime,
        invalid_edits,
        "restore_copy_3",
        &inserted,
        &ids,
    );

    // The isolated structural replay starts from the first rebuild at revision 1.
    for (name, revision) in [
        ("insert_unused", 2),
        ("move_unused_before_pattern", 2),
        ("roll_back_to_pattern_instances", 3),
        ("move_unused_beyond_marker", 4),
        ("move_unused_into_prefix", 5),
        ("restore_head", 6),
        ("remove_unused", 6),
    ] {
        let transition = transition(portable, name);
        let action: StructuralEdit = serde_json::from_value(transition["action"].clone()).unwrap();
        let expected = &transition["expected"];
        let previous_results = result_views(&runtime, &ids);
        let previous_revision = runtime.revision();
        action.apply(&mut runtime, &inserted).unwrap();
        assert_eq!(
            json!(runtime.authored_order()),
            expected["authored_order"],
            "{name}"
        );
        assert_eq!(
            json!(runtime.rollback_marker()),
            expected["rollback_marker"],
            "{name}"
        );
        assert_eq!(
            json!(runtime.dirty()),
            expected["pending_dirty_roots"],
            "{name}"
        );
        assert_eq!(runtime.revision(), previous_revision, "{name}");
        assert_eq!(result_views(&runtime, &ids), previous_results, "{name}");
        if name == "insert_unused" {
            // Rejecting a duplicate after staging the insertion must keep that pending dirty root.
            assert_eq!(runtime.feature(inserted.id), Some(&inserted));
            let duplicate = invalid_edits
                .iter()
                .find(|edit| edit["error"]["kind"] == "duplicate_feature")
                .unwrap();
            check_rejected_edit(&mut runtime, duplicate, &inserted, &ids);
        }
        if name == "remove_unused" {
            assert!(runtime.feature(inserted.id).is_none());
            assert_eq!(runtime.is_suppressed(inserted.id), None);
            let saved = serde_json::to_string(&runtime.authored_graph()).unwrap();
            let graph = serde_json::from_str(&saved).unwrap();
            assert_eq!(initial_graph, graph);
            let reloaded = replay::Runtime::from_authored_graph(graph).unwrap();
            assert_eq!(reloaded.authored_graph(), initial_graph);
            assert_eq!(result_views(&runtime, &ids), previous_results);
        }

        let report = mock.rebuild(&mut runtime);
        let calls = mock.calls.take();
        assert_eq!(report.order, calls, "{name}");
        assert_eq!(json!(calls), expected["calls"], "{name}");
        assert_eq!(json!(report.dirty), expected["affected"], "{name}");
        assert_eq!(json!(runtime.dirty()), expected["dirty_roots"], "{name}");
        assert_eq!(
            report.references.values().map(BTreeMap::len).sum::<usize>(),
            expected["claims"].as_array().unwrap().len(),
            "{name}"
        );
        assert_eq!(runtime.revision(), revision, "{name}");
        assert_eq!(
            report.statuses.len(),
            runtime.authored_order().len(),
            "{name}"
        );
        for (id, status) in report.statuses {
            let expected_kind = expected["statuses"][id.to_string()]["kind"]
                .as_str()
                .unwrap();
            let (previous_current, previous_stale) = &previous_results[&id];
            match (expected_kind, status) {
                (
                    "current",
                    FeatureStatus::Current {
                        revision: result_revision,
                    },
                ) => {
                    let current = runtime.current_result(id).unwrap();
                    assert_eq!(current.record.scope.revision, result_revision, "{name}");
                    assert!(runtime.stale_result(id).is_none(), "{name}");
                    if calls.contains(&id) {
                        if id == inserted.id {
                            assert_eq!(current.output, replay::Output::Independent, "{name}");
                        }
                        assert_eq!(result_revision, revision, "{name}");
                    } else {
                        assert_eq!(Some(current), previous_current.as_ref(), "{name}");
                    }
                }
                ("beyond_rollback", FeatureStatus::BeyondRollback { stale_revision }) => {
                    let cached = previous_current
                        .as_ref()
                        .or(previous_stale.as_ref())
                        .unwrap();
                    assert_eq!(stale_revision, Some(cached.record.scope.revision), "{name}");
                    assert!(runtime.current_result(id).is_none(), "{name}");
                    assert_eq!(runtime.stale_result(id), Some(cached), "{name}");
                }
                _ => panic!("{name}: unexpected status for feature {id}"),
            }
        }
        if name == "remove_unused" {
            assert!(runtime.current_result(inserted.id).is_none());
            assert!(runtime.stale_result(inserted.id).is_none());
        }
        checked += check_rejected_edits(&mut runtime, invalid_edits, name, &inserted, &ids);
    }
    assert_eq!(checked, 9);
}

fn runtime_with_unused_feature(
    portable: &Value,
    mock: &replay::Mock<'_>,
) -> (replay::Runtime, AuthoredFeature) {
    let features: Vec<_> = serde_json::from_value(portable["features"].clone()).unwrap();
    let mut runtime = replay::Runtime::new_ordered(features).unwrap();
    mock.rebuild(&mut runtime);

    let inserted = serde_json::from_value(portable["inserted_feature"].clone()).unwrap();
    for name in ["insert_unused", "move_unused_before_pattern"] {
        let action: StructuralEdit =
            serde_json::from_value(transition(portable, name)["action"].clone()).unwrap();
        action.apply(&mut runtime, &inserted).unwrap();
        mock.rebuild(&mut runtime);
    }
    mock.calls.take();
    (runtime, inserted)
}

#[test]
fn interrupted_rebuild_leaves_removal_and_independent_edit_pending() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/consumer_gate.json")).unwrap();
    let portable = &fixture["portable"];
    let projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    let mock = replay::Mock {
        projection: &projection,
        calls: Default::default(),
    };
    let (mut runtime, inserted) = runtime_with_unused_feature(portable, &mock);
    let case = &portable["additional_cases"]["interrupted_removal"];
    let ids = runtime.authored_order().to_vec();
    let revision = runtime.revision();
    let committed = result_views(&runtime, &ids);

    for action in case["actions"].as_array().unwrap() {
        let action: StructuralEdit = serde_json::from_value(action.clone()).unwrap();
        action.apply(&mut runtime, &inserted).unwrap();
    }
    let pending = runtime.authored_graph();
    assert!(runtime.feature(inserted.id).is_none());
    assert_eq!(result_views(&runtime, &ids), committed);
    assert_eq!(
        json!(runtime.dirty()),
        case["interrupted"]["pending_dirty_roots"]
    );

    let mut evaluators: Evaluators<'_, _, _, _, Infallible> = BTreeMap::new();
    evaluators.insert(
        "independent".into(),
        Box::new(|input| {
            mock.calls.borrow_mut().push(input.feature);
            Err(EvaluationError::Interrupted)
        }),
    );
    let feature = case["interrupted"]["feature"].as_u64().unwrap();
    assert_eq!(
        runtime.rebuild(&mut evaluators),
        Err(RebuildError::Interrupted { feature })
    );
    assert_eq!(json!(mock.calls.take()), case["interrupted"]["calls"]);
    assert_eq!(runtime.authored_graph(), pending);
    assert_eq!(
        json!(runtime.dirty()),
        case["interrupted"]["pending_dirty_roots"]
    );
    assert_eq!(runtime.revision(), revision);
    assert_eq!(result_views(&runtime, &ids), committed);

    let report = mock.rebuild(&mut runtime);
    let calls = mock.calls.take();
    let retry = &case["retry"];
    assert_eq!(report.order, calls);
    assert_eq!(json!(calls), retry["calls"]);
    assert_eq!(json!(report.dirty), retry["affected"]);
    assert_eq!(json!(runtime.dirty()), retry["dirty_roots"]);
    assert_eq!(runtime.authored_graph(), pending);
    assert_eq!(runtime.revision(), revision + 1);
    assert_eq!(
        report.statuses.get(&feature),
        Some(&FeatureStatus::Current {
            revision: revision + 1
        })
    );
    assert_eq!(
        runtime
            .current_result(feature)
            .unwrap()
            .record
            .scope
            .revision,
        revision + 1
    );
    assert!(!report.statuses.contains_key(&inserted.id));
    assert!(runtime.current_result(inserted.id).is_none());
    assert!(runtime.stale_result(inserted.id).is_none());
    for id in ids
        .into_iter()
        .filter(|&id| id != feature && id != inserted.id)
    {
        assert_eq!(runtime.current_result(id), committed[&id].0.as_ref());
    }
}

#[test]
fn removal_clears_dirty_and_activation_state() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/consumer_gate.json")).unwrap();
    let portable = &fixture["portable"];
    let projection = serde_json::from_value(fixture["projection"].clone()).unwrap();
    let mock = replay::Mock {
        projection: &projection,
        calls: Default::default(),
    };
    let (mut runtime, inserted) = runtime_with_unused_feature(portable, &mock);
    let id = inserted.id;
    runtime.set_suppressed(id, true).unwrap();
    mock.rebuild(&mut runtime);
    assert!(mock.calls.take().is_empty());
    let stale = runtime.stale_result(id).unwrap().clone();
    runtime
        .set_parameters(id, BTreeMap::from([("value".into(), 1)]))
        .unwrap();
    assert!(runtime.dirty().contains(&id));

    runtime.remove_feature(id).unwrap();
    assert!(!runtime.dirty().contains(&id));
    assert!(!runtime.authored_graph().suppressed.contains(&id));
    assert_eq!(runtime.stale_result(id), Some(&stale));
    let revision = runtime.revision();
    let report = mock.rebuild(&mut runtime);
    assert!(mock.calls.take().is_empty());
    assert!(report.dirty.is_empty());
    assert!(!report.statuses.contains_key(&id));
    assert_eq!(runtime.revision(), revision);
    assert!(runtime.stale_result(id).is_none());
    assert_eq!(
        runtime.remove_feature(id),
        Err(EditError::Graph(GraphError::UnknownChange(id)))
    );

    runtime.insert_feature(0, inserted.clone()).unwrap();
    assert_eq!(runtime.is_suppressed(id), Some(false));
    mock.rebuild(&mut runtime);
    assert_eq!(mock.calls.take(), [id]);

    let current = runtime.current_result(id).unwrap().clone();
    runtime.remove_feature(id).unwrap();
    runtime.insert_feature(0, inserted).unwrap();
    runtime.set_suppressed(id, true).unwrap();
    assert_eq!(runtime.current_result(id), Some(&current));
    let report = mock.rebuild(&mut runtime);
    assert!(mock.calls.take().is_empty());
    assert_eq!(
        report.statuses[&id],
        FeatureStatus::Suppressed {
            stale_revision: None
        }
    );
    assert!(runtime.current_result(id).is_none());
    assert!(runtime.stale_result(id).is_none());
}
