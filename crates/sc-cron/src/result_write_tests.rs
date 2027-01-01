#![cfg(test)]
use super::*;
use sc_storage::{Filter, Query, Reader, Transactional, Writer};
use std::sync::atomic::AtomicBool;
#[derive(Clone, Default)]
struct FaultStore {
    inner: MemoryStorage,
    fail_transaction: Arc<AtomicBool>,
}
#[async_trait::async_trait]
impl Reader<Schedule> for FaultStore {
    async fn get(&self, key: &[StorageValue]) -> Result<Option<Schedule>, Error> {
        self.inner.get(key).await
    }
    async fn select(&self, query: &Query) -> Result<Vec<Schedule>, Error> {
        self.inner.select(query).await
    }
    async fn count(&self, filter: &Filter) -> Result<u64, Error> {
        self.inner.count(filter).await
    }
}
#[async_trait::async_trait]
impl Writer<Schedule> for FaultStore {
    async fn insert(&self, row: &Schedule) -> Result<Vec<StorageValue>, Error> {
        self.inner.insert(row).await
    }
    async fn upsert(&self, row: &Schedule) -> Result<(), Error> {
        self.inner.upsert(row).await
    }
    async fn delete(&self, key: &[StorageValue]) -> Result<bool, Error> {
        self.inner.delete(key).await
    }
    async fn delete_where(&self, filter: &Filter) -> Result<u64, Error> {
        self.inner.delete_where(filter).await
    }
}
#[async_trait::async_trait]
impl Transactional for FaultStore {
    type Tx = <MemoryStorage as Transactional>::Tx;
    async fn transaction<R: Send, F>(&self, producer: F) -> Result<R, Error>
    where
        F: for<'t> FnMut(&'t mut Self::Tx) -> futures_util::future::BoxFuture<'t, Result<R, Error>>
            + Send,
    {
        if self.fail_transaction.swap(false, Ordering::SeqCst) {
            return Err(sc_storage::codes::other(
                "controlled result transaction failure",
            ));
        }
        self.inner.transaction(producer).await
    }
}

#[tokio::test]
async fn result_write_failure_still_delivers_original_success_and_failure() {
    guard(async {
        let mut r = rig();
        let store = FaultStore::default();
        let cron = Cron::new(store.clone(), r.registry.clone(), r.app.clone())
            .with_clock(r.clock.clone());
        for spec in ["ok", "fail"] {
            let id = cron.add(new(spec, spec)).await.unwrap();
            store.fail_transaction.store(true, Ordering::SeqCst);
            assert!(matches!(cron.trigger(&id).await, Err(error) if error.code().wire() == "STO.OTHER"));
            r.started.recv().await.unwrap();
            let (seen, result) = r.results.recv().await.unwrap();
            assert_eq!(seen, id.0);
            if spec == "ok" {
                assert_eq!(result.unwrap(), vec![serde_json::json!({"ok": true})]);
            } else {
                assert!(matches!(result, Err(error) if matches!(sc_invoke::InvokeError::of(&error), Some(sc_invoke::InvokeError::Exited { code: 3, .. }))));
            }
            let row = cron.list().await.unwrap().into_iter().find(|r| r.id == id).unwrap();
            assert!(row.last_run_at.is_none());
            assert!(row.last_error.is_none());
        }
    }).await;
}

struct ChannelLog {
    service: sc_observability_types::ServiceName,
    events: mpsc::UnboundedSender<sc_observability_types::LogEvent>,
}
impl sc_command::observability::CanonicalLog for ChannelLog {
    fn service_name(&self) -> &sc_observability_types::ServiceName {
        &self.service
    }
    fn emit(
        &self,
        event: sc_observability_types::LogEvent,
    ) -> Result<(), sc_observability_types::v2::EventError> {
        self.events.send(event).unwrap();
        Ok(())
    }
}

#[tokio::test]
async fn scheduled_run_failure_emits_one_event_after_its_task_is_joined() {
    if ran_in_fixture() {
        return;
    }
    let repo = temp_repo();
    guard(async {
        for (fail_source, code) in [(false, "INVOKE.EXITED"), (true, "INVOKE.ENV_SOURCE_FAILED")] {
            let mut r = rig();
            r.fail_source.store(fail_source, Ordering::SeqCst);
            let (events, mut logged) = mpsc::unbounded_channel();
            let log = Arc::new(ChannelLog {
                service: sc_observability_types::ServiceName::new("scheduler-failure").unwrap(),
                events,
            });
            let cron = memory(&r).with_log(log, LogLevel::All);
            let mut failure = new("failure", "fail");
            failure.env_source = Some("test-source".into());
            failure.job.spec["cwd"] = serde_json::json!(repo.path());
            let id = cron.add(failure).await.unwrap();
            r.clock.advance(60);
            let cancel = CancellationToken::new();
            let mut tasks = JoinSet::new();
            let mut completed = None;
            // Drive the scheduler until it consumes the completed task. Receiving the
            // run event alone would not prove that the join arm emitted no extra event.
            std::future::poll_fn(|cx| {
                {
                    let mut runner = std::pin::pin!(cron.run_loop(&cancel, &cancel, &mut tasks));
                    assert!(std::future::Future::poll(runner.as_mut(), cx).is_pending());
                }
                if completed.is_none() {
                    completed = r.results.try_recv().ok();
                }
                if completed.is_some() && tasks.is_empty() {
                    std::task::Poll::Ready(())
                } else {
                    std::task::Poll::Pending
                }
            })
            .await;
            let (seen, result) = completed.unwrap();
            assert_eq!(seen, id.0);
            assert_eq!(result.unwrap_err().code().wire(), code);
            let event = logged.try_recv().unwrap();
            assert_eq!(event.level, sc_observability_types::Level::Error);
            assert_eq!(event.fields["schedule_id"], id.0);
            assert_eq!(event.fields["outcome_kind"], code);
            assert!(event.fields.contains_key("error"));
            assert!(matches!(
                logged.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            ));
            assert!(cron.list().await.unwrap()[0].last_error.is_some());
        }
    })
    .await;
}

#[tokio::test]
async fn scheduler_logs_completion_write_and_join_failures_and_keeps_running() {
    guard(async {
        for spec in ["release", "panic"] {
            let mut r = rig();
            let store = FaultStore::default();
            let (events, mut logged) = mpsc::unbounded_channel();
            let log = Arc::new(ChannelLog {
                service: sc_observability_types::ServiceName::new("scheduler-errors").unwrap(),
                events,
            });
            let cron = Cron::new(store.clone(), r.registry.clone(), r.app.clone())
                .with_clock(r.clock.clone()).with_log(log, LogLevel::Errors);
            let id = cron.add(new("fault", spec)).await.unwrap();
            let cancel = CancellationToken::new();
            let runner = cron.run(cancel.clone());
            tokio::pin!(runner);
            settled(runner.as_mut(), &mut r.waits, r.clock.now()).await;
            r.clock.advance(60);
            tokio::select! {
                result = &mut runner => panic!("scheduler exited before invocation: {result:?}"),
                started = r.started.recv() => { started.unwrap(); }
            }
            if spec == "release" {
                // Only the completion transaction can run while this job is held.
                store.fail_transaction.store(true, Ordering::SeqCst);
                r.finish.cancel();
                tokio::select! {
                    result = &mut runner => panic!("scheduler exited after write failure: {result:?}"),
                    result = r.results.recv() => assert!(result.unwrap().1.is_ok()),
                }
                assert!(!store.fail_transaction.load(Ordering::SeqCst));
            }
            let event = tokio::select! {
                result = &mut runner => panic!("scheduler exited instead of logging failure: {result:?}"),
                event = logged.recv() => event.unwrap(),
            };
            assert_eq!(event.level, sc_observability_types::Level::Error);
            let error = event.fields["error"].as_str().unwrap();
            assert!(error.contains(if spec == "release" {
                "controlled result transaction failure"
            } else {
                "controlled invoker panic"
            }));
            assert!(cron.list().await.unwrap()[0].last_run_at.is_none());
            cron.remove(&id).await.unwrap();
            cron.add(new("next", "ok")).await.unwrap();
            r.clock.advance(60);
            tokio::select! {
                result = &mut runner => panic!("scheduler did not continue: {result:?}"),
                started = r.started.recv() => { started.unwrap(); }
            }
            tokio::select! {
                result = &mut runner => panic!("scheduler exited on next job: {result:?}"),
                result = r.results.recv() => assert!(result.unwrap().1.is_ok()),
            }
            cancel.cancel();
            runner.await.unwrap();
        }
    }).await;
}

#[tokio::test]
async fn unpersistable_detail_still_delivers_and_logs_the_run_and_codec_failure() {
    let mut r = rig();
    let (events, mut logged) = mpsc::unbounded_channel();
    let log = Arc::new(ChannelLog {
        service: sc_observability_types::ServiceName::new("codec-failure").unwrap(),
        events,
    });
    let cron = memory(&r).with_log(log, LogLevel::Errors);
    let id = cron.add(new("deep-error", "deep-error")).await.unwrap();
    let error = cron.trigger(&id).await.unwrap_err();
    assert_eq!(error.code(), sc_storage::codes::SCHEMA_MISMATCH);
    let (seen, result) = r.results.try_recv().unwrap();
    assert_eq!(seen, id.0);
    assert_eq!(result.unwrap_err().code(), sc_invoke::codes::EXITED);
    let run = logged.try_recv().unwrap();
    assert_eq!(run.fields["schedule_id"], id.0);
    assert_eq!(run.fields["outcome_kind"], "INVOKE.EXITED");
    assert_eq!(
        logged.try_recv().unwrap().fields["error"],
        error.to_string()
    );
    assert!(matches!(
        logged.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    assert!(cron.list().await.unwrap()[0].last_run_at.is_none());
}
