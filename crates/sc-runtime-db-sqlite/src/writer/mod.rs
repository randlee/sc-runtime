include!("../copied/writer_mod.rs");
pub(crate) mod ops;
mod shutdown_support;

use crate::observability::{
    SqliteObservability, SqliteObservabilityEvent, SqliteObservabilityOutcome,
};
use crate::shared_db::{
    SharedDbTarget, SqliteConnection, open_writer_connection_for_target, sqlite_error,
};
pub(crate) use ops::{WriteOp, WriteOpResult};
use rusqlite::TransactionBehavior;
use sc_error::Error;
use shutdown_support::{
    checkpoint_writer_connection, drain_submit_replies, writer_channel_closed_error,
    writer_queue_timeout_error, writer_reply_timeout_error,
};

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

// The pinned writer takes its code and message from these two methods.
// Keep the adapter code in observability while returning the original error.
struct StorageError(Error);
impl StorageError {
    fn code(&self) -> &'static str {
        crate::error::diagnostic(&self.0)
    }

    fn message(&self) -> String {
        self.0.to_string()
    }
}

fn submit_failure(
    observability: &dyn SqliteObservability,
    stage: &'static str,
    outcome: SqliteObservabilityOutcome,
    error: Error,
) -> Error {
    fail_submit(observability, stage, outcome, StorageError(error)).0
}

// Coalesce immediately following admissions under the sole writer's private
// budget, then acknowledge the burst after its native commit.

// Bound one write request long enough for a short lock wait + flush cycle while
// still surfacing wedged durable-state work as an actionable timeout.

// Host constants and feature selection are boundary glue; copied budgets stay unchanged.
mod atm_storage {
    pub(super) const SQLITE_WRITER_REPLY_TIMEOUT: std::time::Duration =
        crate::SQLITE_WRITER_REPLY_TIMEOUT;
}
#[cfg(feature = "sync")]
mod blocking_ingress {
    use super::Duration;
    include!("../copied/blocking_timing.rs");
    pub(super) fn retry_interval() -> Duration {
        SUBMIT_RETRY_INTERVAL
    }
}
pub(crate) fn default_shutdown_join_deadline() -> Duration {
    #[cfg(feature = "test-util")]
    {
        crate::test_util::HANG_GUARD.max(WRITER_SHUTDOWN_JOIN_DEADLINE)
    }
    #[cfg(not(feature = "test-util"))]
    {
        WRITER_SHUTDOWN_JOIN_DEADLINE
    }
}

impl SerialWriterQueue {
    pub(crate) fn open(target: &SharedDbTarget) -> Result<Self, Error> {
        let connection = open_writer_connection_for_target(target)?;
        Ok(Self {
            connection: Mutex::new(connection),
            #[cfg(test)]
            contention_signal: Mutex::new(None),
        })
    }
}

impl SqliteWriter {
    pub(crate) fn is_alive(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| !worker.is_finished())
    }
}

pub(crate) enum ReplyTx {
    #[cfg(feature = "sync")]
    Sync(mpsc::SyncSender<Result<WriteOpResult, Error>>),
    #[cfg(any(feature = "async", test))]
    Async(tokio::sync::oneshot::Sender<Result<WriteOpResult, Error>>),
}

impl ReplyTx {
    fn send(self, result: Result<WriteOpResult, Error>) {
        match self {
            #[cfg(feature = "sync")]
            Self::Sync(sender) => {
                let _ = sender.send(result);
            }
            #[cfg(any(feature = "async", test))]
            Self::Async(sender) => {
                let _ = sender.send(result);
            }
        }
    }
}

pub(crate) struct SqliteWriter {
    sender: Option<tokio::sync::mpsc::Sender<WriterMessage>>,
    worker: Option<JoinHandle<()>>,
    observability: Arc<dyn SqliteObservability>,
    write_op_deadline: Duration,
    shutdown_join_deadline: Duration,
}

impl std::fmt::Debug for SqliteWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteWriter")
            .field("sender_present", &self.sender.is_some())
            .field("worker_present", &self.worker.is_some())
            .field("write_op_deadline", &self.write_op_deadline)
            .field("shutdown_join_deadline", &self.shutdown_join_deadline)
            .finish()
    }
}

impl SqliteWriter {
    #[cfg(feature = "sync")]
    pub(crate) fn submit(&self, op: WriteOp) -> Result<WriteOpResult, Error> {
        let sender = self.sender.as_ref().ok_or_else(|| {
            submit_failure(
                self.observability.as_ref(),
                "writer_submit",
                SqliteObservabilityOutcome::Failed,
                writer_channel_closed_error(),
            )
        })?;
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let deadline = Instant::now() + self.write_op_deadline;
        let timing = WriteTiming::new();
        let mut message = WriterMessage::Submit {
            timing: Arc::clone(&timing),
            op: Box::new(op),
            reply: ReplyTx::Sync(reply_tx),
        };
        loop {
            match sender.try_send(message) {
                Ok(()) => break,
                Err(tokio::sync::mpsc::error::TrySendError::Full(returned)) => {
                    if Instant::now() >= deadline {
                        return Err(submit_failure(
                            self.observability.as_ref(),
                            "writer_submit",
                            SqliteObservabilityOutcome::Timeout,
                            writer_queue_timeout_error(self.write_op_deadline),
                        ));
                    }
                    message = returned;
                    thread::park_timeout(blocking_ingress::retry_interval());
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                    return Err(submit_failure(
                        self.observability.as_ref(),
                        "writer_submit",
                        SqliteObservabilityOutcome::Failed,
                        writer_channel_closed_error(),
                    ));
                }
            }
        }
        reply_rx
            .recv_timeout(self.write_op_deadline)
            .map_err(|error| match error {
                RecvTimeoutError::Timeout => self.writer_reply_timeout(&timing, sender),
                RecvTimeoutError::Disconnected => submit_failure(
                    self.observability.as_ref(),
                    "writer_reply",
                    SqliteObservabilityOutcome::Failed,
                    writer_channel_closed_error(),
                ),
            })?
    }

    pub(crate) fn start_with_queue(
        target: Arc<SharedDbTarget>,
        observability: Arc<dyn SqliteObservability>,
        serial_queue: Arc<SerialWriterQueue>,
    ) -> Result<Self, Error> {
        Self::start_with_runtime_builder(
            target,
            observability,
            serial_queue,
            CHANNEL_CAPACITY,
            WRITE_OP_DEADLINE,
            default_shutdown_join_deadline(),
            || {
                tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
            },
        )
    }

    fn start_with_runtime_builder<BuildRuntime>(
        target: Arc<SharedDbTarget>,
        observability: Arc<dyn SqliteObservability>,
        serial_queue: Arc<SerialWriterQueue>,
        channel_capacity: usize,
        write_op_deadline: Duration,
        shutdown_join_deadline: Duration,
        build_runtime: BuildRuntime,
    ) -> Result<Self, Error>
    where
        BuildRuntime: FnOnce() -> std::io::Result<tokio::runtime::Runtime>,
    {
        let (sender, receiver) = tokio::sync::mpsc::channel(channel_capacity);
        let worker_runtime = build_runtime().map_err(|error| {
            let error = crate::error::failure(
                sc_storage::codes::store_unavailable,
                crate::constants::CODE_OPEN,
                format!("failed to initialize sqlite writer timer: {error}"),
            )
            .with_source(error);
            observability.emit_or_warn(SqliteObservabilityEvent::new(
                "writer_start",
                SqliteObservabilityOutcome::Failed,
                error.to_string(),
                Some(crate::error::diagnostic(&error)),
            ));
            error
        })?;
        let worker_observability = Arc::clone(&observability);
        let worker = thread::Builder::new()
            .name("atm-sqlite-writer".to_string())
            .spawn(move || {
                writer_loop(
                    target,
                    serial_queue,
                    receiver,
                    worker_observability,
                    worker_runtime,
                    BATCH_TIME_BUDGET,
                )
            })
            .map_err(|error| {
                let error = crate::error::failure(
                    sc_storage::codes::store_unavailable,
                    crate::constants::CODE_OPEN,
                    format!("failed to start sqlite writer thread: {error}"),
                )
                .with_source(error);
                observability.emit_or_warn(SqliteObservabilityEvent::new(
                    "writer_start",
                    SqliteObservabilityOutcome::Failed,
                    error.to_string(),
                    Some(crate::error::diagnostic(&error)),
                ));
                error
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
            observability,
            write_op_deadline,
            shutdown_join_deadline,
        })
    }

    /// Enqueues one operation without blocking the Tokio executor, then awaits
    /// the reply from the single synchronous SQLite writer thread.
    #[cfg(any(feature = "async", test))]
    pub(crate) async fn submit_async(&self, op: WriteOp) -> Result<WriteOpResult, Error> {
        let sender = self.sender.as_ref().ok_or_else(|| {
            submit_failure(
                self.observability.as_ref(),
                "writer_submit",
                SqliteObservabilityOutcome::Failed,
                writer_channel_closed_error(),
            )
        })?;
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        let timing = WriteTiming::new();
        let message = WriterMessage::Submit {
            timing: Arc::clone(&timing),
            op: Box::new(op),
            reply: ReplyTx::Async(reply_tx),
        };
        tokio::time::timeout(self.write_op_deadline, sender.send(message))
            .await
            .map_err(|_| {
                submit_failure(
                    self.observability.as_ref(),
                    "writer_submit",
                    SqliteObservabilityOutcome::Timeout,
                    writer_queue_timeout_error(self.write_op_deadline),
                )
            })?
            .map_err(|_| {
                submit_failure(
                    self.observability.as_ref(),
                    "writer_submit",
                    SqliteObservabilityOutcome::Failed,
                    writer_channel_closed_error(),
                )
            })?;
        tokio::time::timeout(self.write_op_deadline, reply_rx)
            .await
            .map_err(|_| self.writer_reply_timeout(&timing, sender))?
            .map_err(|_| {
                submit_failure(
                    self.observability.as_ref(),
                    "writer_reply",
                    SqliteObservabilityOutcome::Failed,
                    writer_channel_closed_error(),
                )
            })?
    }

    fn writer_reply_timeout(
        &self,
        timing: &WriteTiming,
        sender: &tokio::sync::mpsc::Sender<WriterMessage>,
    ) -> Error {
        let error = writer_reply_timeout_error(self.write_op_deadline);
        let (queue_wait_ms, run_time_ms) = timing.snapshot();
        let mut event = SqliteObservabilityEvent::new(
            "writer_reply",
            SqliteObservabilityOutcome::Timeout,
            error.to_string(),
            Some(crate::error::diagnostic(&error)),
        );
        event.queue_wait_ms = Some(queue_wait_ms);
        event.run_time_ms = Some(run_time_ms);
        event.queue_depth = Some((sender.max_capacity() - sender.capacity()) as u64);
        self.observability.emit_or_warn(event);
        error
    }
}

impl Drop for SqliteWriter {
    fn drop(&mut self) {
        let sender = self.sender.take();
        let worker = self.worker.take();

        if let Some(sender) = sender {
            match sender.try_send(WriterMessage::Shutdown) {
                Ok(()) | Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {}
                // Accepted risk: std::sync::mpsc::SyncSender does not expose a
                // queue-depth probe here, so shutdown logging cannot report an
                // exact depth without replacing the channel primitive.
                Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                    let detail = "sqlite writer shutdown signal skipped because the bounded queue was full; relying on channel disconnect to let the writer exit once in-flight work drains";
                    tracing::warn!("{detail}");
                    self.observability
                        .emit_or_warn(SqliteObservabilityEvent::new(
                            "writer_shutdown_signal",
                            SqliteObservabilityOutcome::Failed,
                            detail,
                            Some(crate::constants::CODE_CHANNEL_CLOSED),
                        ));
                }
            }
            drop(sender);
        }

        self.join_worker(worker);
    }
}

impl SqliteWriter {
    fn finish_failed_join(&self, join_helper: thread::JoinHandle<()>, detail: &'static str) {
        let _ = join_helper.join();
        tracing::warn!("{detail}");
        self.observability
            .emit_or_warn(SqliteObservabilityEvent::new(
                "writer_shutdown_join",
                SqliteObservabilityOutcome::Failed,
                detail,
                Some(crate::constants::CODE_CHANNEL_CLOSED),
            ));
    }

    fn finish_timed_out_join(&self, join_helper: thread::JoinHandle<()>) {
        drop(join_helper);
        #[cfg(feature = "test-util")]
        crate::test_util::assert_join_not_hung(self.shutdown_join_deadline);
        let detail = format!(
            "sqlite writer shutdown exceeded the bounded join deadline ({:?}); detaching join helper",
            self.shutdown_join_deadline
        );
        tracing::warn!(
            timeout_ms = self.shutdown_join_deadline.as_millis(),
            "{detail}"
        );
        self.observability
            .emit_or_warn(SqliteObservabilityEvent::new(
                "writer_shutdown_join",
                SqliteObservabilityOutcome::Timeout,
                detail,
                Some(crate::constants::CODE_CHANNEL_CLOSED),
            ));
    }
}

mod batch;
#[cfg(test)]
pub(crate) use batch::collect_batch;
pub(crate) use batch::writer_loop;

#[cfg(test)]
mod tests {
    mod path;
    use super::*;
    use crate::observability::NullSqliteObservability;
    use crate::shared_db::SharedDbTarget;
    use hexide_testing::HangGuard;

    #[derive(Default)]
    struct RecordingObservability(Mutex<Vec<SqliteObservabilityEvent>>);

    impl SqliteObservability for RecordingObservability {
        fn emit(&self, event: SqliteObservabilityEvent) -> Result<(), sc_error::Error> {
            self.0
                .lock()
                .expect("observability events lock")
                .push(event);
            Ok(())
        }
    }

    fn names(path: &std::path::Path) -> Vec<String> {
        let connection = rusqlite::Connection::open(path).expect("read connection");
        connection
            .busy_timeout(Duration::from_secs(2))
            .expect("busy timeout");
        let mut statement = connection
            .prepare("SELECT name FROM item ORDER BY id")
            .expect("prepare");
        statement
            .query_map([], |row| row.get(0))
            .expect("query")
            .collect::<Result<Vec<_>, _>>()
            .expect("rows")
    }

    #[tokio::test]
    async fn open_and_execute_round_trip() {
        let dir = tempfile::TempDir::new().expect("temp dir");
        let db = crate::shared_db::SharedDb::new(
            dir.path().join("db.sqlite"),
            Arc::new(NullSqliteObservability),
            crate::reader_pool::SharedReadPoolConfig::default(),
        )
        .expect("open writer");
        let writer = &db.writer;
        writer
            .submit_async(WriteOp::Raw {
                sql: "CREATE TABLE item (id INTEGER PRIMARY KEY, name TEXT NOT NULL)".to_owned(),
                params: Vec::new(),
            })
            .await
            .expect("create");
        let inserted = writer
            .submit_async(WriteOp::Raw {
                sql: "INSERT INTO item (id, name) VALUES (?1, ?2)".to_owned(),
                params: vec![
                    crate::SqlValue::Integer(1),
                    crate::SqlValue::Text("hello".to_owned()),
                ],
            })
            .await
            .expect("insert");
        assert_eq!(inserted, 1);
        assert_eq!(
            names(dir.path().join("db.sqlite").as_path()),
            vec!["hello".to_owned()]
        );
        let rendered = format!("{writer:?}");
        assert!(!rendered.contains("hello"));
        assert!(!rendered.contains("INSERT"));
    }

    #[test]
    fn fail_submit_emits_the_error_once_and_returns_it_unchanged() {
        let observability = RecordingObservability::default();
        let error = writer_reply_timeout_error(Duration::from_secs(1));
        let message = error.to_string();
        let code = crate::error::diagnostic(&error);

        let returned = submit_failure(
            &observability,
            "writer_reply",
            SqliteObservabilityOutcome::Timeout,
            error,
        );

        assert_eq!(returned.to_string(), message);
        assert_eq!(crate::error::diagnostic(&returned), code);
        let events = observability.0.lock().expect("observability events lock");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, "writer_reply");
        assert_eq!(events[0].outcome, SqliteObservabilityOutcome::Timeout);
        assert_eq!(events[0].message, message);
        assert_eq!(events[0].error_code, Some(code));
    }

    #[test]
    fn writer_runtime_builder_failure_returns_typed_open_error() {
        let target = Arc::new(SharedDbTarget::memory(
            "file:writer-runtime-build-failure?mode=memory&cache=shared".to_owned(),
        ));
        let serial_queue =
            Arc::new(SerialWriterQueue::open(target.as_ref()).expect("writer queue"));
        let error = SqliteWriter::start_with_runtime_builder(
            target,
            Arc::new(NullSqliteObservability),
            serial_queue,
            CHANNEL_CAPACITY,
            WRITE_OP_DEADLINE,
            default_shutdown_join_deadline(),
            || Err(std::io::Error::other("injected runtime build failure")),
        )
        .expect_err("injected writer runtime failure must be surfaced");

        assert_eq!(
            crate::error::diagnostic(&error),
            crate::constants::CODE_OPEN
        );
        assert_eq!(error.code(), sc_storage::codes::STORE_UNAVAILABLE);
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
        assert!(
            std::error::Error::source(&error)
                .unwrap()
                .is::<std::io::Error>()
        );
        assert!(
            error.to_string().contains(
                "failed to initialize sqlite writer timer: injected runtime build failure"
            )
        );
    }

    #[tokio::test]
    async fn dropped_native_writer_returns_closed_through_remaining_sender() {
        let _guard = HangGuard::new();
        let target = Arc::new(SharedDbTarget::memory(
            "file:closed-writer-error?mode=memory&cache=shared".into(),
        ));
        let queue = Arc::new(SerialWriterQueue::open(&target).unwrap());
        let writer =
            SqliteWriter::start_with_queue(target, Arc::new(NullSqliteObservability), queue)
                .unwrap();
        let sender = writer.sender.as_ref().unwrap().clone();
        drop(writer);
        sender.closed().await;
        let writer = SqliteWriter {
            sender: Some(sender),
            worker: None,
            observability: Arc::new(NullSqliteObservability),
            write_op_deadline: WRITE_OP_DEADLINE,
            shutdown_join_deadline: default_shutdown_join_deadline(),
        };
        let error = writer
            .submit_async(WriteOp::Raw {
                sql: "SELECT 1".into(),
                params: vec![],
            })
            .await
            .unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::CLOSED);
        assert_eq!(
            crate::error::diagnostic(&error),
            crate::constants::CODE_CHANNEL_CLOSED
        );
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
    }

    #[tokio::test(start_paused = true)]
    // REQ-DBSQ-0028, REQ-STO-0004. Admission makes a replay unsafe.
    async fn admitted_write_timeout_does_not_cancel_a_later_native_commit() {
        let _guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        let writer = SqliteWriter {
            sender: Some(sender),
            worker: None,
            observability: Arc::new(NullSqliteObservability),
            write_op_deadline: Duration::from_secs(1),
            shutdown_join_deadline: default_shutdown_join_deadline(),
        };
        let mut pending = Box::pin(writer.submit_async(WriteOp::Raw {
            sql: "INSERT INTO timed_out VALUES(1)".into(),
            params: vec![],
        }));
        poll_pending(pending.as_mut()).await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let error = pending.await.unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::STORE_UNAVAILABLE);
        assert_eq!(
            crate::error::diagnostic(&error),
            crate::constants::CODE_DEADLINE_EXCEEDED
        );
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
        assert!(error.fields().hints[0].contains("may already have committed"));
        assert!(error.fields().hints[0].contains("may still commit"));
        assert!(error.fields().hints[0].contains("do not retry automatically"));
        let queued = first_queued_write(&mut receiver);
        // Clock control covered only a held channel reply. The retained work
        // now runs through the real native batch path on the real clock.
        tokio::time::resume();
        let target =
            SharedDbTarget::memory("file:late-native-commit?mode=memory&cache=shared".into());
        let queue = SerialWriterQueue::open(&target).unwrap();
        queue.with_connection(|connection| {
            connection
                .execute_batch("CREATE TABLE timed_out(id)")
                .unwrap();
            batch::process_batch(&target, connection, vec![queued]);
            assert_eq!(
                connection
                    .query_row("SELECT count(*) FROM timed_out", [], |row| row
                        .get::<_, i64>(0))
                    .unwrap(),
                1
            );
        });
    }

    #[tokio::test(start_paused = true)]
    async fn unadmitted_write_is_retryable_queue_full() {
        let _guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(1);
        sender
            .try_send(queued_write())
            .expect("fill queue before submission");
        let writer = SqliteWriter {
            sender: Some(sender),
            worker: None,
            observability: Arc::new(NullSqliteObservability),
            write_op_deadline: Duration::from_secs(1),
            shutdown_join_deadline: default_shutdown_join_deadline(),
        };
        let mut pending = Box::pin(writer.submit_async(WriteOp::Raw {
            sql: "SELECT 2".into(),
            params: vec![],
        }));
        poll_pending(pending.as_mut()).await;
        tokio::time::advance(Duration::from_secs(1)).await;
        let error = pending.await.unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::TIMEOUT);
        assert_eq!(
            crate::error::diagnostic(&error),
            crate::constants::CODE_QUEUE_FULL
        );
        assert!(sc_storage::StorageError::of(&error).unwrap().retryable());
        assert!(matches!(
            receiver.try_recv(),
            Ok(WriterMessage::Submit { .. })
        ));
        assert!(
            matches!(
                receiver.try_recv(),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty)
            ),
            "rejected write never entered the channel"
        );
    }

    #[cfg(feature = "async")]
    #[test]
    fn process_queued_write_refuses_before_savepoint_commit() {
        let mut connection = rusqlite::Connection::open_in_memory().unwrap();
        connection.execute_batch("CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT COLLATE NOCASE,PRIMARY KEY(tenant,n)); INSERT INTO composite VALUES(1,'preserve','a'); CREATE TABLE audit(tenant TEXT); CREATE TRIGGER attempted BEFORE INSERT ON composite BEGIN INSERT INTO audit VALUES(new.tenant); END").unwrap();
        let mut transaction = connection.transaction().unwrap();
        let target = SharedDbTarget::memory("pre-commit-refusal".into());
        let (reply, _receiver) = tokio::sync::oneshot::channel();
        let queued = QueuedWrite {
            op: Box::new(
                WriteOp::write(&crate::test_rows::Composite {
                    tenant: "A".into(),
                    n: 1,
                    value: "refused".into(),
                })
                .unwrap(),
            ),
            reply: ReplyTx::Async(reply),
            timing: WriteTiming::new(),
        };
        let (_reply, result) = batch::process_queued_write(&target, &mut transaction, queued);
        let error = result.unwrap_err();
        assert_eq!(error.code(), sc_storage::codes::CONSTRAINT);
        assert_eq!(
            crate::error::diagnostic(&error),
            crate::constants::CODE_SQLITE
        );
        assert!(!sc_storage::StorageError::of(&error).unwrap().retryable());
        // The earlier ops::execute -> written check failed and the savepoint
        // was rolled back before an outer commit or any public reply mapper.
        assert_eq!(
            transaction
                .query_row("SELECT COUNT(*) FROM audit", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            0
        );
        transaction.commit().unwrap();
        assert_eq!(
            connection
                .query_row("SELECT value FROM composite", [], |row| row
                    .get::<_, String>(0))
                .unwrap(),
            "preserve"
        );
    }

    #[cfg(feature = "test-util")]
    #[test]
    fn non_deadline_tests_use_one_hang_guard_config() {
        let dir = tempfile::tempdir().unwrap();
        for db in [
            crate::SharedDb::open_in_memory_with_observability(Arc::new(NullSqliteObservability))
                .unwrap(),
            crate::SharedDb::new(
                dir.path().join("query_fixture.sqlite"),
                Arc::new(NullSqliteObservability),
                crate::SharedReadPoolConfig::default(),
            )
            .unwrap(),
        ] {
            assert_eq!(
                db.read_pool.request_deadline(),
                crate::test_util::HANG_GUARD
            );
            assert_eq!(db.writer.write_op_deadline, crate::test_util::HANG_GUARD);
            assert_eq!(
                db.writer.shutdown_join_deadline,
                crate::test_util::HANG_GUARD
            );
        }
        assert_eq!(
            crate::SharedReadPoolConfig::default().pool.request_deadline,
            Duration::from_secs(10),
            "production configuration defaults are retained"
        );
    }

    fn queued_write() -> WriterMessage {
        let (reply, _receiver) = tokio::sync::oneshot::channel();
        WriterMessage::Submit {
            op: Box::new(WriteOp::Raw {
                sql: "SELECT 1".to_owned(),
                params: Vec::new(),
            }),
            timing: WriteTiming::new(),
            reply: ReplyTx::Async(reply),
        }
    }

    fn first_queued_write(
        receiver: &mut tokio::sync::mpsc::Receiver<WriterMessage>,
    ) -> QueuedWrite {
        let WriterMessage::Submit { op, reply, timing } = receiver.try_recv().expect("first write")
        else {
            panic!("test queue contains only submit messages");
        };
        QueuedWrite { op, reply, timing }
    }

    async fn poll_pending<F: std::future::Future>(mut future: std::pin::Pin<&mut F>) {
        assert!(
            std::future::poll_fn(|context| {
                std::task::Poll::Ready(future.as_mut().poll(context))
            })
            .await
            .is_pending()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_drains_all_currently_queued_writes() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(128);
        sender.try_send(queued_write()).expect("first queued write");
        for _ in 0..96 {
            sender.try_send(queued_write()).expect("queued write");
        }
        let first = first_queued_write(&mut receiver);
        let mut collection = Box::pin(async move {
            let mut batch = vec![first];
            let mut shutting_down = false;
            collect_batch(
                &mut receiver,
                &mut batch,
                &mut shutting_down,
                BATCH_TIME_BUDGET,
            )
            .await;
            (batch, shutting_down)
        });

        poll_pending(collection.as_mut()).await;
        tokio::time::advance(BATCH_TIME_BUDGET).await;
        let (batch, shutting_down) = collection.await;

        assert_eq!(batch.len(), 97);
        assert!(!shutting_down);
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_includes_write_received_before_deadline() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
        sender.try_send(queued_write()).expect("first queued write");
        let first = first_queued_write(&mut receiver);
        let mut collection = Box::pin(async move {
            let mut batch = vec![first];
            let mut shutting_down = false;
            collect_batch(
                &mut receiver,
                &mut batch,
                &mut shutting_down,
                BATCH_TIME_BUDGET,
            )
            .await;
            (batch, shutting_down)
        });

        poll_pending(collection.as_mut()).await;
        sender
            .try_send(queued_write())
            .expect("write within window");
        poll_pending(collection.as_mut()).await;
        tokio::time::advance(BATCH_TIME_BUDGET).await;
        let (batch, shutting_down) = collection.await;

        assert_eq!(batch.len(), 2);
        assert!(!shutting_down);
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_leaves_write_received_after_deadline_for_next_transaction() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
        sender.try_send(queued_write()).expect("first queued write");
        let first = first_queued_write(&mut receiver);
        let mut collection = Box::pin(async move {
            let mut batch = vec![first];
            let mut shutting_down = false;
            collect_batch(
                &mut receiver,
                &mut batch,
                &mut shutting_down,
                BATCH_TIME_BUDGET,
            )
            .await;
            (batch, shutting_down, receiver)
        });

        poll_pending(collection.as_mut()).await;
        tokio::time::advance(BATCH_TIME_BUDGET).await;
        let (batch, shutting_down, mut receiver) = collection.await;
        sender.try_send(queued_write()).expect("write after window");

        assert_eq!(batch.len(), 1);
        assert!(!shutting_down);
        assert!(matches!(
            receiver.try_recv(),
            Ok(WriterMessage::Submit { .. })
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_stops_waiting_when_shutdown_arrives() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
        sender.try_send(queued_write()).expect("first queued write");
        let first = first_queued_write(&mut receiver);
        let mut collection = Box::pin(async move {
            let mut batch = vec![first];
            let mut shutting_down = false;
            collect_batch(
                &mut receiver,
                &mut batch,
                &mut shutting_down,
                BATCH_TIME_BUDGET,
            )
            .await;
            (batch, shutting_down)
        });

        poll_pending(collection.as_mut()).await;
        sender
            .try_send(queued_write())
            .expect("queued write before shutdown");
        sender
            .try_send(WriterMessage::Shutdown)
            .expect("shutdown signal");
        let (batch, shutting_down) = collection.await;

        assert_eq!(batch.len(), 2);
        assert!(shutting_down);
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_marks_disconnected_receiver_for_shutdown() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
        sender.try_send(queued_write()).expect("first queued write");
        let first = first_queued_write(&mut receiver);
        drop(sender);
        let mut batch = vec![first];
        let mut shutting_down = false;

        collect_batch(
            &mut receiver,
            &mut batch,
            &mut shutting_down,
            BATCH_TIME_BUDGET,
        )
        .await;

        assert_eq!(batch.len(), 1);
        assert!(shutting_down);
    }

    #[tokio::test(start_paused = true)]
    async fn batch_collection_marks_shutdown_when_sender_disconnects_while_waiting() {
        let _hang_guard = HangGuard::new();
        let (sender, mut receiver) = tokio::sync::mpsc::channel(8);
        sender.try_send(queued_write()).expect("first queued write");
        let first = first_queued_write(&mut receiver);
        let mut collection = Box::pin(async move {
            let mut batch = vec![first];
            let mut shutting_down = false;
            collect_batch(
                &mut receiver,
                &mut batch,
                &mut shutting_down,
                BATCH_TIME_BUDGET,
            )
            .await;
            (batch, shutting_down)
        });

        poll_pending(collection.as_mut()).await;
        drop(sender);
        let (batch, shutting_down) = collection.await;

        assert_eq!(batch.len(), 1);
        assert!(shutting_down);
    }
}
