#![cfg(test)]
use super::*;
use crate::{
    blocking::SqliteDatabase,
    constants::FAILURE_GUARD,
    reply::ReplySlot,
    test_rows::{self, Composite},
};
use sc_storage::blocking::BlockingStorage;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

struct Clock {
    start: Instant,
    controls_reply: bool,
    elapsed: AtomicU64,
    observed: mpsc::Sender<Duration>,
    resume: Mutex<mpsc::Receiver<Duration>>,
}
impl Clock {
    fn step(&self, duration: Duration) {
        self.observed.send(duration).unwrap();
        let advance = self
            .resume
            .lock()
            .unwrap()
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for controlled clock advance");
        self.elapsed
            .fetch_add(u64::try_from(advance.as_nanos()).unwrap(), Ordering::SeqCst);
    }
}
impl crate::writer::TestWait for Clock {
    fn now(&self) -> Instant {
        self.start + Duration::from_nanos(self.elapsed.load(Ordering::SeqCst))
    }
    fn wait(&self, duration: Duration) {
        self.step(duration);
    }
    fn controls_reply(&self) -> bool {
        self.controls_reply
    }
    fn reply_wait(&self, remaining: Duration) {
        self.step(remaining);
    }
}
pub(super) struct Hold {
    release: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Hold {
    fn drop(&mut self) {
        self.release.take();
        if let Some(thread) = self.thread.take() {
            crate::constants::join_test_thread(thread, "thread thread completion").unwrap();
        }
    }
}
pub(super) fn hold(db: &SqliteDatabase) -> Hold {
    let raw = db.writer();
    let (release, released) = mpsc::channel::<()>();
    let (entered, entry) = mpsc::channel();
    let worker = thread::spawn(move || {
        raw.transaction(move |_| {
            entered.send(()).unwrap();
            crate::constants::await_test_release(&released, "held worker release");
            Ok(())
        })
        .unwrap();
    });
    entry
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for entry");
    Hold {
        release: Some(release),
        thread: Some(worker),
    }
}
fn full_queue_case(typed: bool, expire: bool) {
    let (_dir, path) = test_rows::file();
    let db = SqliteDatabase::open(
        path,
        crate::SqliteOpenOptions {
            channel_capacity: 1,
            write_deadline: FAILURE_GUARD,
            read_deadline: FAILURE_GUARD,
            ..Default::default()
        },
    )
    .unwrap();
    let held = hold(&db);
    let (filled, fill_reply) = mpsc::sync_channel(1);
    let job = Job::Execute(ExecuteWork {
        op: WriteOp::Raw {
            sql: "INSERT INTO composite VALUES(1,'filler','a')".into(),
            params: vec![],
        },
        reply: ReplySlot::new(filled),
    });
    {
        let mut count = db.core.writer.queued.lock();
        db.core.writer.sender().unwrap().try_send(job).unwrap();
        db.core.writer.queued.accept(&mut count);
    }
    let (observed, full) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    let clock = Arc::new(Clock {
        start: Instant::now(),
        controls_reply: false,
        elapsed: AtomicU64::new(0),
        observed,
        resume: Mutex::new(resumed),
    });
    *db.core.writer.test_wait.lock().unwrap() = Some(clock);
    let caller = db.clone();
    let (finished, result) = mpsc::channel();
    let worker = thread::spawn(move || {
        let outcome = if typed {
            let result = caller.write(&Composite {
                tenant: "a".into(),
                n: 2,
                value: "typed".into(),
            });
            if expire {
                let e = result.unwrap_err();
                assert_eq!(e.kind(), sc_storage::StorageErrorKind::Timeout);
                assert_eq!(e.code(), "DBSQ.QUEUE_FULL");
                assert!(e.retryable());
                false
            } else {
                result.unwrap();
                true
            }
        } else {
            let result = caller
                .writer()
                .execute("INSERT INTO composite VALUES(2,'raw','a')", &[]);
            if expire {
                assert!(matches!(result, Err(SqliteWriterError::QueueFull)));
                false
            } else {
                assert_eq!(result.unwrap(), 1);
                true
            }
        };
        finished.send(outcome).unwrap();
    });
    let requested = full
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for full");
    assert!(requested <= RETRY);
    assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
    if expire {
        resume.send(FAILURE_GUARD).unwrap();
        assert!(
            !result
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("timed out waiting for result")
        );
        drop(held);
        fill_reply
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for fill_reply")
            .unwrap();
    } else {
        drop(held);
        fill_reply
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for fill_reply")
            .unwrap();
        resume.send(Duration::ZERO).unwrap();
        assert!(
            result
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("timed out waiting for result")
        );
    }
    crate::constants::join_test_thread(worker, "worker thread completion").unwrap();
    *db.core.writer.test_wait.lock().unwrap() = None;
    assert_eq!(
        BlockingStorage::<Composite>::read_all(&db).unwrap().len(),
        if expire { 1 } else { 2 }
    );
}
#[test]
fn real_writer_retries_raw_and_typed_admission_after_capacity_is_released() {
    full_queue_case(false, false);
    full_queue_case(true, false);
}
#[test]
fn real_writer_raw_and_typed_admission_expire_on_the_controlled_clock() {
    full_queue_case(false, true);
    full_queue_case(true, true);
}

#[test]
fn plain_read_admission_expiry_is_a_reply_deadline_for_file_and_memory() {
    for memory in [false, true] {
        let (_dir, path) = test_rows::file();
        let target = if memory {
            std::path::Path::new(":memory:")
        } else {
            path.as_path()
        };
        let db = SqliteDatabase::open(
            target,
            crate::SqliteOpenOptions {
                channel_capacity: 1,
                reader_count: 1,
                write_deadline: FAILURE_GUARD,
                read_deadline: Duration::ZERO,
                ..Default::default()
            },
        )
        .unwrap();
        if memory {
            db.writer().execute("CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))",&[]).unwrap();
        }
        let (release, released) = mpsc::channel::<()>();
        let (entered, entry) = mpsc::channel();
        let held = if memory {
            Some(hold(&db))
        } else {
            db.core
                .readers
                .as_ref()
                .unwrap()
                .sender()
                .unwrap()
                .try_send(ReadWork::Hold(Box::new(move |_| {
                    entered.send(()).unwrap();
                    crate::constants::await_test_release(&released, "held worker release");
                })))
                .unwrap();
            entry
                .recv_timeout(crate::constants::HANDOFF_GUARD)
                .expect("timed out waiting for entry");
            None
        };
        let (sender, _reply) = mpsc::sync_channel(1);
        let slot = ReplySlot::new(sender);
        let op = ReadOp::new::<Composite>(crate::writer::ops::ReadKind::All).unwrap();
        if memory {
            let mut count = db.core.writer.queued.lock();
            db.core
                .writer
                .sender()
                .unwrap()
                .try_send(Job::Read(op, slot))
                .unwrap();
            db.core.writer.queued.accept(&mut count);
        } else {
            db.core
                .readers
                .as_ref()
                .unwrap()
                .sender()
                .unwrap()
                .try_send(ReadWork::Read(op, slot))
                .unwrap();
        }
        let error = BlockingStorage::<Composite>::read_all(&db).unwrap_err();
        assert_eq!(error.kind(), sc_storage::StorageErrorKind::Timeout);
        assert_eq!(error.code(), "DBSQ.DEADLINE_EXCEEDED");
        drop(release);
        drop(held);
    }
}

const TICK: Duration = Duration::from_nanos(1);
const REPLY_DEADLINE: Duration = Duration::from_secs(10);

/// A held writer, an accepted write with a positive reply deadline, and a
/// controlled clock. The caller blocks inside the seam until the test moves time.
struct ReplyCase {
    db: SqliteDatabase,
    held: Hold,
    observed: mpsc::Receiver<Duration>,
    resume: mpsc::Sender<Duration>,
    result: mpsc::Receiver<Result<u64, SqliteWriterError>>,
    worker: thread::JoinHandle<()>,
    _dir: tempfile::TempDir,
}
fn reply_case() -> ReplyCase {
    let (dir, path) = test_rows::file();
    let db = SqliteDatabase::open(
        path,
        crate::SqliteOpenOptions {
            write_deadline: FAILURE_GUARD,
            read_deadline: FAILURE_GUARD,
            ..Default::default()
        },
    )
    .unwrap();
    let held = hold(&db);
    let (observed, observe) = mpsc::channel();
    let (resume, resumed) = mpsc::channel();
    *db.core.writer.test_wait.lock().unwrap() = Some(Arc::new(Clock {
        start: Instant::now(),
        controls_reply: true,
        elapsed: AtomicU64::new(0),
        observed,
        resume: Mutex::new(resumed),
    }));
    let caller = db.writer().with_test_deadline(REPLY_DEADLINE);
    let (finished, result) = mpsc::channel();
    let worker = thread::spawn(move || {
        finished
            .send(caller.execute("CREATE TABLE late (n INTEGER)", &[]))
            .unwrap();
    });
    ReplyCase {
        db,
        held,
        observed: observe,
        resume,
        result,
        worker,
        _dir: dir,
    }
}

#[test]
fn reply_wait_does_not_expire_before_a_positive_deadline_on_the_controlled_clock() {
    let case = reply_case();
    assert_eq!(
        case.observed
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for case.observed"),
        REPLY_DEADLINE
    );
    assert!(matches!(
        case.result.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    case.resume.send(REPLY_DEADLINE - TICK).unwrap();
    assert_eq!(
        case.observed
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for case.observed"),
        TICK
    );
    assert!(matches!(
        case.result.try_recv(),
        Err(mpsc::TryRecvError::Empty)
    ));
    case.resume.send(TICK).unwrap();
    let error = case
        .result
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for .result")
        .unwrap_err();
    assert!(matches!(error, SqliteWriterError::DeadlineExceeded));
    crate::constants::join_test_thread(case.worker, "case.worker thread completion").unwrap();
    *case.db.core.writer.test_wait.lock().unwrap() = None;
    drop(case.held);
}

#[test]
fn reply_arriving_before_a_positive_deadline_is_returned_not_expired() {
    let case = reply_case();
    assert_eq!(
        case.observed
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for case.observed"),
        REPLY_DEADLINE
    );
    drop(case.held);
    // A job queued behind the accepted write is answered after it, so the
    // accepted write's reply is already in its channel once this one arrives.
    let (filled, barrier) = mpsc::sync_channel(1);
    let job = Job::Execute(ExecuteWork {
        op: WriteOp::Raw {
            sql: "CREATE TABLE barrier (n INTEGER)".into(),
            params: vec![],
        },
        reply: ReplySlot::new(filled),
    });
    {
        let mut count = case.db.core.writer.queued.lock();
        case.db.core.writer.sender().unwrap().try_send(job).unwrap();
        case.db.core.writer.queued.accept(&mut count);
    }
    barrier
        .recv_timeout(crate::constants::HANDOFF_GUARD)
        .expect("timed out waiting for barrier")
        .unwrap();
    case.resume.send(Duration::ZERO).unwrap();
    assert_eq!(
        case.result
            .recv_timeout(crate::constants::HANDOFF_GUARD)
            .expect("timed out waiting for case.result")
            .unwrap(),
        0
    );
    crate::constants::join_test_thread(case.worker, "case.worker thread completion").unwrap();
    *case.db.core.writer.test_wait.lock().unwrap() = None;
}
