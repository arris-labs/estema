use estema::GraphError;
use estema::reference::{
    Generated, ProvenanceIssue, ReferenceError, ReferenceOutcome, ReferencePath, ReferenceRecipe,
    ReferenceReport, ResultRecord, ResultScope, RoleRef, Signature, capture_reference,
    resolve_reference,
};
use estema::regeneration_order;
use estema::runtime::{
    AuthoredGraph, AuthoredGraphLoadError, BlockReason, EditError, FeatureFailure, FeatureStatus,
    RebuildError, Runtime,
};
use serde_json::json;

#[path = "fixtures/first_referenced_fillet.rs"]
mod fixture;
#[path = "fixtures/fillet_replay.rs"]
mod replay;

use fixture::{COMMENT_REFERENCE, capture_historical_recipe, find_result, set_parameter};

#[test]
fn authored_order_is_independent_of_dispatch_order() {
    let mut features = fixture::authored_graph();
    features.rotate_right(1);
    let mut runtime = fixture::Runtime::new_ordered(features).unwrap();
    assert_eq!(runtime.authored_order(), [40, 10, 20, 30]);

    let mock = fixture::Mock::default();
    let report = runtime.rebuild(&mut mock.evaluators()).unwrap();
    assert_eq!(report.order, fixture::expected::FIRST_BUILD_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_eq!(
        report.references[&30]["rim"].outcome,
        ReferenceOutcome::Resolved {
            entity: runtime
                .current_result(20)
                .unwrap()
                .record
                .scope
                .entity(fixture::expected::HEAD_WINNER),
        }
    );
}

#[test]
fn authored_order_checks_the_named_input_producer_and_preserves_legacy_input() {
    let mut features = fixture::authored_graph();
    features.swap(1, 2);
    features.rotate_right(1);
    assert_eq!(
        fixture::Runtime::new_ordered(features.clone()).err(),
        Some(EditError::OrderViolation {
            feature: 30,
            dependency: 20,
        })
    );

    let mut runtime = fixture::Runtime::new(features).unwrap();
    assert_eq!(
        runtime.authored_order(),
        fixture::expected::FIRST_BUILD_CALLS
    );
    let mock = fixture::Mock::default();
    let report = runtime.rebuild(&mut mock.evaluators()).unwrap();
    assert_eq!(report.order, fixture::expected::FIRST_BUILD_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_eq!(
        report.references[&30]["rim"].candidates,
        [fixture::expected::HEAD_WINNER]
    );
}

#[test]
fn authored_order_checks_the_named_input_source_without_an_explicit_edge() {
    let mut features = fixture::authored_graph();
    features[1].dependencies.clear();
    features.swap(0, 3);
    assert_eq!(
        fixture::Runtime::new_ordered(features).err(),
        Some(EditError::OrderViolation {
            feature: 30,
            dependency: 10,
        })
    );
}

#[test]
fn authored_order_reports_graph_errors_before_precedence_errors() {
    let mut features = fixture::authored_graph();
    features[1].dependencies.push(30);
    assert_eq!(
        fixture::Runtime::new_ordered(features).err(),
        Some(EditError::Graph(GraphError::Cycle {
            blocked: vec![20, 30],
        }))
    );
}

#[test]
fn authored_dependencies_rebuild_only_affected_features() {
    let mut features = fixture::authored_graph();
    features.rotate_right(1);
    let mut runtime = fixture::Runtime::new_ordered(features).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let reused = [10, 20, 40].map(|id| (id, runtime.current_result(id).unwrap().clone()));

    runtime.set_dependencies(30, vec![40]).unwrap();
    assert_eq!(runtime.feature(30).unwrap().dependencies, [40]);
    assert_eq!(runtime.dirty(), &[30].into());
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.dirty, [30].into());
    assert_eq!(report.order, [30]);
    assert_eq!(mock.take_calls(), [30]);
    assert_eq!(
        report.references[&30]["rim"].candidates,
        [fixture::expected::HEAD_WINNER]
    );
    for (id, previous) in &reused {
        assert_eq!(runtime.current_result(*id), Some(previous));
    }

    let revision = runtime.revision();
    runtime.set_dependencies(30, vec![40, 40, 40]).unwrap();
    assert_eq!(runtime.feature(30).unwrap().dependencies, [40, 40, 40]);
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.order.is_empty());
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
    assert_eq!(runtime.revision(), revision);

    set_parameter(&mut runtime, 40, "size_mm", 6);
    let upstream_edit = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(upstream_edit.dirty, [30, 40].into());
    assert_eq!(upstream_edit.order, [40, 30]);
    assert_eq!(mock.take_calls(), [40, 30]);

    runtime.set_dependencies(30, vec![]).unwrap();
    let removed = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(removed.dirty, [30].into());
    assert_eq!(removed.order, [30]);
    assert_eq!(mock.take_calls(), [30]);
    set_parameter(&mut runtime, 40, "size_mm", 7);
    let independent_edit = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(independent_edit.dirty, [40].into());
    assert_eq!(independent_edit.order, [40]);
    assert_eq!(mock.take_calls(), [40]);
}

#[test]
fn authored_dependencies_rejections_preserve_authored_and_committed_state() {
    let mut features = fixture::authored_graph();
    features.rotate_right(1);
    let mut runtime = fixture::Runtime::new_ordered(features).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    set_parameter(&mut runtime, 40, "size_mm", 6);

    let authored_order = runtime.authored_order().to_vec();
    let authored = [10, 20, 30, 40].map(|id| {
        (
            runtime.feature(id).unwrap().clone(),
            runtime.current_result(id).cloned(),
            runtime.stale_result(id).cloned(),
        )
    });
    let marker = runtime.rollback_marker();
    let revision = runtime.revision();
    let dirty = runtime.dirty().clone();
    assert_eq!(dirty, [40].into());
    for (id, dependencies, error) in [
        (
            20,
            vec![10, 30],
            EditError::Graph(GraphError::Cycle {
                blocked: vec![20, 30],
            }),
        ),
        (
            40,
            vec![20],
            EditError::OrderViolation {
                feature: 40,
                dependency: 20,
            },
        ),
        (
            20,
            vec![10, 99],
            EditError::Graph(GraphError::UnknownDependency {
                feature: 20,
                dependency: 99,
            }),
        ),
        (
            99,
            vec![10],
            EditError::Graph(GraphError::UnknownChange(99)),
        ),
    ] {
        assert_eq!(runtime.set_dependencies(id, dependencies), Err(error));
        assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
        assert_eq!(runtime.authored_order(), authored_order);
        assert_eq!(runtime.rollback_marker(), marker);
        assert_eq!(runtime.revision(), revision);
        assert_eq!(runtime.dirty(), &dirty);
        for (feature, current, stale) in &authored {
            assert_eq!(runtime.feature(feature.id), Some(feature));
            assert_eq!(runtime.current_result(feature.id), current.as_ref());
            assert_eq!(runtime.stale_result(feature.id), stale.as_ref());
        }
    }

    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.dirty, [40].into());
    assert_eq!(report.order, [40]);
    assert_eq!(mock.take_calls(), [40]);
    assert_eq!(
        runtime.current_result(40).unwrap().output,
        fixture::Output::Independent { size_mm: 6 }
    );
}

#[test]
fn activation_suppression_restores_the_pad_after_committing_independent_work() {
    let graph = fixture::authored_graph();
    let mut runtime = fixture::Runtime::new(graph.clone()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let [sketch, pad, fillet, independent] =
        [10, 20, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());
    let recipe = &graph[2].references["rim"].recipe;
    let revision = runtime.revision();

    assert_eq!(runtime.is_suppressed(20), Some(false));
    runtime.set_suppressed(20, true).unwrap();
    set_parameter(&mut runtime, 40, "size_mm", 6);
    assert_eq!(runtime.is_suppressed(20), Some(true));
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.current_result(20), Some(&pad));
    assert_eq!(runtime.current_result(30), Some(&fillet));
    let suppressed = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(suppressed.dirty, [20, 30, 40].into());
    assert_eq!(suppressed.order, [40]);
    assert_eq!(mock.take_calls(), [40]);
    assert_eq!(runtime.revision(), revision + 1);
    assert_eq!(
        suppressed.statuses[&20],
        FeatureStatus::Suppressed {
            stale_revision: Some(pad.record.scope.revision),
        }
    );
    assert_eq!(
        suppressed.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet.record.scope.revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
    assert!(runtime.current_result(20).is_none());
    assert!(runtime.current_result(30).is_none());
    assert_eq!(runtime.stale_result(20), Some(&pad));
    assert_eq!(runtime.stale_result(30), Some(&fillet));
    assert_eq!(
        runtime.resolve(fixture::FILLET_REFERENCE, recipe),
        Err(ReferenceError::MissingResult { producer: 20 })
    );
    assert!(suppressed.references.is_empty());
    assert_eq!(runtime.current_result(10), Some(&sketch));
    let updated = runtime.current_result(40).unwrap().clone();
    assert_eq!(updated.output, fixture::Output::Independent { size_mm: 6 });
    assert!(updated.record.scope.revision > independent.record.scope.revision);

    runtime.set_suppressed(20, false).unwrap();
    assert_eq!(runtime.is_suppressed(20), Some(false));
    assert_eq!(runtime.stale_result(20), Some(&pad));
    let restored = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(restored.dirty, [20, 30].into());
    assert_eq!(restored.order, [20, 30]);
    assert_eq!(mock.take_calls(), [20, 30]);
    assert_eq!(runtime.current_result(10), Some(&sketch));
    assert_eq!(runtime.current_result(40), Some(&updated));
    assert!(runtime.stale_result(20).is_none());
    assert!(runtime.stale_result(30).is_none());

    let mut fresh = fixture::Runtime::new(graph).unwrap();
    set_parameter(&mut fresh, 40, "size_mm", 6);
    let fresh_report = fresh.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_same_current_results(&runtime, &fresh);
    let claim = &restored.references[&30]["rim"];
    let fresh_claim = &fresh_report.references[&30]["rim"];
    assert_eq!(claim.reference, fresh_claim.reference);
    assert_eq!(claim.source, fresh_claim.source);
    assert_eq!(claim.candidates, fresh_claim.candidates);
    assert_eq!(claim.candidates, [fixture::expected::HEAD_WINNER]);
    assert_ne!(claim.producer, pad.record.scope);
    assert_ne!(claim.producer, fresh_claim.producer);
    for (model, claim) in [(&runtime, claim), (&fresh, fresh_claim)] {
        let scope = model.current_result(20).unwrap().record.scope;
        assert_eq!(claim.producer, scope);
        assert_eq!(
            claim.outcome,
            ReferenceOutcome::Resolved {
                entity: scope.entity(fixture::expected::HEAD_WINNER),
            }
        );
    }

    let revision = runtime.revision();
    runtime.set_suppressed(20, false).unwrap();
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(runtime.revision(), revision);
}

#[test]
fn activation_suppression_preserves_the_committed_snapshot_on_interruption() {
    let graph = fixture::authored_graph();
    let recipe = &graph[2].references["rim"].recipe;
    let mut runtime = fixture::Runtime::new(graph.clone()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let before = [10, 20, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());
    let revision = runtime.revision();
    let claim = runtime.resolve(fixture::FILLET_REFERENCE, recipe).unwrap();

    runtime.set_suppressed(20, true).unwrap();
    set_parameter(&mut runtime, 40, "size_mm", 6);
    let dirty = runtime.dirty().clone();
    mock.interrupt_next_independent();
    assert_eq!(
        runtime.rebuild(&mut evaluators),
        Err(RebuildError::Interrupted { feature: 40 })
    );
    assert_eq!(mock.take_calls(), [40]);
    assert_eq!(runtime.revision(), revision);
    for result in &before {
        let id = result.record.scope.producer;
        assert_eq!(runtime.current_result(id), Some(result));
        assert!(runtime.stale_result(id).is_none());
    }
    assert_eq!(
        runtime.resolve(fixture::FILLET_REFERENCE, recipe),
        Ok(claim)
    );
    assert_eq!(runtime.is_suppressed(20), Some(true));
    assert_eq!(runtime.feature(40).unwrap().parameters["size_mm"], 6);
    assert_eq!(runtime.dirty(), &dirty);

    let retry = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(retry.dirty, [20, 30, 40].into());
    assert_eq!(retry.order, [40]);
    assert_eq!(mock.take_calls(), [40]);
    assert_eq!(runtime.revision(), revision + 1);
    let [sketch, pad, fillet, _] = &before;
    assert_eq!(runtime.current_result(10), Some(sketch));
    assert_eq!(runtime.stale_result(20), Some(pad));
    assert_eq!(runtime.stale_result(30), Some(fillet));
    assert_eq!(
        runtime.current_result(40).unwrap().output,
        fixture::Output::Independent { size_mm: 6 }
    );
    assert_eq!(
        retry.statuses[&20],
        FeatureStatus::Suppressed {
            stale_revision: Some(pad.record.scope.revision),
        }
    );
    assert_eq!(
        retry.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet.record.scope.revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
}

#[test]
fn activation_suppression_commits_without_dispatch() {
    let mut runtime = fixture::Runtime::new(fixture::authored_graph()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let independent = runtime.current_result(40).unwrap().clone();
    let revision = runtime.revision();

    runtime.set_suppressed(40, true).unwrap();
    assert_eq!(runtime.is_suppressed(99), None);
    assert_eq!(
        runtime.set_suppressed(99, true),
        Err(GraphError::UnknownChange(99))
    );
    assert_eq!(runtime.is_suppressed(40), Some(true));
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.current_result(40), Some(&independent));
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.dirty, [40].into());
    assert!(report.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(runtime.revision(), revision + 1);
    assert!(runtime.current_result(40).is_none());
    assert_eq!(runtime.stale_result(40), Some(&independent));
    assert_eq!(
        report.statuses[&40],
        FeatureStatus::Suppressed {
            stale_revision: Some(independent.record.scope.revision),
        }
    );

    runtime.set_suppressed(40, true).unwrap();
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(no_op.statuses, report.statuses);
    assert_eq!(runtime.revision(), revision + 1);
}

#[test]
fn activation_rollback_moves_across_the_pad_in_authored_order() {
    let mut graph = fixture::authored_graph();
    graph.rotate_right(1);
    let recipe = graph[3].references["rim"].recipe.clone();
    let mut runtime = fixture::Runtime::new_ordered(graph).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    assert_eq!(runtime.authored_order(), [40, 10, 20, 30]);
    assert_eq!(runtime.rollback_marker(), None);
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let [sketch, pad, fillet, independent] =
        [10, 20, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());
    let revision = runtime.revision();

    runtime.set_rollback_marker(Some(10)).unwrap();
    assert_eq!(runtime.rollback_marker(), Some(10));
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.current_result(20), Some(&pad));
    assert_eq!(runtime.current_result(30), Some(&fillet));
    let at_sketch = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(at_sketch.dirty, [20, 30].into());
    assert!(at_sketch.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(runtime.revision(), revision + 1);
    assert_eq!(runtime.current_result(10), Some(&sketch));
    assert_eq!(runtime.current_result(40), Some(&independent));
    for (id, result) in [(20, &pad), (30, &fillet)] {
        assert_eq!(
            at_sketch.statuses[&id],
            FeatureStatus::BeyondRollback {
                stale_revision: Some(result.record.scope.revision),
            }
        );
        assert_eq!(runtime.current_result(id), None);
        assert_eq!(runtime.stale_result(id), Some(result));
    }
    assert_eq!(
        runtime.resolve(fixture::FILLET_REFERENCE, &recipe),
        Err(ReferenceError::MissingResult { producer: 20 })
    );

    runtime.set_rollback_marker(Some(10)).unwrap();
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(no_op.statuses, at_sketch.statuses);
    assert_eq!(runtime.revision(), revision + 1);

    runtime.set_rollback_marker(Some(20)).unwrap();
    let at_pad = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(at_pad.dirty, [20].into());
    assert_eq!(at_pad.order, [20]);
    assert_eq!(mock.take_calls(), [20]);
    let pad_scope = runtime.current_result(20).unwrap().record.scope;
    assert_ne!(pad_scope, pad.record.scope);
    assert_eq!(runtime.stale_result(20), None);
    assert_eq!(runtime.stale_result(30), Some(&fillet));
    assert_eq!(at_pad.statuses[&30], at_sketch.statuses[&30]);

    runtime.set_rollback_marker(None).unwrap();
    let at_head = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(runtime.rollback_marker(), None);
    assert_eq!(at_head.dirty, [30].into());
    assert_eq!(at_head.order, [30]);
    assert_eq!(mock.take_calls(), [30]);
    assert_eq!(runtime.current_result(10), Some(&sketch));
    assert_eq!(runtime.current_result(40), Some(&independent));
    assert_eq!(runtime.current_result(20).unwrap().record.scope, pad_scope);
    let claim = &at_head.references[&30]["rim"];
    assert_eq!(claim.producer, pad_scope);
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: pad_scope.entity(fixture::expected::HEAD_WINNER),
        }
    );
    assert_eq!(runtime.stale_result(30), None);
}

#[test]
fn activation_rollback_keeps_suppression_when_the_pad_returns_to_the_prefix() {
    let mut graph = fixture::authored_graph();
    graph.rotate_right(1);
    let mut runtime = fixture::Runtime::new_ordered(graph).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let [pad, fillet] = [20, 30].map(|id| runtime.current_result(id).unwrap().clone());
    runtime.set_rollback_marker(Some(10)).unwrap();
    let suffix = runtime.rebuild(&mut evaluators).unwrap();
    assert!(mock.take_calls().is_empty());

    runtime.set_suppressed(20, true).unwrap();
    assert_eq!(runtime.is_suppressed(20), Some(true));
    let still_suffix = runtime.rebuild(&mut evaluators).unwrap();
    assert!(still_suffix.dirty.is_empty());
    assert!(still_suffix.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(still_suffix.statuses, suffix.statuses);

    runtime.set_rollback_marker(None).unwrap();
    let at_head = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(at_head.dirty, [20, 30].into());
    assert!(at_head.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(
        at_head.statuses[&20],
        FeatureStatus::Suppressed {
            stale_revision: Some(pad.record.scope.revision),
        }
    );
    assert_eq!(
        at_head.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet.record.scope.revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
    assert_eq!(runtime.current_result(20), None);
    assert_eq!(runtime.current_result(30), None);
    assert_eq!(runtime.stale_result(20), Some(&pad));
    assert_eq!(runtime.stale_result(30), Some(&fillet));

    runtime.set_suppressed(20, false).unwrap();
    let restored = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(restored.dirty, [20, 30].into());
    assert_eq!(restored.order, [20, 30]);
    assert_eq!(mock.take_calls(), [20, 30]);
    assert!(runtime.current_result(20).is_some());
    assert!(runtime.current_result(30).is_some());
}

#[test]
fn activation_rollback_rejects_invalid_edits_in_the_inactive_suffix() {
    let mut graph = fixture::authored_graph();
    graph.rotate_right(1);
    let mut runtime = fixture::Runtime::new_ordered(graph).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    runtime.set_rollback_marker(Some(10)).unwrap();
    runtime.rebuild(&mut evaluators).unwrap();
    assert!(mock.take_calls().is_empty());
    set_parameter(&mut runtime, 40, "size_mm", 6);

    let revision = runtime.revision();
    let authored_order = runtime.authored_order().to_vec();
    let snapshot = [10, 20, 30, 40].map(|id| {
        (
            runtime.feature(id).unwrap().clone(),
            runtime.is_suppressed(id),
            runtime.current_result(id).cloned(),
            runtime.stale_result(id).cloned(),
        )
    });
    assert_eq!(
        runtime.set_dependencies(20, vec![10, 30]),
        Err(EditError::Graph(GraphError::Cycle {
            blocked: vec![20, 30],
        }))
    );
    assert_eq!(
        runtime.set_rollback_marker(Some(99)),
        Err(GraphError::UnknownChange(99))
    );
    assert_eq!(
        runtime.set_suppressed(99, true),
        Err(GraphError::UnknownChange(99))
    );
    assert!(mock.take_calls().is_empty());
    assert_eq!(runtime.authored_order(), authored_order);
    assert_eq!(runtime.rollback_marker(), Some(10));
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.dirty(), &[40].into());
    assert_eq!(runtime.is_suppressed(99), None);
    for (feature, suppressed, current, stale) in &snapshot {
        assert_eq!(runtime.feature(feature.id), Some(feature));
        assert_eq!(runtime.is_suppressed(feature.id), *suppressed);
        assert_eq!(runtime.current_result(feature.id), current.as_ref());
        assert_eq!(runtime.stale_result(feature.id), stale.as_ref());
    }

    let independent_edit = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(independent_edit.dirty, [40].into());
    assert_eq!(independent_edit.order, [40]);
    assert_eq!(mock.take_calls(), [40]);
    assert_eq!(
        runtime.current_result(40).unwrap().output,
        fixture::Output::Independent { size_mm: 6 }
    );
}

#[test]
fn persistence_record_round_trips_authored_history() {
    let mut features = fixture::authored_graph();
    features.rotate_right(1);
    features[2].dependencies.push(10);
    let references = &mut features[3].references;
    let mut unsigned = references["rim"].clone();
    unsigned.id = "second fillet rim";
    unsigned.recipe.signature = None;
    references.insert("other_rim".into(), unsigned);

    let mut runtime = fixture::Runtime::new_ordered(features).unwrap();
    let mock = fixture::Mock::default();
    runtime.rebuild(&mut mock.evaluators()).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    runtime.set_suppressed(30, true).unwrap();
    runtime.rebuild(&mut mock.evaluators()).unwrap();
    runtime.set_suppressed(20, true).unwrap();
    runtime.set_rollback_marker(Some(20)).unwrap();
    set_parameter(&mut runtime, 40, "size_mm", 6);

    let ids = [40, 10, 20, 30];
    let revision = runtime.revision();
    let dirty = runtime.dirty().clone();
    let snapshot = ids.map(|id| {
        (
            runtime.current_result(id).cloned(),
            runtime.stale_result(id).cloned(),
        )
    });

    let record = runtime.authored_graph();
    assert!(mock.take_calls().is_empty());
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.dirty(), &dirty);
    for (id, (current, stale)) in ids.into_iter().zip(&snapshot) {
        assert_eq!(runtime.current_result(id), current.as_ref());
        assert_eq!(runtime.stale_result(id), stale.as_ref());
    }

    let stored = serde_json::to_string(&record).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
        json!({
            "version": 1,
            "features": [
                {
                    "id": 40, "evaluator": "independent", "parameters": { "size_mm": 6 },
                    "dependencies": [], "references": {}
                },
                {
                    "id": 10, "evaluator": "sketch", "parameters": { "diameter_mm": 10 },
                    "dependencies": [], "references": {}
                },
                {
                    "id": 20, "evaluator": "pad", "parameters": { "height_mm": 8 },
                    "dependencies": [10, 10], "references": {}
                },
                {
                    "id": 30, "evaluator": "fillet", "parameters": { "radius_mm": 1 },
                    "dependencies": [],
                    "references": {
                        "rim": {
                            "id": "fillet rim",
                            "recipe": {
                                "expected_kind": "edge", "producer": 20,
                                "path": {
                                    "relation": "generated_from_role",
                                    "source": { "feature": 10, "role": "circle" }
                                },
                                "signature": { "schema": "pad.rim.centroid_x_um.v1", "value": 0 }
                            }
                        },
                        "other_rim": {
                            "id": "second fillet rim",
                            "recipe": {
                                "expected_kind": "edge", "producer": 20,
                                "path": {
                                    "relation": "generated_from_role",
                                    "source": { "feature": 10, "role": "circle" }
                                }
                            }
                        }
                    }
                }
            ],
            "suppressed": [20, 30],
            "rollback_marker": 20
        })
    );

    let decoded: AuthoredGraph<u64, fixture::Parameters, String> =
        serde_json::from_str(&stored).unwrap();
    let loaded = Runtime::<_, _, _, fixture::Output>::from_authored_graph(decoded).unwrap();
    assert_eq!(loaded.authored_order(), ids);
    assert_eq!(loaded.revision(), 0);
    assert_eq!(loaded.dirty(), &ids.into());
    for id in ids {
        assert_eq!(loaded.current_result(id), None);
        assert_eq!(loaded.stale_result(id), None);
    }
    assert_eq!(
        serde_json::to_string(&loaded.authored_graph()).unwrap(),
        stored
    );
}

#[test]
fn persistence_record_distinguishes_decode_errors_from_unsupported_versions() {
    type Record = AuthoredGraph<u64, fixture::Parameters, String>;
    type Loaded = Runtime<u64, fixture::Parameters, String, fixture::Output>;

    let empty = json!({ "version": 1, "features": [], "suppressed": [] });
    for required in ["version", "features", "suppressed"] {
        let mut missing = empty.clone();
        missing.as_object_mut().unwrap().remove(required);
        assert!(
            serde_json::from_value::<Record>(missing).is_err(),
            "{required}"
        );
    }
    let mut malformed = empty.clone();
    malformed["features"] = json!([{
        "id": 10,
        "evaluator": "sketch",
        "parameters": { "diameter_mm": "ten" },
        "dependencies": [],
        "references": {}
    }]);
    assert!(serde_json::from_value::<Record>(malformed).is_err());

    let absent = serde_json::from_value::<Record>(empty.clone()).unwrap();
    assert_eq!(absent.rollback_marker, None);
    assert_eq!(
        Loaded::from_authored_graph(absent)
            .unwrap()
            .rollback_marker(),
        None
    );
    let mut null = empty;
    null["rollback_marker"] = json!(null);
    let explicit_null = serde_json::from_value::<Record>(null).unwrap();
    assert_eq!(explicit_null.rollback_marker, None);

    let unsupported: Record = serde_json::from_value(json!({
        "version": 2,
        "features": [{
            "id": 10,
            "evaluator": "sketch",
            "parameters": { "diameter_mm": 10 },
            "dependencies": [99],
            "references": {}
        }],
        "suppressed": []
    }))
    .unwrap();
    assert_eq!(
        Loaded::from_authored_graph(unsupported).err(),
        Some(AuthoredGraphLoadError::UnsupportedVersion { version: 2 })
    );
}

#[test]
fn persistence_record_validates_all_dependencies_before_authored_order() {
    let valid = fixture::Runtime::new_ordered(fixture::authored_graph())
        .unwrap()
        .authored_graph();
    let graph_error = |error| Some(AuthoredGraphLoadError::Edit(EditError::Graph(error)));
    let order_error = |dependency| {
        Some(AuthoredGraphLoadError::Edit(EditError::OrderViolation {
            feature: 30,
            dependency,
        }))
    };

    let mut duplicate = valid.clone();
    duplicate.features.push(duplicate.features[0].clone());
    assert_eq!(
        fixture::Runtime::from_authored_graph(duplicate).err(),
        graph_error(GraphError::DuplicateFeature(10))
    );

    let mut explicit = valid.clone();
    explicit.features[1].dependencies.push(99);
    assert_eq!(
        fixture::Runtime::from_authored_graph(explicit).err(),
        graph_error(GraphError::UnknownDependency {
            feature: 20,
            dependency: 99,
        })
    );

    let mut producer = valid.clone();
    producer.features[2]
        .references
        .get_mut("rim")
        .unwrap()
        .recipe
        .producer = 98;
    assert_eq!(
        fixture::Runtime::from_authored_graph(producer).err(),
        graph_error(GraphError::UnknownDependency {
            feature: 30,
            dependency: 98,
        })
    );

    let mut source = valid.clone();
    source.features[2]
        .references
        .get_mut("rim")
        .unwrap()
        .recipe
        .path = ReferencePath::GeneratedFromRole {
        source: RoleRef {
            feature: 97,
            role: fixture::SKETCH_CIRCLE.into(),
        },
    };
    assert_eq!(
        fixture::Runtime::from_authored_graph(source).err(),
        graph_error(GraphError::UnknownDependency {
            feature: 30,
            dependency: 97,
        })
    );

    let mut cycle = valid.clone();
    cycle.features.rotate_right(1);
    cycle.features[1].dependencies.push(20);
    cycle.rollback_marker = Some(40);
    cycle.suppressed.insert(10);
    assert_eq!(
        fixture::Runtime::from_authored_graph(cycle).err(),
        graph_error(GraphError::Cycle {
            blocked: vec![10, 20, 30],
        })
    );

    let mut late_producer = valid.clone();
    late_producer.features.swap(1, 2);
    assert_eq!(
        fixture::Runtime::from_authored_graph(late_producer).err(),
        order_error(20)
    );

    let mut late_source = valid;
    late_source.features[1].dependencies.clear();
    late_source.features.rotate_left(1);
    assert_eq!(
        fixture::Runtime::from_authored_graph(late_source).err(),
        order_error(10)
    );
}

#[test]
fn persistence_record_rejects_unknown_activation_ids() {
    let valid = fixture::Runtime::new_ordered(fixture::authored_graph())
        .unwrap()
        .authored_graph();
    let unknown = |id| {
        Some(AuthoredGraphLoadError::Edit(EditError::Graph(
            GraphError::UnknownChange(id),
        )))
    };

    let mut suppressed = valid.clone();
    suppressed.suppressed.insert(98);
    assert_eq!(
        fixture::Runtime::from_authored_graph(suppressed).err(),
        unknown(98)
    );

    let mut rollback = valid;
    rollback.rollback_marker = Some(99);
    assert_eq!(
        fixture::Runtime::from_authored_graph(rollback).err(),
        unknown(99)
    );
}

#[test]
fn persistence_reload_applies_pending_edits_and_restores_the_fillet() {
    let ids = [40, 10, 20, 30];
    let stored = {
        let mut features = fixture::authored_graph();
        features.rotate_right(1);
        let mut saving = fixture::Runtime::new_ordered(features).unwrap();
        let mock = fixture::Mock::default();
        let head = saving.rebuild(&mut mock.evaluators()).unwrap();
        assert_eq!(head.order, fixture::expected::FIRST_BUILD_CALLS);
        assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);

        set_parameter(&mut saving, 40, "size_mm", 6);
        saving.set_dependencies(30, vec![40]).unwrap();
        saving.set_suppressed(20, true).unwrap();
        saving.set_suppressed(30, true).unwrap();
        saving.set_rollback_marker(Some(20)).unwrap();
        let stored = serde_json::to_string(&saving.authored_graph()).unwrap();
        assert!(mock.take_calls().is_empty());
        assert_eq!(saving.dirty(), &[30, 40].into());
        for id in ids {
            assert!(saving.current_result(id).is_some());
        }
        stored
    };

    let decoded: AuthoredGraph<u64, fixture::Parameters, String> =
        serde_json::from_str(&stored).unwrap();
    let mut loaded = Runtime::<_, _, _, fixture::Output>::from_authored_graph(decoded).unwrap();
    assert_eq!(loaded.authored_order(), ids);
    assert_eq!(loaded.feature(40).unwrap().parameters["size_mm"], 6);
    assert_eq!(loaded.feature(30).unwrap().dependencies, [40]);
    assert_eq!(loaded.rollback_marker(), Some(20));
    assert_eq!(loaded.is_suppressed(20), Some(true));
    assert_eq!(loaded.is_suppressed(30), Some(true));
    assert_eq!(loaded.revision(), 0);
    assert_eq!(loaded.dirty(), &ids.into());
    for id in ids {
        assert!(loaded.current_result(id).is_none());
        assert!(loaded.stale_result(id).is_none());
    }

    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    let at_marker = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(at_marker.dirty, ids.into());
    assert_eq!(at_marker.order, [10, 40]);
    assert_eq!(mock.take_calls(), [10, 40]);
    assert_eq!(
        loaded.current_result(40).unwrap().output,
        fixture::Output::Independent { size_mm: 6 }
    );
    let suppressed = FeatureStatus::Suppressed {
        stale_revision: None,
    };
    assert_eq!(at_marker.statuses[&20], suppressed);
    assert_eq!(
        at_marker.statuses[&30],
        FeatureStatus::BeyondRollback {
            stale_revision: None,
        }
    );

    loaded.set_rollback_marker(None).unwrap();
    let at_head = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(at_head.dirty, [30].into());
    assert!(at_head.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(at_head.statuses[&20], suppressed);
    assert_eq!(at_head.statuses[&30], suppressed);

    loaded.set_suppressed(30, false).unwrap();
    let blocked = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(blocked.dirty, [30].into());
    assert!(blocked.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(
        blocked.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: None,
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );

    loaded.set_suppressed(20, false).unwrap();
    let restored = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(restored.dirty, [20, 30].into());
    assert_eq!(restored.order, [20, 30]);
    assert_eq!(mock.take_calls(), [20, 30]);
    let pad = loaded.current_result(20).unwrap();
    let winner = fixture::expected::HEAD_WINNER;
    assert_eq!(pad.record.scope.revision, loaded.revision());
    assert_eq!(
        restored.references[&30]["rim"].outcome,
        ReferenceOutcome::Resolved {
            entity: pad.record.scope.entity(winner),
        }
    );
    assert_eq!(
        loaded.current_result(30).unwrap().output,
        fixture::Output::Fillet {
            radius_mm: 1,
            rim: winner,
        }
    );
}

#[test]
fn persistence_reload_retries_after_binding_the_saved_evaluator() {
    let saving = fixture::Runtime::new_ordered(fixture::authored_graph()).unwrap();
    let stored = serde_json::to_string(&saving.authored_graph()).unwrap();
    let decoded: AuthoredGraph<u64, fixture::Parameters, String> =
        serde_json::from_str(&stored).unwrap();
    let mut loaded = Runtime::<_, _, _, fixture::Output>::from_authored_graph(decoded).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    let pad = evaluators.remove("pad").unwrap();

    let unbound = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(unbound.dirty, [10, 20, 30, 40].into());
    assert_eq!(unbound.order, [10, 40]);
    assert_eq!(mock.take_calls(), [10, 40]);
    assert_eq!(
        unbound.statuses[&20],
        FeatureStatus::Failed {
            stale_revision: None,
            failure: FeatureFailure::MissingEvaluator { key: "pad".into() },
        }
    );
    assert_eq!(
        unbound.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: None,
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
    assert_eq!(loaded.dirty(), &[20, 30].into());

    evaluators.insert("pad".into(), pad);
    let retry = loaded.rebuild(&mut evaluators).unwrap();
    assert_eq!(retry.dirty, [20, 30].into());
    assert_eq!(retry.order, [20, 30]);
    assert_eq!(mock.take_calls(), [20, 30]);
    for id in [20, 30] {
        assert_eq!(
            retry.statuses[&id],
            FeatureStatus::Current {
                revision: loaded.revision(),
            }
        );
    }

    let revision = loaded.revision();
    let no_op = loaded.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.order.is_empty());
    assert!(mock.take_calls().is_empty());
    assert_eq!(loaded.revision(), revision);
}

#[test]
fn fixture_schedule() {
    // The existing planner takes explicit edges. Include the named input's producer
    // when projecting the authored graph onto that API.
    let mut graph: Vec<_> = fixture::GRAPH
        .iter()
        .map(|feature| {
            let mut dependencies = feature.dependencies.to_vec();
            dependencies.extend(feature.reference.iter().map(|reference| reference.producer));
            (feature.id, dependencies)
        })
        .collect();
    let sketch = fixture::GRAPH[0].id;

    assert_eq!(
        regeneration_order(graph.clone(), [sketch]).unwrap(),
        fixture::expected::DIAMETER_CALLS
    );

    graph.rotate_left(2);
    for (_, dependencies) in &mut graph {
        dependencies.extend_from_within(..);
    }
    assert_eq!(
        regeneration_order(graph, [sketch, sketch]).unwrap(),
        fixture::expected::DIAMETER_CALLS
    );
}

fn restored_historical_recipe() -> ReferenceRecipe<u64> {
    let stored = serde_json::to_string(&capture_historical_recipe()).unwrap();
    serde_json::from_str(&stored).unwrap()
}

fn edited_runtime(recipe: &ReferenceRecipe<u64>) -> fixture::Runtime {
    let mut graph = fixture::authored_graph();
    graph[2].references.get_mut("rim").unwrap().recipe = recipe.clone();
    let mut runtime = fixture::Runtime::new(graph).unwrap();
    set_parameter(&mut runtime, 10, "diameter_mm", fixture::EDITED.diameter_mm);
    runtime
}

#[test]
fn capture_and_resolve_saved_pick() {
    let recipe = capture_historical_recipe();
    let stored = serde_json::to_string(&recipe).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&stored).unwrap(),
        json!({
            "expected_kind": "edge",
            "producer": 20,
            "path": {
                "relation": "generated_from_role",
                "source": { "feature": 10, "role": "circle" }
            },
            "signature": {
                "schema": "pad.rim.centroid_x_um.v1",
                "value": 0
            }
        })
    );
    let restored = serde_json::from_str(&stored).unwrap();
    assert_eq!(recipe, restored);

    let records = fixture::reference_records(&fixture::HEAD);
    let report = resolve_reference(COMMENT_REFERENCE, &restored, |producer| {
        find_result(&records, producer)
    })
    .unwrap();
    assert_eq!(report.reference, COMMENT_REFERENCE);
    assert_eq!(
        report.source,
        RoleRef {
            feature: 10,
            role: fixture::SKETCH_CIRCLE.into(),
        }
    );
    assert_eq!(report.producer, records[1].scope);
    assert_eq!(report.candidates, [fixture::expected::HEAD_WINNER]);
    assert_eq!(
        report.outcome,
        ReferenceOutcome::Resolved {
            entity: records[1].scope.entity(fixture::expected::HEAD_WINNER),
        }
    );
}

#[test]
fn legacy_recipe_omits_the_signature_and_signed_measurements_round_trip() {
    let legacy = json!({
        "expected_kind": "edge",
        "producer": 20,
        "path": {
            "relation": "generated_from_role",
            "source": { "feature": 10, "role": "circle" }
        }
    });
    let recipe: ReferenceRecipe<u64> = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(recipe.signature, None);
    assert_eq!(serde_json::to_value(&recipe).unwrap(), legacy);

    let mut records = fixture::reference_records(&fixture::HISTORICAL);
    let pick = records[1].scope.entity(fixture::expected::HISTORICAL_PICK);
    records[1].signatures.get_mut(&pick.entity).unwrap().value = i64::MIN;
    let signed = capture_reference(pick, |producer| find_result(&records, producer)).unwrap();
    let serialized = serde_json::to_value(&signed).unwrap();
    assert_eq!(serialized["signature"]["value"], json!(i64::MIN));
    assert_eq!(
        serde_json::from_value::<ReferenceRecipe<u64>>(serialized).unwrap(),
        signed
    );
}

#[test]
fn capture_and_resolve_reject_bad_record_scopes_and_provenance() {
    let historical = fixture::reference_records(&fixture::HISTORICAL);
    let mut head = fixture::reference_records(&fixture::HEAD);
    let pick = historical[1]
        .scope
        .entity(fixture::expected::HISTORICAL_PICK);
    assert_eq!(
        capture_reference(pick, |producer| find_result(&head, producer)),
        Err(ReferenceError::WrongRevision {
            pick,
            available: head[1].scope,
        })
    );

    let pick = head[1].scope.entity(fixture::expected::HEAD_WINNER);
    head[1].generated[0].origin.result.revision = fixture::HEAD.id;
    let bad_origin = head[1].generated[0].origin;
    let invalid_origin = ReferenceError::InconsistentProvenance {
        result: ResultScope {
            producer: 20,
            revision: fixture::HEAD.id,
        },
        issue: ProvenanceIssue::InvalidOrigin { origin: bad_origin },
    };
    assert_eq!(
        capture_reference(pick, |producer| find_result(&head, producer)),
        Err(invalid_origin.clone())
    );
    let recipe = capture_historical_recipe();
    assert_eq!(
        resolve_reference(COMMENT_REFERENCE, &recipe, |producer| find_result(
            &head, producer
        )),
        Err(invalid_origin)
    );
}

#[test]
fn capture_and_resolve_lost_continuation() {
    let recipe = capture_historical_recipe();
    let records = fixture::reference_records(&fixture::LOST);
    let report = resolve_reference(COMMENT_REFERENCE, &recipe, |producer| {
        find_result(&records, producer)
    })
    .unwrap();

    assert_eq!(report.reference, COMMENT_REFERENCE);
    assert_eq!(report.producer, records[1].scope);
    assert!(report.candidates.is_empty());
    assert_eq!(
        report.outcome,
        ReferenceOutcome::Lost {
            at: 20,
            last_matched: Some(records[0].scope.entity(fixture::expected::LAST_ORIGIN)),
        }
    );
}

#[test]
fn capture_and_resolve_ambiguous_continuation_in_recorded_order() {
    let recipe = capture_historical_recipe();
    let records = fixture::reference_records(&fixture::SPLIT);
    let replay = |records: &[ResultRecord<u64>]| {
        resolve_reference(COMMENT_REFERENCE, &recipe, |producer| {
            find_result(records, producer)
        })
        .unwrap()
    };
    let report = replay(&records);
    assert_eq!(report.reference, COMMENT_REFERENCE);
    assert_eq!(report.producer, records[1].scope);
    assert_eq!(report.candidates, fixture::expected::SPLIT_CANDIDATES);
    assert_eq!(report.outcome, ReferenceOutcome::Ambiguous { at: 20 });

    let mut records = fixture::reference_records(&fixture::UNIQUE_SPLIT);
    let picked_piece = records[1]
        .scope
        .entity(fixture::expected::SPLIT_CANDIDATES[0]);
    assert_eq!(
        capture_reference(picked_piece, |producer| find_result(&records, producer)),
        Err(ReferenceError::UnsupportedCapture { pick: picked_piece })
    );
    records[1].generated.reverse();
    let reversed = replay(&records);
    assert_eq!(reversed.candidates, [83, 82]);
    assert_eq!(
        reversed.outcome,
        ReferenceOutcome::Resolved {
            entity: records[1].scope.entity(fixture::expected::SPLIT_WINNER),
        }
    );
}

#[test]
fn rebuild_rejects_disconnected_reference_cycle_before_dispatch() {
    let mut graph = fixture::authored_graph();
    let mut reference = graph[2].references["rim"].clone();
    reference.recipe.producer = 50;
    let ReferencePath::GeneratedFromRole { source } = &mut reference.recipe.path;
    source.feature = 80;
    let independent = graph[3].clone();
    graph.extend([
        fixture::AuthoredFeature {
            id: 70,
            dependencies: vec![60],
            ..independent.clone()
        },
        fixture::AuthoredFeature {
            id: 60,
            references: [("rim".into(), reference)].into(),
            ..independent.clone()
        },
        fixture::AuthoredFeature {
            id: 50,
            dependencies: vec![60, 80],
            ..independent.clone()
        },
        fixture::AuthoredFeature {
            id: 80,
            ..independent
        },
    ]);

    let mock = fixture::Mock::default();
    let attempt =
        fixture::Runtime::new(graph).map(|mut runtime| runtime.rebuild(&mut mock.evaluators()));
    assert_eq!(
        attempt,
        Err(GraphError::Cycle {
            blocked: vec![50, 60, 70]
        })
    );
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
}

fn result_without_revisions(runtime: &fixture::Runtime, feature: u64) -> ResultRecord<u64> {
    let mut record = runtime.current_result(feature).unwrap().record.clone();
    for generated in &mut record.generated {
        let scope = generated.origin.result;
        assert_eq!(
            scope,
            runtime.current_result(scope.producer).unwrap().record.scope
        );
        generated.origin.result.revision = 0;
    }
    assert_eq!(record.scope.producer, feature);
    record.scope.revision = 0;
    record
}

fn assert_same_current_results(runtime: &fixture::Runtime, fresh: &fixture::Runtime) {
    for feature in &fixture::GRAPH {
        assert_eq!(
            runtime.current_result(feature.id).unwrap().output,
            fresh.current_result(feature.id).unwrap().output
        );
        assert_eq!(
            result_without_revisions(runtime, feature.id),
            result_without_revisions(fresh, feature.id)
        );
    }
}

#[test]
fn merged_lineage_replays_both_picks_through_incremental_and_fresh_runs() {
    let mock = fixture::Mock::default();
    let (mut runtime, incremental) = fixture::replay_merged_lineage(&mock);
    let mut evaluators = mock.evaluators();

    let revision = runtime.revision();
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.references.is_empty());
    assert_eq!(no_op.order, fixture::expected::NO_OP_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
    assert_eq!(runtime.revision(), revision);

    let authored = fixture::GRAPH
        .iter()
        .map(|entry| runtime.feature(entry.id).unwrap().clone());
    let mut fresh = fixture::Runtime::new(authored).unwrap();
    let fresh_report = fresh.rebuild(&mut evaluators).unwrap();
    assert_eq!(fresh_report.order, fixture::expected::FIRST_BUILD_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_same_current_results(&runtime, &fresh);

    let winner = fixture::expected::MERGED_WINNER;
    let unrelated = fixture::expected::MERGED_UNRELATED_EDGE;
    assert_ne!(
        incremental.references[&30]["rim"].producer.revision,
        fresh_report.references[&30]["rim"].producer.revision
    );
    for (model, report) in [(&runtime, incremental), (&fresh, fresh_report)] {
        let pad = &model.current_result(20).unwrap().record;
        let fillet = model.feature(30).unwrap();
        assert!(!pad.signatures.contains_key(&winner));
        assert_eq!(pad.inventory[&unrelated], "edge");
        assert_eq!(
            fillet.references["rim"].recipe.signature.as_ref(),
            Some(&pad.signatures[&unrelated])
        );
        assert_eq!(report.references[&30].len(), fixture::MERGE_PICKS.len());
        for (name, id, role, _) in fixture::MERGE_PICKS {
            assert_eq!(
                report.references[&30][name],
                ReferenceReport {
                    reference: id,
                    producer: pad.scope,
                    source: RoleRef {
                        feature: 10,
                        role: role.into()
                    },
                    candidates: vec![winner],
                    outcome: ReferenceOutcome::Resolved {
                        entity: pad.scope.entity(winner)
                    },
                },
                "{report:#?}"
            );
        }
        assert_eq!(
            model.current_result(30).unwrap().output,
            fixture::Output::TwoRimFillet {
                radius_mm: 1,
                rim: winner,
                other_rim: winner
            }
        );
    }
}

#[test]
fn rebuild_replays_historical_pick_through_incremental_and_fresh_runs() {
    let mock = fixture::Mock::default();
    let (mut runtime, rebuilt) = fixture::replay_widen_comment(&mock);
    let mut evaluators = mock.evaluators();
    let claim = &rebuilt.references[&30]["rim"];
    assert_eq!(claim.reference, fixture::FILLET_REFERENCE);
    assert_ne!(claim.reference, COMMENT_REFERENCE);
    let pad = &runtime.current_result(20).unwrap().record;
    assert!(
        pad.inventory
            .contains_key(&fixture::expected::UNRELATED_EDGE)
    );
    assert_eq!(claim.producer, pad.scope);
    assert_eq!(claim.candidates, [fixture::expected::EDITED_WINNER]);
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: pad.scope.entity(fixture::expected::EDITED_WINNER)
        }
    );
    assert_eq!(
        runtime.current_result(30).unwrap().output,
        fixture::Output::Fillet {
            radius_mm: 1,
            rim: fixture::expected::EDITED_WINNER
        }
    );

    let authored = fixture::GRAPH
        .iter()
        .map(|entry| runtime.feature(entry.id).unwrap().clone());
    let mut fresh = fixture::Runtime::new(authored).unwrap();
    let fresh_report = fresh.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_same_current_results(&runtime, &fresh);
    let fresh_claim = &fresh_report.references[&30]["rim"];
    assert_eq!(claim.reference, fresh_claim.reference);
    assert_eq!(claim.source, fresh_claim.source);
    assert_eq!(claim.candidates, fresh_claim.candidates);
    let fresh_pad = &fresh.current_result(20).unwrap().record;
    assert_eq!(fresh_claim.producer, fresh_pad.scope);
    assert_ne!(claim.producer.revision, fresh_claim.producer.revision);
    assert_eq!(
        fresh_claim.outcome,
        ReferenceOutcome::Resolved {
            entity: fresh_pad.scope.entity(fixture::expected::EDITED_WINNER)
        }
    );

    set_parameter(&mut runtime, 30, "radius_mm", 2);
    let radius_only = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(radius_only.order, fixture::expected::RADIUS_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::RADIUS_CALLS);
    assert_eq!(radius_only.references[&30]["rim"], *claim);
    assert_eq!(
        runtime.current_result(30).unwrap().output,
        fixture::Output::Fillet {
            radius_mm: 2,
            rim: fixture::expected::EDITED_WINNER
        }
    );

    let revision = runtime.revision();
    set_parameter(&mut runtime, 30, "radius_mm", 2);
    let no_op = runtime.rebuild(&mut evaluators).unwrap();
    assert!(no_op.dirty.is_empty());
    assert!(no_op.references.is_empty());
    assert_eq!(no_op.order, fixture::expected::NO_OP_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
    assert_eq!(runtime.revision(), revision);
}

#[test]
fn pad_only_rebuild_and_comment_resolve_the_same_unique_split() {
    let recipe = restored_historical_recipe();
    let mut runtime = edited_runtime(&recipe);
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let independent = runtime.current_result(40).unwrap().clone();
    let old_pad = &runtime.current_result(20).unwrap().record;
    let winner = fixture::expected::EDITED_WINNER;
    let saved = recipe.signature.as_ref().unwrap();
    assert_eq!(old_pad.signatures[&winner].schema, saved.schema);
    assert_ne!(old_pad.signatures[&winner].value, saved.value);
    assert_eq!(
        runtime.resolve(COMMENT_REFERENCE, &recipe).unwrap().outcome,
        ReferenceOutcome::Resolved {
            entity: old_pad.scope.entity(winner)
        }
    );
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);

    set_parameter(
        &mut runtime,
        20,
        "height_mm",
        fixture::UNIQUE_SPLIT.height_mm,
    );
    let incremental = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(incremental.dirty, [20, 30].into());
    assert_eq!(incremental.order, fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(runtime.current_result(40), Some(&independent));

    let authored = fixture::GRAPH
        .iter()
        .map(|entry| runtime.feature(entry.id).unwrap().clone());
    let mut fresh = fixture::Runtime::new(authored).unwrap();
    let fresh_report = fresh.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_same_current_results(&runtime, &fresh);
    for (model, report) in [(&runtime, incremental), (&fresh, fresh_report)] {
        let claim = &report.references[&30]["rim"];
        let pad = &model.current_result(20).unwrap().record;
        assert_eq!(claim.reference, fixture::FILLET_REFERENCE);
        assert_eq!(claim.producer, pad.scope);
        assert_eq!(claim.candidates, fixture::expected::SPLIT_CANDIDATES);
        assert_eq!(
            claim.outcome,
            ReferenceOutcome::Resolved {
                entity: pad.scope.entity(fixture::expected::SPLIT_WINNER),
            }
        );
        assert_eq!(
            model.current_result(30).unwrap().output,
            fixture::Output::Fillet {
                radius_mm: 1,
                rim: fixture::expected::SPLIT_WINNER
            }
        );
    }

    let claim = fixture::apply_widen_comment(&mut runtime, &recipe);
    assert_eq!(claim.reference, COMMENT_REFERENCE);
    assert_eq!(claim.candidates, fixture::expected::SPLIT_CANDIDATES);
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: runtime
                .current_result(20)
                .unwrap()
                .record
                .scope
                .entity(fixture::expected::SPLIT_WINNER),
        }
    );
    assert_eq!(runtime.feature(10).unwrap().parameters["diameter_mm"], 14);
    assert_eq!(runtime.dirty(), &[10].into());
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
}

#[test]
fn weak_provenance_preserves_order_and_blocks_the_fillet_until_restored() {
    let variants = replay::variants();
    let variant = |name| variants.iter().find(|row| row.name == name).unwrap();
    let edited = variant("edited");
    let weak = variant("weak_provenance");
    let mock = fixture::Mock::default();
    let (mut runtime, head) = replay::incremental(&mock, edited, fixture::authored_graph());
    replay::assert_report(&runtime, &head, edited);
    let [sketch, fillet, independent] =
        [10, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());
    assert_eq!(
        fillet.output,
        fixture::Output::Fillet {
            radius_mm: 1,
            rim: fixture::expected::EDITED_WINNER,
        }
    );
    assert_eq!(sketch.record.roles[fixture::SKETCH_CIRCLE], 9);
    assert_eq!(sketch.record.roles["other"], 11);

    let mut evaluators = mock.evaluators();
    set_parameter(&mut runtime, 20, "height_mm", weak.height_mm);
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.dirty, [20, 30].into());
    assert_eq!(report.order, weak.incremental_calls);
    assert_eq!(mock.take_calls(), weak.incremental_calls);
    let outputs = replay::assert_report(&runtime, &report, weak);
    assert_eq!(runtime.current_result(10), Some(&sketch));
    assert_eq!(runtime.current_result(40), Some(&independent));
    assert_eq!(runtime.stale_result(30), Some(&fillet));
    assert_eq!(runtime.dirty(), &[30].into());

    let pad = &runtime.current_result(20).unwrap().record;
    assert_eq!(
        pad.generated,
        [(11, 83), (9, 83), (9, 86), (9, 82), (9, 83), (11, 92)].map(|(origin, output)| {
            Generated {
                origin: sketch.record.scope.entity(origin),
                outputs: vec![output],
            }
        })
    );
    let recipe = capture_historical_recipe();
    assert_eq!(pad.inventory[&86], "face");
    assert_eq!(pad.signatures.len(), 3);
    for edge in [83, 82, 92] {
        assert_eq!(pad.inventory[&edge], recipe.expected_kind);
        assert_eq!(pad.signatures.get(&edge), recipe.signature.as_ref());
    }

    let precise_pad = fixture::precise_weak_provenance(pad);
    assert_eq!(precise_pad.inventory, pad.inventory);
    assert_eq!(precise_pad.signatures, pad.signatures);
    let records = [sketch.record, precise_pad];
    let control = resolve_reference(fixture::FILLET_REFERENCE, &recipe, |id| {
        find_result(&records, id)
    })
    .unwrap();
    assert_eq!(
        control,
        ReferenceReport {
            candidates: vec![82],
            outcome: ReferenceOutcome::Resolved {
                entity: pad.scope.entity(82),
            },
            ..report.references[&30]["rim"].clone()
        }
    );

    let parameters = [10, 20, 30, 40].map(|id| runtime.feature(id).unwrap().parameters.clone());
    let revision = runtime.revision();
    let comment = fixture::apply_widen_comment(&mut runtime, &recipe);
    assert_eq!(
        comment,
        ReferenceReport {
            reference: COMMENT_REFERENCE,
            ..report.references[&30]["rim"].clone()
        }
    );
    assert_eq!(
        [10, 20, 30, 40].map(|id| runtime.feature(id).unwrap().parameters.clone()),
        parameters
    );
    assert_eq!(runtime.revision(), revision);
    assert_eq!(runtime.dirty(), &[30].into());
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);

    let mut fresh = fixture::Runtime::from_authored_graph(runtime.authored_graph()).unwrap();
    let fresh_mock = fixture::Mock::default();
    let fresh_report = fresh.rebuild(&mut fresh_mock.evaluators()).unwrap();
    assert_eq!(fresh_report.dirty, [10, 20, 30, 40].into());
    assert_eq!(fresh_report.order, weak.fresh_calls);
    assert_eq!(fresh_mock.take_calls(), weak.fresh_calls);
    assert_eq!(replay::assert_report(&fresh, &fresh_report, weak), outputs);
    assert!(fresh.stale_result(30).is_none());

    set_parameter(&mut runtime, 20, "height_mm", edited.height_mm);
    let restored = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(restored.dirty, [20, 30].into());
    assert_eq!(restored.order, fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::PAD_HEIGHT_CALLS);
    replay::assert_report(&runtime, &restored, edited);
    assert_eq!(runtime.current_result(30).unwrap().output, fillet.output);
    assert!(runtime.stale_result(30).is_none());
}

#[test]
fn partial_results_commit_independent_work_and_retry_the_failed_branch() {
    let mut runtime = fixture::Runtime::new(fixture::authored_graph()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let [sketch, pad, fillet, independent] =
        [10, 20, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());

    set_parameter(&mut runtime, 20, "height_mm", fixture::HISTORICAL.height_mm);
    set_parameter(&mut runtime, 40, "size_mm", 6);
    mock.fail_next_pad();
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.dirty, [20, 30, 40].into());
    assert_eq!(report.order, fixture::expected::FAILED_PAD_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::FAILED_PAD_CALLS);
    assert_eq!(
        report.statuses[&20],
        FeatureStatus::Failed {
            stale_revision: Some(pad.record.scope.revision),
            failure: FeatureFailure::Evaluation(fixture::Failure::PadRejected),
        }
    );
    assert_eq!(
        report.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet.record.scope.revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
    assert_eq!(runtime.stale_result(20), Some(&pad));
    assert_eq!(runtime.stale_result(30), Some(&fillet));
    assert!(runtime.current_result(20).is_none());
    assert!(runtime.current_result(30).is_none());
    assert!(report.references.is_empty());
    assert_eq!(
        runtime.resolve(COMMENT_REFERENCE, &capture_historical_recipe()),
        Err(ReferenceError::MissingResult { producer: 20 })
    );
    assert_eq!(runtime.current_result(10), Some(&sketch));
    assert_eq!(
        report.statuses[&10],
        FeatureStatus::Current {
            revision: sketch.record.scope.revision
        }
    );
    assert!(runtime.stale_result(40).is_none());
    let updated = runtime.current_result(40).unwrap().clone();
    assert_eq!(updated.output, fixture::Output::Independent { size_mm: 6 });
    assert!(updated.record.scope.revision > independent.record.scope.revision);
    assert_eq!(
        report.statuses[&40],
        FeatureStatus::Current {
            revision: updated.record.scope.revision
        }
    );
    assert_eq!(runtime.dirty(), &[20, 30].into());

    let retry = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(retry.dirty, [20, 30].into());
    assert_eq!(retry.order, fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(runtime.current_result(40), Some(&updated));
    assert!(runtime.dirty().is_empty());
    for id in [20, 30] {
        assert!(runtime.stale_result(id).is_none());
        assert_eq!(
            retry.statuses[&id],
            FeatureStatus::Current {
                revision: runtime.revision()
            }
        );
    }
    assert_eq!(
        runtime.current_result(30).unwrap().output,
        fixture::Output::Fillet {
            radius_mm: 1,
            rim: fixture::expected::HISTORICAL_PICK
        }
    );
}

#[test]
fn rebuild_rejects_an_evaluator_signature_for_an_unknown_entity() {
    let mut runtime = fixture::Runtime::new(fixture::authored_graph()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    let pad = runtime.current_result(20).unwrap().clone();
    let fillet_revision = runtime.current_result(30).unwrap().record.scope.revision;

    let unknown = 999;
    let mut evaluate_pad = evaluators.remove("pad").unwrap();
    evaluators.insert(
        "pad".into(),
        Box::new(move |input| {
            let mut evaluated = evaluate_pad(input)?;
            evaluated.signatures.insert(
                unknown,
                Signature {
                    schema: fixture::RIM_SIGNATURE_SCHEMA.into(),
                    value: 0,
                },
            );
            Ok(evaluated)
        }),
    );

    set_parameter(&mut runtime, 20, "height_mm", fixture::HISTORICAL.height_mm);
    let report = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(report.order, [20]);
    assert_eq!(
        report.statuses[&20],
        FeatureStatus::Failed {
            stale_revision: Some(pad.record.scope.revision),
            failure: FeatureFailure::InvalidResult(ReferenceError::InconsistentProvenance {
                result: ResultScope {
                    producer: 20,
                    revision: runtime.revision(),
                },
                issue: ProvenanceIssue::UnknownSignatureEntity { entity: unknown },
            }),
        }
    );
    assert!(runtime.current_result(20).is_none());
    assert_eq!(runtime.stale_result(20), Some(&pad));
    assert_eq!(
        report.statuses[&30],
        FeatureStatus::Blocked {
            stale_revision: Some(fillet_revision),
            reason: BlockReason::Upstream { features: vec![20] },
        }
    );
}

#[test]
fn partial_results_discard_interrupted_work_and_retry_from_the_snapshot() {
    let graph = fixture::authored_graph();
    let mut runtime = fixture::Runtime::new(graph.clone()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let before = [10, 20, 30, 40].map(|id| runtime.current_result(id).unwrap().clone());
    let revision = runtime.revision();

    set_parameter(&mut runtime, 10, "diameter_mm", fixture::EDITED.diameter_mm);
    mock.interrupt_next_pad();
    assert_eq!(
        runtime.rebuild(&mut evaluators),
        Err(RebuildError::Interrupted { feature: 20 })
    );
    assert_eq!(mock.take_calls(), fixture::expected::INTERRUPTED_CALLS);
    assert_eq!(runtime.revision(), revision);
    for result in &before {
        let id = result.record.scope.producer;
        assert_eq!(runtime.current_result(id), Some(result));
        assert!(runtime.stale_result(id).is_none());
    }
    assert_eq!(runtime.dirty(), &[10].into());
    assert_eq!(runtime.feature(10).unwrap().parameters["diameter_mm"], 12);

    let retry = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(retry.order, fixture::expected::DIAMETER_CALLS);
    assert_eq!(mock.take_calls(), fixture::expected::DIAMETER_CALLS);
    assert_eq!(runtime.revision(), revision + 1);
    assert!(runtime.dirty().is_empty());
    let mut fresh = fixture::Runtime::new(graph).unwrap();
    set_parameter(&mut fresh, 10, "diameter_mm", fixture::EDITED.diameter_mm);
    let fresh_report = fresh.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    assert_same_current_results(&runtime, &fresh);
    for (model, report) in [(&runtime, retry), (&fresh, fresh_report)] {
        let claim = &report.references[&30]["rim"];
        assert_eq!(claim.reference, fixture::FILLET_REFERENCE);
        assert_eq!(claim.candidates, [fixture::expected::EDITED_WINNER]);
        assert_eq!(
            claim.outcome,
            ReferenceOutcome::Resolved {
                entity: model
                    .current_result(20)
                    .unwrap()
                    .record
                    .scope
                    .entity(fixture::expected::EDITED_WINNER),
            }
        );
    }
}

#[test]
fn partial_results_keep_lost_and_ambiguous_reference_claims() {
    let recipe = restored_historical_recipe();
    let mut runtime = edited_runtime(&recipe);
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let fillet = runtime.current_result(30).unwrap().clone();
    let origin = runtime
        .current_result(10)
        .unwrap()
        .record
        .scope
        .entity(fixture::expected::LAST_ORIGIN);

    for (head, candidates, outcome) in [
        (
            fixture::LOST,
            &[][..],
            ReferenceOutcome::Lost {
                at: 20,
                last_matched: Some(origin),
            },
        ),
        (
            fixture::SPLIT,
            fixture::expected::SPLIT_CANDIDATES,
            ReferenceOutcome::Ambiguous { at: 20 },
        ),
    ] {
        set_parameter(&mut runtime, 20, "height_mm", head.height_mm);
        let report = runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(report.order, fixture::expected::UNRESOLVED_PAD_CALLS);
        assert_eq!(mock.take_calls(), fixture::expected::UNRESOLVED_PAD_CALLS);
        assert_eq!(
            report.statuses[&30],
            FeatureStatus::Blocked {
                stale_revision: Some(fillet.record.scope.revision),
                reason: BlockReason::UnresolvedReference { name: "rim".into() },
            }
        );
        let claim = &report.references[&30]["rim"];
        let pad = &runtime.current_result(20).unwrap().record;
        assert_eq!(claim.reference, fixture::FILLET_REFERENCE);
        assert_eq!(claim.producer, pad.scope);
        assert_eq!(claim.candidates, candidates);
        assert_eq!(claim.outcome, outcome);
        if candidates.is_empty() {
            let unrelated = fixture::expected::UNRELATED_EDGE;
            assert_eq!(pad.inventory[&unrelated], recipe.expected_kind);
            assert_eq!(pad.signatures.get(&unrelated), recipe.signature.as_ref());
        }
        assert_eq!(runtime.stale_result(30), Some(&fillet));
        assert!(runtime.current_result(30).is_none());
        assert_eq!(runtime.dirty(), &[30].into());

        let before = fixture::GRAPH
            .each_ref()
            .map(|feature| runtime.feature(feature.id).unwrap().parameters.clone());
        let revision = runtime.revision();
        let comment = fixture::apply_widen_comment(&mut runtime, &recipe);
        assert_eq!(comment.reference, COMMENT_REFERENCE);
        assert_eq!(comment.producer, claim.producer);
        assert_eq!(comment.candidates, candidates);
        assert_eq!(comment.outcome, outcome);
        for (feature, parameters) in fixture::GRAPH.iter().zip(before) {
            assert_eq!(runtime.feature(feature.id).unwrap().parameters, parameters);
        }
        assert_eq!(runtime.revision(), revision);
        assert_eq!(runtime.dirty(), &[30].into());
        assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);
    }
}

#[test]
fn split_requires_compatible_signatures_and_exactly_one_match() {
    let schema = fixture::RIM_SIGNATURE_SCHEMA;
    for (case, saved, left, right) in [
        (
            "neither matches",
            true,
            Some((schema, -600)),
            Some((schema, 1)),
        ),
        (
            "no saved signature",
            false,
            Some((schema, -600)),
            Some((schema, 0)),
        ),
        ("missing candidate", true, None, Some((schema, 0))),
        (
            "incompatible candidate",
            true,
            Some((schema, 0)),
            Some(("other", 0)),
        ),
    ] {
        let mut recipe = restored_historical_recipe();
        if !saved {
            recipe.signature = None;
        }
        let mut runtime = edited_runtime(&recipe);
        let mock = fixture::Mock::default();
        let mut evaluators = mock.evaluators();
        runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(
            mock.take_calls(),
            fixture::expected::FIRST_BUILD_CALLS,
            "{case}"
        );
        let fillet_revision = runtime.current_result(30).unwrap().record.scope.revision;

        let mut evaluate_pad = evaluators.remove("pad").unwrap();
        evaluators.insert(
            "pad".into(),
            Box::new(move |input| {
                let mut evaluated = evaluate_pad(input)?;
                evaluated.signatures = fixture::expected::SPLIT_CANDIDATES
                    .iter()
                    .copied()
                    .zip([left, right])
                    .filter_map(|(entity, measurement)| {
                        let (schema, value) = measurement?;
                        Some((
                            entity,
                            Signature {
                                schema: schema.into(),
                                value,
                            },
                        ))
                    })
                    .collect();
                Ok(evaluated)
            }),
        );

        set_parameter(
            &mut runtime,
            20,
            "height_mm",
            fixture::UNIQUE_SPLIT.height_mm,
        );
        let report = runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(
            report.order,
            fixture::expected::UNRESOLVED_PAD_CALLS,
            "{case}"
        );
        assert_eq!(
            mock.take_calls(),
            fixture::expected::UNRESOLVED_PAD_CALLS,
            "{case}"
        );
        assert_eq!(
            report.statuses[&30],
            FeatureStatus::Blocked {
                stale_revision: Some(fillet_revision),
                reason: BlockReason::UnresolvedReference { name: "rim".into() },
            },
            "{case}"
        );
        let claim = &report.references[&30]["rim"];
        let comment = runtime.resolve(COMMENT_REFERENCE, &recipe).unwrap();
        assert_eq!(claim.reference, fixture::FILLET_REFERENCE, "{case}");
        assert_eq!(comment.reference, COMMENT_REFERENCE, "{case}");
        assert_eq!(
            claim.candidates,
            fixture::expected::SPLIT_CANDIDATES,
            "{case}"
        );
        assert_eq!(comment.candidates, claim.candidates, "{case}");
        assert_eq!(
            claim.outcome,
            ReferenceOutcome::Ambiguous { at: 20 },
            "{case}"
        );
        assert_eq!(comment.outcome, claim.outcome, "{case}");
        assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS, "{case}");
    }
}
