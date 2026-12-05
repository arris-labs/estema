use estema::reference::ReferenceOutcome;
use estema_check::{CheckError, check_reference};

#[path = "../../../tests/fixtures/consumer_replay.rs"]
mod replay;

#[test]
fn checks_surviving_floor_and_loss_against_the_records_used_for_replay() {
    replay::replay_through_loss(|transition, runtime, report| {
        for (consumer, references) in &report.references {
            for (name, claim) in references {
                let input = &runtime.feature(*consumer).unwrap().references[name];
                let lookup = |id| runtime.current_result(id).map(|result| &result.record);
                let check = |claim| check_reference(&input.id, &input.recipe, lookup, claim);
                assert_eq!(check(claim), Ok(()), "{transition}");

                let mut corrupt = claim.clone();
                corrupt.outcome = match claim.outcome {
                    ReferenceOutcome::Resolved { entity } => {
                        let record = lookup(entity.result.producer).unwrap();
                        let other_floor = *record
                            .inventory
                            .keys()
                            .find(|&&id| id != entity.entity)
                            .unwrap();
                        ReferenceOutcome::Resolved {
                            entity: record.scope.entity(other_floor),
                        }
                    }
                    ReferenceOutcome::Lost { last_matched, .. } => ReferenceOutcome::Lost {
                        at: claim.producer.producer,
                        last_matched,
                    },
                    _ => panic!("unexpected consumer replay claim {claim:?}"),
                };
                assert_eq!(
                    check(&corrupt),
                    Err(CheckError::Mismatch {
                        expected: Box::new(claim.clone())
                    }),
                    "{transition}"
                );
            }
        }
    });
}
