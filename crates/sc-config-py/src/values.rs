//! Lossless JSON/Python conversion and an explicit Python environment snapshot.

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString};
use serde_json::{Map, Value};
use std::ffi::OsString;

pub(crate) fn from_python(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
    if depth > 128 {
        return Err(PyValueError::new_err(
            "JSON input is cyclic or exceeds 128 nesting levels",
        ));
    }
    if value.is_none() {
        return Ok(Value::Null);
    }
    if value.is_instance_of::<PyBool>() {
        return value.extract::<bool>().map(Value::Bool);
    }
    if value.is_instance_of::<PyInt>() {
        return value
            .extract::<i64>()
            .map(Value::from)
            .or_else(|_| value.extract::<u64>().map(Value::from))
            .map_err(|_| PyValueError::new_err("integer is outside i64 and u64"));
    }
    if value.is_instance_of::<PyFloat>() {
        return serde_json::Number::from_f64(value.extract()?)
            .map(Value::Number)
            .ok_or_else(|| PyValueError::new_err("JSON inputs must contain finite numbers"));
    }
    if value.is_instance_of::<PyString>() {
        return value.extract::<String>().map(Value::String);
    }
    if let Ok(list) = value.cast::<PyList>() {
        return list
            .iter()
            .map(|item| from_python(&item, depth + 1))
            .collect::<PyResult<Vec<_>>>()
            .map(Value::Array);
    }
    if let Ok(dict) = value.cast::<PyDict>() {
        let mut result = Map::new();
        for (key, value) in dict.iter() {
            result.insert(key.extract::<String>()?, from_python(&value, depth + 1)?);
        }
        return Ok(Value::Object(result));
    }
    Err(PyTypeError::new_err(
        "expected a JSON value (dict, list, str, int, float, bool or None)",
    ))
}

pub(crate) fn to_python(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    match value {
        Value::Null => Ok(py.None()),
        Value::Bool(value) => value.into_py_any(py),
        Value::String(value) => value.into_py_any(py),
        Value::Number(value) => {
            if let Some(value) = value.as_i64() {
                return value.into_py_any(py);
            }
            if let Some(value) = value.as_u64() {
                return value.into_py_any(py);
            }
            value
                .as_f64()
                .ok_or_else(|| PyValueError::new_err("number is not representable"))?
                .into_py_any(py)
        }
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

pub(crate) fn optional_json(value: Option<&Bound<'_, PyAny>>) -> PyResult<Option<Value>> {
    value
        .filter(|value| !value.is_none())
        .map(|value| from_python(value, 0))
        .transpose()
}

pub(crate) fn environment(
    py: Python<'_>,
    supplied: Option<&Bound<'_, PyDict>>,
) -> PyResult<Vec<(OsString, OsString)>> {
    let snapshot;
    let dict = match supplied {
        Some(dict) => dict,
        None => {
            snapshot = py.import("os")?.getattr("environ")?.call_method0("copy")?;
            snapshot.cast::<PyDict>()?
        }
    };
    dict.iter()
        .map(|(key, value)| {
            // OsString uses Python's filesystem codec, retaining surrogate escapes.
            Ok((key.extract::<OsString>()?, value.extract::<OsString>()?))
        })
        .collect()
}
