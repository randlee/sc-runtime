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
    elapsed: AtomicU64,
    observed: mpsc::Sender<Duration>,
    resume: Mutex<mpsc::Receiver<Duration>>,
}
impl crate::writer::TestWait for Clock {
    fn now(&self) -> Instant {
        self.start + Duration::from_nanos(self.elapsed.load(Ordering::SeqCst))
    }
    fn wait(&self, duration: Duration) {
        self.observed.send(duration).unwrap();
        let advance = self
            .resume
            .lock()
            .unwrap()
            .recv_timeout(FAILURE_GUARD)
            .unwrap();
        self.elapsed
            .fetch_add(u64::try_from(advance.as_nanos()).unwrap(), Ordering::SeqCst);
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
            thread.join().unwrap();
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
            let _ = released.recv_timeout(FAILURE_GUARD);
            Ok(())
        })
        .unwrap();
    });
    entry.recv_timeout(FAILURE_GUARD).unwrap();
    Hold {
        release: Some(release),
        thread: Some(worker),
    }
}
fn full_queue_case(typed: bool, expire: bool) {
    let (_dir, path) = test_rows::file();
    let mut db = SqliteDatabase::open(
        path,
        crate::SqliteOpenOptions {
            channel_capacity: 1,
            write_deadline: FAILURE_GUARD,
            ..Default::default()
        },
    )
    .unwrap();
    test_rows::guard_core(&mut db.core);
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
    let requested = full.recv_timeout(FAILURE_GUARD).unwrap();
    assert!(requested <= RETRY);
    assert!(matches!(result.try_recv(), Err(mpsc::TryRecvError::Empty)));
    if expire {
        resume.send(FAILURE_GUARD).unwrap();
        assert!(!result.recv_timeout(FAILURE_GUARD).unwrap());
        drop(held);
        fill_reply.recv_timeout(FAILURE_GUARD).unwrap().unwrap();
    } else {
        drop(held);
        fill_reply.recv_timeout(FAILURE_GUARD).unwrap().unwrap();
        resume.send(Duration::ZERO).unwrap();
        assert!(result.recv_timeout(FAILURE_GUARD).unwrap());
    }
    worker.join().unwrap();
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
        let mut db = SqliteDatabase::open(
            target,
            crate::SqliteOpenOptions {
                channel_capacity: 1,
                reader_count: 1,
                write_deadline: FAILURE_GUARD,
                ..Default::default()
            },
        )
        .unwrap();
        if memory {
            db.writer().execute("CREATE TABLE composite(n INTEGER,value TEXT,tenant TEXT,PRIMARY KEY(tenant,n))",&[]).unwrap();
        }
        Arc::get_mut(&mut db.core).unwrap().read_deadline = Duration::ZERO;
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
                    let _ = released.recv_timeout(FAILURE_GUARD);
                })))
                .unwrap();
            entry.recv_timeout(FAILURE_GUARD).unwrap();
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
