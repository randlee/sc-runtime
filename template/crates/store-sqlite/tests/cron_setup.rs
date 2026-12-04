{% if cron %}
use rusqlite::Connection;
use store_sqlite::setup;

#[test]
fn setup_creates_the_cron_table_for_a_fresh_application_database() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("app.db");

    setup(&path).expect("create application schema");

    let connection = Connection::open(path).expect("open application database");
    let columns: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM pragma_table_info('sc_cron_schedule')",
            [],
            |row| row.get(0),
        )
        .expect("read cron table columns");
    assert_eq!(columns, 18);
}

#[test]
fn setup_preserves_an_existing_cron_table() {
    let directory = tempfile::tempdir().expect("temporary directory");
    let path = directory.path().join("app.db");
    let connection = Connection::open(&path).expect("open application database");
    connection
        .execute_batch(
            "CREATE TABLE sc_cron_schedule (marker TEXT NOT NULL);\
             INSERT INTO sc_cron_schedule (marker) VALUES ('preserve');",
        )
        .expect("create existing cron table");
    drop(connection);

    setup(&path).expect("leave existing cron schema intact");

    let connection = Connection::open(path).expect("reopen application database");
    let marker: String = connection
        .query_row("SELECT marker FROM sc_cron_schedule", [], |row| row.get(0))
        .expect("read existing cron row");
    assert_eq!(marker, "preserve");
}
{% endif %}
