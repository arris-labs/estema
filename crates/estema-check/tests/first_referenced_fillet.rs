use std::fmt::Debug;

use estema::reference::{
    EntityId, ProvenanceIssue, ReferenceError, ReferenceOutcome, ReferencePath, ReferenceRecipe,
    ReferenceReport, ResultRecord, RoleRef, resolve_reference,
};
use estema::runtime::{BlockReason, FeatureStatus, RebuildReport};
use estema_check::{CheckError, check_reference};
use serde::Deserialize;

// The core integration test also uses this adapter, including its retry helpers.
#[allow(dead_code)]
#[path = "../../../tests/fixtures/first_referenced_fillet.rs"]
mod fixture;

#[derive(Deserialize)]
struct ReplayExpectations {
    historical_pick: EntityId,
    variants: Vec<ReplayVariant>,
}

#[derive(Deserialize)]
struct ReplayVariant {
    name: String,
    diameter_mm: u32,
    height_mm: u32,
    incremental_calls: Vec<u64>,
    fresh_calls: Vec<u64>,
    candidates: Vec<EntityId>,
    outcome: ReplayOutcome,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ReplayOutcome {
    Resolved { entity: EntityId },
    Ambiguous { at: u64 },
    Lost { at: u64, last_matched: EntityId },
}

use ReplayOutcome::{Ambiguous, Lost, Resolved};

fn assert_replay<RefId: AsRef<str> + Clone + Debug + Eq>(
    runtime: &fixture::Runtime<RefId>,
    report: &RebuildReport<u64, RefId, fixture::Failure>,
    variant: &ReplayVariant,
    picks: &[(&str, &str, &str, EntityId)],
) -> [Option<fixture::Output>; 4] {
    let lookup = |id| runtime.current_result(id).map(|result| &result.record);
    let pad = lookup(20).unwrap();
    let claims = &report.references[&30];
    let inputs = &runtime.feature(30).unwrap().references;
    assert_eq!(claims.len(), picks.len());
    assert_eq!(inputs.len(), picks.len());
    for &(name, id, role, _) in picks {
        let input = &inputs[name];
        let claim = &claims[name];
        assert_eq!(input.id.as_ref(), id);
        assert_eq!(
            claim,
            &ReferenceReport {
                reference: input.id.clone(),
                producer: pad.scope,
                source: RoleRef {
                    feature: 10,
                    role: role.into(),
                },
                candidates: variant.candidates.clone(),
                outcome: match variant.outcome {
                    Resolved { entity } => ReferenceOutcome::Resolved {
                        entity: pad.scope.entity(entity),
                    },
                    Ambiguous { at } => ReferenceOutcome::Ambiguous { at },
                    Lost { at, last_matched } => ReferenceOutcome::Lost {
                        at,
                        last_matched: Some(lookup(10).unwrap().scope.entity(last_matched)),
                    },
                },
            },
            "{name}: {report:#?}"
        );
        assert_eq!(
            check_reference(&input.id, &input.recipe, lookup, claim),
            Ok(())
        );
    }

    [10, 20, 30, 40].map(|id| {
        if id == 30 && !matches!(variant.outcome, Resolved { .. }) {
            assert!(runtime.current_result(id).is_none());
            assert_eq!(
                report.statuses[&id],
                FeatureStatus::Blocked {
                    stale_revision: runtime
                        .stale_result(id)
                        .map(|result| result.record.scope.revision),
                    reason: BlockReason::UnresolvedReference { name: "rim".into() },
                }
            );
            None
        } else {
            let result = runtime.current_result(id).unwrap();
            assert_eq!(
                report.statuses[&id],
                FeatureStatus::Current {
                    revision: result.record.scope.revision
                }
            );
            Some(result.output.clone())
        }
    })
}

fn check_corrupt_replay(runtime: &fixture::Runtime<String>, claim: &ReferenceReport<u64, String>) {
    let input = &runtime.feature(30).unwrap().references["rim"];
    let check = |corrupted| {
        let lookup = |id| runtime.current_result(id).map(|result| &result.record);
        assert_eq!(
            check_reference(&input.id, &input.recipe, lookup, &corrupted),
            Err(CheckError::Mismatch {
                expected: Box::new(claim.clone())
            }),
            "modified claim {corrupted:#?}"
        );
    };
    let mut wrong_outcome = claim.clone();
    wrong_outcome.outcome = match claim.outcome {
        ReferenceOutcome::Resolved { .. } if claim.candidates.len() > 1 => {
            let mut missing = claim.clone();
            missing.candidates.remove(0);
            check(missing);
            let mut swapped = claim.clone();
            swapped.candidates.swap(0, 1);
            check(swapped);
            ReferenceOutcome::Resolved {
                entity: claim.producer.entity(claim.candidates[0]),
            }
        }
        ReferenceOutcome::Ambiguous { .. } => ReferenceOutcome::Resolved {
            entity: claim.producer.entity(fixture::expected::SPLIT_WINNER),
        },
        ReferenceOutcome::Lost { .. } => ReferenceOutcome::Lost {
            at: 10,
            last_matched: None,
        },
        ReferenceOutcome::Resolved { .. } => return,
    };
    check(wrong_outcome);
}

#[test]
fn persistence_replay_reproduces_the_referenced_fillet_sweep() {
    use fixture::expected::*;

    let expectations: ReplayExpectations = serde_json::from_str(include_str!(
        "../../../tests/fixtures/first_referenced_fillet.json"
    ))
    .unwrap();
    let recipe = fixture::capture_historical_recipe();
    assert_eq!(expectations.historical_pick, HISTORICAL_PICK);
    let original_pick = [(
        "rim",
        fixture::FILLET_REFERENCE,
        fixture::SKETCH_CIRCLE,
        expectations.historical_pick,
    )];
    let edited_variant = expectations
        .variants
        .iter()
        .find(|variant| variant.name == "edited")
        .unwrap();

    for variant in &expectations.variants {
        let name = &variant.name;
        let merged = name == "merged";
        let picks: &[_] = if merged {
            &fixture::MERGE_PICKS
        } else {
            &original_pick
        };
        // Keep only the authored record and output values from the saving runtime.
        let (saved, incremental_outputs) = {
            let mock = fixture::Mock::default();
            let (runtime, report) = if merged {
                fixture::replay_merged_lineage(&mock)
            } else {
                let mut graph = fixture::authored_graph();
                graph[2].references.get_mut("rim").unwrap().recipe = recipe.clone();
                graph[1]
                    .parameters
                    .insert("height_mm".into(), fixture::HISTORICAL.height_mm);
                let mut runtime = fixture::Runtime::new(graph).unwrap();
                let mut evaluators = mock.evaluators();
                runtime.rebuild(&mut evaluators).unwrap();
                assert_eq!(mock.take_calls(), FIRST_BUILD_CALLS, "{name}");
                fixture::set_parameter(&mut runtime, 20, "height_mm", fixture::HEAD.height_mm);
                let mut report = runtime.rebuild(&mut evaluators).unwrap();
                if variant.diameter_mm != fixture::HEAD.diameter_mm {
                    assert_eq!(mock.take_calls(), PAD_HEIGHT_CALLS, "{name}");
                    fixture::set_parameter(&mut runtime, 10, "diameter_mm", variant.diameter_mm);
                    report = runtime.rebuild(&mut evaluators).unwrap();
                }
                if variant.height_mm != fixture::HEAD.height_mm {
                    assert_eq!(mock.take_calls(), DIAMETER_CALLS, "{name}");
                    fixture::set_parameter(&mut runtime, 20, "height_mm", variant.height_mm);
                    report = runtime.rebuild(&mut evaluators).unwrap();
                }
                assert_eq!(mock.take_calls(), variant.incremental_calls, "{name}");
                (runtime, report)
            };
            assert_eq!(report.order, variant.incremental_calls, "{name}");
            let outputs = assert_replay(&runtime, &report, variant, picks);
            (
                serde_json::to_string(&runtime.authored_graph()).unwrap(),
                outputs,
            )
        };

        let mut runtime =
            fixture::Runtime::<String>::from_authored_graph(serde_json::from_str(&saved).unwrap())
                .unwrap();
        assert_eq!(
            serde_json::to_string(&runtime.authored_graph()).unwrap(),
            saved,
            "{name}"
        );
        let mock = fixture::Mock::default();
        let mut evaluators = mock.evaluators();
        let report = runtime.rebuild(&mut evaluators).unwrap();
        assert_eq!(report.order, variant.fresh_calls, "{name}");
        assert_eq!(mock.take_calls(), variant.fresh_calls, "{name}");
        assert_eq!(
            assert_replay(&runtime, &report, variant, picks),
            incremental_outputs,
            "{name}"
        );
        assert!(runtime.stale_result(30).is_none(), "{name}");

        let claim = &report.references[&30]["rim"];
        check_corrupt_replay(&runtime, claim);
        let saved_recipe = runtime.feature(30).unwrap().references["rim"]
            .recipe
            .clone();
        if !merged {
            assert_eq!(saved_recipe, recipe, "{name}");
        }
        if matches!(variant.outcome, Lost { .. }) {
            let pad = &runtime.current_result(20).unwrap().record;
            assert_eq!(pad.inventory[&UNRELATED_EDGE], recipe.expected_kind);
            assert_eq!(
                pad.signatures.get(&UNRELATED_EDGE),
                recipe.signature.as_ref()
            );
        }
        if name == "head" || !matches!(variant.outcome, Resolved { .. }) {
            let parameters = runtime.feature(10).unwrap().parameters.clone();
            let dirty = runtime.dirty().clone();
            let comment = fixture::apply_widen_comment(&mut runtime, &saved_recipe);
            assert_eq!(comment.reference, fixture::COMMENT_REFERENCE, "{name}");
            assert_eq!(comment.producer, claim.producer, "{name}");
            assert_eq!(comment.source, claim.source, "{name}");
            assert_eq!(comment.candidates, claim.candidates, "{name}");
            assert_eq!(comment.outcome, claim.outcome, "{name}");
            let lookup = |id| runtime.current_result(id).map(|result| &result.record);
            assert_eq!(
                check_reference(&fixture::COMMENT_REFERENCE, &saved_recipe, lookup, &comment),
                Ok(()),
                "{name}"
            );
            assert_eq!(mock.take_calls(), NO_OP_CALLS, "{name}");

            if name == "head" {
                assert_eq!(runtime.feature(10).unwrap().parameters["diameter_mm"], 12);
                let independent = runtime.current_result(40).unwrap().clone();
                let edited = runtime.rebuild(&mut evaluators).unwrap();
                assert_eq!(edited.order, DIAMETER_CALLS);
                assert_eq!(edited.dirty, [10, 20, 30].into());
                assert_eq!(mock.take_calls(), DIAMETER_CALLS);
                assert_eq!(runtime.current_result(40), Some(&independent));
                assert_replay(&runtime, &edited, edited_variant, picks);
            } else {
                assert_eq!(
                    runtime.feature(10).unwrap().parameters,
                    parameters,
                    "{name}"
                );
                assert_eq!(runtime.dirty(), &dirty, "{name}");
            }
        }
    }
}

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
    assert_eq!(
        claim.outcome,
        ReferenceOutcome::Resolved {
            entity: pad.scope.entity(fixture::expected::EDITED_WINNER),
        },
        "{}",
        trace(),
    );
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
fn checks_split_winners_candidate_order_and_loss_blame() {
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
        (
            fixture::UNIQUE_SPLIT,
            fixture::expected::SPLIT_CANDIDATES,
            ReferenceOutcome::Resolved {
                entity: fixture::reference_records(&fixture::UNIQUE_SPLIT)[1]
                    .scope
                    .entity(fixture::expected::SPLIT_WINNER),
            },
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

        let comment = runtime
            .resolve(fixture::COMMENT_REFERENCE, &input.recipe)
            .unwrap();
        assert_eq!(
            check_reference(
                &fixture::COMMENT_REFERENCE,
                &input.recipe,
                |id| runtime.current_result(id).map(|result| &result.record),
                &comment,
            ),
            Ok(()),
            "{trace}\ncomment {comment:#?}",
        );

        let mut wrong_outcome = claim.clone();
        wrong_outcome.outcome = match outcome {
            ReferenceOutcome::Lost { .. } => ReferenceOutcome::Lost {
                at: 10,
                last_matched: None,
            },
            ReferenceOutcome::Ambiguous { .. } => ReferenceOutcome::Resolved {
                entity: claim.producer.entity(fixture::expected::SPLIT_WINNER),
            },
            ReferenceOutcome::Resolved { .. } => ReferenceOutcome::Resolved {
                entity: claim
                    .producer
                    .entity(fixture::expected::SPLIT_CANDIDATES[0]),
            },
        };
        let mismatch = Err(CheckError::Mismatch {
            expected: Box::new(claim.clone()),
        });
        assert_eq!(
            check(&wrong_outcome),
            mismatch,
            "{trace}\nmodified claim {wrong_outcome:#?}",
        );
        if candidates.len() > 1 {
            let mut wrong_order = claim.clone();
            wrong_order.candidates.reverse();
            assert_eq!(
                check(&wrong_order),
                mismatch,
                "{trace}\nmodified claim {wrong_order:#?}",
            );
        }
    }
}

#[test]
fn merged_lineage_checks_both_claims_and_requires_each_origin() {
    let mock = fixture::Mock::default();
    let (runtime, report) = fixture::replay_merged_lineage(&mock);
    let inputs = &runtime.feature(30).unwrap().references;
    let claims = &report.references[&30];
    let lookup = |id| runtime.current_result(id).map(|result| &result.record);
    let sketch = lookup(10).unwrap();
    let pad = lookup(20).unwrap();
    let winner = fixture::expected::MERGED_WINNER;
    let unrelated = fixture::expected::MERGED_UNRELATED_EDGE;
    let [rim, other_rim] = fixture::MERGE_PICKS;

    assert_eq!(claims.len(), fixture::MERGE_PICKS.len());
    for ((name, reference, role, _), other_name) in [(rim, other_rim.0), (other_rim, rim.0)] {
        let input = &inputs[name];
        let claim = &claims[name];
        let expected = ReferenceReport {
            reference,
            producer: pad.scope,
            source: RoleRef {
                feature: 10,
                role: role.into(),
            },
            candidates: vec![winner],
            outcome: ReferenceOutcome::Resolved {
                entity: pad.scope.entity(winner),
            },
        };
        assert_eq!(claim, &expected, "{name}");
        let check = |claim| check_reference(&input.id, &input.recipe, lookup, claim);
        assert_eq!(check(claim), Ok(()), "{name}");

        let mismatch = Err(CheckError::Mismatch {
            expected: Box::new(expected),
        });
        let mut wrong_winner = claim.clone();
        wrong_winner.outcome = ReferenceOutcome::Resolved {
            entity: pad.scope.entity(unrelated),
        };
        assert_eq!(check(&wrong_winner), mismatch, "{name}: unrelated winner");

        let mut duplicate_candidate = claim.clone();
        duplicate_candidate.candidates.push(winner);
        assert_eq!(
            check(&duplicate_candidate),
            mismatch,
            "{name}: duplicate candidate"
        );

        let mut wrong_source = claim.clone();
        wrong_source.source = claims[other_name].source.clone();
        assert_eq!(
            check(&wrong_source),
            mismatch,
            "{name}: swapped source role"
        );
    }

    let (other_name, other_reference, other_role, _) = other_rim;
    let other_origin = sketch.scope.entity(sketch.roles[other_role]);
    let mut one_origin = [sketch.clone(), pad.clone()];
    one_origin[1]
        .generated
        .retain(|row| row.origin != other_origin);
    assert_eq!(one_origin[1].generated.len() + 1, pad.generated.len());
    let lookup = |id| fixture::find_result(&one_origin, id);
    let expected_lost = ReferenceReport {
        reference: other_reference,
        producer: pad.scope,
        source: RoleRef {
            feature: 10,
            role: other_role.into(),
        },
        candidates: vec![],
        outcome: ReferenceOutcome::Lost {
            at: 20,
            last_matched: Some(other_origin),
        },
    };
    for (name, expected) in [(rim.0, &claims[rim.0]), (other_name, &expected_lost)] {
        let input = &inputs[name];
        let replayed = resolve_reference(input.id, &input.recipe, lookup).unwrap();
        assert_eq!(&replayed, expected, "{name}");
        assert_eq!(
            check_reference(&input.id, &input.recipe, lookup, &replayed),
            Ok(()),
            "{name}"
        );
    }
    let input = &inputs[other_name];
    assert_eq!(
        check_reference(&input.id, &input.recipe, lookup, &claims[other_name]),
        Err(CheckError::Mismatch {
            expected: Box::new(expected_lost),
        })
    );
}

#[test]
fn requires_complete_comparable_evidence_with_one_match_for_a_split() {
    let graph = fixture::authored_graph();
    let recipe = &graph[2].references["rim"].recipe;
    let ReferencePath::GeneratedFromRole { source } = &recipe.path;
    let records = fixture::reference_records(&fixture::UNIQUE_SPLIT);
    let claim = ReferenceReport {
        reference: fixture::COMMENT_REFERENCE,
        producer: records[1].scope,
        source: source.clone(),
        candidates: fixture::expected::SPLIT_CANDIDATES.to_vec(),
        outcome: ReferenceOutcome::Ambiguous { at: 20 },
    };
    let check = |recipe: &ReferenceRecipe<u64>, records: &[ResultRecord<u64>]| {
        check_reference(
            &fixture::COMMENT_REFERENCE,
            recipe,
            |id| fixture::find_result(records, id),
            &claim,
        )
    };

    let mut unsigned_recipe = recipe.clone();
    unsigned_recipe.signature = None;
    assert_eq!(check(&unsigned_recipe, &records), Ok(()));

    let [first, second] = fixture::expected::SPLIT_CANDIDATES else {
        panic!("expected a two-way split");
    };
    let mut missing = records.clone();
    missing[1].signatures.remove(first);
    assert_eq!(check(recipe, &missing), Ok(()));

    let mut incompatible = records.clone();
    incompatible[1].signatures.get_mut(first).unwrap().schema = "different schema".into();
    assert_eq!(check(recipe, &incompatible), Ok(()));

    let mut no_match = records.clone();
    no_match[1].signatures.get_mut(second).unwrap().value = 1;
    assert_eq!(check(recipe, &no_match), Ok(()));

    for (index, record) in records.iter().enumerate() {
        let mut invalid = records.clone();
        let entity = 999;
        invalid[index]
            .signatures
            .insert(entity, recipe.signature.clone().unwrap());
        assert_eq!(
            check(recipe, &invalid),
            Err(CheckError::InvalidRecords(
                ReferenceError::InconsistentProvenance {
                    result: record.scope,
                    issue: ProvenanceIssue::UnknownSignatureEntity { entity },
                },
            )),
        );
    }
}
