//! A Python Result value; only unwrap raises a configuration exception.

use pyo3::IntoPyObjectExt;
use pyo3::prelude::*;
use pyo3::types::{PyList, PyTuple};
use sc_config_core::{ConfigError as CoreError, Resolved};
use serde_json::Value;

use crate::errors::Error;

/// The outcome of one complete load, detached from caller inputs and environment.
#[pyclass(name = "Result", module = "sc_config", frozen)]
pub(crate) struct ConfigResult {
    value: Option<Py<PyAny>>,
    provenance: Option<Py<PyList>>,
    error: Option<Py<Error>>,
}

impl ConfigResult {
    pub(crate) fn finish(py: Python<'_>, result: Result<Resolved, CoreError>) -> PyResult<Self> {
        let result = result.and_then(|resolved| {
            let rows = resolved.rows();
            resolved.deserialize::<Value>().map(|value| (value, rows))
        });
        match result {
            Err(error) => Self::failure(py, Error::from_core(error)),
            Ok((value, rows)) => {
                let provenance = PyList::empty(py);
                for row in rows {
                    let path = PyTuple::new(py, row.path)?;
                    let fields = [
                        path.into_any().unbind(),
                        row.source.kind.to_string().into_py_any(py)?,
                        row.source.name.into_py_any(py)?,
                    ];
                    provenance.append(PyTuple::new(py, fields)?)?;
                }
                Ok(Self {
                    value: Some(crate::values::to_python(py, &value)?),
                    provenance: Some(provenance.unbind()),
                    error: None,
                })
            }
        }
    }

    pub(crate) fn failure(py: Python<'_>, error: Error) -> PyResult<Self> {
        Ok(Self {
            value: None,
            provenance: None,
            error: Some(Py::new(py, error)?),
        })
    }
}

#[pymethods]
impl ConfigResult {
    fn is_ok(&self) -> bool {
        self.error.is_none()
    }
    fn is_err(&self) -> bool {
        self.error.is_some()
    }
    #[getter]
    fn value(&self, py: Python<'_>) -> Option<Py<PyAny>> {
        self.value.as_ref().map(|value| value.clone_ref(py))
    }
    #[getter]
    fn error(&self, py: Python<'_>) -> Option<Py<Error>> {
        self.error.as_ref().map(|error| error.clone_ref(py))
    }
    #[getter]
    fn provenance(&self, py: Python<'_>) -> Option<Py<PyList>> {
        self.provenance.as_ref().map(|rows| rows.clone_ref(py))
    }

    fn unwrap(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match &self.error {
            Some(error) => {
                let exception = crate::ConfigError::new_err(error.bind(py).str()?.to_string());
                exception.value(py).setattr("error", error.clone_ref(py))?;
                Err(exception)
            }
            None => Ok(self
                .value
                .as_ref()
                .map(|value| value.clone_ref(py))
                .unwrap_or_else(|| py.None())),
        }
    }
}
