//! Recording drivers verify the shared algorithm, not engine atomicity.
#![cfg(any(feature = "async", feature = "blocking"))]
use sc_storage::{
    SchemaSpec, StorageEngine as Engine, StorageError, StorageErrorKind, UpgradeStep,
};
use std::sync::Mutex;

#[derive(Default)]
struct State {
    version: Option<String>,
    calls: Vec<String>,
    fail_read: bool,
    fail_step: bool,
    refuse_step: bool,
    race_to: Option<String>,
    create_race_to: Option<String>,
    race_to_after_create: Option<String>,
}
#[derive(Default)]
struct Driver(Mutex<State>);
impl Driver {
    fn read(&self, owner: &str) -> Result<Option<String>, StorageError> {
        let mut state = self.0.lock().unwrap();
        state.calls.push(format!("read:{owner}"));
        if state.fail_read {
            return Err(failure());
        }
        Ok(state.version.clone())
    }
    fn create(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        let mut state = self.0.lock().unwrap();
        state
            .calls
            .push(format!("create:{}:{}", spec.owner(), spec.target_version()));
        if let Some(version) = state.create_race_to.take() {
            state.version = Some(version);
            state.race_to = state.race_to_after_create.take();
            return Ok(false);
        }
        if let Some(version) = state.race_to.take() {
            state.version = Some(version);
            return Ok(false);
        }
        state.version = Some(spec.target_version().into());
        Ok(true)
    }
    fn step(&self, owner: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        let mut state = self.0.lock().unwrap();
        state.calls.push(format!(
            "step:{owner}:{}:{}",
            step.from_version(),
            step.to_version()
        ));
        if state.fail_step {
            return Err(failure());
        }
        if state.refuse_step {
            return Ok(false);
        }
        if let Some(version) = state.race_to.take() {
            state.version = Some(version);
            return Ok(false);
        }
        assert_eq!(state.version.as_deref(), Some(step.from_version()));
        state.version = Some(step.to_version().into());
        Ok(true)
    }
    fn at(version: Option<&str>) -> Self {
        Self(Mutex::new(State {
            version: version.map(String::from),
            ..State::default()
        }))
    }
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }
    fn version(&self) -> Option<String> {
        self.0.lock().unwrap().version.clone()
    }
}
fn failure() -> StorageError {
    StorageError::new(
        StorageErrorKind::Timeout,
        "TEST.LOCK",
        "lock refused",
        true,
        "Retry.",
    )
}
#[cfg(feature = "async")]
impl sc_storage::SchemaDriver for Driver {
    fn engine(&self) -> Engine {
        Engine::Sqlite
    }
    async fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        self.read(owner)
    }
    async fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        self.create(spec)
    }
    async fn run_upgrade_step(
        &self,
        owner: &str,
        step: &UpgradeStep,
    ) -> Result<bool, StorageError> {
        self.step(owner, step)
    }
}
#[cfg(feature = "blocking")]
impl sc_storage::blocking::SchemaDriver for Driver {
    fn engine(&self) -> Engine {
        Engine::Sqlite
    }
    fn stored_version(&self, owner: &str) -> Result<Option<String>, StorageError> {
        self.read(owner)
    }
    fn create_schema(&self, spec: &SchemaSpec) -> Result<bool, StorageError> {
        self.create(spec)
    }
    fn run_upgrade_step(&self, owner: &str, step: &UpgradeStep) -> Result<bool, StorageError> {
        self.step(owner, step)
    }
}
#[cfg(feature = "async")]
fn ready<R>(future: impl std::future::Future<Output = R> + Send) -> R {
    use std::task::{Context, Poll, Waker};
    match std::pin::pin!(future)
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("recording driver unexpectedly suspended"),
    }
}
#[derive(Clone, Copy)]
enum Api {
    #[cfg(feature = "async")]
    Async,
    #[cfg(feature = "blocking")]
    Blocking,
}
impl Api {
    fn register(self, driver: &Driver, spec: &SchemaSpec) -> Result<(), StorageError> {
        match self {
            #[cfg(feature = "async")]
            Self::Async => ready(sc_storage::register_schema(driver, spec)),
            #[cfg(feature = "blocking")]
            Self::Blocking => sc_storage::blocking::register_schema(driver, spec),
        }
    }
    fn version(self, driver: &Driver, owner: &str) -> Result<Option<String>, StorageError> {
        match self {
            #[cfg(feature = "async")]
            Self::Async => ready(sc_storage::schema_version(driver, owner)),
            #[cfg(feature = "blocking")]
            Self::Blocking => sc_storage::blocking::schema_version(driver, owner),
        }
    }
}
fn each(test: impl Fn(Api)) {
    #[cfg(feature = "async")]
    test(Api::Async);
    #[cfg(feature = "blocking")]
    test(Api::Blocking);
}
fn path() -> SchemaSpec {
    SchemaSpec::new("jobs", "four")
        .add_create_statement(Engine::Sqlite, "create")
        .add_upgrade_step(UpgradeStep::new("one", "two").add_statement(Engine::Sqlite, "first"))
        .add_upgrade_step(UpgradeStep::new("two", "three").add_statement(Engine::Sqlite, "second"))
        .add_upgrade_step(UpgradeStep::new("three", "four").add_statement(Engine::Sqlite, "third"))
}
#[test]
fn creates_then_reads_then_noops_at_target() {
    each(|api| {
        let driver = Driver::default();
        api.register(&driver, &path()).unwrap();
        assert_eq!(
            api.version(&driver, "jobs").unwrap().as_deref(),
            Some("four")
        );
        api.register(&driver, &path()).unwrap();
        assert_eq!(
            driver.calls(),
            ["read:jobs", "create:jobs:four", "read:jobs", "read:jobs"]
        );
    });
}
#[test]
fn runs_complete_path_in_order() {
    each(|api| {
        let driver = Driver::at(Some("one"));
        api.register(&driver, &path()).unwrap();
        assert_eq!(
            driver.calls(),
            [
                "read:jobs",
                "step:jobs:one:two",
                "step:jobs:two:three",
                "step:jobs:three:four"
            ]
        );
        assert_eq!(driver.version().as_deref(), Some("four"));
    });
}
#[test]
fn absent_version_only_reads_the_driver() {
    each(|api| {
        let driver = Driver::default();
        assert_eq!(api.version(&driver, "unregistered").unwrap(), None);
        assert_eq!(driver.calls(), ["read:unregistered"]);
    });
}
#[test]
fn missing_engine_create_list_never_creates() {
    each(|api| {
        let driver = Driver::default();
        let spec = SchemaSpec::new("jobs", "one").add_create_statement(Engine::Postgres, "create");
        assert_eq!(
            api.register(&driver, &spec).unwrap_err().kind(),
            StorageErrorKind::SchemaMismatch
        );
        assert_eq!(driver.calls(), ["read:jobs"]);
        assert_eq!(driver.version(), None);
    });
}
#[test]
fn validates_the_last_step_before_running_the_first() {
    each(|api| {
        let driver = Driver::at(Some("one"));
        let spec = SchemaSpec::new("jobs", "four")
            .add_upgrade_step(UpgradeStep::new("one", "two").add_statement(Engine::Sqlite, "first"))
            .add_upgrade_step(
                UpgradeStep::new("two", "three").add_statement(Engine::Sqlite, "second"),
            )
            .add_upgrade_step(
                UpgradeStep::new("three", "four").add_statement(Engine::MySql, "third"),
            );
        assert_eq!(
            api.register(&driver, &spec).unwrap_err().kind(),
            StorageErrorKind::SchemaMismatch
        );
        assert_eq!(driver.calls(), ["read:jobs"]);
        assert_eq!(driver.version().as_deref(), Some("one"));
    });
}
#[test]
fn rejects_unknown_versions_without_changes() {
    each(|api| {
        let driver = Driver::at(Some("unknown"));
        assert_eq!(
            api.register(&driver, &path()).unwrap_err().kind(),
            StorageErrorKind::SchemaMismatch
        );
        assert_eq!(driver.calls(), ["read:jobs"]);
        assert_eq!(driver.version().as_deref(), Some("unknown"));
    });
}
#[test]
fn refuses_ambiguous_or_cyclic_graphs_without_driver_changes() {
    each(|api| {
        for spec in [
            path().add_upgrade_step(UpgradeStep::new("one", "four")),
            path().add_upgrade_step(UpgradeStep::new("four", "one")),
        ] {
            let driver = Driver::at(Some("one"));
            assert_eq!(
                api.register(&driver, &spec).unwrap_err().kind(),
                StorageErrorKind::SchemaMismatch
            );
            assert_eq!(driver.calls(), ["read:jobs"]);
        }
    });
}
#[test]
fn preserves_typed_failures_and_stops_at_failed_step() {
    each(|api| {
        let driver = Driver::at(Some("one"));
        driver.0.lock().unwrap().fail_read = true;
        assert_eq!(
            api.register(&driver, &path()).unwrap_err().code(),
            "TEST.LOCK"
        );
        assert_eq!(driver.calls(), ["read:jobs"]);
        driver.0.lock().unwrap().fail_read = false;
        driver.0.lock().unwrap().fail_step = true;
        assert_eq!(
            api.register(&driver, &path()).unwrap_err().kind(),
            StorageErrorKind::Timeout
        );
        assert_eq!(
            driver.calls(),
            ["read:jobs", "read:jobs", "step:jobs:one:two"]
        );
        assert_eq!(driver.version().as_deref(), Some("one"));
    });
}

#[cfg(all(feature = "async", feature = "blocking"))]
#[test]
fn blocking_refuses_a_later_data_step_before_any_upgrade() {
    let driver = Driver::at(Some("one"));
    let spec = SchemaSpec::new("jobs", "three")
        .add_upgrade_step(UpgradeStep::new("one", "two").add_statement(Engine::Sqlite, "first"))
        .add_upgrade_step(
            UpgradeStep::new("two", "three")
                .add_statement(Engine::Sqlite, "second")
                .with_data_step(|_| Box::pin(async { Ok(()) })),
        );
    let error = sc_storage::blocking::register_schema(&driver, &spec).unwrap_err();
    assert_eq!(error.kind(), StorageErrorKind::SchemaMismatch);
    assert_eq!(driver.calls(), ["read:jobs"]);
    assert_eq!(driver.version().as_deref(), Some("one"));
}

#[test]
fn replans_after_refused_creation_and_rejects_a_raced_unknown_version() {
    each(|api| {
        let driver = Driver::default();
        driver.0.lock().unwrap().race_to = Some("two".into());
        api.register(&driver, &path()).unwrap();
        assert_eq!(
            driver.calls(),
            [
                "read:jobs",
                "create:jobs:four",
                "read:jobs",
                "step:jobs:two:three",
                "step:jobs:three:four"
            ]
        );
        let driver = Driver::at(Some("one"));
        driver.0.lock().unwrap().race_to = Some("unrelated".into());
        assert_eq!(
            api.register(&driver, &path()).unwrap_err().kind(),
            StorageErrorKind::SchemaMismatch
        );
        assert_eq!(
            driver.calls(),
            ["read:jobs", "step:jobs:one:two", "read:jobs"]
        );
    });
}
#[test]
fn continuously_refused_work_stops_after_steps_plus_two_passes() {
    each(|api| {
        let driver = Driver::at(Some("one"));
        driver.0.lock().unwrap().refuse_step = true;
        assert_eq!(
            api.register(&driver, &path()).unwrap_err().kind(),
            StorageErrorKind::SchemaMismatch
        );
        assert_eq!(
            driver
                .calls()
                .iter()
                .filter(|call| call.starts_with("step:"))
                .count(),
            path().upgrade_steps().len() + 2
        );
        assert_eq!(driver.version().as_deref(), Some("one"));
    });
}

#[test]
fn zero_step_create_losing_to_a_completed_registration_succeeds() {
    each(|api| {
        let driver = Driver::default();
        driver.0.lock().unwrap().create_race_to = Some("target".into());
        let spec = SchemaSpec::new("jobs", "target").add_create_statement(Engine::Sqlite, "create");
        api.register(&driver, &spec).unwrap();
        assert_eq!(
            driver.calls(),
            ["read:jobs", "create:jobs:target", "read:jobs"]
        );
        assert_eq!(driver.version().as_deref(), Some("target"));
    });
}
#[test]
fn create_and_upgrade_both_losing_to_other_registrations_succeeds() {
    each(|api| {
        let driver = Driver::default();
        {
            let mut state = driver.0.lock().unwrap();
            state.create_race_to = Some("start".into());
            state.race_to_after_create = Some("target".into());
        }
        let spec = SchemaSpec::new("jobs", "target")
            .add_create_statement(Engine::Sqlite, "create")
            .add_upgrade_step(
                UpgradeStep::new("start", "target").add_statement(Engine::Sqlite, "step"),
            );
        api.register(&driver, &spec).unwrap();
        assert_eq!(
            driver.calls(),
            [
                "read:jobs",
                "create:jobs:target",
                "read:jobs",
                "step:jobs:start:target",
                "read:jobs"
            ]
        );
        assert_eq!(driver.version().as_deref(), Some("target"));
    });
}
