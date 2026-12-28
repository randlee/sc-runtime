//! Embedded Python calls run on a bounded pool. Timeout and cancellation end
//! the caller's wait; Python continues on its pool thread until it returns.
use crate::{Script, ScriptEndpoint, error};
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
    reply: oneshot::Sender<Result<Value, sc_error::Error>>,
}

/// Runs trusted Python scripts on an application-sized pool of threads.
pub struct PythonRunner {
    slots: Arc<Semaphore>,
    sender: mpsc::Sender<Work>,
}

impl PythonRunner {
    /// Creates a fixed pool. Connections are opened on the executing thread.
    pub fn new(threads: NonZeroUsize, connect: Option<Py<PyAny>>) -> Result<Self, sc_error::Error> {
        if threads.get() > Semaphore::MAX_PERMITS {
            return Err(
                error::invalid_input().with_message("thread count exceeds the supported pool size")
            );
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
                .map_err(script_error)?;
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
    ) -> Result<oneshot::Receiver<Result<Value, sc_error::Error>>, sc_error::Error> {
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| error::busy())?;
        let Script::Python(path) = &ep.script else {
            return Err(error::invalid_input().with_message("endpoint is not a Python script"));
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
            .map_err(|_| error::shut_down())?;
        Ok(receiver)
    }

    /// Calls a Python endpoint until completion, timeout, or cancellation.
    /// Convert the returned error with [`sc_error_py::ScError::from`] to expose
    /// its code and exception text to Python.
    pub async fn call(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        objects: Py<PyDict>,
        cancel: CancellationToken,
    ) -> Result<Value, sc_error::Error> {
        let deadline = tokio::time::Instant::now().checked_add(ep.timeout);
        if deadline.is_some_and(|deadline| deadline <= tokio::time::Instant::now()) {
            return Err(error::timeout());
        }
        let result = self.call_until(ep, input, objects, cancel, std::future::pending());
        match deadline {
            Some(deadline) => tokio::time::timeout_at(deadline, result)
                .await
                .map_err(|_| error::timeout())?,
            None => result.await,
        }
    }

    /// Calls a Python endpoint, ending with [`crate::ScriptError::Timeout`] when the
    /// deadline completes first; `call()` is `call_until` with the endpoint timeout.
    pub async fn call_until(
        &self,
        ep: &ScriptEndpoint,
        input: Value,
        objects: Py<PyDict>,
        cancel: CancellationToken,
        deadline: impl Future<Output = ()>,
    ) -> Result<Value, sc_error::Error> {
        let result = wait(self.submit(ep, input, objects)?, cancel);
        tokio::select! {
            biased;
            result = result => result,
            () = deadline => Err(error::timeout()),
        }
    }
}

async fn wait(
    result: oneshot::Receiver<Result<Value, sc_error::Error>>,
    cancel: CancellationToken,
) -> Result<Value, sc_error::Error> {
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(error::cancelled()),
        result = result => result.map_err(|_| error::shut_down())?,
    }
}

fn script_error(message: impl std::fmt::Display) -> sc_error::Error {
    error::script().with_message(message)
}

fn execute_work(work: Work, connect: Option<&Py<PyAny>>) {
    if work.reply.is_closed() {
        return;
    }
    let result = run(&work, connect);
    drop(work.slot);
    let _ = work.reply.send(result);
}

fn run(work: &Work, connect: Option<&Py<PyAny>>) -> Result<Value, sc_error::Error> {
    if !work.input.is_object() {
        return Err(error::invalid_input().with_message("Python input must be a JSON object"));
    }
    let source = std::fs::read_to_string(&work.path)
        .map_err(|error| error::source(work.path.display(), &error).with_source(error))?;
    let source = CString::new(source).map_err(script_error)?;
    let filename = CString::new(work.path.to_string_lossy().as_bytes()).map_err(script_error)?;
    let module_name = CString::new(format!(
        "_sc_script_{}_{}",
        std::process::id(),
        NEXT_MODULE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
    .map_err(script_error)?;
    Python::attach(|py| -> Result<Value, sc_error::Error> {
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
        let exception = |error: PyErr| match error.value(py).str() {
            Ok(text) => script_error(text.to_string_lossy()),
            Err(_) => script_error(error),
        };
        let encoded = result.map_err(exception)?;
        cleanup.map_err(exception)?;
        serde_json::from_str(&encoded).map_err(script_error)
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
