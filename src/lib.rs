#![doc = "Deterministic feature graph regeneration and references for parametric CAD."]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::fmt;

// Shared fixtures also exercise the library through integration tests.
#[cfg(test)]
extern crate self as estema;

#[cfg(feature = "python")]
mod python;
pub mod reference;
pub mod runtime;

/// A feature graph or change set that cannot be scheduled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError<Id> {
    /// Two graph entries declare the same feature ID.
    DuplicateFeature(Id),
    /// A feature depends on an ID absent from the graph.
    UnknownDependency { feature: Id, dependency: Id },
    /// A changed feature is absent from the graph.
    UnknownChange(Id),
    /// The features on or downstream of a dependency cycle, sorted by ID.
    Cycle { blocked: Vec<Id> },
}

impl<Id: fmt::Debug> fmt::Display for GraphError<Id> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateFeature(id) => write!(formatter, "duplicate feature {id:?}"),
            Self::UnknownDependency {
                feature,
                dependency,
            } => {
                write!(
                    formatter,
                    "feature {feature:?} depends on unknown feature {dependency:?}"
                )
            }
            Self::UnknownChange(id) => write!(formatter, "unknown changed feature {id:?}"),
            Self::Cycle { blocked } => write!(formatter, "dependency cycle blocks {blocked:?}"),
        }
    }
}

impl<Id: fmt::Debug> std::error::Error for GraphError<Id> {}

/// Return changed features and their transitive dependents in dependency order.
///
/// Each graph entry pairs a feature ID with its direct dependencies. Among
/// features ready to be visited at the same time, the lowest ID goes first.
/// Repeated dependency IDs and repeated changes count once. The entire graph
/// is validated, including components unrelated to the change set.
///
/// # Examples
///
/// ```
/// use estema::regeneration_order;
///
/// let features = [("sketch", vec![]), ("extrude", vec!["sketch"]), ("other", vec![])];
/// assert_eq!(regeneration_order(features, ["sketch"]), Ok(vec!["sketch", "extrude"]));
/// ```
pub fn regeneration_order<Id: Copy + Ord>(
    features: impl IntoIterator<Item = (Id, Vec<Id>)>,
    changed: impl IntoIterator<Item = Id>,
) -> Result<Vec<Id>, GraphError<Id>> {
    let mut pending = BTreeMap::<Id, BTreeSet<Id>>::new();
    for (feature, dependencies) in features {
        match pending.entry(feature) {
            Entry::Vacant(entry) => entry.insert(dependencies.into_iter().collect()),
            Entry::Occupied(_) => return Err(GraphError::DuplicateFeature(feature)),
        };
    }

    let mut dependents = BTreeMap::<Id, Vec<Id>>::new();
    let mut ready = BTreeSet::new();
    for (&feature, dependencies) in &pending {
        if dependencies.is_empty() {
            ready.insert(feature);
        }
        for &dependency in dependencies {
            if !pending.contains_key(&dependency) {
                return Err(GraphError::UnknownDependency {
                    feature,
                    dependency,
                });
            }
            dependents.entry(dependency).or_default().push(feature);
        }
    }

    let mut dirty = BTreeSet::new();
    for feature in changed {
        if !pending.contains_key(&feature) {
            return Err(GraphError::UnknownChange(feature));
        }
        dirty.insert(feature);
    }

    let mut order = Vec::new();
    while let Some(feature) = ready.pop_first() {
        pending.remove(&feature);
        let regenerate = dirty.remove(&feature);
        if regenerate {
            order.push(feature);
        }
        for dependent in dependents.remove(&feature).into_iter().flatten() {
            if regenerate {
                dirty.insert(dependent);
            }
            if let Some(dependencies) = pending.get_mut(&dependent) {
                dependencies.remove(&feature);
                if dependencies.is_empty() {
                    ready.insert(dependent);
                }
            }
        }
    }

    if pending.is_empty() {
        Ok(order)
    } else {
        Err(GraphError::Cycle {
            blocked: pending.into_keys().collect(),
        })
    }
}
