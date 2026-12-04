use std::sync::Arc;

#[test]
fn rusqlite_hooks_and_interrupt_are_available() {
    let mut connection = rusqlite::Connection::open_in_memory().expect("database");
    let _interrupt = connection.get_interrupt_handle();
    connection
        .busy_handler(Some(|_| false))
        .expect("busy handler");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let progress_stop = Arc::clone(&stop);
    connection
        .progress_handler(
            1,
            Some(move || progress_stop.load(std::sync::atomic::Ordering::Acquire)),
        )
        .expect("install progress handler");
    let veto = Arc::clone(&stop);
    connection
        .commit_hook(Some(move || {
            veto.load(std::sync::atomic::Ordering::Acquire)
        }))
        .expect("install commit hook");
    connection
        .execute_batch("CREATE TABLE probe (id INTEGER)")
        .expect("initial commit");
    stop.store(true, std::sync::atomic::Ordering::Release);
    connection
        .progress_handler(0, None::<fn() -> bool>)
        .expect("remove progress handler");
    assert!(matches!(
        connection.execute("INSERT INTO probe VALUES (1)", []),
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.extended_code == rusqlite::ffi::SQLITE_CONSTRAINT_COMMITHOOK
    ));
    connection
        .commit_hook(None::<fn() -> bool>)
        .expect("remove commit hook");
    let count: i64 = connection
        .query_row("SELECT COUNT(*) FROM probe", [], |row| row.get(0))
        .expect("readback");
    assert_eq!(count, 0);
}
