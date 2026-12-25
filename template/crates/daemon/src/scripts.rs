// Registers the application's plain service handlers on HTTP and MCP.
use api_types::scripts::{SCRIPT_EXAMPLES, ScriptExampleReq, ScriptKind};
use sc_command::{OpError, Ops, Surfaces, observability::SharedCanonicalLog};
use service::{
    Stores,
    scripts::{AppObjects, Scripts},
};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicU64},
};

pub fn app(
    stores: &Stores,
    config: serde_json::Value,
    logger: SharedCanonicalLog,
    database: Option<PathBuf>,
) -> Result<AppObjects, OpError> {
    let directory = directory(&config, std::env::current_dir)?;
    Ok(AppObjects {
        cache: Arc::new(AtomicU64::new(config["cache"].as_u64().unwrap_or_default())),
        config,
        directory,
        logger,
        database,
        store_read: stores.script_reader(),
    })
}

fn directory(
    config: &serde_json::Value,
    current_dir: impl FnOnce() -> std::io::Result<PathBuf>,
) -> Result<PathBuf, OpError> {
    let configured = config["directory"]
        .as_str()
        .filter(|path| !path.is_empty())
        .ok_or_else(|| config_error("scripts.directory is required in config/default.json"))?;
    let path = PathBuf::from(configured);
    let path = if path.is_absolute() {
        path
    } else {
        current_dir()
            .map_err(|error| {
                config_error(&format!(
                    "scripts.directory in config/default.json: {error}"
                ))
            })?
            .join(path)
    };
    let path = path.canonicalize().map_err(|error| {
        config_error(&format!(
            "scripts.directory in config/default.json: {error}"
        ))
    })?;
    if !path.is_dir() {
        return Err(config_error(
            "scripts.directory in config/default.json must name a directory",
        ));
    }
    Ok(path)
}

pub fn build(app: AppObjects) -> Result<Scripts, OpError> {
    #[cfg(feature = "python")]
    let threads = python_threads(&app.config)?;
    let invoker =
        service::scripts::register_hosts(monty_invoke::MontyInvoker::new(Default::default()), &app)
            .map_err(startup_error)?;
    #[cfg(feature = "python")]
    let python = python_runner(&app, threads).map_err(startup_error)?;
    Ok(Scripts::with_runners(
        sc_script::monty::MontyRunner::new(invoker),
        #[cfg(feature = "python")]
        python,
        app,
    ))
}

fn config_error(message: &str) -> OpError {
    OpError::from_code(sc_command::ErrorKind::Internal, "SCRIPT.CONFIG", message)
}

fn startup_error(error: impl std::fmt::Display) -> OpError {
    OpError::from_code(
        sc_command::ErrorKind::Internal,
        "SCRIPT.STARTUP",
        error.to_string(),
    )
}

#[cfg(feature = "python")]
fn python_threads(config: &serde_json::Value) -> Result<std::num::NonZeroUsize, OpError> {
    config["python_threads"]
        .as_u64()
        .and_then(|count| usize::try_from(count).ok())
        .and_then(std::num::NonZeroUsize::new)
        .ok_or_else(|| {
            config_error("scripts.python_threads must be a positive integer in config/default.json")
        })
}

#[cfg(feature = "python")]
fn python_runner(
    app: &AppObjects,
    threads: std::num::NonZeroUsize,
) -> Result<sc_script::python::PythonRunner, sc_script::ScriptError> {
    let connect = app.database.as_deref().map(connect).transpose()?;
    sc_script::python::PythonRunner::new(threads, connect)
}

#[cfg(feature = "python")]
fn connect(
    path: &std::path::Path,
) -> Result<sc_script::pyo3::Py<sc_script::pyo3::PyAny>, sc_script::ScriptError> {
    use sc_script::pyo3::{prelude::*, types::PyModule};
    Python::attach(|py| -> PyResult<Py<PyAny>> {
        let module = PyModule::from_code(py, c"import sqlite3\nfrom pathlib import Path\ndef connect(access, timeout):\n    return sqlite3.connect(Path(database).resolve().as_uri() + '?mode=ro', uri=True, timeout=timeout)\n", c"app_connect.py", c"app_connect")?;
        module.setattr("database", path.to_string_lossy().as_ref())?;
        Ok(module.getattr("connect")?.unbind())
    }).map_err(|error| sc_script::ScriptError::Script { message: error.to_string() })
}

pub fn register(
    registry: &mut Ops<crate::Server>,
    surfaces: Surfaces,
    scripts: Option<Arc<Scripts>>,
) {
    for &spec in SCRIPT_EXAMPLES {
        if spec.kind == ScriptKind::Python && !cfg!(feature = "python") {
            continue;
        }
        let scripts = scripts.clone();
        registry.add_with_access(
            spec.name,
            surfaces,
            spec.access,
            move |request: ScriptExampleReq| {
                let scripts = scripts.clone();
                async move {
                    let Some(scripts) = scripts else {
                        return Err(OpError::from_code(
                            sc_command::ErrorKind::Internal,
                            "OPS.BINDING_MISSING",
                            "API description only",
                        ));
                    };
                    scripts.call(spec, request).await
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn directory_requires_explicit_existing_directory() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("file"), "not a directory").unwrap();
        for config in [
            json!({}),
            json!({"directory":""}),
            json!({"directory":42}),
            json!({"directory":"missing"}),
            json!({"directory":"file"}),
        ] {
            let error = directory(&config, || Ok(root.path().to_path_buf())).unwrap_err();
            assert_eq!(error.code.as_str(), "SCRIPT.CONFIG");
            assert!(error.message.contains("config/default.json"));
        }
        std::fs::create_dir(root.path().join("application-scripts")).unwrap();
        let expected = root
            .path()
            .join("application-scripts")
            .canonicalize()
            .unwrap();
        assert_eq!(
            directory(&json!({"directory":"application-scripts"}), || Ok(root
                .path()
                .to_path_buf()))
            .unwrap(),
            expected
        );
        assert_eq!(
            directory(&json!({"directory":expected}), || panic!(
                "absolute directory must not query cwd"
            ))
            .unwrap(),
            expected
        );
    }

    #[cfg(feature = "python")]
    #[test]
    fn thread_count_comes_from_configuration() {
        assert_eq!(
            python_threads(&json!({"python_threads":3})).unwrap().get(),
            3
        );
        for config in [
            json!({}),
            json!({"python_threads":0}),
            json!({"python_threads":"3"}),
        ] {
            assert_eq!(
                python_threads(&config).unwrap_err().code.as_str(),
                "SCRIPT.CONFIG"
            );
        }
    }
}
