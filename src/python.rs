use pyo3::create_exception;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

create_exception!(
    estema,
    GraphError,
    PyValueError,
    "An invalid feature graph or change set."
);

/// Return changed features and their dependents in deterministic dependency order.
///
/// Each feature is a pair of an unsigned 64-bit ID and its direct dependencies.
/// GraphError carries the error kind and the relevant caller IDs in its args.
#[pyfunction]
fn regeneration_order(features: Vec<(u64, Vec<u64>)>, changed: Vec<u64>) -> PyResult<Vec<u64>> {
    crate::regeneration_order(features, changed).map_err(|error| match error {
        crate::GraphError::DuplicateFeature(id) => GraphError::new_err(("duplicate_feature", id)),
        crate::GraphError::UnknownDependency {
            feature,
            dependency,
        } => GraphError::new_err(("unknown_dependency", feature, dependency)),
        crate::GraphError::UnknownChange(id) => GraphError::new_err(("unknown_change", id)),
        crate::GraphError::Cycle { blocked } => GraphError::new_err(("cycle", blocked)),
    })
}

#[pymodule]
fn estema(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("GraphError", module.py().get_type::<GraphError>())?;
    module.add_function(wrap_pyfunction!(regeneration_order, module)?)
}
