//! Embedded Python calls run on a bounded pool. Timeout and cancellation end
//! the caller's wait; Python continues on its pool thread until it returns.
use crate::{Script, ScriptEndpoint, ScriptError};
use pyo3::{
    prelude::*,
    types::{PyDict, PyModule},
};
use serde_json::Value;
use std::{
    ffi::CString,
    future::Future,
    num::NonZeroUsize,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};
use tokio_util::sync::CancellationToken;

static NEXT_MODULE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

struct Work {
    path: PathBuf,
    access: &'static str,
    timeout: f64,
    input: Value,
    objects: Py<PyDict>,
    slot: OwnedSemaphorePermit,
    reply: oneshot::Sender<Result<Value, ScriptError>>,
}

/// Runs trusted Python scripts on an application-sized pool of threads.
pub struct PythonRunner {
    slots: Arc<Semaphore>,
    sender: mpsc::Sender<Work>,
}

impl PythonRunner {
    /// Creates a fixed pool. Connections are opened on the executing thread.
    pub fn new(threads: NonZeroUsize, connect: Option<Py<PyAny>>) -> Result<Self, ScriptError> {
        if threads.get() > Semaphore::MAX_PERMITS {
            return Err(script_error("thread count exceeds the supported pool size"));
        }
        let (sender, receiver) = mpsc::channel::<Work>();
        let receiver = Arc::new(Mutex::new(receiver));
        let connect = connect.map(Arc::new);
        for index in 0..threads.get() {
            let receiver = Arc::clone(&receiver);
            let connect = connect.clone();
            std::thread::Builder::new()
                .name(format!("sc-python-{index}"))
                .spawn(move || {
                    loop {
                        let work = match receiver.lock() {
                            Ok(receiver) => receiver.recv(),
                            Err(_) => return,
                        };
                        let Ok(work) = work else { return };
                        execute_work(work, connect.as_deref());
                    }
                })
                .map_err(|error| script_error(error.to_string()))?;
        }
        Ok(Self {
            slots: Arc::new(Semaphore::new(threads.get())),
            sender,
        })
    }

    fn submit(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        objects: Py<PyDict>,
    ) -> Result<oneshot::Receiver<Result<Value, ScriptError>>, ScriptError> {
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| ScriptError::Busy)?;
        let Script::Python(path) = &ep.script else {
            return Err(script_error("endpoint is not a Python script"));
        };
        let (reply, receiver) = oneshot::channel();
        self.sender
            .send(Work {
                path: path.clone(),
                access: ep.access.as_str(),
                timeout: ep.timeout.as_secs_f64(),
                input,
                objects,
                slot,
                reply,
            })
            .map_err(|_| ScriptError::ShutDown)?;
        Ok(receiver)
    }

    /// Calls a Python endpoint until completion, timeout, or cancellation.
    pub async fn call(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        objects: Py<PyDict>,
        cancel: CancellationToken,
    ) -> Result<Value, ScriptError> {
        let deadline = tokio::time::Instant::now().checked_add(ep.timeout);
        if deadline.is_some_and(|deadline| deadline <= tokio::time::Instant::now()) {
            return Err(ScriptError::Timeout);
        }
        let result = self.call_until(ep, input, objects, cancel, std::future::pending());
        match deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, result)
                .await
                .map_err(|_| ScriptError::Timeout)?,
            None => result.await,
        }
    }

    /// Calls a Python endpoint, ending with [`ScriptError::Timeout`] when the
    /// deadline completes first; `call()` is `call_until` with the endpoint timeout.
    pub async fn call_until(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        objects: Py<PyDict>,
        cancel: CancellationToken,
        deadline: impl Future<Output = ()>,
    ) -> Result<Value, ScriptError> {
        let result = wait(self.submit(ep, input, objects)?, cancel);
        tokio::select! {
            biased;
            result = result => result,
            () = deadline => Err(ScriptError::Timeout),
        }
    }
}

async fn wait(
    result: oneshot::Receiver<Result<Value, ScriptError>>,
    cancel: CancellationToken,
) -> Result<Value, ScriptError> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(ScriptError::Cancelled),
        result = result => result.map_err(|_| ScriptError::ShutDown)?,
    }
}

fn script_error(message: impl Into<String>) -> ScriptError {
    ScriptError::Script {
        message: message.into(),
    }
}

fn execute_work(work: Work, connect: Option<&Py<PyAny>>) {
    if work.reply.is_closed() {
        return;
    }
    let result = run(&work, connect);
    drop(work.slot);
    let _ = work.reply.send(result);
}

fn run(work: &Work, connect: Option<&Py<PyAny>>) -> Result<Value, ScriptError> {
    if !work.input.is_object() {
        return Err(script_error("Python input must be a JSON object"));
    }
    let source = std::fs::read_to_string(&work.path).map_err(|error| ScriptError::Source {
        path: work.path.display().to_string(),
        message: error.to_string(),
    })?;
    let source = CString::new(source).map_err(|error| script_error(error.to_string()))?;
    let filename = CString::new(work.path.to_string_lossy().as_bytes())
        .map_err(|error| script_error(error.to_string()))?;
    let module_name = CString::new(format!(
        "_sc_script_{}_{}",
        std::process::id(),
        NEXT_MODULE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
    .map_err(|error| script_error(error.to_string()))?;
    Python::attach(|py| -> Result<Value, ScriptError> {
        let execute = || -> PyResult<String> {
            let module = PyModule::from_code(py, &source, &filename, &module_name)?;
            let json = PyModule::import(py, "json")?;
            let input = json.call_method1("loads", (work.input.to_string(),))?;
            let conn = match connect {
                Some(connect) => connect.bind(py).call1((work.access, work.timeout))?,
                None => py.None().into_bound(py),
            };
            let result = module
                .getattr("handle")
                .and_then(|handle| handle.call1((input, &conn, work.objects.bind(py))));
            let closed = if connect.is_some() {
                conn.call_method0("close").map(|_| ())
            } else {
                Ok(())
            };
            let result = result?;
            closed?;
            json.call_method1("dumps", (result,))?.extract()
        };
        let result = execute();
        let cleanup = PyModule::import(py, "sys").and_then(|sys| {
            sys.getattr("modules")?
                .call_method1("pop", (module_name.to_string_lossy().as_ref(), py.None()))?;
            Ok(())
        });
        let encoded = result.map_err(|error| script_error(error.to_string()))?;
        cleanup.map_err(|error| script_error(error.to_string()))?;
        serde_json::from_str(&encoded).map_err(|error| script_error(error.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[pyclass]
    struct Marker(Arc<AtomicBool>);

    #[pymethods]
    impl Marker {
        fn notify(&self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn abandoned_work_does_not_run_and_releases_its_slot() {
        let called = Arc::new(AtomicBool::new(false));
        let objects = Python::attach(|py| {
            let objects = PyDict::new(py);
            objects
                .set_item("signal", Py::new(py, Marker(called.clone())).unwrap())
                .unwrap();
            objects.unbind()
        });
        let slots = Arc::new(Semaphore::new(1));
        let slot = slots.clone().try_acquire_owned().unwrap();
        let (reply, receiver) = oneshot::channel();
        drop(receiver);
        let work = Work {
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/python/marker.py"),
            access: "read-only",
            timeout: 1.0,
            input: serde_json::json!({}),
            objects,
            slot,
            reply,
        };
        execute_work(work, None);
        assert!(!called.load(Ordering::SeqCst));
        assert_eq!(slots.available_permits(), 1);
    }
}
