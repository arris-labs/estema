use std::cell::Cell;
use std::collections::BTreeMap;

use pyo3::PyTraverseError;
use pyo3::create_exception;
use pyo3::exceptions::{PyRuntimeError, PyTypeError, PyValueError};
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyMapping, PyMappingMethods};

use super::parameters::Parameters;
use super::records::{
    EntityRef, Generated, NamedReference, ReferenceProblem, ReferenceRecipe, ReferenceReport,
    ResultRecord, Signature, reference_error,
};
use super::{extract_dict, graph_error};
use crate::runtime as core;

create_exception!(
    estema,
    EditError,
    PyValueError,
    "An invalid authored graph edit."
);
create_exception!(
    estema,
    RebuildError,
    PyRuntimeError,
    "A rebuild that could not commit."
);
create_exception!(
    estema,
    GraphRecordError,
    PyValueError,
    "An invalid or unsupported authored graph JSON record."
);

type CoreFeature = core::Feature<u64, Parameters, String>;
type CoreRuntime = core::Runtime<u64, Parameters, String, Py<PyAny>>;

fn edit_error(error: core::EditError<u64>) -> PyErr {
    match error {
        core::EditError::Graph(error) => graph_error(error),
        core::EditError::PositionOutOfBounds { index, len } => {
            EditError::new_err(("position_out_of_bounds", index, len))
        }
        core::EditError::OrderViolation {
            feature,
            dependency,
        } => EditError::new_err(("order_violation", feature, dependency)),
        core::EditError::RollbackMarker { feature } => {
            EditError::new_err(("rollback_marker", feature))
        }
        core::EditError::UnknownReference { feature, name } => {
            EditError::new_err(("unknown_reference", feature, name))
        }
    }
}

fn rebuild_error(error: core::RebuildError<u64>) -> PyErr {
    match error {
        core::RebuildError::Graph(error) => graph_error(error),
        core::RebuildError::RevisionExhausted => RebuildError::new_err(("revision_exhausted",)),
        core::RebuildError::Interrupted { feature } => {
            RebuildError::new_err(("interrupted", feature))
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
struct Feature(CoreFeature);

#[pymethods]
impl Feature {
    #[new]
    #[pyo3(signature = (id, evaluator, parameters, dependencies=None, references=None))]
    fn new(
        id: u64,
        evaluator: String,
        parameters: &Bound<'_, PyAny>,
        dependencies: Option<Vec<u64>>,
        references: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let references: Option<BTreeMap<String, NamedReference>> =
            references.map(extract_dict).transpose()?;
        Ok(Self(core::Feature {
            id,
            evaluator,
            parameters: Parameters::from_python(parameters)?,
            dependencies: dependencies.unwrap_or_default(),
            references: references
                .unwrap_or_default()
                .into_iter()
                .map(|(name, reference)| (name, reference.into()))
                .collect(),
        }))
    }

    #[getter]
    fn id(&self) -> u64 {
        self.0.id
    }

    #[getter]
    fn evaluator(&self) -> &str {
        &self.0.evaluator
    }

    #[getter]
    fn parameters(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        self.0.parameters.to_python(py)
    }

    #[getter]
    fn dependencies(&self) -> Vec<u64> {
        self.0.dependencies.clone()
    }

    #[getter]
    fn references(&self) -> BTreeMap<String, NamedReference> {
        self.0
            .references
            .iter()
            .map(|(name, reference)| (name.clone(), reference.clone().into()))
            .collect()
    }
}

#[pyclass(module = "estema", frozen)]
struct CachedResult {
    record: ResultRecord,
    output: Py<PyAny>,
}

impl CachedResult {
    fn new(py: Python<'_>, value: &core::CachedResult<u64, Py<PyAny>>) -> Self {
        Self {
            record: ResultRecord(value.record.clone()),
            output: value.output.clone_ref(py),
        }
    }
}

#[pymethods]
impl CachedResult {
    #[getter]
    fn record(&self) -> ResultRecord {
        self.record.clone()
    }

    #[getter]
    fn output(&self, py: Python<'_>) -> Py<PyAny> {
        self.output.clone_ref(py)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.output)
    }
}

#[pyclass(module = "estema", frozen)]
struct EvaluationSuccess(core::EvaluationOutput<u64, Py<PyAny>>);

#[pymethods]
impl EvaluationSuccess {
    #[new]
    #[pyo3(signature = (output, inventory=None, roles=None, generated=None, signatures=None))]
    fn new(
        output: Py<PyAny>,
        inventory: Option<&Bound<'_, PyDict>>,
        roles: Option<&Bound<'_, PyDict>>,
        generated: Option<Vec<Generated>>,
        signatures: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        let signatures: Option<BTreeMap<u64, Signature>> =
            signatures.map(extract_dict).transpose()?;
        Ok(Self(core::EvaluationOutput {
            output,
            inventory: inventory.map(extract_dict).transpose()?.unwrap_or_default(),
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

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.0.output)
    }
}

#[pyclass(module = "estema", frozen, eq, get_all)]
#[derive(Clone, PartialEq, Eq)]
struct EvaluationFailed {
    code: String,
    message: String,
}

#[pymethods]
impl EvaluationFailed {
    #[new]
    fn new(code: String, message: String) -> Self {
        Self { code, message }
    }
}

#[pyclass(module = "estema", frozen)]
struct EvaluationInterrupted;

#[pymethods]
impl EvaluationInterrupted {
    #[new]
    fn new() -> Self {
        Self
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
enum FeatureFailure {
    MissingEvaluator { key: String },
    Evaluation { error: EvaluationFailed },
    InvalidResult { error: ReferenceProblem },
}

impl From<core::FeatureFailure<u64, EvaluationFailed>> for FeatureFailure {
    fn from(value: core::FeatureFailure<u64, EvaluationFailed>) -> Self {
        match value {
            core::FeatureFailure::MissingEvaluator { key } => Self::MissingEvaluator { key },
            core::FeatureFailure::Evaluation(error) => Self::Evaluation { error },
            core::FeatureFailure::InvalidResult(error) => Self::InvalidResult {
                error: error.into(),
            },
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
enum BlockReason {
    Upstream {
        features: Vec<u64>,
    },
    InvalidReference {
        name: String,
        reference: String,
        error: ReferenceProblem,
    },
    UnresolvedReference {
        name: String,
    },
}

impl From<core::BlockReason<u64, String>> for BlockReason {
    fn from(value: core::BlockReason<u64, String>) -> Self {
        match value {
            core::BlockReason::Upstream { features } => Self::Upstream { features },
            core::BlockReason::InvalidReference {
                name,
                reference,
                error,
            } => Self::InvalidReference {
                name,
                reference,
                error: error.into(),
            },
            core::BlockReason::UnresolvedReference { name } => Self::UnresolvedReference { name },
        }
    }
}

#[pyclass(module = "estema", frozen, eq)]
#[derive(Clone, PartialEq, Eq)]
enum FeatureStatus {
    Current {
        revision: u64,
    },
    Suppressed {
        stale_revision: Option<u64>,
    },
    BeyondRollback {
        stale_revision: Option<u64>,
    },
    Failed {
        stale_revision: Option<u64>,
        failure: FeatureFailure,
    },
    Blocked {
        stale_revision: Option<u64>,
        reason: BlockReason,
    },
}

impl From<core::FeatureStatus<u64, String, EvaluationFailed>> for FeatureStatus {
    fn from(value: core::FeatureStatus<u64, String, EvaluationFailed>) -> Self {
        use core::FeatureStatus as Core;
        match value {
            Core::Current { revision } => Self::Current { revision },
            Core::Suppressed { stale_revision } => Self::Suppressed { stale_revision },
            Core::BeyondRollback { stale_revision } => Self::BeyondRollback { stale_revision },
            Core::Failed {
                stale_revision,
                failure,
            } => Self::Failed {
                stale_revision,
                failure: failure.into(),
            },
            Core::Blocked {
                stale_revision,
                reason,
            } => Self::Blocked {
                stale_revision,
                reason: reason.into(),
            },
        }
    }
}

#[pyclass(module = "estema", frozen, get_all)]
struct RebuildReport {
    dirty: Vec<u64>,
    order: Vec<u64>,
    references: BTreeMap<u64, BTreeMap<String, ReferenceReport>>,
    statuses: BTreeMap<u64, FeatureStatus>,
}

impl From<core::RebuildReport<u64, String, EvaluationFailed>> for RebuildReport {
    fn from(value: core::RebuildReport<u64, String, EvaluationFailed>) -> Self {
        Self {
            dirty: value.dirty.into_iter().collect(),
            order: value.order,
            references: value
                .references
                .into_iter()
                .map(|(id, references)| {
                    (
                        id,
                        references
                            .into_iter()
                            .map(|(name, claim)| (name, claim.into()))
                            .collect(),
                    )
                })
                .collect(),
            statuses: value
                .statuses
                .into_iter()
                .map(|(id, status)| (id, status.into()))
                .collect(),
        }
    }
}

#[pyclass(module = "estema")]
struct Runtime {
    // Drop opaque outputs if the Python collector breaks a cycle.
    inner: Option<CoreRuntime>,
}

fn cleared_runtime() -> PyErr {
    PyRuntimeError::new_err("runtime was cleared by the garbage collector")
}

impl Runtime {
    fn core(&self) -> PyResult<&CoreRuntime> {
        self.inner.as_ref().ok_or_else(cleared_runtime)
    }

    fn core_mut(&mut self) -> PyResult<&mut CoreRuntime> {
        self.inner.as_mut().ok_or_else(cleared_runtime)
    }
}

#[pymethods]
impl Runtime {
    #[new]
    #[pyo3(signature = (features, *, ordered=false))]
    fn new(features: Vec<Feature>, ordered: bool) -> PyResult<Self> {
        let features = features.into_iter().map(|feature| feature.0);
        let inner = if ordered {
            CoreRuntime::new_ordered(features).map_err(edit_error)?
        } else {
            CoreRuntime::new(features).map_err(graph_error)?
        };
        Ok(Self { inner: Some(inner) })
    }

    /// Load a v1 authored graph at revision zero with empty result caches.
    #[staticmethod]
    fn load(record: &str) -> PyResult<Self> {
        let graph = serde_json::from_str(record)
            .map_err(|error| GraphRecordError::new_err(("invalid_json", error.to_string())))?;
        let inner = CoreRuntime::from_authored_graph(graph).map_err(|error| match error {
            core::AuthoredGraphLoadError::UnsupportedVersion { version } => {
                GraphRecordError::new_err(("unsupported_version", version))
            }
            core::AuthoredGraphLoadError::Edit(error) => edit_error(error),
        })?;
        Ok(Self { inner: Some(inner) })
    }

    /// Save the authored graph, including pending edits, as v1 JSON text.
    fn save(&self) -> PyResult<String> {
        serde_json::to_string(&self.core()?.authored_graph())
            .map_err(|error| GraphRecordError::new_err(("encode_error", error.to_string())))
    }

    /// Resolve a standalone recipe against the committed current results.
    fn resolve(&self, reference: String, recipe: ReferenceRecipe) -> PyResult<ReferenceReport> {
        self.core()?
            .resolve(reference, &recipe.0)
            .map(Into::into)
            .map_err(reference_error)
    }

    #[getter]
    fn authored_order(&self) -> PyResult<Vec<u64>> {
        Ok(self.core()?.authored_order().to_vec())
    }

    #[getter]
    fn revision(&self) -> PyResult<u64> {
        Ok(self.core()?.revision())
    }

    #[getter]
    fn dirty(&self) -> PyResult<Vec<u64>> {
        Ok(self.core()?.dirty().iter().copied().collect())
    }

    #[getter]
    fn rollback_marker(&self) -> PyResult<Option<u64>> {
        Ok(self.core()?.rollback_marker())
    }

    fn feature(&self, id: u64) -> PyResult<Option<Feature>> {
        Ok(self.core()?.feature(id).cloned().map(Feature))
    }

    fn current_result(&self, py: Python<'_>, id: u64) -> PyResult<Option<CachedResult>> {
        Ok(self
            .core()?
            .current_result(id)
            .map(|result| CachedResult::new(py, result)))
    }

    fn stale_result(&self, py: Python<'_>, id: u64) -> PyResult<Option<CachedResult>> {
        Ok(self
            .core()?
            .stale_result(id)
            .map(|result| CachedResult::new(py, result)))
    }

    fn is_suppressed(&self, id: u64) -> PyResult<Option<bool>> {
        Ok(self.core()?.is_suppressed(id))
    }

    /// Insert a feature at a zero-based authored position. The length appends.
    fn insert_feature(&mut self, index: usize, feature: Feature) -> PyResult<()> {
        self.core_mut()?
            .insert_feature(index, feature.0)
            .map_err(edit_error)
    }

    /// Move a feature to a zero-based position in the final authored order.
    fn reorder_feature(&mut self, id: u64, index: usize) -> PyResult<()> {
        self.core_mut()?
            .reorder_feature(id, index)
            .map_err(edit_error)
    }

    /// Stage removal of an unused feature. Its cached result remains until commit.
    fn remove_feature(&mut self, id: u64) -> PyResult<()> {
        self.core_mut()?.remove_feature(id).map_err(edit_error)
    }

    fn set_parameters(&mut self, id: u64, parameters: &Bound<'_, PyAny>) -> PyResult<()> {
        let parameters = Parameters::from_python(parameters)?;
        self.core_mut()?
            .set_parameters(id, parameters)
            .map_err(graph_error)
    }

    fn set_dependencies(&mut self, id: u64, dependencies: Vec<u64>) -> PyResult<()> {
        self.core_mut()?
            .set_dependencies(id, dependencies)
            .map_err(edit_error)
    }

    /// Replace the recipe of an existing named input and keep its caller ID.
    fn set_reference(&mut self, id: u64, name: &str, recipe: ReferenceRecipe) -> PyResult<()> {
        self.core_mut()?
            .set_reference(id, name, recipe.0)
            .map_err(edit_error)
    }

    fn set_suppressed(&mut self, id: u64, suppressed: bool) -> PyResult<()> {
        self.core_mut()?
            .set_suppressed(id, suppressed)
            .map_err(graph_error)
    }

    #[pyo3(signature = (marker))]
    fn set_rollback_marker(&mut self, marker: Option<u64>) -> PyResult<()> {
        self.core_mut()?
            .set_rollback_marker(marker)
            .map_err(graph_error)
    }

    fn rebuild(
        &mut self,
        py: Python<'_>,
        evaluators: &Bound<'_, PyMapping>,
    ) -> PyResult<RebuildReport> {
        // A Python exception uses the core's interruption path, which drops all
        // staged results. Keep the exception to return it unchanged to Python.
        let exception = Cell::new(None);
        let mut dispatch = core::Evaluators::<u64, Parameters, Py<PyAny>, EvaluationFailed>::new();
        for row in evaluators.items()?.iter() {
            let (key, evaluator) = row.extract::<(String, Bound<'_, PyAny>)>()?;
            let exception = &exception;
            dispatch.insert(
                key,
                Box::new(move |evaluation| {
                    evaluate(py, &evaluator, evaluation).unwrap_or_else(|error| {
                        exception.set(Some(error));
                        Err(core::EvaluationError::Interrupted)
                    })
                }),
            );
        }
        let rebuilt = self.core_mut()?.rebuild(&mut dispatch);
        if let Some(error) = exception.take() {
            return Err(error);
        }
        rebuilt.map(Into::into).map_err(rebuild_error)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        if let Some(runtime) = &self.inner {
            for output in runtime.cached_outputs() {
                visit.call(output)?;
            }
        }
        Ok(())
    }

    fn __clear__(&mut self) {
        self.inner = None;
    }
}

type EvaluationResult =
    Result<core::EvaluationOutput<u64, Py<PyAny>>, core::EvaluationError<EvaluationFailed>>;

fn evaluate(
    py: Python<'_>,
    evaluator: &Bound<'_, PyAny>,
    evaluation: core::Evaluation<'_, u64, Parameters, Py<PyAny>>,
) -> PyResult<EvaluationResult> {
    let inputs: BTreeMap<_, EntityRef> = evaluation
        .inputs
        .iter()
        .map(|(name, &entity)| (name.as_str(), entity.into()))
        .collect();
    let upstream: BTreeMap<_, _> = evaluation
        .upstream
        .iter()
        .map(|(&id, result)| (id, CachedResult::new(py, result)))
        .collect();
    let returned = evaluator.call1((
        evaluation.feature,
        evaluation.parameters.to_python(py)?,
        inputs,
        upstream,
    ))?;

    if let Ok(result) = returned.cast::<EvaluationSuccess>() {
        let result = &result.get().0;
        return Ok(Ok(core::EvaluationOutput {
            output: result.output.clone_ref(py),
            inventory: result.inventory.clone(),
            signatures: result.signatures.clone(),
            roles: result.roles.clone(),
            generated: result.generated.clone(),
        }));
    }
    if let Ok(result) = returned.cast::<EvaluationFailed>() {
        return Ok(Err(core::EvaluationError::Failed(result.get().clone())));
    }
    if returned.is_instance_of::<EvaluationInterrupted>() {
        return Ok(Err(core::EvaluationError::Interrupted));
    }
    Err(PyTypeError::new_err(
        "evaluator must return EvaluationSuccess, EvaluationFailed or EvaluationInterrupted",
    ))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("EditError", module.py().get_type::<EditError>())?;
    module.add("RebuildError", module.py().get_type::<RebuildError>())?;
    module.add(
        "GraphRecordError",
        module.py().get_type::<GraphRecordError>(),
    )?;
    module.add_class::<Feature>()?;
    module.add_class::<CachedResult>()?;
    module.add_class::<EvaluationSuccess>()?;
    module.add_class::<EvaluationFailed>()?;
    module.add_class::<EvaluationInterrupted>()?;
    module.add_class::<FeatureFailure>()?;
    module.add_class::<BlockReason>()?;
    module.add_class::<FeatureStatus>()?;
    module.add_class::<RebuildReport>()?;
    module.add_class::<Runtime>()
}
