//! Capture and replay of references generated from an upstream feature's role.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

/// An evaluator-supplied entity ID, local to one result.
pub type EntityId = u64;

/// An adapter-defined measurement of an entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    /// Identifies the measured field, frame, unit and quantization rule.
    pub schema: String,
    pub value: i64,
}

/// The caller's revision for one producer's result.
pub type ResultRevision = u64;

/// The scope that identifies one result of a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResultScope<Id> {
    pub producer: Id,
    pub revision: ResultRevision,
}

impl<Id> ResultScope<Id> {
    /// Identify an entity within this result.
    pub fn entity(self, entity: EntityId) -> EntityRef<Id> {
        EntityRef {
            result: self,
            entity,
        }
    }
}

/// An entity within a particular result, including a pick in a retained result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct EntityRef<Id> {
    pub result: ResultScope<Id>,
    pub entity: EntityId,
}

/// The producer's ordered generated outputs from one upstream entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated<Id> {
    pub origin: EntityRef<Id>,
    pub outputs: Vec<EntityId>,
}

/// Geometry-free facts from a successful evaluator result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRecord<Id> {
    pub scope: ResultScope<Id>,
    /// Entity IDs and their evaluator-defined kinds.
    pub inventory: BTreeMap<EntityId, String>,
    /// Optional measurements keyed by entity ID in this result.
    pub signatures: BTreeMap<EntityId, Signature>,
    /// Stable local role keys and the result entities they identify.
    pub roles: BTreeMap<String, EntityId>,
    /// Generated provenance in evaluator-supplied order.
    pub generated: Vec<Generated<Id>>,
}

impl<Id: Copy + Ord> ResultRecord<Id> {
    /// Check signature, role and provenance endpoints and ensure every entity has an origin.
    /// The lookup supplies the upstream results available to this result.
    pub fn validate<'a>(
        &self,
        lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
    ) -> Result<(), ReferenceError<Id>>
    where
        Id: 'a,
    {
        let invalid = |issue| ReferenceError::InconsistentProvenance {
            result: self.scope,
            issue,
        };
        if let Some(&entity) = self
            .signatures
            .keys()
            .find(|entity| !self.inventory.contains_key(entity))
        {
            return Err(invalid(ProvenanceIssue::UnknownSignatureEntity { entity }));
        }
        let mut accounted_for = BTreeSet::new();
        for (role, &entity) in &self.roles {
            if !self.inventory.contains_key(&entity) {
                return Err(invalid(ProvenanceIssue::UnknownRoleEntity {
                    role: role.clone(),
                    entity,
                }));
            }
            accounted_for.insert(entity);
        }
        for Generated { origin, outputs } in &self.generated {
            let producer = origin.result.producer;
            let valid_origin = producer != self.scope.producer
                && lookup(producer).is_some_and(|result| {
                    result.scope == origin.result && result.inventory.contains_key(&origin.entity)
                });
            if !valid_origin {
                return Err(invalid(ProvenanceIssue::InvalidOrigin { origin: *origin }));
            }
            for &entity in outputs {
                if !self.inventory.contains_key(&entity) {
                    return Err(invalid(ProvenanceIssue::UnknownGeneratedEntity {
                        origin: *origin,
                        entity,
                    }));
                }
                accounted_for.insert(entity);
            }
        }
        if let Some(&entity) = self
            .inventory
            .keys()
            .find(|entity| !accounted_for.contains(entity))
        {
            return Err(invalid(ProvenanceIssue::EntityWithoutOrigin { entity }));
        }
        Ok(())
    }
}

/// A durable role key within a feature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleRef<Id> {
    pub feature: Id,
    pub role: String,
}

/// The durable path to an entity in the recipe's producer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "relation", rename_all = "snake_case")]
pub enum ReferencePath<Id> {
    GeneratedFromRole { source: RoleRef<Id> },
}

/// A persistent selection recipe. Feature IDs and role keys survive rebuilds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceRecipe<Id> {
    pub expected_kind: String,
    pub producer: Id,
    pub path: ReferencePath<Id>,
    /// The picked entity's measurement at the inspected revision, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<Signature>,
}

/// A replay claim that can be checked against the recipe and result records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceReport<Id, RefId> {
    pub reference: RefId,
    pub producer: ResultScope<Id>,
    pub source: RoleRef<Id>,
    /// Compatible entity IDs in the producer's result, in provenance order.
    pub candidates: Vec<EntityId>,
    pub outcome: ReferenceOutcome<Id>,
}

/// The result of following a recipe against the supplied current results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceOutcome<Id> {
    Resolved {
        entity: EntityRef<Id>,
    },
    Lost {
        at: Id,
        last_matched: Option<EntityRef<Id>>,
    },
    /// The ordered alternatives are in [`ReferenceReport::candidates`].
    Ambiguous {
        at: Id,
    },
}

/// The inconsistent fact in an evaluator result record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProvenanceIssue<Id> {
    UnknownSignatureEntity {
        entity: EntityId,
    },
    UnknownRoleEntity {
        role: String,
        entity: EntityId,
    },
    InvalidOrigin {
        origin: EntityRef<Id>,
    },
    UnknownGeneratedEntity {
        origin: EntityRef<Id>,
        entity: EntityId,
    },
    EntityWithoutOrigin {
        entity: EntityId,
    },
}

/// Invalid result records or a pick outside the supported capture path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceError<Id> {
    MissingResult {
        producer: Id,
    },
    WrongProducer {
        requested: Id,
        available: ResultScope<Id>,
    },
    WrongRevision {
        pick: EntityRef<Id>,
        available: ResultScope<Id>,
    },
    UnknownPick {
        pick: EntityRef<Id>,
    },
    UnsupportedCapture {
        pick: EntityRef<Id>,
    },
    InconsistentProvenance {
        result: ResultScope<Id>,
        issue: ProvenanceIssue<Id>,
    },
}

impl<Id: fmt::Debug> fmt::Display for ReferenceError<Id> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingResult { producer } => write!(formatter, "no result for {producer:?}"),
            Self::WrongProducer {
                requested,
                available,
            } => write!(
                formatter,
                "expected a result for {requested:?}, got {available:?}"
            ),
            Self::WrongRevision { pick, available } => {
                write!(
                    formatter,
                    "pick {pick:?} belongs to a different revision than {available:?}"
                )
            }
            Self::UnknownPick { pick } => write!(formatter, "unknown entity for pick {pick:?}"),
            Self::UnsupportedCapture { pick } => {
                write!(formatter, "pick {pick:?} has no unique generated role path")
            }
            Self::InconsistentProvenance { result, issue } => write!(
                formatter,
                "inconsistent provenance for producer {:?} at revision {}: {issue:?}",
                result.producer, result.revision
            ),
        }
    }
}

impl<Id: fmt::Debug> std::error::Error for ReferenceError<Id> {}

/// Capture the supported single `Generated` path from a pick in a retained result.
/// The lookup supplies the inspected result and its historical upstream results.
pub fn capture_reference<'a, Id: Copy + Ord + 'a>(
    pick: EntityRef<Id>,
    lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
) -> Result<ReferenceRecipe<Id>, ReferenceError<Id>> {
    let result = result_for(pick.result.producer, &lookup)?;
    if result.scope != pick.result {
        return Err(ReferenceError::WrongRevision {
            pick,
            available: result.scope,
        });
    }
    let expected_kind = result
        .inventory
        .get(&pick.entity)
        .ok_or(ReferenceError::UnknownPick { pick })?;
    result.validate(&lookup)?;

    let mut origins = result
        .generated
        .iter()
        .filter(|row| row.outputs.contains(&pick.entity))
        .map(|row| row.origin);
    let Some(origin) = origins.next() else {
        return Err(ReferenceError::UnsupportedCapture { pick });
    };
    if origins.any(|other| other != origin) {
        return Err(ReferenceError::UnsupportedCapture { pick });
    }
    let upstream = result_for(origin.result.producer, &lookup)?;
    upstream.validate(&lookup)?;
    let mut matching_roles = upstream
        .roles
        .iter()
        .filter(|&(_, &id)| id == origin.entity);
    let Some((role, _)) = matching_roles.next() else {
        return Err(ReferenceError::UnsupportedCapture { pick });
    };
    if matching_roles.next().is_some()
        || generated_candidates(result, origin, expected_kind) != [pick.entity]
    {
        return Err(ReferenceError::UnsupportedCapture { pick });
    }

    Ok(ReferenceRecipe {
        expected_kind: expected_kind.clone(),
        producer: result.scope.producer,
        path: ReferencePath::GeneratedFromRole {
            source: RoleRef {
                feature: upstream.scope.producer,
                role: role.clone(),
            },
        },
        signature: result.signatures.get(&pick.entity).cloned(),
    })
}

/// Replay a recipe against current results and report the claim under a caller ID.
/// The lookup supplies the current result for each requested feature ID.
/// A split resolves only when every candidate has a signature in the saved
/// schema and exactly one has the saved value.
pub fn resolve_reference<'a, Id: Copy + Ord + 'a, RefId>(
    reference: RefId,
    recipe: &ReferenceRecipe<Id>,
    lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
) -> Result<ReferenceReport<Id, RefId>, ReferenceError<Id>> {
    let ReferencePath::GeneratedFromRole { source } = &recipe.path;
    let result = result_for(recipe.producer, &lookup)?;
    let upstream = result_for(source.feature, &lookup)?;
    result.validate(&lookup)?;
    upstream.validate(&lookup)?;

    let origin = upstream
        .roles
        .get(&source.role)
        .map(|&entity| upstream.scope.entity(entity));
    let candidates = origin.map_or_else(Vec::new, |origin| {
        generated_candidates(result, origin, &recipe.expected_kind)
    });
    let outcome = match candidates.as_slice() {
        [entity] => ReferenceOutcome::Resolved {
            entity: result.scope.entity(*entity),
        },
        [] => ReferenceOutcome::Lost {
            at: origin.map_or(source.feature, |_| recipe.producer),
            last_matched: origin,
        },
        _ => match recipe
            .signature
            .as_ref()
            .and_then(|saved| match_signature(saved, &candidates, &result.signatures))
        {
            Some(entity) => ReferenceOutcome::Resolved {
                entity: result.scope.entity(entity),
            },
            None => ReferenceOutcome::Ambiguous {
                at: recipe.producer,
            },
        },
    };
    Ok(ReferenceReport {
        reference,
        producer: result.scope,
        source: source.clone(),
        candidates,
        outcome,
    })
}

fn match_signature(
    saved: &Signature,
    candidates: &[EntityId],
    signatures: &BTreeMap<EntityId, Signature>,
) -> Option<EntityId> {
    let mut matched = None;
    for &candidate in candidates {
        let signature = signatures.get(&candidate)?;
        if signature.schema != saved.schema {
            return None;
        }
        if signature.value == saved.value && matched.replace(candidate).is_some() {
            return None;
        }
    }
    matched
}

fn result_for<'a, Id: Copy + Ord + 'a>(
    producer: Id,
    lookup: impl Fn(Id) -> Option<&'a ResultRecord<Id>>,
) -> Result<&'a ResultRecord<Id>, ReferenceError<Id>> {
    let result = lookup(producer).ok_or(ReferenceError::MissingResult { producer })?;
    if result.scope.producer != producer {
        return Err(ReferenceError::WrongProducer {
            requested: producer,
            available: result.scope,
        });
    }
    Ok(result)
}

fn generated_candidates<Id: Copy + Ord>(
    result: &ResultRecord<Id>,
    origin: EntityRef<Id>,
    kind: &str,
) -> Vec<EntityId> {
    let mut seen = BTreeSet::new();
    result
        .generated
        .iter()
        .filter(|row| row.origin == origin)
        .flat_map(|row| row.outputs.iter().copied())
        .filter(|entity| {
            result
                .inventory
                .get(entity)
                .is_some_and(|found| found == kind)
                && seen.insert(*entity)
        })
        .collect()
}
