//! Evaluate an authored feature graph and cache its committed results.

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::reference::{
    EntityId, EntityRef, Generated, ReferenceError, ReferenceOutcome, ReferencePath,
    ReferenceRecipe, ReferenceReport, ResultRecord, ResultRevision, ResultScope, Signature,
    resolve_reference,
};
use crate::{GraphError, regeneration_order};

/// One required input. The name that addresses it in the evaluator is the map key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedReference<Id, RefId> {
    pub id: RefId,
    pub recipe: ReferenceRecipe<Id>,
}

/// An authored feature. Parameters and evaluator keys belong to the consumer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
            .chain(self.reference_dependencies())
    }

    fn reference_dependencies(&self) -> impl Iterator<Item = Id> + '_ {
        self.references
            .values()
            .flat_map(|input| recipe_dependencies(&input.recipe))
    }
}

fn recipe_dependencies<Id: Copy>(recipe: &ReferenceRecipe<Id>) -> [Id; 2] {
    let ReferencePath::GeneratedFromRole { source } = &recipe.path;
    [recipe.producer, source.feature]
}

const AUTHORED_GRAPH_VERSION: u32 = 1;

/// A versioned record of authored history and activation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthoredGraph<Id, Parameters, RefId> {
    pub version: u32,
    /// Features in authored order.
    pub features: Vec<Feature<Id, Parameters, RefId>>,
    /// Suppressed feature IDs, serialized in ascending order.
    #[serde(bound(deserialize = "Id: Deserialize<'de> + Ord"))]
    pub suppressed: BTreeSet<Id>,
    /// The inclusive rollback marker, or `None` if the head is selected.
    pub rollback_marker: Option<Id>,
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
    /// Optional measurements of entities in the inventory.
    pub signatures: BTreeMap<EntityId, Signature>,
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

/// A candidate authored graph that the runtime cannot accept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError<Id> {
    Graph(GraphError<Id>),
    /// The zero-based position is outside the operation's range for this history length.
    PositionOutOfBounds {
        index: usize,
        len: usize,
    },
    /// The dependency does not precede the feature in authored order.
    OrderViolation {
        feature: Id,
        dependency: Id,
    },
    /// Move the rollback marker before removing the feature it selects.
    RollbackMarker {
        feature: Id,
    },
    /// The feature does not have a named input with this key.
    UnknownReference {
        feature: Id,
        name: String,
    },
}

/// A decoded authored graph that the runtime cannot load.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthoredGraphLoadError<Id> {
    /// The version is checked before interpreting the authored graph.
    UnsupportedVersion { version: u32 },
    /// Graph, authored order, or activation validation failed.
    Edit(EditError<Id>),
}

/// A rebuild that could not commit its staged results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebuildError<Id> {
    Graph(GraphError<Id>),
    RevisionExhausted,
    Interrupted { feature: Id },
}

/// Failure of a feature in a rebuild that committed partial results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureFailure<Id, Failure> {
    MissingEvaluator { key: String },
    Evaluation(Failure),
    InvalidResult(ReferenceError<Id>),
}

/// A required input that prevented evaluator dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockReason<Id, RefId> {
    /// Direct dependencies with no current result, in feature ID order.
    Upstream { features: Vec<Id> },
    InvalidReference {
        name: String,
        reference: RefId,
        error: ReferenceError<Id>,
    },
    /// The named input's lost or ambiguous claim is in the report's references.
    UnresolvedReference { name: String },
}

/// The result available for a feature after a rebuild commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureStatus<Id, RefId, Failure> {
    Current {
        revision: ResultRevision,
    },
    Suppressed {
        stale_revision: Option<ResultRevision>,
    },
    /// The feature follows the rollback marker in authored order.
    BeyondRollback {
        stale_revision: Option<ResultRevision>,
    },
    Failed {
        stale_revision: Option<ResultRevision>,
        failure: FeatureFailure<Id, Failure>,
    },
    Blocked {
        stale_revision: Option<ResultRevision>,
        reason: BlockReason<Id, RefId>,
    },
}

/// The outcome of a committed rebuild, including any partial results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RebuildReport<Id, RefId, Failure> {
    pub dirty: BTreeSet<Id>,
    /// Evaluator calls in dispatch order, including callbacks that failed.
    pub order: Vec<Id>,
    /// Replay claims produced during this run, including lost or ambiguous inputs.
    pub references: BTreeMap<Id, BTreeMap<String, ReferenceReport<Id, RefId>>>,
    /// Committed statuses for every authored feature, including reused results.
    pub statuses: BTreeMap<Id, FeatureStatus<Id, RefId, Failure>>,
}

#[derive(PartialEq, Eq)]
enum Inactive {
    Suppressed,
    BeyondRollback,
}

/// Authored features, pending edits and the last committed results.
pub struct Runtime<Id, Parameters, RefId, Output> {
    features: BTreeMap<Id, Feature<Id, Parameters, RefId>>,
    authored_order: Vec<Id>,
    rollback_marker: Option<Id>,
    suppressed: BTreeSet<Id>,
    committed_inactive: BTreeMap<Id, Inactive>,
    pending_removals: BTreeSet<Id>,
    dirty: BTreeSet<Id>,
    revision: ResultRevision,
    results: BTreeMap<Id, CachedResult<Id, Output>>,
    unavailable: BTreeSet<Id>,
}

impl<Id: Copy + Ord, Parameters, RefId, Output> Runtime<Id, Parameters, RefId, Output> {
    /// Validate the graph and use the full planner schedule as authored order.
    /// The input features may be supplied in any order.
    pub fn new(
        features: impl IntoIterator<Item = Feature<Id, Parameters, RefId>>,
    ) -> Result<Self, GraphError<Id>> {
        let features: Vec<_> = features.into_iter().collect();
        let authored_order = regeneration_order(
            features
                .iter()
                .map(|feature| (feature.id, feature.required_dependencies().collect())),
            features.iter().map(|feature| feature.id),
        )?;
        Ok(Self::from_validated_features(features, authored_order))
    }

    /// Keep the supplied feature order for authored history.
    ///
    /// Every prerequisite must precede its consumer, including prerequisites
    /// from named references. Evaluator dispatch still chooses the lowest ready ID.
    pub fn new_ordered(
        features: impl IntoIterator<Item = Feature<Id, Parameters, RefId>>,
    ) -> Result<Self, EditError<Id>> {
        let features: Vec<_> = features.into_iter().collect();
        Self::validate_ordered(&features)?;
        let authored_order = features.iter().map(|feature| feature.id).collect();
        Ok(Self::from_validated_features(features, authored_order))
    }

    fn validate_ordered(
        features: &[impl Borrow<Feature<Id, Parameters, RefId>>],
    ) -> Result<(), EditError<Id>> {
        Self::validate_ordered_dependencies(features.iter().map(|feature| {
            let feature = feature.borrow();
            (feature.id, feature.required_dependencies())
        }))
    }

    fn validate_ordered_dependencies<Dependencies: Iterator<Item = Id>>(
        dependencies: impl Iterator<Item = (Id, Dependencies)> + Clone,
    ) -> Result<(), EditError<Id>> {
        regeneration_order(
            dependencies
                .clone()
                .map(|(id, required)| (id, required.collect())),
            [],
        )
        .map_err(EditError::Graph)?;

        let mut preceding = BTreeSet::new();
        for (feature, mut required) in dependencies {
            if let Some(dependency) = required.find(|dependency| !preceding.contains(dependency)) {
                return Err(EditError::OrderViolation {
                    feature,
                    dependency,
                });
            }
            preceding.insert(feature);
        }
        Ok(())
    }

    /// Validate and load an authored graph at revision zero with empty result
    /// caches and every feature dirty.
    ///
    /// Bind consumer evaluators by their saved keys when rebuilding.
    pub fn from_authored_graph(
        graph: AuthoredGraph<Id, Parameters, RefId>,
    ) -> Result<Self, AuthoredGraphLoadError<Id>> {
        if graph.version != AUTHORED_GRAPH_VERSION {
            return Err(AuthoredGraphLoadError::UnsupportedVersion {
                version: graph.version,
            });
        }

        let mut runtime =
            Self::new_ordered(graph.features).map_err(AuthoredGraphLoadError::Edit)?;
        let activation_error = |error| AuthoredGraphLoadError::Edit(EditError::Graph(error));
        for id in graph.suppressed {
            runtime.set_suppressed(id, true).map_err(activation_error)?;
        }
        runtime
            .set_rollback_marker(graph.rollback_marker)
            .map_err(activation_error)?;
        Ok(runtime)
    }

    fn from_validated_features(
        features: Vec<Feature<Id, Parameters, RefId>>,
        authored_order: Vec<Id>,
    ) -> Self {
        let features: BTreeMap<_, _> = features
            .into_iter()
            .map(|feature| (feature.id, feature))
            .collect();
        Self {
            dirty: features.keys().copied().collect(),
            features,
            authored_order,
            rollback_marker: None,
            suppressed: BTreeSet::new(),
            committed_inactive: BTreeMap::new(),
            pending_removals: BTreeSet::new(),
            revision: 0,
            results: BTreeMap::new(),
            unavailable: BTreeSet::new(),
        }
    }

    /// Feature IDs in the validated authored history order.
    pub fn authored_order(&self) -> &[Id] {
        &self.authored_order
    }

    /// Export authored history and activation state, including pending edits.
    pub fn authored_graph(&self) -> AuthoredGraph<Id, Parameters, RefId>
    where
        Parameters: Clone,
        RefId: Clone,
    {
        AuthoredGraph {
            version: AUTHORED_GRAPH_VERSION,
            features: self
                .authored_order
                .iter()
                .map(|id| self.features[id].clone())
                .collect(),
            suppressed: self.suppressed.clone(),
            rollback_marker: self.rollback_marker,
        }
    }

    /// Look up the authored feature, including pending edits.
    pub fn feature(&self, id: Id) -> Option<&Feature<Id, Parameters, RefId>> {
        self.features.get(&id)
    }

    /// The revision of the last committed rebuild, or zero before the first build.
    pub fn revision(&self) -> ResultRevision {
        self.revision
    }

    /// The authored rollback marker, or `None` if the head is selected.
    pub fn rollback_marker(&self) -> Option<Id> {
        self.rollback_marker
    }

    /// Stage an inclusive rollback prefix. Use `None` to select the head.
    /// Result visibility changes on rebuild commit.
    pub fn set_rollback_marker(&mut self, marker: Option<Id>) -> Result<(), GraphError<Id>> {
        if let Some(id) = marker.filter(|id| !self.features.contains_key(id)) {
            return Err(GraphError::UnknownChange(id));
        }
        self.rollback_marker = marker;
        Ok(())
    }

    /// The authored suppression flag, or `None` if the feature is unknown.
    pub fn is_suppressed(&self, id: Id) -> Option<bool> {
        self.features
            .contains_key(&id)
            .then(|| self.suppressed.contains(&id))
    }

    /// Stage a suppression change. Result visibility changes on rebuild commit.
    pub fn set_suppressed(&mut self, id: Id, suppressed: bool) -> Result<(), GraphError<Id>> {
        if !self.features.contains_key(&id) {
            return Err(GraphError::UnknownChange(id));
        }
        if suppressed {
            self.suppressed.insert(id);
        } else {
            self.suppressed.remove(&id);
        }
        Ok(())
    }

    /// Roots marked by insertion, parameter or dependency edits, or a prior
    /// failed or blocked run.
    /// The rebuild also considers pending activation changes and transitive dependents.
    pub fn dirty(&self) -> &BTreeSet<Id> {
        &self.dirty
    }

    /// Get a current output from the committed snapshot.
    pub fn current_result(&self, id: Id) -> Option<&CachedResult<Id, Output>> {
        if self.unavailable.contains(&id) {
            return None;
        }
        self.results.get(&id)
    }

    /// Get the last successful output of an unavailable feature for display.
    pub fn stale_result(&self, id: Id) -> Option<&CachedResult<Id, Output>> {
        if self.unavailable.contains(&id) {
            return self.results.get(&id);
        }
        None
    }

    /// Visit every cached output, including results of pending removals.
    #[cfg(feature = "python")]
    pub(crate) fn cached_outputs(&self) -> impl Iterator<Item = &Output> {
        self.results.values().map(|result| &result.output)
    }

    /// Resolve a standalone recipe against the current results.
    pub fn resolve<ReferenceId>(
        &self,
        reference: ReferenceId,
        recipe: &ReferenceRecipe<Id>,
    ) -> Result<ReferenceReport<Id, ReferenceId>, ReferenceError<Id>> {
        resolve_reference(reference, recipe, |id| {
            self.current_result(id).map(|result| &result.record)
        })
    }

    /// Insert a feature at a zero-based position in authored order.
    /// The current history length appends the feature. An accepted insertion
    /// marks the new feature dirty and leaves the committed snapshot intact.
    pub fn insert_feature(
        &mut self,
        index: usize,
        feature: Feature<Id, Parameters, RefId>,
    ) -> Result<(), EditError<Id>> {
        let len = self.authored_order.len();
        if index > len {
            return Err(EditError::PositionOutOfBounds { index, len });
        }
        let mut candidate: Vec<_> = self
            .authored_order
            .iter()
            .map(|id| &self.features[id])
            .collect();
        candidate.insert(index, &feature);
        Self::validate_ordered(&candidate)?;

        let id = feature.id;
        self.features.insert(id, feature);
        self.authored_order.insert(index, id);
        self.dirty.insert(id);
        Ok(())
    }

    /// Move an existing feature to its zero-based position in the final authored order.
    /// The rollback marker stays on the same feature. Rebuild considers any
    /// resulting activation changes.
    pub fn reorder_feature(&mut self, id: Id, index: usize) -> Result<(), EditError<Id>> {
        let len = self.authored_order.len();
        if index >= len {
            return Err(EditError::PositionOutOfBounds { index, len });
        }
        let previous = self
            .authored_order
            .iter()
            .position(|&feature| feature == id)
            .ok_or(EditError::Graph(GraphError::UnknownChange(id)))?;
        let mut order = self.authored_order.clone();
        order.remove(previous);
        order.insert(index, id);
        let candidate: Vec<_> = order.iter().map(|id| &self.features[id]).collect();
        Self::validate_ordered(&candidate)?;

        self.authored_order = order;
        Ok(())
    }

    /// Remove an unused feature from authored history.
    /// Explicit dependencies and named reference recipes must remain valid,
    /// and the rollback marker must select another feature or the head.
    /// The prior result remains visible until a rebuild commits the removal.
    pub fn remove_feature(&mut self, id: Id) -> Result<(), EditError<Id>> {
        if !self.features.contains_key(&id) {
            return Err(EditError::Graph(GraphError::UnknownChange(id)));
        }
        if self.rollback_marker == Some(id) {
            return Err(EditError::RollbackMarker { feature: id });
        }
        let candidate: Vec<_> = self
            .authored_order
            .iter()
            .filter(|&&feature| feature != id)
            .map(|feature| &self.features[feature])
            .collect();
        Self::validate_ordered(&candidate)?;

        self.features.remove(&id);
        self.authored_order.retain(|&feature| feature != id);
        self.suppressed.remove(&id);
        self.dirty.remove(&id);
        self.pending_removals.insert(id);
        Ok(())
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

    /// Replace the recipe of an existing named input, preserving its caller ID.
    ///
    /// A changed recipe must keep the graph and authored order valid. It marks
    /// the feature dirty and leaves the committed snapshot intact until rebuild.
    /// Submitting the same recipe leaves pending edits unchanged.
    pub fn set_reference(
        &mut self,
        id: Id,
        name: &str,
        recipe: ReferenceRecipe<Id>,
    ) -> Result<(), EditError<Id>> {
        let missing_reference = || EditError::UnknownReference {
            feature: id,
            name: name.into(),
        };
        let feature = self
            .features
            .get(&id)
            .ok_or(EditError::Graph(GraphError::UnknownChange(id)))?;
        let input = feature.references.get(name).ok_or_else(missing_reference)?;
        if input.recipe == recipe {
            return Ok(());
        }

        Self::validate_ordered_dependencies(self.authored_order.iter().map(|&feature_id| {
            let feature = &self.features[&feature_id];
            let replacement = &recipe;
            let references = feature.references.iter().flat_map(move |(key, input)| {
                let recipe = if feature_id == id && key == name {
                    replacement
                } else {
                    &input.recipe
                };
                recipe_dependencies(recipe)
            });
            let required = feature.dependencies.iter().copied().chain(references);
            (feature_id, required)
        }))?;

        let input = self
            .features
            .get_mut(&id)
            .and_then(|feature| feature.references.get_mut(name))
            .ok_or_else(missing_reference)?;
        input.recipe = recipe;
        self.dirty.insert(id);
        Ok(())
    }

    /// Replace a feature's explicit dependencies after validating the whole graph.
    ///
    /// Named references still contribute their required edges. A change to the
    /// explicit dependency set marks the feature for evaluation. The feature
    /// retains the submitted list, so reordering or repeating dependencies
    /// updates that list without scheduling evaluation.
    pub fn set_dependencies(&mut self, id: Id, dependencies: Vec<Id>) -> Result<(), EditError<Id>> {
        regeneration_order(
            self.features.values().map(|feature| {
                let required = if feature.id == id {
                    dependencies
                        .iter()
                        .copied()
                        .chain(feature.reference_dependencies())
                        .collect()
                } else {
                    feature.required_dependencies().collect()
                };
                (feature.id, required)
            }),
            [],
        )
        .map_err(EditError::Graph)?;

        // Only the replacement edges need a precedence check after graph validation.
        let feature = self
            .features
            .get_mut(&id)
            .ok_or(EditError::Graph(GraphError::UnknownChange(id)))?;
        let preceding: BTreeSet<_> = self
            .authored_order
            .iter()
            .take_while(|&&feature| feature != id)
            .copied()
            .collect();
        if let Some(&dependency) = dependencies.iter().find(|dep| !preceding.contains(dep)) {
            return Err(EditError::OrderViolation {
                feature: id,
                dependency,
            });
        }

        let previous: BTreeSet<_> = feature.dependencies.iter().copied().collect();
        let replacement: BTreeSet<_> = dependencies.iter().copied().collect();
        if previous != replacement {
            self.dirty.insert(id);
        }
        feature.dependencies = dependencies;
        Ok(())
    }

    /// Apply pending removals and activation changes, and run affected active features.
    /// Successful results share a new revision. Active failed or blocked features
    /// stay dirty. Interruption preserves the committed snapshot and pending changes.
    pub fn rebuild<Failure>(
        &mut self,
        evaluators: &mut Evaluators<'_, Id, Parameters, Output, Failure>,
    ) -> Result<RebuildReport<Id, RefId, Failure>, RebuildError<Id>>
    where
        RefId: Clone,
    {
        self.rebuild_impl(
            evaluators,
            #[cfg(test)]
            || {},
        )
    }

    fn rebuild_impl<Failure>(
        &mut self,
        evaluators: &mut Evaluators<'_, Id, Parameters, Output, Failure>,
        #[cfg(test)] planning_finished: impl FnOnce(),
    ) -> Result<RebuildReport<Id, RefId, Failure>, RebuildError<Id>>
    where
        RefId: Clone,
    {
        let mut inactive: BTreeMap<_, _> = self
            .suppressed
            .iter()
            .map(|&id| (id, Inactive::Suppressed))
            .collect();
        if let Some(marker) = self.rollback_marker {
            let suffix = self
                .authored_order
                .iter()
                .skip_while(|&&id| id != marker)
                .skip(1);
            inactive.extend(suffix.map(|&id| (id, Inactive::BeyondRollback)));
        }
        let activation_changes = inactive
            .keys()
            .chain(self.committed_inactive.keys())
            .filter(|id| self.features.contains_key(id))
            .filter(|&id| inactive.get(id) != self.committed_inactive.get(id));
        let roots: BTreeSet<_> = self
            .dirty
            .iter()
            .chain(activation_changes)
            .copied()
            .collect();
        let order = regeneration_order(
            self.features
                .values()
                .map(|feature| (feature.id, feature.required_dependencies().collect())),
            roots.iter().copied(),
        )
        .map_err(RebuildError::Graph)?;
        // An unchanged inactive dependent has no result to invalidate.
        let order: Vec<_> = order
            .into_iter()
            .filter(|id| !inactive.contains_key(id) || roots.contains(id))
            .collect();
        let dirty: BTreeSet<_> = order.iter().copied().collect();
        #[cfg(test)]
        planning_finished();

        let mut statuses: BTreeMap<_, _> = self
            .results
            .iter()
            .filter(|(id, _)| !self.pending_removals.contains(id))
            .filter(|(id, _)| !dirty.contains(id) && !self.unavailable.contains(id))
            .map(|(&id, result)| {
                (
                    id,
                    FeatureStatus::Current {
                        revision: result.record.scope.revision,
                    },
                )
            })
            .collect();
        // A reinserted ID starts without a result from the removed feature.
        let stale_revision = |id| {
            self.results
                .get(&id)
                .filter(|_| !self.pending_removals.contains(&id))
                .map(|result| result.record.scope.revision)
        };
        for (&id, state) in &inactive {
            let stale_revision = stale_revision(id);
            let status = match state {
                Inactive::Suppressed => FeatureStatus::Suppressed { stale_revision },
                Inactive::BeyondRollback => FeatureStatus::BeyondRollback { stale_revision },
            };
            statuses.insert(id, status);
        }
        let mut report = RebuildReport {
            dirty,
            order: Vec::new(),
            references: BTreeMap::new(),
            statuses,
        };
        let revision = if order.is_empty() {
            self.revision
        } else {
            self.revision
                .checked_add(1)
                .ok_or(RebuildError::RevisionExhausted)?
        };
        let mut staged = BTreeMap::<Id, CachedResult<Id, Output>>::new();
        'feature: for id in order {
            if inactive.contains_key(&id) {
                continue;
            }
            let feature = self
                .features
                .get(&id)
                .ok_or(RebuildError::Graph(GraphError::UnknownChange(id)))?;
            let stale_revision = stale_revision(id);
            let lookup = |producer| {
                if report.dirty.contains(&producer) {
                    staged.get(&producer)
                } else {
                    self.current_result(producer)
                }
            };
            let mut upstream = BTreeMap::new();
            let mut missing = Vec::new();
            for dependency in feature.required_dependencies().collect::<BTreeSet<_>>() {
                if let Some(result) = lookup(dependency) {
                    upstream.insert(dependency, result);
                } else {
                    missing.push(dependency);
                }
            }
            if !missing.is_empty() {
                report.statuses.insert(
                    id,
                    FeatureStatus::Blocked {
                        stale_revision,
                        reason: BlockReason::Upstream { features: missing },
                    },
                );
                continue;
            }
            let mut inputs = BTreeMap::new();
            for (name, input) in &feature.references {
                let claim = match resolve_reference(input.id.clone(), &input.recipe, |producer| {
                    lookup(producer).map(|result| &result.record)
                }) {
                    Ok(claim) => claim,
                    Err(error) => {
                        report.statuses.insert(
                            id,
                            FeatureStatus::Blocked {
                                stale_revision,
                                reason: BlockReason::InvalidReference {
                                    name: name.clone(),
                                    reference: input.id.clone(),
                                    error,
                                },
                            },
                        );
                        continue 'feature;
                    }
                };
                let entity = match claim.outcome {
                    ReferenceOutcome::Resolved { entity } => Some(entity),
                    ReferenceOutcome::Lost { .. } | ReferenceOutcome::Ambiguous { .. } => None,
                };
                report
                    .references
                    .entry(id)
                    .or_default()
                    .insert(name.clone(), claim);
                let Some(entity) = entity else {
                    report.statuses.insert(
                        id,
                        FeatureStatus::Blocked {
                            stale_revision,
                            reason: BlockReason::UnresolvedReference { name: name.clone() },
                        },
                    );
                    continue 'feature;
                };
                inputs.insert(name.clone(), entity);
            }

            let Some(evaluate) = evaluators.get_mut(&feature.evaluator) else {
                report.statuses.insert(
                    id,
                    FeatureStatus::Failed {
                        stale_revision,
                        failure: FeatureFailure::MissingEvaluator {
                            key: feature.evaluator.clone(),
                        },
                    },
                );
                continue;
            };
            report.order.push(id);
            let evaluated = match evaluate(Evaluation {
                feature: id,
                parameters: &feature.parameters,
                inputs: &inputs,
                upstream: &upstream,
            }) {
                Ok(evaluated) => evaluated,
                Err(EvaluationError::Failed(failure)) => {
                    report.statuses.insert(
                        id,
                        FeatureStatus::Failed {
                            stale_revision,
                            failure: FeatureFailure::Evaluation(failure),
                        },
                    );
                    continue;
                }
                Err(EvaluationError::Interrupted) => {
                    return Err(RebuildError::Interrupted { feature: id });
                }
            };
            let record = ResultRecord {
                scope: ResultScope {
                    producer: id,
                    revision,
                },
                inventory: evaluated.inventory,
                signatures: evaluated.signatures,
                roles: evaluated.roles,
                generated: evaluated.generated,
            };
            if let Err(error) =
                record.validate(|producer| upstream.get(&producer).map(|result| &result.record))
            {
                report.statuses.insert(
                    id,
                    FeatureStatus::Failed {
                        stale_revision,
                        failure: FeatureFailure::InvalidResult(error),
                    },
                );
                continue;
            }
            staged.insert(
                id,
                CachedResult {
                    record,
                    output: evaluated.output,
                },
            );
            report
                .statuses
                .insert(id, FeatureStatus::Current { revision });
        }
        self.dirty = report
            .dirty
            .iter()
            .copied()
            .filter(|id| !staged.contains_key(id) && !inactive.contains_key(id))
            .collect();
        self.unavailable = self.dirty.iter().chain(inactive.keys()).copied().collect();
        self.committed_inactive = inactive;
        for id in std::mem::take(&mut self.pending_removals) {
            self.results.remove(&id);
        }
        self.results.extend(staged);
        self.revision = revision;
        Ok(report)
    }
}

#[cfg(test)]
#[path = "../tests/fixtures/consumer_replay.rs"]
mod consumer_replay;

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::consumer_replay;

    #[test]
    #[ignore = "prints a local wall-clock baseline"]
    fn consumer_gate_timing() {
        const WARMUP: usize = 100;
        const REPETITIONS: usize = 1_000;
        let mut samples = [
            ("approve_shared_diameter", Vec::new(), Vec::new()),
            ("remove_copy_3", Vec::new(), Vec::new()),
            ("repair_to_copy_1", Vec::new(), Vec::new()),
            ("suppress_cut", Vec::new(), Vec::new()),
        ];
        let last = samples.last().unwrap().0;
        let recording = serde_json::from_str(consumer_replay::RECORDING).unwrap();
        // Check the ordinary entry point on the same recorded transitions.
        consumer_replay::replay_through(last, |name, runtime, report| {
            if samples.iter().any(|sample| sample.0 == name) {
                println!(
                    "{name}: {} features, calls {:?}",
                    runtime.authored_order().len(),
                    report.order,
                );
            }
        });
        for repetition in 0..WARMUP + REPETITIONS {
            consumer_replay::replay_recording(
                &recording,
                last,
                false,
                |name, mock, runtime| {
                    let Some((_, planning, regeneration)) =
                        samples.iter_mut().find(|sample| sample.0 == name)
                    else {
                        return mock.rebuild(runtime);
                    };
                    let mut evaluators = mock.evaluators(runtime.revision());
                    let start = Instant::now();
                    let mut boundary = start;
                    let report = runtime
                        .rebuild_impl(&mut evaluators, || boundary = Instant::now())
                        .unwrap();
                    let end = Instant::now();
                    if repetition >= WARMUP {
                        planning.push(boundary - start);
                        regeneration.push(end - boundary);
                    }
                    report
                },
                |_, _, _| {},
            );
        }

        println!("{REPETITIONS} samples after {WARMUP} warm-up replays");
        for (name, mut planning, mut regeneration) in samples {
            let median_ns = |times: &mut [Duration]| {
                assert_eq!(times.len(), REPETITIONS);
                times.sort_unstable();
                let middle = times.len() / 2;
                (times[middle - 1].as_nanos() + times[middle].as_nanos()) / 2
            };
            println!(
                "{name}: planning {} ns, regeneration {} ns (medians)",
                median_ns(&mut planning),
                median_ns(&mut regeneration),
            );
        }
    }
}
