//! Test-wheel-only native fault injection. These constructors verify binding
//! translation for variants unreachable through a JSON-valued loading API;
//! they do not claim to exercise those engine failure modes.

use crate::result::ConfigResult;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use sc_config_core::{ConfigError, Source};

#[pyfunction]
fn _panic_for_test(py: Python<'_>) -> PyResult<ConfigResult> {
    crate::boundary(py, || panic!("injected native test panic"))
}

#[pyfunction]
fn _error_for_test(py: Python<'_>, kind: &str) -> PyResult<ConfigResult> {
    let error = match kind {
        "Deserialize" => ConfigError::Deserialize {
            message: "fixture type mismatch".into(),
            files: vec!["fixture.json".into()],
            variables: vec!["SC_X".into()],
        },
        "SourceFailed" => ConfigError::SourceFailed {
            origin: Source::custom("fixture", "adapter"),
            message: "fixture source failed".into(),
        },
        "UnsupportedFormat" => ConfigError::UnsupportedFormat {
            path: "fixture.yaml".into(),
            extension: "yaml".into(),
            feature: "yaml",
        },
        _ => {
            return Err(PyValueError::new_err(
                "unknown native error translation fixture",
            ));
        }
    };
    crate::boundary(py, || ConfigResult::finish(py, Err(error)))
}

pub(crate) fn install<'a>(
    module: &Bound<'_, PyModule>,
    mut exports: Vec<&'a str>,
) -> PyResult<Vec<&'a str>> {
    module.add_function(wrap_pyfunction!(_panic_for_test, module)?)?;
    module.add_function(wrap_pyfunction!(_error_for_test, module)?)?;
    exports.extend(["_panic_for_test", "_error_for_test"]);
    Ok(exports)
}
