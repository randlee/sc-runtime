//! Python bindings over sc-config's existing synchronous loaders.

mod errors;
mod result;
mod values;

#[cfg(feature = "test-hooks")]
#[path = "../tests/support/hooks.rs"]
mod hooks;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use pyo3::exceptions::{PyException, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};
use sc_config_core::{
    AppName, EnvSource, FileSource, Layers, Source, StandardContext, StandardLayers, ValueSource,
};
use serde_json::Value;

use result::ConfigResult;

pyo3::create_exception!(sc_config, ConfigError, PyException);

type Paths = HashMap<String, Vec<Vec<String>>>;
type Aliases = HashMap<String, Vec<String>>;

fn boundary(
    py: Python<'_>,
    work: impl FnOnce() -> PyResult<ConfigResult>,
) -> PyResult<ConfigResult> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(result) => result,
        Err(payload) => {
            let message = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| {
                    payload
                        .downcast_ref::<&str>()
                        .map(|message| (*message).to_owned())
                })
                .unwrap_or_else(|| "Rust panic with non-string payload".to_owned());
            ConfigResult::failure(py, errors::Error::internal(message))
        }
    }
}

fn keyword<'py>(
    kwargs: Option<&Bound<'py, PyDict>>,
    name: &str,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    Ok(kwargs
        .map(|kwargs| kwargs.get_item(name))
        .transpose()?
        .flatten()
        .filter(|value| !value.is_none()))
}

fn check_keywords(kwargs: Option<&Bound<'_, PyDict>>, names: &[&str]) -> PyResult<()> {
    if let Some(kwargs) = kwargs {
        for (key, _) in kwargs.iter() {
            let key: String = key.extract()?;
            if !names.contains(&key.as_str()) {
                return Err(PyTypeError::new_err(format!(
                    "unexpected keyword argument '{key}'"
                )));
            }
        }
    }
    Ok(())
}

struct Options {
    project_root: Option<PathBuf>,
    home: Option<PathBuf>,
    system_dir: Option<PathBuf>,
    environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    prefixes: Vec<String>,
    aliases: Aliases,
    accepts: Paths,
    defaults: Option<Value>,
    flags: Option<Value>,
}

impl Options {
    fn parse(py: Python<'_>, kwargs: Option<&Bound<'_, PyDict>>, standard: bool) -> PyResult<Self> {
        let names: &[&str] = if standard {
            &[
                "project_root",
                "home",
                "system_dir",
                "environment",
                "env_prefixes",
                "aliases",
                "accepts",
                "defaults",
                "flags",
            ]
        } else {
            &["environment", "env_prefixes", "defaults"]
        };
        check_keywords(kwargs, names)?;
        let path = |name| {
            keyword(kwargs, name)?
                .map(|value| value.extract::<PathBuf>())
                .transpose()
        };
        let environment = keyword(kwargs, "environment")?;
        let environment = environment
            .as_ref()
            .map(|value| value.cast::<PyDict>())
            .transpose()?;
        let prefixes = keyword(kwargs, "env_prefixes")?
            .map(|value| value.extract())
            .transpose()?
            .unwrap_or_default();
        let aliases = keyword(kwargs, "aliases")?
            .map(|value| value.extract())
            .transpose()?
            .unwrap_or_default();
        let accepts = keyword(kwargs, "accepts")?
            .map(|value| value.extract())
            .transpose()?
            .unwrap_or_default();
        let defaults = keyword(kwargs, "defaults")?;
        let flags = keyword(kwargs, "flags")?;
        Ok(Self {
            project_root: path("project_root")?,
            home: path("home")?,
            system_dir: path("system_dir")?,
            environment: values::environment(py, environment)?,
            prefixes,
            aliases,
            accepts,
            defaults: values::optional_json(defaults.as_ref())?,
            flags: values::optional_json(flags.as_ref())?,
        })
    }
}

fn standard(
    family: &str,
    products: Vec<String>,
    options: Options,
) -> Result<sc_config_core::Resolved, sc_config_core::ConfigError> {
    let family = AppName::new(family)?;
    let products = products
        .iter()
        .map(|product| AppName::new(product))
        .collect::<Result<Vec<_>, _>>()?;
    let mut context = StandardContext::new(family, products, options.environment);
    if let Some(path) = options.project_root {
        context = context.with_project_root(path);
    }
    if let Some(path) = options.home {
        context = context.with_home(path);
    }
    if let Some(path) = options.system_dir {
        context = context.with_system_dir(path);
    }
    let mut layers = StandardLayers::new(context)
        .system()
        .user()
        .project()
        .local()
        .env(options.prefixes);
    if let Some(value) = options.defaults {
        layers = layers.defaults(value);
    }
    if let Some(value) = options.flags {
        layers = layers.flags(value);
    }
    for (variable, path) in &options.aliases {
        layers = layers.alias(
            variable,
            path.iter().map(String::as_str).collect::<Vec<_>>(),
        );
    }
    for (product, paths) in &options.accepts {
        let product = AppName::new(product)?;
        let paths = paths
            .iter()
            .map(|path| path.iter().map(String::as_str).collect::<Vec<_>>());
        layers = layers.accepts(&product, paths);
    }
    layers.resolve()
}

/// Load the standard layer stack, using keyword arguments documented in the stub.
#[pyfunction(signature=(family, products, **kwargs), text_signature="(family, products, *, project_root=None, home=None, system_dir=None, environment=None, env_prefixes=None, aliases=None, accepts=None, defaults=None, flags=None)")]
fn load_standard(
    py: Python<'_>,
    family: &str,
    products: Vec<String>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<ConfigResult> {
    boundary(py, || {
        let options = Options::parse(py, kwargs, true)?;
        ConfigResult::finish(py, standard(family, products, options))
    })
}

/// Load explicit `(path, optional)` pairs in the order supplied.
#[pyfunction(signature=(files, **kwargs), text_signature="(files, *, environment=None, env_prefixes=None, defaults=None)")]
fn load_files(
    py: Python<'_>,
    files: Vec<(PathBuf, bool)>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<ConfigResult> {
    boundary(py, || {
        let options = Options::parse(py, kwargs, false)?;
        let mut layers = Layers::new();
        if let Some(value) = options.defaults {
            layers = layers.push(ValueSource::new(Source::default("defaults"), value));
        }
        for (path, optional) in files {
            let source = FileSource::new(path);
            layers = layers.push(if optional { source.optional() } else { source });
        }
        for prefix in options.prefixes {
            layers = layers.push(EnvSource::new(prefix, options.environment.clone()));
        }
        ConfigResult::finish(py, layers.resolve())
    })
}

/// Initialize the Python module. Rust consumers should use sc-config directly.
#[pymodule]
#[pyo3(name = "sc_config")]
pub fn python_module(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = module.py();
    module.add_class::<errors::Error>()?;
    module.add_class::<ConfigResult>()?;
    module.add("ConfigError", py.get_type::<ConfigError>())?;
    module.add(
        "ERROR_VARIANTS",
        PyTuple::new(py, sc_config_core::ConfigError::KINDS)?,
    )?;
    module.add_function(wrap_pyfunction!(load_standard, module)?)?;
    module.add_function(wrap_pyfunction!(load_files, module)?)?;
    let exports = vec![
        "Error",
        "Result",
        "ConfigError",
        "ERROR_VARIANTS",
        "load_standard",
        "load_files",
    ];
    #[cfg(feature = "test-hooks")]
    let exports = hooks::install(module, exports)?;
    module.add("__all__", exports)?;
    Ok(())
}
