use estema::GraphError;
use estema::reference::{
    ProvenanceIssue, ReferenceError, ReferenceOutcome, ReferencePath, ReferenceRecipe,
    ResultRecord, ResultScope, RoleRef, capture_reference, resolve_reference,
};
use estema::regeneration_order;
use estema::runtime::{BlockReason, FeatureFailure, FeatureStatus, RebuildError};
use serde_json::json;

#[path = "fixtures/first_referenced_fillet.rs"]
mod fixture;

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

const COMMENT_REFERENCE: &str = "widen pad comment";

fn find_result(records: &[ResultRecord<u64>], producer: u64) -> Option<&ResultRecord<u64>> {
    records
        .iter()
        .find(|record| record.scope.producer == producer)
}

fn capture_historical_recipe() -> ReferenceRecipe<u64> {
    let records = fixture::reference_records(&fixture::HISTORICAL);
    let pick = records[1].scope.entity(fixture::expected::HISTORICAL_PICK);
    capture_reference(pick, |producer| find_result(&records, producer)).unwrap()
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
    let mut records = fixture::reference_records(&fixture::SPLIT);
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

    let picked_piece = records[1]
        .scope
        .entity(fixture::expected::SPLIT_CANDIDATES[0]);
    assert_eq!(
        capture_reference(picked_piece, |producer| find_result(&records, producer)),
        Err(ReferenceError::UnsupportedCapture { pick: picked_piece })
    );
    records[1].generated.reverse();
    assert_eq!(replay(&records).candidates, [83, 82]);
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

fn set_parameter(runtime: &mut fixture::Runtime, feature: u64, key: &str, value: u32) {
    let mut parameters = runtime.feature(feature).unwrap().parameters.clone();
    *parameters.get_mut(key).unwrap() = value;
    runtime.set_parameters(feature, parameters).unwrap();
}

fn apply_widen_comment(runtime: &mut fixture::Runtime, recipe: &ReferenceRecipe<u64>) {
    let claim = runtime.resolve(COMMENT_REFERENCE, recipe).unwrap();
    assert_eq!(claim.reference, COMMENT_REFERENCE);
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: runtime
                .current_result(20)
                .unwrap()
                .record
                .scope
                .entity(fixture::expected::HEAD_WINNER),
        }
    );
    // The consumer interprets the sketch role and the comment text.
    let RoleRef { feature, role } = claim.source;
    assert_eq!((feature, role.as_str()), (10, fixture::SKETCH_CIRCLE));
    let key = "diameter_mm";
    let diameter = runtime.feature(feature).unwrap().parameters[key];
    set_parameter(runtime, feature, key, diameter + 2);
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
fn rebuild_replays_historical_pick_through_incremental_and_fresh_runs() {
    let mut graph = fixture::authored_graph();
    graph[1]
        .parameters
        .insert("height_mm".into(), fixture::HISTORICAL.height_mm);
    graph.rotate_left(2);
    graph
        .iter_mut()
        .for_each(|feature| feature.dependencies.extend_from_within(..));
    let mut runtime = fixture::Runtime::new(graph).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let retained = [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone());
    assert_eq!(retained, fixture::reference_records(&fixture::HISTORICAL));

    set_parameter(&mut runtime, 20, "height_mm", fixture::HEAD.height_mm);
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::PAD_HEIGHT_CALLS);
    assert_eq!(
        [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone()),
        fixture::reference_records(&fixture::HEAD)
    );
    assert!(runtime.dirty().is_empty());
    let head_state = (
        runtime.revision(),
        runtime.rollback_marker(),
        runtime.dirty().clone(),
    );
    let independent = runtime.current_result(40).unwrap().clone();

    let pick = retained[1].scope.entity(fixture::expected::HISTORICAL_PICK);
    let recipe = capture_reference(pick, |producer| find_result(&retained, producer)).unwrap();
    let serialized = serde_json::to_string(&recipe).unwrap();
    drop(retained);
    let restored = serde_json::from_str(&serialized).unwrap();
    assert_eq!(recipe, restored);
    assert_eq!(
        head_state,
        (
            runtime.revision(),
            runtime.rollback_marker(),
            runtime.dirty().clone()
        )
    );
    assert_eq!(mock.take_calls(), fixture::expected::NO_OP_CALLS);

    apply_widen_comment(&mut runtime, &restored);
    assert_eq!(runtime.feature(10).unwrap().parameters["diameter_mm"], 12);
    assert_eq!(
        runtime.feature(30).unwrap().references["rim"].recipe,
        restored
    );
    let rebuilt = runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(rebuilt.order, fixture::expected::DIAMETER_CALLS);
    assert_eq!(rebuilt.dirty, [10, 20, 30].into());
    assert_eq!(mock.take_calls(), fixture::expected::DIAMETER_CALLS);
    assert_eq!(
        [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone()),
        fixture::reference_records(&fixture::EDITED)
    );
    assert_eq!(runtime.current_result(40).unwrap(), &independent);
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
    let mut runtime = fixture::Runtime::new(fixture::authored_graph()).unwrap();
    let mock = fixture::Mock::default();
    let mut evaluators = mock.evaluators();
    runtime.rebuild(&mut evaluators).unwrap();
    assert_eq!(mock.take_calls(), fixture::expected::FIRST_BUILD_CALLS);
    let fillet = runtime.current_result(30).unwrap().clone();
    set_parameter(&mut runtime, 10, "diameter_mm", fixture::EDITED.diameter_mm);

    for (height, calls, candidates, ambiguous) in [
        (
            fixture::LOST.height_mm,
            fixture::expected::LOST_CALLS,
            &[][..],
            false,
        ),
        (
            fixture::SPLIT.height_mm,
            fixture::expected::SPLIT_CALLS,
            fixture::expected::SPLIT_CANDIDATES,
            true,
        ),
    ] {
        set_parameter(&mut runtime, 20, "height_mm", height);
        let report = runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(report.order, calls);
        assert_eq!(mock.take_calls(), calls);
        assert_eq!(
            report.statuses[&30],
            FeatureStatus::Blocked {
                stale_revision: Some(fillet.record.scope.revision),
                reason: BlockReason::UnresolvedReference { name: "rim".into() },
            }
        );
        let claim = &report.references[&30]["rim"];
        assert_eq!(claim.reference, fixture::FILLET_REFERENCE);
        assert_eq!(
            claim.producer,
            runtime.current_result(20).unwrap().record.scope
        );
        assert_eq!(claim.candidates, candidates);
        assert_eq!(
            claim.outcome,
            if ambiguous {
                ReferenceOutcome::Ambiguous { at: 20 }
            } else {
                let sketch = &runtime.current_result(10).unwrap().record;
                ReferenceOutcome::Lost {
                    at: 20,
                    last_matched: Some(sketch.scope.entity(fixture::expected::LAST_ORIGIN)),
                }
            }
        );
        assert_eq!(runtime.stale_result(30), Some(&fillet));
        assert!(runtime.current_result(30).is_none());
        assert_eq!(runtime.dirty(), &[30].into());
    }
}
