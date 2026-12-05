//! Independently verify reference claims against recorded evaluator results.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt;

use estema::reference::{
    EntityId, ProvenanceIssue, ReferenceError, ReferenceOutcome, ReferencePath, ReferenceRecipe,
    ReferenceReport, ResultRecord,
};

/// A claim could not be verified using the supplied records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError<Id, RefId> {
    /// The records are missing or inconsistent.
    InvalidRecords(ReferenceError<Id>),
    /// The independently derived report differs from the claim.
    Mismatch {
        expected: Box<ReferenceReport<Id, RefId>>,
    },
}

impl<Id: fmt::Debug, RefId: fmt::Debug> fmt::Display for CheckError<Id, RefId> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidRecords(error) => error.fmt(formatter),
            Self::Mismatch { expected } => write!(
                formatter,
                "reference {:?} differs from the derived report {expected:?}",
                expected.reference
            ),
        }
    }
}

impl<Id: fmt::Debug, RefId: fmt::Debug> std::error::Error for CheckError<Id, RefId> {}

/// Check a replay claim for the caller's reference ID and recipe.
///
/// The lookup supplies the exact current records available during replay,
/// keyed by producer. This includes any upstream records needed to check
/// provenance endpoints. The check derives the scope, source role, ordered
/// candidates and outcome, then checks them along with the reference ID.
pub fn check_reference<'a, Id: Copy + Ord + 'a, RefId: Clone + Eq>(
    reference: &RefId,
    recipe: &ReferenceRecipe<Id>,
    lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
    claim: &ReferenceReport<Id, RefId>,
) -> Result<(), CheckError<Id, RefId>> {
    let ReferencePath::GeneratedFromRole { source } = &recipe.path;
    let result_for = |producer| {
        let result = lookup(producer).ok_or(ReferenceError::MissingResult { producer })?;
        if result.scope.producer != producer {
            return Err(ReferenceError::WrongProducer {
                requested: producer,
                available: result.scope,
            });
        }
        validate_record(result, &lookup)?;
        Ok(result)
    };
    let result = result_for(recipe.producer).map_err(CheckError::InvalidRecords)?;
    let upstream = result_for(source.feature).map_err(CheckError::InvalidRecords)?;

    let mut candidates = Vec::new();
    let origin = upstream
        .roles
        .get(&source.role)
        .map(|&entity| upstream.scope.entity(entity));
    if let Some(origin) = origin {
        let mut seen = BTreeSet::new();
        for row in result.generated.iter().filter(|row| row.origin == origin) {
            for &entity in &row.outputs {
                if result.inventory.get(&entity) == Some(&recipe.expected_kind)
                    && seen.insert(entity)
                {
                    candidates.push(entity);
                }
            }
        }
    }

    let outcome = match candidates.as_slice() {
        [] => ReferenceOutcome::Lost {
            at: if origin.is_some() {
                recipe.producer
            } else {
                source.feature
            },
            last_matched: origin,
        },
        [entity] => ReferenceOutcome::Resolved {
            entity: result.scope.entity(*entity),
        },
        _ => match split_winner(recipe, result, &candidates) {
            Some(entity) => ReferenceOutcome::Resolved {
                entity: result.scope.entity(entity),
            },
            None => ReferenceOutcome::Ambiguous {
                at: recipe.producer,
            },
        },
    };
    let expected = ReferenceReport {
        reference: reference.clone(),
        producer: result.scope,
        source: source.clone(),
        candidates,
        outcome,
    };
    if claim == &expected {
        Ok(())
    } else {
        Err(CheckError::Mismatch {
            expected: Box::new(expected),
        })
    }
}

fn split_winner<Id>(
    recipe: &ReferenceRecipe<Id>,
    record: &ResultRecord<Id>,
    candidates: &[EntityId],
) -> Option<EntityId> {
    let saved = recipe.signature.as_ref()?;
    let mut matching = None;
    for &candidate in candidates {
        let recorded = record.signatures.get(&candidate)?;
        if recorded.schema != saved.schema {
            return None;
        }
        if recorded.value == saved.value {
            if matching.is_some() {
                return None;
            }
            matching = Some(candidate);
        }
    }
    matching
}

fn validate_record<'a, Id: Copy + Ord + 'a>(
    record: &ResultRecord<Id>,
    lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
) -> Result<(), ReferenceError<Id>> {
    let invalid = |issue| ReferenceError::InconsistentProvenance {
        result: record.scope,
        issue,
    };
    for &entity in record.signatures.keys() {
        if !record.inventory.contains_key(&entity) {
            return Err(invalid(ProvenanceIssue::UnknownSignatureEntity { entity }));
        }
    }
    let mut unexplained: BTreeSet<_> = record.inventory.keys().copied().collect();
    for (role, &entity) in &record.roles {
        if !record.inventory.contains_key(&entity) {
            return Err(invalid(ProvenanceIssue::UnknownRoleEntity {
                role: role.clone(),
                entity,
            }));
        }
        unexplained.remove(&entity);
    }
    for row in &record.generated {
        let origin = row.origin;
        if origin.result.producer == record.scope.producer
            || !lookup(origin.result.producer).is_some_and(|upstream| {
                upstream.scope == origin.result && upstream.inventory.contains_key(&origin.entity)
            })
        {
            return Err(invalid(ProvenanceIssue::InvalidOrigin { origin }));
        }
        for &entity in &row.outputs {
            if !record.inventory.contains_key(&entity) {
                return Err(invalid(ProvenanceIssue::UnknownGeneratedEntity {
                    origin,
                    entity,
                }));
            }
            unexplained.remove(&entity);
        }
    }
    if let Some(entity) = unexplained.pop_first() {
        return Err(invalid(ProvenanceIssue::EntityWithoutOrigin { entity }));
    }
    Ok(())
}
