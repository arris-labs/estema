#[path = "fixtures/consumer_replay.rs"]
mod replay;

use std::collections::BTreeMap;

use estema::GraphError;
use estema::runtime::{CachedResult, EditError, Feature, FeatureStatus};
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
    SetRollback {
        marker: Option<u64>,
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
            Self::SetRollback { marker } => runtime
                .set_rollback_marker(marker)
                .map_err(EditError::Graph),
        }
    }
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
        edit["at"] == at && matches!(edit["action"]["kind"].as_str(), Some("insert" | "reorder"))
    }) {
        check_rejected_edit(runtime, edit, inserted, ids);
        checked += 1;
    }
    checked
}

#[test]
fn insertion_and_reorder_preserve_cached_results_until_activation_changes() {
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
    ] {
        let transition = portable["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["name"] == name)
            .unwrap();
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

        let report = mock.rebuild(&mut runtime);
        let calls = mock.calls.take();
        assert_eq!(report.order, calls, "{name}");
        assert_eq!(json!(calls), expected["calls"], "{name}");
        assert_eq!(json!(report.dirty), expected["affected"], "{name}");
        assert_eq!(json!(runtime.dirty()), expected["dirty_roots"], "{name}");
        assert!(report.references.is_empty(), "{name}");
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
                        assert_eq!(current.output, replay::Output::Independent, "{name}");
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
        checked += check_rejected_edits(&mut runtime, invalid_edits, name, &inserted, &ids);
    }
    assert_eq!(checked, 6);
}
