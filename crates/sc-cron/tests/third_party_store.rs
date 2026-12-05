#![cfg(all(feature = "async", feature = "blocking"))]

//! AsyncStore can be implemented by an application crate outside sc-cron.
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

use sc_cron::{
    AsyncStore, CronError, CronStorage, ScheduleLimits, ScheduleSpec, Scheduler, SystemClock,
    SystemJitter,
    store::{Reply, Request},
};
use sc_storage::conformance::MemoryStorage;

struct ApplicationStore {
    inner: Arc<CronStorage>,
    requests: AtomicUsize,
}

impl AsyncStore for ApplicationStore {
    fn cooperative(&self) -> bool {
        true
    }

    fn limits(&self) -> ScheduleLimits {
        self.inner.limits()
    }

    fn attach_logger(&self, logger: sc_command::observability::SharedCanonicalLog) {
        <CronStorage as AsyncStore>::attach_logger(&self.inner, logger);
    }

    fn execute(
        self: Arc<Self>,
        request: Request,
        context: Option<sc_cron::StoreOperationContext>,
    ) -> Reply {
        self.requests.fetch_add(1, Ordering::Relaxed);
        <CronStorage as AsyncStore>::execute(Arc::clone(&self.inner), request, context)
    }
}

#[tokio::test]
async fn scheduler_executes_requests_through_an_external_async_store() -> Result<(), CronError> {
    let inner = Arc::new(CronStorage::new(
        MemoryStorage::new(),
        ScheduleLimits::default(),
    ));
    let store = Arc::new(ApplicationStore {
        inner,
        requests: AtomicUsize::new(0),
    });
    let scheduler = Scheduler::new(
        Arc::clone(&store),
        Arc::new(SystemClock),
        Arc::new(SystemJitter),
    );

    let schedule = scheduler
        .start_async(ScheduleSpec::new(
            "third-party",
            "* * * * *",
            Duration::from_secs(10),
            serde_json::json!({}),
        )?)
        .await?;
    assert_eq!(schedule.spec.name.as_str(), "third-party");
    assert!(store.requests.load(Ordering::Relaxed) > 0);
    assert_eq!(store.limits(), ScheduleLimits::default());
    Ok(())
}
