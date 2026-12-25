// Application-owned script endpoints and the objects they can reach.
#[cfg(feature = "python")]
use api_types::scripts::SCRIPT_PYTHON_EXAMPLE;
use api_types::scripts::{SCRIPT_MONTY_EXAMPLE, ScriptExampleReq, ScriptExampleResp};
use monty_invoke::{AsyncHostFn, ErrorKind, InvokeError, MontyInvoker};
use sc_command::{OpError, observability::SharedCanonicalLog};
use sc_script::{Script, ScriptEndpoint, ScriptError, monty::MontyRunner};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio_util::sync::CancellationToken;

/// Live application data and the optional SQLite connection source.
pub struct AppObjects {
    pub cache: Arc<AtomicU64>,
    pub config: Value,
    pub logger: SharedCanonicalLog,
    pub database: Option<PathBuf>,
    pub store_read: Option<AsyncHostFn>,
}

/// The runners and live app data used by the two example handlers.
pub struct Scripts {
    monty: MontyRunner,
    #[cfg(feature = "python")]
    python: sc_script::python::PythonRunner,
    app: AppObjects,
}

impl Scripts {
    pub fn new(app: AppObjects) -> Result<Self, ScriptError> {
        let cache = app.cache.clone();
        let mut config = app
            .config
            .as_object()
            .cloned()
            .ok_or_else(|| script_error("script config must be an object"))?;
        config.insert("store".into(), json!(app.store_read.is_some()));
        let logger = app.logger.clone();
        let mut invoker = MontyInvoker::new(Default::default())
            .with_async_host_fn("cache_get", move |_, _| {
                let value = cache.load(Ordering::Relaxed);
                Box::pin(async move { Ok(json!(value)) })
            })
            .map_err(script_error)?
            .with_async_host_fn("app_config", move |_, _| {
                let value = Value::Object(config.clone());
                Box::pin(async move { Ok(value) })
            })
            .map_err(script_error)?
            .with_async_host_fn("log", move |_, message| {
                let result = log(&logger, message.as_str().unwrap_or_default()).map_err(|error| {
                    InvokeError {
                        kind: ErrorKind::Panicked,
                        message: error.to_string(),
                    }
                });
                Box::pin(async move { result.map(|()| Value::Null) })
            })
            .map_err(script_error)?;
        if let Some(reader) = app.store_read.clone() {
            invoker = invoker
                .with_async_host_fn("store_count", move |ctx, input| reader(ctx, input))
                .map_err(script_error)?;
        }
        #[cfg(feature = "python")]
        let python = python::runner(&app)?;
        Ok(Self::with_runners(
            MontyRunner::new(invoker),
            #[cfg(feature = "python")]
            python,
            app,
        ))
    }

    pub fn with_runners(
        monty: MontyRunner,
        #[cfg(feature = "python")] python: sc_script::python::PythonRunner,
        app: AppObjects,
    ) -> Self {
        Self {
            monty,
            #[cfg(feature = "python")]
            python,
            app,
        }
    }

    pub async fn monty_example(&self, req: ScriptExampleReq) -> Result<ScriptExampleResp, OpError> {
        let endpoint = ScriptEndpoint::new(
            SCRIPT_MONTY_EXAMPLE,
            Script::Monty(source(&self.app.config, "monty_example.mty").map_err(op_error)?),
        );
        let result = self
            .monty
            .call(
                &endpoint,
                json!({"name": req.name}),
                CancellationToken::new(),
            )
            .await
            .map_err(op_error)?;
        serde_json::from_value(result).map_err(op_error)
    }

    #[cfg(feature = "python")]
    pub async fn python_example(
        &self,
        req: ScriptExampleReq,
    ) -> Result<ScriptExampleResp, OpError> {
        let objects = python::objects(&self.app).map_err(op_error)?;
        let endpoint = ScriptEndpoint::new(
            SCRIPT_PYTHON_EXAMPLE,
            Script::Python(source(&self.app.config, "python_example.py").map_err(op_error)?),
        );
        let result = self
            .python
            .call(
                &endpoint,
                json!({"name": req.name}),
                objects,
                CancellationToken::new(),
            )
            .await
            .map_err(op_error)?;
        serde_json::from_value(result).map_err(op_error)
    }

    pub async fn shutdown(&self) {
        self.monty.shutdown().await;
    }
}

fn source(config: &Value, name: &str) -> std::io::Result<PathBuf> {
    let current = std::env::current_dir()?;
    let root = current
        .ancestors()
        .find(|root| root.join("config/default.json").is_file())
        .unwrap_or(&current);
    Ok(root
        .join(config["directory"].as_str().unwrap_or("scripts"))
        .join(name))
}

fn log(logger: &SharedCanonicalLog, message: &str) -> Result<(), ScriptError> {
    use sc_observability_types::{
        ActionName, Level, LogEvent, ProcessIdentity, SchemaVersion, TargetCategory, Timestamp,
        constants::OBSERVATION_ENVELOPE_VERSION,
    };
    logger
        .emit(LogEvent {
            version: SchemaVersion::new(OBSERVATION_ENVELOPE_VERSION).map_err(script_error)?,
            timestamp: Timestamp::now_utc(),
            level: Level::Info,
            service: logger.service_name().clone(),
            target: TargetCategory::new("script").map_err(script_error)?,
            action: ActionName::new("example.call").map_err(script_error)?,
            message: Some(message.to_owned()),
            identity: ProcessIdentity::default(),
            trace: None,
            request_id: None,
            correlation_id: None,
            outcome: None,
            diagnostic: None,
            state_transition: None,
            fields: Default::default(),
        })
        .map_err(script_error)
}

fn script_error(error: impl std::fmt::Display) -> ScriptError {
    ScriptError::Script {
        message: error.to_string(),
    }
}
fn op_error(error: impl std::fmt::Display) -> OpError {
    OpError::from_code(
        sc_command::ErrorKind::Internal,
        "SCRIPT.FAILED",
        error.to_string(),
    )
    .with_suggestion("check the script source and application objects")
}

#[cfg(feature = "python")]
mod python {
    use super::*;
    use sc_script::{
        pyo3::{
            self,
            prelude::*,
            types::{PyDict, PyModule},
        },
        python::PythonRunner,
    };
    use std::{num::NonZeroUsize, path::Path};

    #[pyclass(crate = "sc_script::pyo3")]
    struct Cache(Arc<AtomicU64>);
    #[pymethods(crate = "sc_script::pyo3")]
    impl Cache {
        #[getter]
        fn value(&self) -> u64 {
            self.0.load(Ordering::Relaxed)
        }
    }

    #[pyclass(crate = "sc_script::pyo3")]
    struct Logger(SharedCanonicalLog);
    #[pymethods(crate = "sc_script::pyo3")]
    impl Logger {
        fn info(&self, message: &str) -> PyResult<()> {
            log(&self.0, message)
                .map_err(|error| pyo3::exceptions::PyRuntimeError::new_err(error.to_string()))
        }
    }

    pub(super) fn runner(app: &AppObjects) -> Result<PythonRunner, ScriptError> {
        let connect = app.database.as_deref().map(connect).transpose()?;
        let threads =
            NonZeroUsize::new(2).ok_or_else(|| script_error("invalid application thread count"))?;
        PythonRunner::new(threads, connect)
    }

    pub(super) fn objects(app: &AppObjects) -> PyResult<Py<PyDict>> {
        Python::attach(|py| -> PyResult<Py<PyDict>> {
            let objects = PyDict::new(py);
            objects.set_item("cache", Py::new(py, Cache(app.cache.clone()))?)?;
            objects.set_item("logger", Py::new(py, Logger(app.logger.clone()))?)?;
            let config =
                PyModule::import(py, "json")?.call_method1("loads", (app.config.to_string(),))?;
            objects.set_item("config", config)?;
            Ok(objects.unbind())
        })
    }

    fn connect(path: &Path) -> Result<Py<PyAny>, ScriptError> {
        Python::attach(|py| -> PyResult<Py<PyAny>> {
        let module = PyModule::from_code(py, c"import sqlite3\nfrom pathlib import Path\ndef connect(access, timeout):\n    return sqlite3.connect(Path(database).resolve().as_uri() + '?mode=ro', uri=True, timeout=timeout)\n", c"app_connect.py", c"app_connect")?;
        module.setattr("database", path.to_string_lossy().as_ref())?;
        Ok(module.getattr("connect")?.unbind())
    }).map_err(script_error)
    }
}
