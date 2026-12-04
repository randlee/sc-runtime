//! Controlled driver tests for the create-only registration decision.
#![cfg(feature = "async")]
use sc_storage::{
    SchemaDriver, SchemaSpec, StorageEngine, StorageError, StorageErrorKind, register_schema,
};
use std::{
    future::Future,
    sync::Mutex,
    task::{Context, Poll, Waker},
};

#[derive(Default)]
struct Driver {
    version: Mutex<Option<String>>,
    creates: Mutex<usize>,
    raced: Option<&'static str>,
    fail: bool,
}
impl SchemaDriver for Driver {
    fn engine(&self) -> StorageEngine {
        StorageEngine::Sqlite
    }
    async fn stored_version(&self, _: &str) -> Result<Option<String>, StorageError> {
        Ok(self.version.lock().unwrap().clone())
    }
    async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        *self.creates.lock().unwrap() += 1;
        if self.fail {
            return Err(StorageError::new(
                StorageErrorKind::Other,
                "TEST.CREATE",
                "create failed",
                false,
                "Fix create statements.",
            ));
        }
        *self.version.lock().unwrap() =
            Some(self.raced.unwrap_or(spec.target_version()).to_owned());
        Ok(self.raced.is_none())
    }
}
fn run<R>(future: impl Future<Output = R>) -> R {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(result) => result,
        Poll::Pending => panic!("controlled driver has no waits"),
    }
}
fn spec() -> SchemaSpec {
    SchemaSpec::new("owner", "1")
        .add_create_statement(StorageEngine::Sqlite, "CREATE TABLE t(id INTEGER)")
}

#[test]
fn creates_once_and_accepts_the_same_version() {
    let driver = Driver::default();
    run(register_schema(&driver, &spec())).unwrap();
    run(register_schema(&driver, &spec())).unwrap();
    assert_eq!(*driver.creates.lock().unwrap(), 1);
    assert_eq!(
        run(driver.stored_version("owner")).unwrap().as_deref(),
        Some("1")
    );
}
#[test]
fn missing_engine_statements_and_version_mismatches_do_not_create() {
    let driver = Driver::default();
    assert_eq!(
        run(register_schema(&driver, &SchemaSpec::new("owner", "1")))
            .unwrap_err()
            .kind(),
        StorageErrorKind::SchemaMismatch
    );
    assert_eq!(*driver.creates.lock().unwrap(), 0);
    *driver.version.lock().unwrap() = Some("other".into());
    assert_eq!(
        run(register_schema(&driver, &spec())).unwrap_err().kind(),
        StorageErrorKind::SchemaMismatch
    );
    assert_eq!(*driver.creates.lock().unwrap(), 0);
}
#[test]
fn a_lost_creation_rechecks_the_winning_version() {
    for winner in ["1", "other"] {
        let driver = Driver {
            raced: Some(winner),
            ..Default::default()
        };
        let result = run(register_schema(&driver, &spec()));
        assert_eq!(result.is_ok(), winner == "1");
        assert_eq!(*driver.creates.lock().unwrap(), 1);
    }
}
#[test]
fn create_errors_propagate_unchanged() {
    let driver = Driver {
        fail: true,
        ..Default::default()
    };
    assert_eq!(
        run(register_schema(&driver, &spec())).unwrap_err().code(),
        "TEST.CREATE"
    );
    assert!(driver.version.lock().unwrap().is_none());
}
