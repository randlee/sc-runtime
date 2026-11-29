//! Typed ConfigError translation. The wildcard preserves forward compatibility.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyOSError;
use pyo3::prelude::*;
use pyo3::types::PyList;
use sc_config_core::ConfigError;
use serde_json::{Value, json};

enum Field {
    Json(Value),
    Os(OsString),
    Paths(Vec<PathBuf>),
    Io(std::io::Error),
}

impl Field {
    fn python(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        match self {
            Self::Json(value) => crate::values::to_python(py, value),
            Self::Os(value) => value.into_py_any(py),
            Self::Paths(paths) => {
                let list = PyList::empty(py);
                for path in paths {
                    list.append(path.as_os_str().into_py_any(py)?)?;
                }
                Ok(list.into_any().unbind())
            }
            Self::Io(error) => {
                let text = error.to_string();
                let error = match error.raw_os_error() {
                    Some(code) => os_error(py, code, text),
                    None => PyOSError::new_err(text),
                };
                Ok(error.into_value(py).into_any())
            }
        }
    }
}

/// The `OSError` Python raises for the OS error `code`, with its subclass.
///
/// `raw_os_error` is a Win32 code on Windows, not an errno. Python takes it as
/// the fourth argument, `winerror`, and derives `errno` and the subclass from
/// it; the first argument is then ignored.
#[cfg(windows)]
fn os_error(py: Python<'_>, code: i32, text: String) -> PyErr {
    PyOSError::new_err((0, text, py.None(), code))
}

/// The `OSError` Python raises for the errno `code`, with its subclass.
#[cfg(not(windows))]
fn os_error(_py: Python<'_>, code: i32, text: String) -> PyErr {
    PyOSError::new_err((code, text))
}

/// A read-only Python diagnostic carrying the original Rust variant fields.
#[pyclass(name = "Error", module = "sc_config", frozen)]
pub(crate) struct Error {
    kind: &'static str,
    code: &'static str,
    recovery: Option<&'static str>,
    display: String,
    fields: BTreeMap<&'static str, Field>,
}

macro_rules! diagnostics {
    ($($variant:ident { $($field:ident),* } => $body:expr),* $(,)?) => {
        impl Error {
            pub(crate) fn from_core(error: ConfigError) -> Self {
                let kind = error.kind();
                let code = error.code();
                let recovery = error.recovery();
                let display = error.to_string();
                let fields = match error {
                    $(ConfigError::$variant { $($field),* } => $body),*,
                    _ => return Self::unlisted(recovery, display),
                };
                Self { kind, code, recovery: Some(recovery), display, fields }
            }
        }
    };
}

fn fields<const N: usize>(values: [(&'static str, Field); N]) -> BTreeMap<&'static str, Field> {
    values.into_iter().collect()
}
fn path(value: PathBuf) -> Field {
    Field::Os(value.into_os_string())
}
fn text(value: String) -> Field {
    Field::Json(value.into())
}

diagnostics! {
    MissingDefault { path } => fields([("path", self::path(path))]),
    Read { path, source } => fields([("path", self::path(path)), ("source", Field::Io(source))]),
    Parse { path, line, column, message } => fields([("path", self::path(path)), ("line", Field::Json(line.into())), ("column", Field::Json(column.into())), ("message", text(message))]),
    Override { variable } => fields([("variable", text(variable))]),
    Deserialize { message, files, variables } => fields([("message", text(message)), ("files", Field::Paths(files)), ("variables", Field::Json(json!(variables)))]),
    InvalidName { name } => fields([("name", text(name))]),
    NonUnicode { variable } => fields([("variable", Field::Os(variable))]),
    UnknownKey { path, key } => fields([("path", self::path(path)), ("key", text(key))]),
    SourceFailed { origin, message } => fields([("origin", Field::Json(json!({"kind": origin.kind.to_string(), "name": origin.name}))), ("message", text(message))]),
    AmbiguousFile { paths } => fields([("paths", Field::Paths(paths))]),
    UnsupportedFormat { path, extension, feature } => fields([("path", self::path(path)), ("extension", text(extension)), ("feature", text(feature.into()))]),
}

impl Error {
    /// A `ConfigError` variant this binding does not list yet: kind `Internal`
    /// with the variant's own recovery step and `Display` text.
    pub(crate) fn unlisted(recovery: &'static str, display: String) -> Self {
        Self {
            recovery: Some(recovery),
            ..Self::internal(display)
        }
    }

    /// A caught panic. It is not a `ConfigError`, so it has no recovery step.
    pub(crate) fn internal(message: String) -> Self {
        Self {
            kind: "Internal",
            code: "CFGPY.INTERNAL",
            recovery: None,
            display: message.clone(),
            fields: fields([("message", text(message))]),
        }
    }
}

macro_rules! getters {
    ($($field:ident),* $(,)?) => {
        #[pymethods]
        impl Error {
            #[getter]
            fn kind(&self) -> &str { self.kind }
            #[getter]
            fn code(&self) -> &str { self.code }
            /// The recovery step of the Rust `ConfigError`, listed variant or not.
            /// `None` only for a caught panic, which is not a `ConfigError`.
            #[getter]
            fn recovery(&self) -> Option<&str> { self.recovery }
            fn __str__(&self) -> &str { &self.display }
            $(#[getter]
            fn $field(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
                self.fields.get(stringify!($field)).map(|field| field.python(py)).unwrap_or_else(|| Ok(py.None()))
            })*
        }
    };
}
getters! { path, line, column, message, variable, files, variables, key, paths, extension, feature, origin, name, source }
