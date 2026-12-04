//! Controlled schedules for registrations holding paths that become stale.
#![cfg(any(feature = "async", feature = "blocking"))]
use sc_storage::{SchemaSpec, StorageEngine as Engine, StorageError, UpgradeStep};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
struct State {
    version: String,
    applied: Vec<String>,
}
struct Driver {
    state: Mutex<State>,
    gated: AtomicBool,
    release: AtomicBool,
}
impl Driver {
    fn new() -> Self {
        Self {
            state: Mutex::new(State {
                version: "one".into(),
                applied: Vec::new(),
            }),
            gated: AtomicBool::new(false),
            release: AtomicBool::new(false),
        }
    }
    fn version(&self) -> Option<String> {
        Some(self.state.lock().unwrap().version.clone())
    }
    fn apply(&self, step: &UpgradeStep) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.version != step.from_version() {
            return false;
        }
        state
            .applied
            .push(format!("{}:{}", step.from_version(), step.to_version()));
        state.version = step.to_version().into();
        true
    }
    fn check(&self) {
        let state = self.state.lock().unwrap();
        assert_eq!(state.version, "four");
        assert_eq!(state.applied, ["one:two", "two:three", "three:four"]);
    }
}
fn spec() -> SchemaSpec {
    SchemaSpec::new("jobs", "four")
        .add_upgrade_step(UpgradeStep::new("one", "two").add_statement(Engine::Sqlite, "first"))
        .add_upgrade_step(UpgradeStep::new("two", "three").add_statement(Engine::Sqlite, "second"))
        .add_upgrade_step(UpgradeStep::new("three", "four").add_statement(Engine::Sqlite, "third"))
}
#[cfg(feature = "async")]
impl sc_storage::SchemaDriver for Driver {
    fn engine(&self) -> Engine {
        Engine::Sqlite
    }
    async fn stored_version(&self, _: &str) -> Result<Option<String>, StorageError> {
        Ok(self.version())
    }
    async fn create_schema(&self, _: &SchemaSpec) -> Result<bool, StorageError> {
        panic!("owner exists")
    }
    async fn run_upgrade_step(&self, _: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        if step.from_version() == "two" && !self.gated.swap(true, Ordering::SeqCst) {
            std::future::poll_fn(|_| {
                if self.release.load(Ordering::SeqCst) {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            })
            .await;
        }
        Ok(self.apply(step))
    }
}
#[cfg(feature = "async")]
#[test]
fn async_registration_replans_after_another_registration_finishes_later_steps() {
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };
    let driver = Driver::new();
    let spec = spec();
    let mut first = std::pin::pin!(sc_storage::register_schema(&driver, &spec));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(first.as_mut().poll(&mut cx).is_pending());
    assert_eq!(driver.version().as_deref(), Some("two"));
    let mut second = std::pin::pin!(sc_storage::register_schema(&driver, &spec));
    assert!(matches!(second.as_mut().poll(&mut cx), Poll::Ready(Ok(()))));
    driver.release.store(true, Ordering::SeqCst);
    assert!(matches!(first.as_mut().poll(&mut cx), Poll::Ready(Ok(()))));
    driver.check();
}
#[cfg(feature = "blocking")]
impl sc_storage::blocking::SchemaDriver for Driver {
    fn engine(&self) -> Engine {
        Engine::Sqlite
    }
    fn stored_version(&self, _: &str) -> Result<Option<String>, StorageError> {
        Ok(self.version())
    }
    fn create_schema(&self, _: &SchemaSpec) -> Result<bool, StorageError> {
        panic!("owner exists")
    }
    fn run_upgrade_step(&self, _: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        if step.from_version() == "two" && !self.gated.swap(true, Ordering::SeqCst) {
            sc_storage::blocking::register_schema(self, &spec())?;
            self.release.store(true, Ordering::SeqCst);
        }
        Ok(self.apply(step))
    }
}
#[cfg(feature = "blocking")]
#[test]
fn blocking_registration_replans_after_a_controlled_second_registration() {
    let driver = Driver::new();
    sc_storage::blocking::register_schema(&driver, &spec()).unwrap();
    driver.check();
}
