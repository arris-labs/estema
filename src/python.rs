use std::collections::BTreeMap;

use pyo3::create_exception;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

mod parameters;
mod records;
mod runtime;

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
    crate::regeneration_order(features, changed).map_err(graph_error)
}

fn graph_error(error: crate::GraphError<u64>) -> PyErr {
    match error {
        crate::GraphError::DuplicateFeature(id) => GraphError::new_err(("duplicate_feature", id)),
        crate::GraphError::UnknownDependency {
            feature,
            dependency,
        } => GraphError::new_err(("unknown_dependency", feature, dependency)),
        crate::GraphError::UnknownChange(id) => GraphError::new_err(("unknown_change", id)),
        crate::GraphError::Cycle { blocked } => GraphError::new_err(("cycle", blocked)),
    }
}

fn extract_dict<'py, K, V>(dict: &Bound<'py, PyDict>) -> PyResult<BTreeMap<K, V>>
where
    K: FromPyObject<'py> + Ord,
    V: FromPyObject<'py>,
{
    // ID conversion can call Python's __index__, which may mutate the dict.
    // Snapshot the items before any conversion can run Python code.
    dict.items().iter().map(|item| item.extract()).collect()
}

#[pymodule]
fn estema(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("GraphError", module.py().get_type::<GraphError>())?;
    module.add_function(wrap_pyfunction!(regeneration_order, module)?)?;
    records::register(module)?;
    runtime::register(module)
}
