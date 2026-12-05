#[path = "fixtures/consumer_replay.rs"]
mod replay;

use std::collections::BTreeMap;
use std::convert::Infallible;

use estema::GraphError;
use estema::reference::ReferencePath;
use estema::runtime::{EditError, EvaluationError, Evaluators, FeatureStatus, RebuildError};
use serde_json::{Value, json};

#[test]
fn recorded_consumer_edits_preserve_and_repair_the_historical_pick() {
    replay::replay_through("remove_unused", |_, _, _| {});
}

#[test]
fn named_reference_replacement_validates_the_full_inactive_graph() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/consumer_gate.json")).unwrap();
    let features: Vec<replay::Feature> =
        serde_json::from_value(fixture["portable"]["features"].clone()).unwrap();
    let datum = fixture["projection"]["datum_feature"].as_u64().unwrap();
    let mut runtime = replay::Runtime::new_ordered(features).unwrap();
    runtime
        .set_rollback_marker(Some(runtime.authored_order()[0]))
        .unwrap();
    let graph = runtime.authored_graph();
    let dirty = runtime.dirty().clone();
    let recipe = runtime.feature(datum).unwrap().references["plane"]
        .recipe
        .clone();
    assert_eq!(
        runtime.set_reference(datum, "missing", recipe.clone()),
        Err(EditError::UnknownReference {
            feature: datum,
            name: "missing".into(),
        })
    );
    assert_eq!(
        runtime.set_reference(999, "plane", recipe.clone()),
        Err(EditError::Graph(GraphError::UnknownChange(999)))
    );
    let mut unknown_source = recipe.clone();
    let ReferencePath::GeneratedFromRole { source } = &mut unknown_source.path;
    source.feature = 999;
    assert_eq!(
        runtime.set_reference(datum, "plane", unknown_source),
        Err(EditError::Graph(GraphError::UnknownDependency {
            feature: datum,
            dependency: 999,
        }))
    );
    let mut self_reference = recipe;
    self_reference.producer = datum;
    assert_eq!(
        runtime.set_reference(datum, "plane", self_reference),
        Err(EditError::Graph(GraphError::Cycle {
            blocked: vec![datum]
        }))
    );
    assert_eq!(runtime.authored_graph(), graph);
    assert_eq!(runtime.dirty(), &dirty);
    assert_eq!(runtime.revision(), 0);
}

#[test]
fn named_reference_replacement_changes_the_required_authored_order() {
    let mut runtime = replay::replay_through("move_unused_before_pattern", |_, _, _| {});
    let [_, _, new_producer, _, old_producer, datum] = *runtime.authored_order() else {
        panic!("expected the inserted feature before the pattern and cut");
    };
    let input = runtime.feature(datum).unwrap().references["plane"].clone();
    let mut replacement = input.recipe;
    let last = runtime.authored_order().len() - 1;
    assert_eq!(replacement.producer, old_producer);
    replacement.producer = new_producer;
    assert_eq!(
        runtime.reorder_feature(old_producer, last),
        Err(EditError::OrderViolation {
            feature: datum,
            dependency: old_producer
        })
    );

    let committed = replay::result_views(&runtime, runtime.authored_order());
    runtime
        .set_reference(datum, "plane", replacement.clone())
        .unwrap();
    runtime.reorder_feature(old_producer, last).unwrap();
    assert_eq!(
        runtime.reorder_feature(new_producer, last),
        Err(EditError::OrderViolation {
            feature: datum,
            dependency: new_producer
        })
    );
    let input_after = &runtime.feature(datum).unwrap().references["plane"];
    assert_eq!(input_after.id, input.id);
    assert_eq!(input_after.recipe, replacement);
    assert_eq!(runtime.dirty().iter().copied().collect::<Vec<_>>(), [datum]);
    assert_eq!(
        replay::result_views(&runtime, runtime.authored_order()),
        committed
    );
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
    let inserted: replay::Feature =
        serde_json::from_value(portable["inserted_feature"].clone()).unwrap();
    let case = &portable["additional_cases"]["interrupted_removal"];
    let mut runtime = replay::replay_through(case["after"].as_str().unwrap(), |_, _, _| {});
    let ids = runtime.authored_order().to_vec();
    let revision = runtime.revision();
    let committed = replay::result_views(&runtime, &ids);
    assert_eq!(json!(revision), case["interrupted"]["revision"]);
    assert_eq!(
        json!(
            runtime
                .current_result(inserted.id)
                .unwrap()
                .record
                .scope
                .revision
        ),
        case["interrupted"]["committed_result_95"]
    );
    let mut expected = runtime.authored_graph();

    for action in case["actions"].as_array().unwrap() {
        let action: replay::Action = serde_json::from_value(action.clone()).unwrap();
        action
            .apply_edit(&mut runtime, &projection, &inserted, &mut expected)
            .unwrap();
    }
    let pending = runtime.authored_graph();
    assert_eq!(pending, expected);
    assert!(runtime.feature(inserted.id).is_none());
    assert_eq!(replay::result_views(&runtime, &ids), committed);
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
    assert_eq!(replay::result_views(&runtime, &ids), committed);

    let pending_dirty = runtime.dirty().clone();
    let report = mock.rebuild(&mut runtime);
    replay::assert_report(
        "interrupted removal retry",
        &runtime,
        &report,
        &pending_dirty,
        &mock.calls.take(),
        &case["retry"],
    );
    assert_eq!(runtime.authored_graph(), pending);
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
    let mut runtime = replay::replay_through("move_unused_before_pattern", |_, _, _| {});
    let inserted: replay::Feature =
        serde_json::from_value(portable["inserted_feature"].clone()).unwrap();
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
