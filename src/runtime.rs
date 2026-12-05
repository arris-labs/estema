//! Evaluate a fixed feature graph and cache its committed results.

use std::collections::{BTreeMap, BTreeSet};

use crate::reference::{
    EntityId, EntityRef, Generated, ReferenceError, ReferenceOutcome, ReferencePath,
    ReferenceRecipe, ReferenceReport, ResultRecord, ResultRevision, ResultScope, resolve_reference,
};
use crate::{GraphError, regeneration_order};

/// One required input. The name that addresses it in the evaluator is the map key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedReference<Id, RefId> {
    pub id: RefId,
    pub recipe: ReferenceRecipe<Id>,
}

/// An authored feature. Parameters and evaluator keys belong to the consumer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feature<Id, Parameters, RefId> {
    pub id: Id,
    pub evaluator: String,
    pub parameters: Parameters,
    pub dependencies: Vec<Id>,
    pub references: BTreeMap<String, NamedReference<Id, RefId>>,
}

impl<Id: Copy + Ord, Parameters, RefId> Feature<Id, Parameters, RefId> {
    fn required_dependencies(&self) -> impl Iterator<Item = Id> + '_ {
        self.dependencies
            .iter()
            .copied()
            .chain(self.references.values().flat_map(|input| {
                let ReferencePath::GeneratedFromRole { source } = &input.recipe.path;
                [input.recipe.producer, source.feature]
            }))
    }
}

/// One successful evaluator result with its committed scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedResult<Id, Output> {
    pub record: ResultRecord<Id>,
    pub output: Output,
}

/// The current upstream results and resolved named inputs for one dispatch.
pub struct Evaluation<'a, Id, Parameters, Output> {
    pub feature: Id,
    pub parameters: &'a Parameters,
    pub inputs: &'a BTreeMap<String, EntityRef<Id>>,
    pub upstream: &'a BTreeMap<Id, &'a CachedResult<Id, Output>>,
}

/// An evaluator's output and the provenance the runtime associates with its scope.
pub struct EvaluationOutput<Id, Output> {
    pub output: Output,
    pub inventory: BTreeMap<EntityId, String>,
    pub roles: BTreeMap<String, EntityId>,
    pub generated: Vec<Generated<Id>>,
}

/// Consumer callbacks keyed by the evaluator keys in authored features.
pub type Evaluators<'a, Id, Parameters, Output, Failure> = BTreeMap<
    String,
    Box<
        dyn for<'input> FnMut(
                Evaluation<'input, Id, Parameters, Output>,
            )
                -> Result<EvaluationOutput<Id, Output>, EvaluationError<Failure>>
            + 'a,
    >,
>;

/// A consumer's typed evaluation failure or interruption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationError<Failure> {
    Failed(Failure),
    Interrupted,
}

/// A rebuild that could not commit its staged results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebuildError<Id, RefId, Failure> {
    Graph(GraphError<Id>),
    RevisionExhausted,
    MissingEvaluator {
        feature: Id,
        key: String,
    },
    MissingUpstream {
        feature: Id,
        upstream: Id,
    },
    InvalidReference {
        feature: Id,
        reference: RefId,
        error: ReferenceError<Id>,
    },
    Unresolved {
        feature: Id,
        report: Box<ReferenceReport<Id, RefId>>,
    },
    InvalidResult(ReferenceError<Id>),
    Failed {
        feature: Id,
        failure: Failure,
    },
    Interrupted {
        feature: Id,
    },
}

/// The planned dirty features, evaluator dispatch order and reference claims.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebuildReport<Id, RefId> {
    pub dirty: BTreeSet<Id>,
    pub order: Vec<Id>,
    pub references: BTreeMap<Id, BTreeMap<String, ReferenceReport<Id, RefId>>>,
}

/// Authored features, pending parameter changes and the last committed results.
pub struct Runtime<Id, Parameters, RefId, Output> {
    features: BTreeMap<Id, Feature<Id, Parameters, RefId>>,
    dirty: BTreeSet<Id>,
    revision: ResultRevision,
    results: BTreeMap<Id, CachedResult<Id, Output>>,
}

impl<Id: Copy + Ord, Parameters, RefId, Output> Runtime<Id, Parameters, RefId, Output> {
    /// Validate the whole graph before it can dispatch any evaluators.
    pub fn new(
        features: impl IntoIterator<Item = Feature<Id, Parameters, RefId>>,
    ) -> Result<Self, GraphError<Id>> {
        let features: Vec<_> = features.into_iter().collect();
        regeneration_order(
            features
                .iter()
                .map(|feature| (feature.id, feature.required_dependencies().collect())),
            [],
        )?;
        let features: BTreeMap<_, _> = features
            .into_iter()
            .map(|feature| (feature.id, feature))
            .collect();
        Ok(Self {
            dirty: features.keys().copied().collect(),
            features,
            revision: 0,
            results: BTreeMap::new(),
        })
    }

    /// Look up the authored feature, including any pending parameter change.
    pub fn feature(&self, id: Id) -> Option<&Feature<Id, Parameters, RefId>> {
        self.features.get(&id)
    }

    /// The revision of the last committed rebuild, or zero before the first build.
    pub fn revision(&self) -> ResultRevision {
        self.revision
    }

    /// The authored rollback marker. This fixed-graph runtime evaluates at the head.
    pub fn rollback_marker(&self) -> Option<Id> {
        None
    }

    /// The feature IDs directly marked for evaluation.
    /// The rebuild report also includes their transitive dependents.
    pub fn dirty(&self) -> &BTreeSet<Id> {
        &self.dirty
    }

    /// Get an output from the committed snapshot.
    pub fn current_result(&self, id: Id) -> Option<&CachedResult<Id, Output>> {
        self.results.get(&id)
    }

    /// Resolve a standalone recipe against the committed results.
    pub fn resolve<ReferenceId>(
        &self,
        reference: ReferenceId,
        recipe: &ReferenceRecipe<Id>,
    ) -> Result<ReferenceReport<Id, ReferenceId>, ReferenceError<Id>> {
        resolve_reference(reference, recipe, |id| {
            self.current_result(id).map(|result| &result.record)
        })
    }

    /// Replace a feature's parameters and mark it for evaluation if they changed.
    pub fn set_parameters(&mut self, id: Id, parameters: Parameters) -> Result<(), GraphError<Id>>
    where
        Parameters: PartialEq,
    {
        let feature = self
            .features
            .get_mut(&id)
            .ok_or(GraphError::UnknownChange(id))?;
        if feature.parameters != parameters {
            feature.parameters = parameters;
            self.dirty.insert(id);
        }
        Ok(())
    }

    /// Run the dirty features with the evaluators registered by key.
    /// Rebuilt results share a new revision. Cached upstream results retain theirs.
    pub fn rebuild<Failure>(
        &mut self,
        evaluators: &mut Evaluators<'_, Id, Parameters, Output, Failure>,
    ) -> Result<RebuildReport<Id, RefId>, RebuildError<Id, RefId, Failure>>
    where
        RefId: Clone,
    {
        let order = regeneration_order(
            self.features
                .values()
                .map(|feature| (feature.id, feature.required_dependencies().collect())),
            self.dirty.iter().copied(),
        )
        .map_err(RebuildError::Graph)?;
        let mut report = RebuildReport {
            dirty: order.iter().copied().collect(),
            order: Vec::new(),
            references: BTreeMap::new(),
        };
        if order.is_empty() {
            return Ok(report);
        }
        let revision = self
            .revision
            .checked_add(1)
            .ok_or(RebuildError::RevisionExhausted)?;
        let mut staged = BTreeMap::<Id, CachedResult<Id, Output>>::new();
        for id in order {
            let feature = self
                .features
                .get(&id)
                .ok_or(RebuildError::Graph(GraphError::UnknownChange(id)))?;
            let lookup = |id| staged.get(&id).or_else(|| self.results.get(&id));
            let upstream = feature
                .required_dependencies()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .map(|upstream| {
                    lookup(upstream).map(|result| (upstream, result)).ok_or(
                        RebuildError::MissingUpstream {
                            feature: id,
                            upstream,
                        },
                    )
                })
                .collect::<Result<BTreeMap<_, _>, _>>()?;
            let mut inputs = BTreeMap::new();
            let mut references = BTreeMap::new();
            for (name, input) in &feature.references {
                let claim = resolve_reference(input.id.clone(), &input.recipe, |producer| {
                    lookup(producer).map(|result| &result.record)
                })
                .map_err(|error| RebuildError::InvalidReference {
                    feature: id,
                    reference: input.id.clone(),
                    error,
                })?;
                let ReferenceOutcome::Resolved { entity } = claim.outcome else {
                    return Err(RebuildError::Unresolved {
                        feature: id,
                        report: Box::new(claim),
                    });
                };
                inputs.insert(name.clone(), entity);
                references.insert(name.clone(), claim);
            }

            let evaluate = evaluators.get_mut(&feature.evaluator).ok_or_else(|| {
                RebuildError::MissingEvaluator {
                    feature: id,
                    key: feature.evaluator.clone(),
                }
            })?;
            let evaluated = evaluate(Evaluation {
                feature: id,
                parameters: &feature.parameters,
                inputs: &inputs,
                upstream: &upstream,
            })
            .map_err(|error| match error {
                EvaluationError::Failed(failure) => RebuildError::Failed {
                    feature: id,
                    failure,
                },
                EvaluationError::Interrupted => RebuildError::Interrupted { feature: id },
            })?;
            let record = ResultRecord {
                scope: ResultScope {
                    producer: id,
                    revision,
                },
                inventory: evaluated.inventory,
                roles: evaluated.roles,
                generated: evaluated.generated,
            };
            record
                .validate(|producer| upstream.get(&producer).map(|result| &result.record))
                .map_err(RebuildError::InvalidResult)?;
            staged.insert(
                id,
                CachedResult {
                    record,
                    output: evaluated.output,
                },
            );
            report.order.push(id);
            if !references.is_empty() {
                report.references.insert(id, references);
            }
        }
        self.results.extend(staged);
        self.revision = revision;
        self.dirty.clear();
        Ok(report)
    }
}
