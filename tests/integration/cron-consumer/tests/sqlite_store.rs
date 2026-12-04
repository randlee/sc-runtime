//! `SqliteScheduleStore`: the store contract with fixed timestamps,
//! generation fencing, the table CHECKs, the schema version and reopen
//! durability, and the first-release table contract
//! (REQ-CRON-0009, REQ-CRON-0014).

#![expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed expectation is the test failure"
)]

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::Connection;
use sc_cron::{
    CronError, Generation, HookTarget, MAX_HOOK_SOURCE_BYTES, MAX_PAYLOAD_BYTES, NewSchedule,
    RunOutcome, ScheduleId, ScheduleLimits, ScheduleName, ScheduleSpec, ScheduleStore,
    StoreErrorKind, Timestamp,
};
use tempfile::TempDir;

fn stamp(day: u32) -> Timestamp {
    stamp_text(day).parse().expect("timestamp")
}

/// The fixed-width text the store writes for `stamp(day)`.
fn stamp_text(day: u32) -> String {
    format!("2026-10-{day:02}T12:00:00.000000Z")
}

fn new_schedule(name: &str) -> NewSchedule {
    NewSchedule {
        spec: ScheduleSpec::new(
            name,
            "*/5 * * * * *",
            Duration::from_secs(30),
            serde_json::json!({"goal": "x", "n": [1, {"y": null}]}),
        )
        .expect("spec"),
        jitter: Duration::from_millis(1799),
        next_run_at: stamp(20),
    }
}

fn generation(value: u32) -> Generation {
    Generation::new(value).expect("generation")
}

#[test]
fn writes_a_schedule_through_the_application_writer() {
    let root = tempfile::tempdir().expect("tempdir");
    let store = cron_consumer_proof::SynchronousStore::open_with_limits(
        &root.path().join("schedules.db"),
        ScheduleLimits::default(),
    )
    .expect("open");
    let spec = ScheduleSpec::with_hook(
        "nightly",
        "*/5 * * * *",
        Duration::from_secs(30),
        serde_json::json!({"name": "nightly"}),
        sc_cron::HookTarget::python(root.path().join("hooks").join("nightly.py")).expect("hook"),
    )
    .expect("spec");
    let created = store
        .create(
            &NewSchedule {
                spec,
                jitter: Duration::from_secs(1),
                next_run_at: stamp(20),
            },
            stamp(3),
        )
        .expect("create");
    assert!(matches!(
        created.spec.hook,
        sc_cron::HookTarget::Python { .. }
    ));
    let again = store.get(created.id).expect("get").expect("row");
    assert_eq!(again.spec.expr.as_str(), "*/5 * * * *");
    assert_eq!(again.spec.payload["name"], "nightly");
}

#[test]
fn a_monty_row_round_trips_and_the_table_rejects_invalid_hook_kinds() {
    let h = Harness::new();
    let source = "def cron_stop(hook): return {'action': 'continue'}\ndef cron_tick(hook): pass";
    let spec = ScheduleSpec::with_hook(
        "monty",
        "*/5 * * * *",
        Duration::from_secs(30),
        serde_json::json!({"scope": "a"}),
        HookTarget::monty(source).expect("monty target"),
    )
    .expect("spec");
    let row = h
        .store
        .create(
            &NewSchedule {
                spec,
                jitter: Duration::ZERO,
                next_run_at: stamp(20),
            },
            stamp(3),
        )
        .expect("create");
    assert_eq!(
        row.spec.hook,
        HookTarget::Monty {
            source: source.to_owned()
        }
    );
    assert_eq!(h.store.get(row.id).expect("get").expect("row"), row);
    assert_check_violation(
        h.sql().execute(
            "UPDATE sc_cron_schedule SET hook_kind = 'other' WHERE id = ?1",
            [i64::try_from(row.id.get()).expect("sqlite id")],
        ),
        "unknown hook kind",
    );
    assert!(HookTarget::monty("x".repeat(MAX_HOOK_SOURCE_BYTES + 1)).is_err());
}

struct Harness {
    // Fields drop in declaration order: the store (and its connection) must
    // close before the temp dir is removed, or Windows cannot delete the file.
    store: cron_consumer_proof::SynchronousStore,
    path: PathBuf,
    _root: TempDir,
}

impl Harness {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("tempdir");
        let path = root.path().join("cron.db");
        let store = cron_consumer_proof::SynchronousStore::open_with_limits(
            &path,
            ScheduleLimits::default(),
        )
        .expect("store");
        Self {
            _root: root,
            path,
            store,
        }
    }

    fn sql(&self) -> Connection {
        Connection::open(&self.path).expect("connection")
    }

    fn create(&self, name: &str, day: u32) -> sc_cron::Schedule {
        self.store
            .create(&new_schedule(name), stamp(day))
            .expect("create")
    }
}

/// Inserts a row by SQL with explicit end-state columns, for the CHECK tests.
fn sql_insert(
    path: &Path,
    name: &str,
    next_run_at: Option<&str>,
    ended_at: Option<&str>,
    stop_reason: Option<&str>,
) -> rusqlite::Result<usize> {
    Connection::open(path)?.execute(
        "INSERT INTO sc_cron_schedule
            (generation, name, expr, timeout_ms, jitter_ms, payload, created_at,
             next_run_at, ended_at, stop_reason)
         VALUES (1, ?1, '@hourly', 1000, 0, '{}', ?2, ?3, ?4, ?5)",
        rusqlite::params![name, stamp_text(1), next_run_at, ended_at, stop_reason],
    )
}

fn assert_check_violation(result: rusqlite::Result<usize>, case: &str) {
    let message = result.expect_err(case).to_string();
    assert!(
        message.contains("CHECK constraint failed"),
        "{case}: expected a CHECK violation, got: {message}"
    );
}

#[test]
fn create_round_trips_every_field_and_timestamps_are_kept_as_given() {
    let h = Harness::new();
    let created = h.create("nightly", 3);
    assert_eq!(created.generation, Generation::FIRST);
    assert_eq!(created.spec, new_schedule("nightly").spec);
    assert_eq!(created.jitter, Duration::from_millis(1799));
    assert_eq!(created.created_at, stamp(3));
    assert_eq!(created.next_run_at, Some(stamp(20)));
    assert_eq!(created.last_run_at, None);
    assert_eq!(created.last_outcome, None);
    assert!(created.is_active());
    assert_eq!(h.store.get(created.id).expect("get"), Some(created));
    let stored: String = h
        .sql()
        .query_row("SELECT created_at FROM sc_cron_schedule", [], |row| {
            row.get(0)
        })
        .expect("created_at");
    assert_eq!(stored, stamp_text(3));
}

#[test]
fn list_active_survives_reopen_and_orders_by_created_at() {
    let h = Harness::new();
    h.create("later", 5);
    let ended = h.create("ended", 2);
    h.create("earlier", 3);
    assert!(
        h.store
            .stop(ended.id, ended.generation, stamp(6), "done")
            .expect("stop")
    );
    let before = h.store.list_active().expect("list");
    let names: Vec<_> = before.iter().map(|row| row.spec.name.as_str()).collect();
    assert_eq!(names, ["earlier", "later"]);

    let reopened =
        cron_consumer_proof::SynchronousStore::open_with_limits(&h.path, ScheduleLimits::default())
            .expect("reopen");
    assert_eq!(reopened.list_active().expect("list"), before);
}

#[test]
fn create_after_stop_restarts_in_place_and_raises_the_generation() {
    let h = Harness::new();
    let first = h.create("nightly", 3);
    assert!(
        h.store
            .record_run(first.id, first.generation, stamp(4), &RunOutcome::Ok)
            .expect("record")
    );
    assert!(
        h.store
            .stop(first.id, first.generation, stamp(4), "phase closed")
            .expect("stop")
    );
    let replacement = NewSchedule {
        spec: ScheduleSpec::new(
            "nightly",
            "0 15 * * * *",
            Duration::from_secs(12),
            serde_json::json!({"replacement": true}),
        )
        .expect("spec"),
        jitter: Duration::from_secs(31),
        next_run_at: stamp(7),
    };
    let restarted = h.store.create(&replacement, stamp(6)).expect("restart");
    assert_eq!(restarted.id, first.id);
    assert_eq!(restarted.generation, generation(2));
    assert_eq!(restarted.spec, replacement.spec);
    assert_eq!(restarted.jitter, Duration::from_secs(31));
    assert_eq!(restarted.created_at, stamp(6));
    assert_eq!(restarted.next_run_at, Some(stamp(7)));
    assert_eq!(restarted.last_run_at, None);
    assert_eq!(restarted.last_outcome, None);
    assert_eq!(restarted.ended_at, None);
    assert_eq!(restarted.stop_reason, None);
}

#[test]
fn create_refuses_an_active_duplicate() {
    let h = Harness::new();
    h.create("nightly", 3);
    let error = h
        .store
        .create(&new_schedule("nightly"), stamp(4))
        .expect_err("duplicate");
    assert!(
        matches!(&error, CronError::AlreadyActive(name) if name.as_str() == "nightly"),
        "{error:?}"
    );
    assert_eq!(h.store.list_active().expect("list").len(), 1);
}

#[test]
fn create_refuses_an_over_size_payload() {
    let h = Harness::new();
    let mut big = new_schedule("big");
    big.spec.payload = serde_json::Value::String("x".repeat(MAX_PAYLOAD_BYTES));
    assert!(matches!(
        h.store.create(&big, stamp(3)),
        Err(CronError::InvalidSpec(_))
    ));
    assert!(h.store.list_active().expect("list").is_empty());
}

#[test]
fn a_stale_generation_changes_nothing() {
    let h = Harness::new();
    let first = h.create("nightly", 3);
    assert!(
        h.store
            .stop(first.id, first.generation, stamp(4), "end")
            .expect("stop")
    );
    let restarted = h.create("nightly", 6);
    let stale = first.generation;
    assert!(
        !h.store
            .record_run(first.id, stale, stamp(7), &RunOutcome::Ok)
            .expect("stale record")
    );
    assert!(
        !h.store
            .set_next(first.id, stale, stamp(8))
            .expect("stale next")
    );
    assert!(
        !h.store
            .stop(first.id, stale, stamp(7), "stale")
            .expect("stale stop")
    );
    assert_eq!(h.store.get(first.id).expect("get"), Some(restarted.clone()));

    assert!(
        h.store
            .record_run(
                first.id,
                restarted.generation,
                stamp(8),
                &RunOutcome::TimedOut
            )
            .expect("current record")
    );
    let row = h.store.get(first.id).expect("get").expect("row");
    assert_eq!(row.last_outcome, Some(RunOutcome::TimedOut));
    assert_eq!(row.last_run_at, Some(stamp(8)));
}

#[test]
fn stop_ends_the_row_once_and_clears_the_next_run() {
    let h = Harness::new();
    let row = h.create("nightly", 3);
    assert!(
        h.store
            .stop(row.id, row.generation, stamp(4), "phase closed")
            .expect("stop")
    );
    assert!(
        !h.store
            .stop(row.id, row.generation, stamp(5), "again")
            .expect("again")
    );
    let ended = h.store.get(row.id).expect("get").expect("row");
    assert!(!ended.is_active());
    assert_eq!(ended.ended_at, Some(stamp(4)));
    assert_eq!(ended.stop_reason.as_deref(), Some("phase closed"));
    assert_eq!(ended.next_run_at, None);
    assert!(h.store.list_active().expect("list").is_empty());
}

#[test]
fn run_state_writes_on_an_ended_row_change_nothing() {
    let h = Harness::new();
    let row = h.create("nightly", 3);
    h.store
        .stop(row.id, row.generation, stamp(4), "end")
        .expect("stop");
    assert!(
        !h.store
            .record_run(row.id, row.generation, stamp(5), &RunOutcome::Ok)
            .expect("late run")
    );
    assert!(
        !h.store
            .set_next(row.id, row.generation, stamp(6))
            .expect("late next")
    );
    let ended = h.store.get(row.id).expect("get").expect("row");
    assert_eq!(ended.last_outcome, None);
    assert_eq!(ended.next_run_at, None);
}

#[test]
fn set_next_stores_the_given_instant() {
    let h = Harness::new();
    let row = h.create("nightly", 3);
    assert!(
        h.store
            .set_next(row.id, row.generation, stamp(9))
            .expect("next")
    );
    let stored = h.store.get(row.id).expect("get").expect("row");
    assert_eq!(stored.next_run_at, Some(stamp(9)));
}

#[test]
fn every_outcome_class_round_trips() {
    let h = Harness::new();
    let row = h.create("nightly", 3);
    for outcome in [
        RunOutcome::Ok,
        RunOutcome::Refused("quota: full".into()),
        RunOutcome::Failed {
            code: None,
            message: "job panicked: boom".into(),
            recovery: None,
        },
        RunOutcome::TimedOut,
    ] {
        assert!(
            h.store
                .record_run(row.id, row.generation, stamp(4), &outcome)
                .expect("record")
        );
        let stored = h.store.get(row.id).expect("get").expect("row");
        assert_eq!(stored.last_outcome, Some(outcome));
    }
}

#[test]
fn an_unstorable_id_changes_nothing_and_reads_as_absent() {
    let h = Harness::new();
    let id = ScheduleId::new(u64::MAX);
    assert!(
        !h.store
            .record_run(id, Generation::FIRST, stamp(4), &RunOutcome::Ok)
            .expect("record")
    );
    assert_eq!(h.store.get(id).expect("get"), None);
}

#[test]
fn table_checks_refuse_contradictory_and_over_size_rows() {
    let h = Harness::new();
    let next = stamp_text(2);
    sql_insert(&h.path, "ok-active", Some(&next), None, None).expect("valid active row");
    sql_insert(&h.path, "ok-ended", None, Some(&next), Some("done")).expect("valid ended row");
    assert_check_violation(
        sql_insert(
            &h.path,
            "ended-with-next",
            Some(&next),
            Some(&next),
            Some("done"),
        ),
        "ended row with a next run",
    );
    assert_check_violation(
        sql_insert(&h.path, "active-without-next", None, None, None),
        "active row without a next run",
    );
    assert_check_violation(
        sql_insert(&h.path, "ended-no-reason", None, Some(&next), None),
        "ended row without a reason",
    );
    assert_check_violation(
        sql_insert(
            &h.path,
            &"n".repeat(sc_cron::MAX_NAME_LEN + 1),
            Some(&next),
            None,
            None,
        ),
        "over-long name",
    );
}

fn schedule_name(name: &str) -> ScheduleName {
    ScheduleName::new(name).expect("name")
}

#[test]
fn set_enabled_changes_only_the_flag_of_the_named_active_schedule() {
    let h = Harness::new();
    let nightly = h.create("nightly", 3);
    let other = h.create("other", 3);
    assert!(nightly.enabled && other.enabled);

    assert!(
        h.store
            .set_enabled(&schedule_name("nightly"), false)
            .expect("disable")
    );
    assert_eq!(
        h.store.get(nightly.id).expect("get"),
        Some(sc_cron::Schedule {
            enabled: false,
            ..nightly.clone()
        })
    );
    assert_eq!(h.store.get(other.id).expect("get"), Some(other.clone()));
    // Idempotent, and it lists with the flag.
    assert!(
        h.store
            .set_enabled(&schedule_name("nightly"), false)
            .expect("again")
    );
    let listed = h.store.list_active().expect("list");
    assert_eq!(
        listed.iter().map(|s| s.enabled).collect::<Vec<_>>(),
        [false, true]
    );

    // A name with no active schedule: nothing changes.
    assert!(
        !h.store
            .set_enabled(&schedule_name("missing"), true)
            .expect("missing")
    );
    assert!(
        h.store
            .stop(nightly.id, nightly.generation, stamp(5), "end")
            .expect("stop")
    );
    assert!(
        !h.store
            .set_enabled(&schedule_name("nightly"), true)
            .expect("ended")
    );
    assert!(!h.store.get(nightly.id).expect("get").expect("row").enabled);
}

#[test]
fn restarting_an_ended_name_enables_it_again() {
    let h = Harness::new();
    let first = h.create("nightly", 3);
    assert!(
        h.store
            .set_enabled(&schedule_name("nightly"), false)
            .expect("disable")
    );
    assert!(
        h.store
            .stop(first.id, first.generation, stamp(4), "end")
            .expect("stop")
    );
    assert!(h.create("nightly", 6).enabled);
}

#[test]
fn set_next_refuses_a_disabled_schedule_and_the_other_writes_still_apply() {
    let h = Harness::new();
    let row = h.create("nightly", 3);
    assert!(
        h.store
            .set_enabled(&schedule_name("nightly"), false)
            .expect("disable")
    );
    assert!(
        !h.store
            .set_next(row.id, row.generation, stamp(9))
            .expect("set_next on a disabled row"),
        "a disabled schedule is not given a next run"
    );
    assert_eq!(
        h.store.get(row.id).expect("get").expect("row").next_run_at,
        row.next_run_at
    );
    // A run in flight when the flag was cleared can still record, and the
    // schedule can still be ended.
    assert!(
        h.store
            .record_run(row.id, row.generation, stamp(7), &RunOutcome::Ok)
            .expect("record")
    );
    assert!(
        h.store
            .stop(row.id, row.generation, stamp(8), "end")
            .expect("stop")
    );
}

#[test]
fn disable_is_fenced_and_records_the_reason_as_a_refused_outcome() {
    let h = Harness::new();
    let first = h.create("nightly", 3);
    assert!(
        h.store
            .stop(first.id, first.generation, stamp(4), "end")
            .expect("stop")
    );
    let restarted = h.create("nightly", 6);
    // A stop check from the old generation cannot disable the restarted schedule.
    assert!(
        !h.store
            .disable(first.id, first.generation, stamp(7), "stale")
            .expect("stale disable")
    );
    assert_eq!(h.store.get(first.id).expect("get"), Some(restarted.clone()));

    assert!(
        h.store
            .disable(first.id, restarted.generation, stamp(8), "quiet")
            .expect("disable")
    );
    let row = h.store.get(first.id).expect("get").expect("row");
    assert!(row.is_active() && !row.enabled);
    assert_eq!(row.last_outcome, Some(RunOutcome::Refused("quiet".into())));
    assert_eq!(row.last_run_at, Some(stamp(8)));
    assert_eq!(row.spec, restarted.spec);
    assert_eq!(row.next_run_at, restarted.next_run_at);
}

#[test]
fn the_enabled_column_accepts_only_zero_or_one() {
    let h = Harness::new();
    h.create("nightly", 3);
    assert_check_violation(
        h.sql()
            .execute("UPDATE sc_cron_schedule SET enabled = 2", []),
        "enabled = 2",
    );
}

#[test]
fn a_corrupt_row_is_a_corrupt_store_error_naming_the_row() {
    for (column, value) in [
        ("payload", "'not json'"),
        ("last_outcome", "'exit'"),
        ("next_run_at", "'soon'"),
        ("expr", "'* * * *'"),
    ] {
        let fresh = Harness::new();
        let row = fresh.create("nightly", 3);
        fresh
            .sql()
            .execute(
                &format!("UPDATE sc_cron_schedule SET {column} = {value}"),
                [],
            )
            .expect("corrupt");
        // `get` names the row; `list_active` skips it (PE-RSH-007).
        let error = fresh.store.get(row.id).expect_err("corrupt row refused");
        assert!(
            matches!(&error, CronError::Store(store)
                if store.kind() == StoreErrorKind::Corrupt
                    && store.context().contains(&format!("sc_cron_schedule id {}", row.id))),
            "{column}: {error}"
        );
        assert!(
            fresh.store.list_active().expect("list").is_empty(),
            "{column}"
        );
    }
}

#[test]
fn a_corrupt_active_row_is_skipped_and_the_good_schedule_still_lists() {
    for (column, value) in [
        ("payload", "'not json'"),
        ("last_outcome", "'exit'"),
        ("next_run_at", "'soon'"),
        ("expr", "'* * * *'"),
    ] {
        let h = Harness::new();
        let bad = h.create("bad", 3);
        let good = h.create("good", 4);
        h.sql()
            .execute(
                &format!("UPDATE sc_cron_schedule SET {column} = {value} WHERE id = ?1"),
                [i64::try_from(bad.id.get()).expect("id")],
            )
            .expect("corrupt");
        // Twice: the second reload skips the same row again.
        for _ in 0..2 {
            assert_eq!(
                h.store.list_active().expect("list"),
                vec![good.clone()],
                "{column}"
            );
        }
    }
}

#[test]
fn a_value_of_the_wrong_storage_class_makes_the_table_unreadable() {
    let h = Harness::new();
    let bad = h.create("bad", 3);
    let good = h.create("good", 4);
    let connection = h.sql();
    assert_eq!(h.store.list_active().unwrap().len(), 2);
    connection
        .execute(
            "UPDATE sc_cron_schedule SET payload=x'00ff' WHERE id=?1",
            [i64::try_from(bad.id.get()).unwrap()],
        )
        .unwrap();
    let snapshot = || {
        let mut statement = connection
            .prepare("SELECT * FROM sc_cron_schedule ORDER BY id")
            .unwrap();
        let count = statement.column_count();
        let rows = statement
            .query_map([], |row| {
                (0..count)
                    .map(|index| row.get::<_, rusqlite::types::Value>(index))
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .unwrap();
        rows.collect::<rusqlite::Result<Vec<_>>>().unwrap()
    };
    let before = snapshot();
    let error = h.store.list_active().unwrap_err();
    assert!(
        matches!(&error, CronError::Store(store) if store.kind() == StoreErrorKind::SchemaMismatch)
    );
    assert!(error.recovery().contains("recreate"));
    let mut source = error.source();
    let mut kind = None;
    while let Some(current) = source {
        if let Some(storage) = current.downcast_ref::<sc_storage::StorageError>() {
            kind = Some(storage.kind());
            break;
        }
        source = current.source();
    }
    assert_eq!(kind, Some(sc_storage::StorageErrorKind::SchemaMismatch));
    let get_error = h.store.get(bad.id).unwrap_err();
    assert!(
        matches!(&get_error, CronError::Store(store) if store.kind() == StoreErrorKind::SchemaMismatch)
    );
    let mut source = get_error.source();
    let mut get_kind = None;
    while let Some(current) = source {
        if let Some(storage) = current.downcast_ref::<sc_storage::StorageError>() {
            get_kind = Some(storage.kind());
            break;
        }
        source = current.source();
    }
    assert_eq!(get_kind, Some(sc_storage::StorageErrorKind::SchemaMismatch));
    let bytes: Vec<u8> = connection
        .query_row(
            "SELECT payload FROM sc_cron_schedule WHERE id=?1",
            [i64::try_from(bad.id.get()).unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(bytes, [0, 255]);
    let name: String = connection
        .query_row(
            "SELECT name FROM sc_cron_schedule WHERE id=?1",
            [i64::try_from(good.id.get()).unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(name, "good");
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM sc_cron_schedule", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(snapshot(), before);
}

#[test]
fn unreadable_ended_row_does_not_fail_active_load() {
    let h = Harness::new();
    let ended = h.create("ended", 1);
    let good = h.create("good", 2);
    h.store
        .stop(ended.id, ended.generation, stamp(3), "ended")
        .unwrap();
    h.sql()
        .execute(
            "UPDATE sc_cron_schedule SET payload=x'00ff' WHERE id=?1",
            [i64::try_from(ended.id.get()).unwrap()],
        )
        .unwrap();
    assert_eq!(h.store.list_active().unwrap(), vec![good]);
}

// --- REQ-CRON-0017: several rows' flags, and a row written with its flag ---

#[tokio::test]
async fn store_errors_expose_their_storage_source() {
    let h = Harness::new();
    h.sql().execute_batch("CREATE TRIGGER planted BEFORE INSERT ON sc_cron_schedule BEGIN SELECT RAISE(ABORT, 'PRIVATE_TRIGGER_CANARY'); END;").unwrap();
    let scheduler = sc_cron::Scheduler::new(
        std::sync::Arc::new(h.store.clone()),
        std::sync::Arc::new(sc_cron::SystemClock),
        std::sync::Arc::new(sc_cron::SystemJitter),
    );
    let error = scheduler
        .start(new_schedule("triggered").spec)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "STORE_FAILED");
    assert!(
        matches!(&error, CronError::Store(store) if store.kind() == StoreErrorKind::Indeterminate)
    );
    assert!(!format!("{error:?} {error}").contains("PRIVATE_TRIGGER_CANARY"));
    let mut source = error.source();
    let mut storage = None;
    while let Some(current) = source {
        if let Some(found) = current.downcast_ref::<sc_storage::StorageError>() {
            storage = Some(found);
            break;
        }
        source = current.source();
    }
    let storage = storage.expect("original StorageError in source chain");
    println!(
        "observed kind={:?}, code={}",
        storage.kind(),
        storage.code()
    );
    assert_eq!(storage.kind(), sc_storage::StorageErrorKind::Constraint);
    assert_eq!(storage.code(), "DBSQ.SQLITE");
}

fn name(text: &str) -> ScheduleName {
    ScheduleName::new(text).expect("name")
}

/// The `enabled` flags of `names`, read in one statement by `c`.
fn flags_of(c: &Connection, names: &[&str]) -> Vec<Option<bool>> {
    names
        .iter()
        .map(|n| {
            c.query_row(
                "SELECT enabled FROM sc_cron_schedule WHERE name = ?1 AND ended_at IS NULL",
                [n],
                |row| row.get::<_, bool>(0),
            )
            .ok()
        })
        .collect()
}

/// Every pair of flags a second connection read while `flip` ran on the store.
/// `set_enabled_many` flips two rows in one transaction, seen whole by a
/// second connection, and touches no other column.
#[test]
fn set_enabled_many_flips_two_rows_seen_whole_by_a_second_connection() {
    let h = Harness::new();
    let a = h.create("a", 1);
    h.create("b", 2);
    h.sql().execute_batch("CREATE TRIGGER planted BEFORE UPDATE OF enabled ON sc_cron_schedule WHEN NEW.name = 'b' BEGIN SELECT RAISE(ABORT, 'planted failure'); END;").unwrap();
    assert!(
        h.store
            .set_enabled_many(&[(name("a"), false), (name("b"), false)])
            .is_err()
    );
    assert_eq!(flags_of(&h.sql(), &["a", "b"]), [Some(true), Some(true)]);
    h.sql().execute_batch("DROP TRIGGER planted").unwrap();
    let observer = cron_consumer_proof::SynchronousStore::open(&h.path).unwrap();
    assert!(
        observer
            .set_enabled_many(&[(name("a"), false), (name("b"), false)])
            .unwrap()
    );
    assert_eq!(flags_of(&h.sql(), &["a", "b"]), [Some(false), Some(false)]);
    assert!(
        observer
            .set_enabled_many(&[(name("a"), true), (name("b"), true)])
            .unwrap()
    );
    let after = observer.get(a.id).unwrap().unwrap();
    assert!(after.enabled);
    assert_eq!(
        (after.generation, after.spec, after.next_run_at),
        (a.generation, a.spec, a.next_run_at)
    );
    assert!(observer.set_enabled_many(&[]).unwrap());
}

/// A flip naming a missing row changes neither row.
#[test]
fn set_enabled_many_naming_a_missing_row_changes_nothing() {
    let h = Harness::new();
    h.create("a", 1);
    h.create("b", 2);
    let changed = h
        .store
        .set_enabled_many(&[(name("a"), false), (name("missing"), false)])
        .expect("flip");
    assert!(!changed);
    assert_eq!(flags_of(&h.sql(), &["a", "b"]), [Some(true), Some(true)]);
}

/// `replace_and_set_enabled` creating a disabled row while enabling another,
/// and back, polled by a second connection, never shows both enabled.
#[test]
fn replace_and_set_enabled_never_shows_both_rows_enabled() {
    let h = Harness::new();
    h.create("builtin", 1);
    h.sql().execute_batch("CREATE TRIGGER planted BEFORE UPDATE OF enabled ON sc_cron_schedule WHEN NEW.name = 'builtin' BEGIN SELECT RAISE(ABORT, 'planted failure'); END;").unwrap();
    assert!(
        h.store
            .replace_and_set_enabled(
                &new_schedule("python"),
                true,
                stamp(2),
                &[(name("builtin"), false)]
            )
            .is_err()
    );
    assert_eq!(
        flags_of(&h.sql(), &["builtin", "python"]),
        [Some(true), None]
    );
    h.sql().execute_batch("DROP TRIGGER planted").unwrap();
    let observer = cron_consumer_proof::SynchronousStore::open(&h.path).unwrap();
    let written = observer
        .replace_and_set_enabled(
            &new_schedule("python"),
            true,
            stamp(2),
            &[(name("builtin"), false)],
        )
        .unwrap()
        .unwrap();
    assert!(written.enabled);
    assert_eq!(
        flags_of(&h.sql(), &["builtin", "python"]),
        [Some(false), Some(true)]
    );
}

/// A replace of an active row keeps its id, raises its generation, keeps the
/// given flag, clears its run state and fences a run of the old generation.
#[test]
fn replace_of_an_active_row_keeps_its_id_and_fences_the_old_generation() {
    let h = Harness::new();
    let first = h.create("python", 1);
    assert!(
        h.store
            .record_run(first.id, first.generation, stamp(2), &RunOutcome::Ok)
            .expect("run")
    );
    let mut replacement = new_schedule("python");
    replacement.spec.payload = serde_json::json!({"module": "new"});
    let replaced = h
        .store
        .replace_and_set_enabled(&replacement, false, stamp(3), &[])
        .expect("replace")
        .expect("written");
    assert_eq!(replaced.id, first.id);
    assert_eq!(replaced.generation, generation(2));
    assert!(!replaced.enabled);
    assert_eq!(replaced.spec.payload, serde_json::json!({"module": "new"}));
    assert_eq!((replaced.last_run_at, replaced.last_outcome), (None, None));
    assert!(
        !h.store
            .record_run(first.id, first.generation, stamp(4), &RunOutcome::Ok)
            .expect("fenced run"),
        "a run of the old generation is fenced"
    );
    // An ended row is restarted in place, with the given flag.
    assert!(
        h.store
            .stop(replaced.id, replaced.generation, stamp(5), "done")
            .expect("stop")
    );
    let restarted = h
        .store
        .replace_and_set_enabled(&new_schedule("python"), true, stamp(6), &[])
        .expect("restart")
        .expect("written");
    assert_eq!(
        (restarted.id, restarted.generation, restarted.enabled),
        (first.id, generation(3), true)
    );
    assert!(restarted.is_active());
}

/// A call naming a missing row changes nothing: the written row is neither
/// created nor replaced; a list naming the written row is `InvalidSpec`.
#[test]
fn replace_and_set_enabled_naming_a_missing_row_changes_nothing() {
    let h = Harness::new();
    let builtin = h.create("builtin", 1);
    let refused = h
        .store
        .replace_and_set_enabled(
            &new_schedule("python"),
            true,
            stamp(2),
            &[(name("builtin"), false), (name("missing"), false)],
        )
        .expect("call");
    assert_eq!(refused, None);
    assert!(
        h.store
            .list_active()
            .expect("list")
            .iter()
            .all(|s| s.spec.name.as_str() != "python")
    );
    assert_eq!(h.store.get(builtin.id).expect("get"), Some(builtin));
    let named_itself = h.store.replace_and_set_enabled(
        &new_schedule("python"),
        true,
        stamp(2),
        &[(name("python"), false)],
    );
    assert!(
        matches!(named_itself, Err(CronError::InvalidSpec(_))),
        "{named_itself:?}"
    );
}

/// A planted failure on the second row's flag update rolls the first row's
/// back too: `set_enabled_many` is one transaction, checked deterministically
/// (the polling test can only make a split write likely to be seen).
#[test]
fn set_enabled_many_rolls_back_whole_when_the_second_row_fails() {
    let h = Harness::new();
    let a = h.create("a", 1);
    let b = h.create("b", 2);
    h.sql()
        .execute_batch(
            "CREATE TRIGGER planted BEFORE UPDATE OF enabled ON sc_cron_schedule \
             WHEN NEW.name = 'b' BEGIN SELECT RAISE(ABORT, 'planted failure'); END;",
        )
        .expect("trigger");
    assert!(
        h.store
            .set_enabled_many(&[(name("a"), false), (name("b"), false)])
            .is_err()
    );
    let observer = cron_consumer_proof::SynchronousStore::open(&h.path).unwrap();
    assert!(observer.get(a.id).expect("get").expect("a").enabled);
    assert!(observer.get(b.id).expect("get").expect("b").enabled);
}

/// A planted failure on the other row's flag rolls the written row back:
/// `replace_and_set_enabled` is one transaction.
#[test]
fn replace_and_set_enabled_rolls_back_whole_when_the_other_flag_fails() {
    let h = Harness::new();
    let builtin = h.create("builtin", 1);
    h.sql()
        .execute_batch(
            "CREATE TRIGGER planted BEFORE UPDATE OF enabled ON sc_cron_schedule \
             WHEN NEW.name = 'builtin' BEGIN SELECT RAISE(ABORT, 'planted failure'); END;",
        )
        .expect("trigger");
    let r = h.store.replace_and_set_enabled(
        &new_schedule("python"),
        true,
        stamp(2),
        &[(name("builtin"), false)],
    );
    assert!(r.is_err(), "{r:?}");
    let observer = cron_consumer_proof::SynchronousStore::open(&h.path).unwrap();
    assert_eq!(observer.list_active().expect("list"), vec![builtin]);
}
