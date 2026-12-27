//! Python value class for sc-error/1 documents. [REQ-SEP-0001..0003]
use pyo3::prelude::*;
use serde_json::Value;

/// Frozen Python value: assignment raises AttributeError. [REQ-SEP-0002]
#[pyclass(frozen, name = "ScError", module = "sc_error")]
#[derive(Clone, Debug)]
pub struct ScError {
    #[pyo3(get)]
    pub code: String,
    #[pyo3(get, name = "class_")]
    pub class: String,
    #[pyo3(get)]
    pub severity: String,
    #[pyo3(get)]
    pub message: String,
    #[pyo3(get)]
    pub hints: Vec<String>,
    details_json: String,
    json: String,
}

#[pymethods]
impl ScError {
    /// `details` as a Python dict.
    #[getter]
    fn details<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        py.import("json")?.call_method1("loads", (self.details_json.as_str(),))
    }
    /// Equals `sc_error::Error::to_json` of the source error.
    fn to_json(&self) -> String {
        self.json.clone()
    }
    fn __repr__(&self) -> String {
        format!("ScError(code={:?}, message={:?})", self.code, self.message)
    }
}

impl From<&sc_error::Error> for ScError {
    fn from(error: &sc_error::Error) -> Self {
        let f = error.fields();
        let details = f
            .details
            .iter()
            .map(|(k, v)| format!("{}:{}", Value::String((*k).to_owned()), v.to_json()))
            .collect::<Vec<_>>()
            .join(",");
        Self {
            code: f.code.wire().to_owned(),
            class: f.class.name().to_owned(),
            severity: f.severity.as_str().to_owned(),
            message: f.message.into_owned(),
            hints: f.hints,
            details_json: format!("{{{details}}}"),
            json: error.to_json(),
        }
    }
}

fn parse(text: &str) -> Result<ScError, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let o = v.as_object().ok_or("not a JSON object")?;
    if o.get("schema").and_then(Value::as_str) != Some("sc-error/1") {
        return Err("`schema` is not \"sc-error/1\"".into());
    }
    let s = |k: &str| {
        o.get(k).and_then(Value::as_str).map(str::to_owned).ok_or(format!("`{k}` is not a string"))
    };
    let details = o.get("details").filter(|d| d.is_object()).ok_or("`details` is not an object")?;
    let hints = o
        .get("hints")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().map(|h| h.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>())
        .ok_or("`hints` is not an array of strings")?;
    if !o.get("cause").is_some_and(Value::is_array) {
        return Err("`cause` is not an array".into());
    }
    Ok(ScError {
        code: s("code")?,
        class: s("class")?,
        severity: s("severity")?,
        message: s("message")?,
        hints,
        details_json: details.to_string(),
        json: text.to_owned(),
    })
}

/// Parses an sc-error/1 document. Bad input returns an ScError of
/// `sc_error::standard::ERR_ARGUMENT`; it never raises. [REQ-SEP-0003]
#[pyfunction]
pub fn from_json(text: &str) -> ScError {
    parse(text).unwrap_or_else(|why| {
        (&sc_error::Error::argument("text", "an sc-error/1 document", why)).into()
    })
}

/// Registers `ScError` and `from_json` on a host crate's module.
pub fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<ScError>()?;
    module.add_function(wrap_pyfunction!(from_json, module)?)
}
