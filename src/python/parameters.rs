use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};
use serde_json::{Number, Value};

// Bound recursion for both deeply nested input and cyclic Python containers.
// Leave space for the v1 graph envelope in serde_json's default depth limit.
const MAX_PARAMETER_DEPTH: usize = 120;

pub(super) fn from_python(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    decode(value, 0)
}

fn decode(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
    if depth > MAX_PARAMETER_DEPTH {
        return Err(PyValueError::new_err(
            "authored parameters are cyclic or nested too deeply",
        ));
    }
    if value.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(value) = value.cast::<PyBool>() {
        return Ok(Value::Bool(value.is_true()));
    }
    if let Ok(value) = value.cast::<PyInt>() {
        let number = value
            .extract::<i64>()
            .map(Number::from)
            .or_else(|_| value.extract::<u64>().map(Number::from))
            .map_err(|_| PyOverflowError::new_err("authored parameter integer out of range"))?;
        return Ok(Value::Number(number));
    }
    if let Ok(value) = value.cast::<PyFloat>() {
        return Number::from_f64(value.value())
            .map(Value::Number)
            .ok_or_else(|| PyValueError::new_err("authored parameter floats must be finite"));
    }
    if let Ok(value) = value.cast::<PyString>() {
        return Ok(Value::String(value.to_str()?.into()));
    }
    if let Ok(values) = value.cast::<PyList>() {
        return values
            .iter()
            .map(|value| decode(&value, depth + 1))
            .collect::<PyResult<_>>()
            .map(Value::Array);
    }
    if let Ok(values) = value.cast::<PyDict>() {
        return values
            .iter()
            .map(|(key, value)| {
                let key = key.extract::<String>()?;
                Ok((key, decode(&value, depth + 1)?))
            })
            .collect::<PyResult<_>>()
            .map(Value::Object);
    }
    Err(PyTypeError::new_err(
        "authored parameters must contain only JSON values",
    ))
}

pub(super) fn to_python(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    use pyo3::IntoPyObjectExt;

    match value {
        Value::Null => Ok(py.None()),
        Value::Bool(value) => value.into_py_any(py),
        Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                value.into_py_any(py)
            } else if let Some(value) = value.as_u64() {
                value.into_py_any(py)
            } else {
                value.as_f64().into_py_any(py)
            }
        }
        Value::String(value) => value.into_py_any(py),
        Value::Array(values) => {
            let list = PyList::empty(py);
            for value in values {
                list.append(to_python(py, value)?)?;
            }
            Ok(list.into_any().unbind())
        }
        Value::Object(values) => {
            let dict = PyDict::new(py);
            for (key, value) in values {
                dict.set_item(key, to_python(py, value)?)?;
            }
            Ok(dict.into_any().unbind())
        }
    }
}
