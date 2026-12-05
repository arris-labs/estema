use estema::reference::{ProvenanceIssue, ReferenceError, ReferenceOutcome};
use estema_check::{CheckError, check_reference};

// The core integration test also uses this adapter, including its retry helpers.
#[allow(dead_code)]
#[path = "../../../tests/fixtures/first_referenced_fillet.rs"]
mod fixture;

#[test]
fn checks_the_edited_rim_against_the_records_used_for_replay() {
    let mock = fixture::Mock::default();
    let (runtime, report) = fixture::replay_widen_comment(&mock);
    let input = &runtime.feature(30).unwrap().references["rim"];
    let claim = &report.references[&30]["rim"];
    let records = [10, 20].map(|id| runtime.current_result(id).unwrap().record.clone());
    let pad = &records[1];
    let unrelated = fixture::expected::UNRELATED_EDGE;
    let trace = || {
        format!(
            "input {input:#?}\nrecords {records:#?}\ndirty {:?}\nevaluation order {:?}\nstatuses {:#?}\nclaim {claim:#?}",
            report.dirty, report.order, report.statuses,
        )
    };
    let check = |claim| {
        check_reference(
            &input.id,
            &input.recipe,
            |id| fixture::find_result(&records, id),
            claim,
        )
    };

    assert_eq!(
        report.order,
        fixture::expected::DIAMETER_CALLS,
        "{}",
        trace()
    );
    assert_eq!(
        pad.inventory[&unrelated],
        input.recipe.expected_kind,
        "{}",
        trace()
    );
    assert_eq!(check(claim), Ok(()), "{}", trace());
    let mismatch = Err(CheckError::Mismatch {
        expected: Box::new(claim.clone()),
    });

    let mut wrong_winner = claim.clone();
    wrong_winner.outcome = ReferenceOutcome::Resolved {
        entity: pad.scope.entity(unrelated),
    };
    assert_eq!(
        check(&wrong_winner),
        mismatch,
        "{}\nmodified claim {wrong_winner:#?}",
        trace()
    );

    let mut wrong_candidates = claim.clone();
    wrong_candidates.candidates.push(unrelated);
    assert_eq!(
        check(&wrong_candidates),
        mismatch,
        "{}\nmodified claim {wrong_candidates:#?}",
        trace()
    );

    let mut wrong_scope = claim.clone();
    wrong_scope.producer.revision -= 1;
    assert_eq!(
        check(&wrong_scope),
        mismatch,
        "{}\nmodified claim {wrong_scope:#?}",
        trace()
    );

    let mut wrong_reference = claim.clone();
    wrong_reference.reference = fixture::COMMENT_REFERENCE;
    assert_eq!(
        check(&wrong_reference),
        mismatch,
        "{}\nmodified claim {wrong_reference:#?}",
        trace()
    );

    let mut wrong_records = records.clone();
    wrong_records[1].generated[0].origin.result.revision -= 1;
    let error = CheckError::InvalidRecords(ReferenceError::InconsistentProvenance {
        result: pad.scope,
        issue: ProvenanceIssue::InvalidOrigin {
            origin: wrong_records[1].generated[0].origin,
        },
    });
    assert_eq!(
        check_reference(
            &input.id,
            &input.recipe,
            |id| fixture::find_result(&wrong_records, id),
            claim,
        ),
        Err(error),
        "{}\nmodified records {wrong_records:#?}",
        trace(),
    );
}

#[test]
fn checks_lost_blame_and_the_order_of_ambiguous_candidates() {
    let mock = fixture::Mock::default();
    let (mut runtime, _) = fixture::replay_widen_comment(&mock);
    let mut evaluators = mock.evaluators();

    for (variant, candidates, outcome) in [
        (
            fixture::LOST,
            &[][..],
            ReferenceOutcome::Lost {
                at: 20,
                last_matched: Some(
                    runtime
                        .current_result(10)
                        .unwrap()
                        .record
                        .scope
                        .entity(fixture::expected::LAST_ORIGIN),
                ),
            },
        ),
        (
            fixture::SPLIT,
            fixture::expected::SPLIT_CANDIDATES,
            ReferenceOutcome::Ambiguous { at: 20 },
        ),
    ] {
        fixture::set_parameter(&mut runtime, 20, "height_mm", variant.height_mm);
        let report = runtime.rebuild(&mut evaluators).unwrap();
        let input = &runtime.feature(30).unwrap().references["rim"];
        let claim = &report.references[&30]["rim"];
        let check = |claim| {
            check_reference(
                &input.id,
                &input.recipe,
                |id| runtime.current_result(id).map(|result| &result.record),
                claim,
            )
        };
        let trace = format!("input {input:#?}\nreport {report:#?}");
        assert_eq!(claim.candidates, candidates, "{trace}");
        assert_eq!(claim.outcome, outcome, "{trace}");
        assert_eq!(check(claim), Ok(()), "{trace}");

        let mut modified = claim.clone();
        if candidates.is_empty() {
            modified.outcome = ReferenceOutcome::Lost {
                at: 10,
                last_matched: None,
            };
        } else {
            modified.candidates.reverse();
        }
        assert_eq!(
            check(&modified),
            Err(CheckError::Mismatch {
                expected: Box::new(claim.clone()),
            }),
            "{trace}\nmodified claim {modified:#?}",
        );
    }
}
