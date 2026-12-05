use estema::reference::{
    ProvenanceIssue, ReferenceError, ReferenceOutcome, ReferenceRecipe, ResultRecord, ResultScope,
    RoleRef, capture_reference, resolve_reference,
};
use estema::regeneration_order;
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
