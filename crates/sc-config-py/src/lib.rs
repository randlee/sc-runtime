//! Thin Python entry points over sc-config's synchronous configuration API.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use sc_config::{
    AppName, ConfigError, EnvSource, FileSource, Layers, Resolved, Source, StandardContext,
    StandardLayers, ValueSource,
};
use serde_json::{Value, json};

type Aliases = HashMap<String, Vec<String>>;
type Accepts = HashMap<String, Vec<Vec<String>>>;
type Environment = HashMap<OsString, OsString>;

fn decode(value: Option<&Bound<'_, PyAny>>) -> PyResult<Option<Value>> {
    value
        .map(|value| {
            let text: String = value
                .py()
                .import("json")?
                .call_method1("dumps", (value,))?
                .extract()?;
            serde_json::from_str(&text).map_err(|error| PyValueError::new_err(error.to_string()))
        })
        .transpose()
}

fn environment(
    py: Python<'_>,
    supplied: Option<Environment>,
) -> PyResult<Vec<(OsString, OsString)>> {
    let values = match supplied {
        Some(values) => values,
        None => py
            .import("os")?
            .getattr("environ")?
            .call_method0("copy")?
            .extract()?,
    };
    Ok(values.into_iter().collect())
}

fn outcome(load: impl FnOnce() -> Result<Resolved, ConfigError>) -> Value {
    let result = load().and_then(|resolved| {
        let rows: Vec<_> = resolved
            .rows()
            .into_iter()
            .map(|row| json!([row.path, row.source.kind.to_string(), row.source.name]))
            .collect();
        resolved
            .deserialize::<Value>()
            .map(|value| json!({"ok": true, "value": value, "provenance": rows}))
    });
    match result {
        Ok(value) => value,
        Err(error) => json!({"ok": false, "error": {
            "code": error.code(), "message": error.to_string(), "recovery": error.recovery()
        }}),
    }
}

fn finish(py: Python<'_>, value: Value) -> PyResult<Py<PyAny>> {
    Ok(py
        .import("json")?
        .call_method1("loads", (value.to_string(),))?
        .unbind())
}

/// Load the standard slots with explicit context and JSON defaults and flags.
#[pyfunction(signature=(family, products, *, project_root=None, home=None, system_dir=None, environment=None, env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None))]
#[expect(
    clippy::too_many_arguments,
    reason = "REQ-CFGPY-0001 fixes the Python keyword signature"
)]
fn load_standard(
    py: Python<'_>,
    family: &str,
    products: Vec<String>,
    project_root: Option<PathBuf>,
    home: Option<PathBuf>,
    system_dir: Option<PathBuf>,
    environment: Option<Environment>,
    env_prefixes: Option<Vec<String>>,
    aliases: Option<Aliases>,
    accepts: Option<Accepts>,
    defaults: Option<&Bound<'_, PyAny>>,
    flags: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    let defaults = decode(defaults)?;
    let flags = decode(flags)?;
    let environment = self::environment(py, environment)?;
    let result = outcome(|| {
        let family = AppName::new(family)?;
        let products = products
            .iter()
            .map(|product| AppName::new(product))
            .collect::<Result<Vec<_>, _>>()?;
        let mut context = StandardContext::new(family, products, environment);
        if let Some(path) = project_root {
            context = context.with_project_root(path);
        }
        if let Some(path) = home {
            context = context.with_home(path);
        }
        if let Some(path) = system_dir {
            context = context.with_system_dir(path);
        }
        let mut layers = StandardLayers::new(context)
            .system()
            .user()
            .project()
            .local()
            .env(env_prefixes.unwrap_or_default());
        if let Some(value) = defaults {
            layers = layers.defaults(value);
        }
        if let Some(value) = flags {
            layers = layers.flags(value);
        }
        for (variable, path) in aliases.unwrap_or_default() {
            layers = layers.alias(
                variable,
                path.iter().map(String::as_str).collect::<Vec<_>>(),
            );
        }
        for (product, paths) in accepts.unwrap_or_default() {
            layers = layers.accepts(
                &AppName::new(&product)?,
                paths
                    .iter()
                    .map(|path| path.iter().map(String::as_str).collect::<Vec<_>>()),
            );
        }
        layers.resolve()
    });
    finish(py, result)
}

/// Load explicit `(path, optional)` pairs in order, followed by environment overrides.
#[pyfunction(signature=(files, *, environment=None, env_prefixes=None, defaults=None))]
fn load_files(
    py: Python<'_>,
    files: Vec<(PathBuf, bool)>,
    environment: Option<Environment>,
    env_prefixes: Option<Vec<String>>,
    defaults: Option<&Bound<'_, PyAny>>,
) -> PyResult<Py<PyAny>> {
    let defaults = decode(defaults)?;
    let environment = self::environment(py, environment)?;
    let result = outcome(|| {
        let mut layers = Layers::new();
        if let Some(value) = defaults {
            layers = layers.push(ValueSource::new(Source::default("defaults"), value));
        }
        for (path, optional) in files {
            let source = FileSource::new(path);
            layers = layers.push(if optional { source.optional() } else { source });
        }
        for prefix in env_prefixes.unwrap_or_default() {
            layers = layers.push(EnvSource::new(prefix, environment.clone()));
        }
        layers.resolve()
    });
    finish(py, result)
}

/// Write one configuration value through the core serializer and atomic file writer.
#[pyfunction]
fn write_file(py: Python<'_>, path: PathBuf, value: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let value = decode(Some(value))?.unwrap_or(Value::Null);
    let result = match sc_config::write_file(&path, &value) {
        Ok(()) => json!({"ok": true, "value": null, "provenance": []}),
        Err(error) => json!({"ok": false, "error": {
            "code": error.code(), "message": error.to_string(), "recovery": error.recovery()
        }}),
    };
    finish(py, result)
}

/// Initialize the three Python functions. Rust consumers use sc-config directly.
#[pymodule]
#[pyo3(name = "sc_config")]
pub fn python_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(load_standard, module)?)?;
    module.add_function(wrap_pyfunction!(load_files, module)?)?;
    module.add_function(wrap_pyfunction!(write_file, module)?)?;
    module.add("__all__", ["load_standard", "load_files", "write_file"])?;
    Ok(())
}
