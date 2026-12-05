use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};
use serde::{Deserialize, Serialize};
use serde_json::{Number, Value};

// Bound recursion for both deeply nested input and cyclic Python containers.
// Leave space for the v1 graph envelope in serde_json's default depth limit.
const MAX_PARAMETER_DEPTH: usize = 120;

#[derive(Clone, Deserialize, Serialize)]
#[serde(transparent)]
pub(super) struct Parameters(Value);

impl Parameters {
    pub(super) fn from_python(value: &Bound<'_, PyAny>) -> PyResult<Self> {
        decode(value, 0).map(Self)
    }

    pub(super) fn to_python(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        encode(py, &self.0)
    }
}

impl PartialEq for Parameters {
    fn eq(&self, other: &Self) -> bool {
        same_value(&self.0, &other.0)
    }
}

impl Eq for Parameters {}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        // JSON preserves the sign of a floating-point zero, which a Python
        // callback can observe. Keep it significant in nested values too.
        (Value::Number(left), Value::Number(right)) if left.is_f64() && right.is_f64() => {
            left.as_f64().map(f64::to_bits) == right.as_f64().map(f64::to_bits)
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same_value(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(key, value)| {
                    right.get(key).is_some_and(|other| same_value(value, other))
                })
        }
        _ => left == right,
    }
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

fn encode(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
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
                list.append(encode(py, value)?)?;
            }
            Ok(list.into_any().unbind())
        }
        Value::Object(values) => {
            let dict = PyDict::new(py);
            for (key, value) in values {
                dict.set_item(key, encode(py, value)?)?;
            }
            Ok(dict.into_any().unbind())
        }
    }
}
