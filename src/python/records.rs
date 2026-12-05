use std::collections::BTreeMap;

use pyo3::create_exception;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use super::extract_dict;
use crate::reference;

create_exception!(
    estema,
    ReferenceRecordError,
    PyValueError,
    "A reference operation could not use the supplied results."
);

pub(super) fn reference_error(error: reference::ReferenceError<u64>) -> PyErr {
    ReferenceRecordError::new_err((ReferenceProblem::from(error),))
}

/// Capture a persistent recipe using retained records keyed by producer ID.
#[pyfunction]
fn capture_reference(pick: EntityRef, records: &Bound<'_, PyDict>) -> PyResult<ReferenceRecipe> {
    let records: BTreeMap<u64, ResultRecord> = extract_dict(records)?;
    reference::capture_reference(pick.into(), |id| records.get(&id).map(|result| &result.0))
        .map(ReferenceRecipe)
        .map_err(reference_error)
}

#[pyclass(module = "estema", name = "ResultScope", frozen, eq, get_all)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ResultScope {
    producer: u64,
    revision: u64,
}

#[pymethods]
impl ResultScope {
    #[new]
    fn new(producer: u64, revision: u64) -> Self {
        Self { producer, revision }
    }

    fn entity(&self, entity: u64) -> EntityRef {
        EntityRef {
            result: *self,
            entity,
        }
    }
}

impl From<reference::ResultScope<u64>> for ResultScope {
    fn from(value: reference::ResultScope<u64>) -> Self {
        Self::new(value.producer, value.revision)
    }
}

impl From<ResultScope> for reference::ResultScope<u64> {
    fn from(value: ResultScope) -> Self {
        Self {
            producer: value.producer,
            revision: value.revision,
        }
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct EntityRef {
    result: ResultScope,
    entity: u64,
}

#[pymethods]
impl EntityRef {
    #[new]
    fn new(result: ResultScope, entity: u64) -> Self {
        Self { result, entity }
    }
}

impl From<reference::EntityRef<u64>> for EntityRef {
    fn from(value: reference::EntityRef<u64>) -> Self {
        Self::new(value.result.into(), value.entity)
    }
}

impl From<EntityRef> for reference::EntityRef<u64> {
    fn from(value: EntityRef) -> Self {
        reference::ResultScope::from(value.result).entity(value.entity)
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Generated {
    origin: EntityRef,
    outputs: Vec<u64>,
}

#[pymethods]
impl Generated {
    #[new]
    fn new(origin: EntityRef, outputs: Vec<u64>) -> Self {
        Self { origin, outputs }
    }
}

impl From<reference::Generated<u64>> for Generated {
    fn from(value: reference::Generated<u64>) -> Self {
        Self::new(value.origin.into(), value.outputs)
    }
}

impl From<Generated> for reference::Generated<u64> {
    fn from(value: Generated) -> Self {
        Self {
            origin: value.origin.into(),
            outputs: value.outputs,
        }
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Signature {
    schema: String,
    value: i64,
}

#[pymethods]
impl Signature {
    #[new]
    fn new(schema: String, value: i64) -> Self {
        Self { schema, value }
    }
}

impl From<reference::Signature> for Signature {
    fn from(value: reference::Signature) -> Self {
        Self::new(value.schema, value.value)
    }
}

impl From<Signature> for reference::Signature {
    fn from(value: Signature) -> Self {
        Self {
            schema: value.schema,
            value: value.value,
        }
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct RoleRef {
    feature: u64,
    role: String,
}

#[pymethods]
impl RoleRef {
    #[new]
    fn new(feature: u64, role: String) -> Self {
        Self { feature, role }
    }
}

impl From<reference::RoleRef<u64>> for RoleRef {
    fn from(value: reference::RoleRef<u64>) -> Self {
        Self::new(value.feature, value.role)
    }
}

impl From<RoleRef> for reference::RoleRef<u64> {
    fn from(value: RoleRef) -> Self {
        Self {
            feature: value.feature,
            role: value.role,
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ReferenceRecipe(pub(super) reference::ReferenceRecipe<u64>);

#[pymethods]
impl ReferenceRecipe {
    #[new]
    #[pyo3(signature = (expected_kind, producer, source, signature=None))]
    fn new(
        expected_kind: String,
        producer: u64,
        source: RoleRef,
        signature: Option<Signature>,
    ) -> Self {
        Self(reference::ReferenceRecipe {
            expected_kind,
            producer,
            path: reference::ReferencePath::GeneratedFromRole {
                source: source.into(),
            },
            signature: signature.map(Into::into),
        })
    }

    #[getter]
    fn expected_kind(&self) -> &str {
        &self.0.expected_kind
    }

    #[getter]
    fn producer(&self) -> u64 {
        self.0.producer
    }

    #[getter]
    fn source(&self) -> RoleRef {
        let reference::ReferencePath::GeneratedFromRole { source } = &self.0.path;
        source.clone().into()
    }

    #[getter]
    fn signature(&self) -> Option<Signature> {
        self.0.signature.clone().map(Into::into)
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct NamedReference {
    id: String,
    recipe: ReferenceRecipe,
}

#[pymethods]
impl NamedReference {
    #[new]
    fn new(id: String, recipe: ReferenceRecipe) -> Self {
        Self { id, recipe }
    }
}

impl From<crate::runtime::NamedReference<u64, String>> for NamedReference {
    fn from(value: crate::runtime::NamedReference<u64, String>) -> Self {
        Self {
            id: value.id,
            recipe: ReferenceRecipe(value.recipe),
        }
    }
}

impl From<NamedReference> for crate::runtime::NamedReference<u64, String> {
    fn from(value: NamedReference) -> Self {
        Self {
            id: value.id,
            recipe: value.recipe.0,
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ResultRecord(pub(super) reference::ResultRecord<u64>);

#[pymethods]
impl ResultRecord {
    #[new]
    #[pyo3(signature = (scope, inventory, roles=None, generated=None, signatures=None))]
    fn new(
        scope: ResultScope,
        inventory: &Bound<'_, PyDict>,
        roles: Option<&Bound<'_, PyDict>>,
        generated: Option<Vec<Generated>>,
        signatures: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let signatures: Option<BTreeMap<u64, Signature>> =
            signatures.map(extract_dict).transpose()?;
        Ok(Self(reference::ResultRecord {
            scope: scope.into(),
            inventory: extract_dict(inventory)?,
            roles: roles.map(extract_dict).transpose()?.unwrap_or_default(),
            generated: generated
                .unwrap_or_default()
                .into_iter()
                .map(Into::into)
                .collect(),
            signatures: signatures
                .unwrap_or_default()
                .into_iter()
                .map(|(entity, value)| (entity, value.into()))
                .collect(),
        }))
    }

    #[getter]
    fn scope(&self) -> ResultScope {
        self.0.scope.into()
    }

    #[getter]
    fn inventory(&self) -> BTreeMap<u64, String> {
        self.0.inventory.clone()
    }

    #[getter]
    fn roles(&self) -> BTreeMap<String, u64> {
        self.0.roles.clone()
    }

    #[getter]
    fn generated(&self) -> Vec<Generated> {
        self.0.generated.iter().cloned().map(Into::into).collect()
    }

    #[getter]
    fn signatures(&self) -> BTreeMap<u64, Signature> {
        self.0
            .signatures
            .iter()
            .map(|(&entity, value)| (entity, value.clone().into()))
            .collect()
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
pub(super) enum ProvenanceIssue {
    UnknownSignatureEntity { entity: u64 },
    UnknownRoleEntity { role: String, entity: u64 },
    InvalidOrigin { origin: EntityRef },
    UnknownGeneratedEntity { origin: EntityRef, entity: u64 },
    EntityWithoutOrigin { entity: u64 },
}

impl From<reference::ProvenanceIssue<u64>> for ProvenanceIssue {
    fn from(value: reference::ProvenanceIssue<u64>) -> Self {
        use reference::ProvenanceIssue as Core;
        match value {
            Core::UnknownSignatureEntity { entity } => Self::UnknownSignatureEntity { entity },
            Core::UnknownRoleEntity { role, entity } => Self::UnknownRoleEntity { role, entity },
            Core::InvalidOrigin { origin } => Self::InvalidOrigin {
                origin: origin.into(),
            },
            Core::UnknownGeneratedEntity { origin, entity } => Self::UnknownGeneratedEntity {
                origin: origin.into(),
                entity,
            },
            Core::EntityWithoutOrigin { entity } => Self::EntityWithoutOrigin { entity },
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
pub(super) enum ReferenceProblem {
    MissingResult {
        producer: u64,
    },
    WrongProducer {
        requested: u64,
        available: ResultScope,
    },
    WrongRevision {
        pick: EntityRef,
        available: ResultScope,
    },
    UnknownPick {
        pick: EntityRef,
    },
    UnsupportedCapture {
        pick: EntityRef,
    },
    InconsistentProvenance {
        result: ResultScope,
        issue: ProvenanceIssue,
    },
}

impl From<reference::ReferenceError<u64>> for ReferenceProblem {
    fn from(value: reference::ReferenceError<u64>) -> Self {
        use reference::ReferenceError as Core;
        match value {
            Core::MissingResult { producer } => Self::MissingResult { producer },
            Core::WrongProducer {
                requested,
                available,
            } => Self::WrongProducer {
                requested,
                available: available.into(),
            },
            Core::WrongRevision { pick, available } => Self::WrongRevision {
                pick: pick.into(),
                available: available.into(),
            },
            Core::UnknownPick { pick } => Self::UnknownPick { pick: pick.into() },
            Core::UnsupportedCapture { pick } => Self::UnsupportedCapture { pick: pick.into() },
            Core::InconsistentProvenance { result, issue } => Self::InconsistentProvenance {
                result: result.into(),
                issue: issue.into(),
            },
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
pub(super) enum ReferenceOutcome {
    Resolved {
        entity: EntityRef,
    },
    Lost {
        at: u64,
        last_matched: Option<EntityRef>,
    },
    Ambiguous {
        at: u64,
    },
}

impl From<reference::ReferenceOutcome<u64>> for ReferenceOutcome {
    fn from(value: reference::ReferenceOutcome<u64>) -> Self {
        use reference::ReferenceOutcome as Core;
        match value {
            Core::Resolved { entity } => Self::Resolved {
                entity: entity.into(),
            },
            Core::Lost { at, last_matched } => Self::Lost {
                at,
                last_matched: last_matched.map(Into::into),
            },
            Core::Ambiguous { at } => Self::Ambiguous { at },
        }
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
pub(super) struct ReferenceReport {
    reference: String,
    producer: ResultScope,
    source: RoleRef,
    candidates: Vec<u64>,
    outcome: ReferenceOutcome,
}

impl From<reference::ReferenceReport<u64, String>> for ReferenceReport {
    fn from(value: reference::ReferenceReport<u64, String>) -> Self {
        Self {
            reference: value.reference,
            producer: value.producer.into(),
            source: value.source.into(),
            candidates: value.candidates,
            outcome: value.outcome.into(),
        }
    }
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<ResultScope>()?;
    module.add_class::<EntityRef>()?;
    module.add_class::<Generated>()?;
    module.add_class::<Signature>()?;
    module.add_class::<RoleRef>()?;
    module.add_class::<ReferenceRecipe>()?;
    module.add_class::<NamedReference>()?;
    module.add_class::<ResultRecord>()?;
    module.add_class::<ProvenanceIssue>()?;
    module.add_class::<ReferenceProblem>()?;
    module.add_class::<ReferenceOutcome>()?;
    module.add_class::<ReferenceReport>()?;
    module.add(
        "ReferenceRecordError",
        module.py().get_type::<ReferenceRecordError>(),
    )?;
    module.add_function(wrap_pyfunction!(capture_reference, module)?)
}
