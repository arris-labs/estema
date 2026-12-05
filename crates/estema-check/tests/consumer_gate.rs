use estema::reference::ReferenceOutcome;
use estema_check::{CheckError, check_reference};

#[path = "../../../tests/fixtures/consumer_replay.rs"]
mod replay;

#[test]
fn checks_floor_survival_loss_and_repair_against_the_records_used_for_replay() {
    replay::replay_through("remove_unused", |transition, runtime, report| {
        for (consumer, references) in &report.references {
            for (name, claim) in references {
                let input = &runtime.feature(*consumer).unwrap().references[name];
                let lookup = |id| runtime.current_result(id).map(|result| &result.record);
                let check = |claim| check_reference(&input.id, &input.recipe, lookup, claim);
                assert_eq!(check(claim), Ok(()), "{transition}");

                let mut corrupt = claim.clone();
                corrupt.outcome = match (transition, &claim.outcome) {
                    ("approve_shared_diameter", ReferenceOutcome::Resolved { entity }) => {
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
                    ("restore_copy_3", ReferenceOutcome::Resolved { entity }) => {
                        let pattern = lookup(claim.source.feature).unwrap();
                        let copy_3 = pattern
                            .scope
                            .entity(pattern.roles["counterbore_floor.copy.3"]);
                        let cut = lookup(entity.result.producer).unwrap();
                        let generated = cut
                            .generated
                            .iter()
                            .find(|row| row.origin == copy_3)
                            .unwrap();
                        let wrong_floor = cut.scope.entity(generated.outputs[0]);
                        assert_ne!(*entity, wrong_floor);
                        ReferenceOutcome::Resolved {
                            entity: wrong_floor,
                        }
                    }
                    ("remove_copy_3", ReferenceOutcome::Lost { last_matched, .. }) => {
                        ReferenceOutcome::Lost {
                            at: claim.producer.producer,
                            last_matched: *last_matched,
                        }
                    }
                    _ => continue,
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
