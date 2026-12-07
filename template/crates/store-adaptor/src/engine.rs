{% if db == "sqlite-mysql" %}
/// Remote sqlx engine this layout pairs with SQLite.
pub const REMOTE_ENGINE: &str = "mysql";

/// MySQL store this adaptor reads and writes.
pub use store_mysql::Store as MysqlStore;
pub use store_mysql::delete_widget as delete_mysql;
pub use store_mysql::open as open_mysql;
pub use store_mysql::probe as probe_mysql;
/// SQLite store this adaptor reads and writes.
pub use store_sqlite::Store as SqliteStore;
pub use store_sqlite::{
    apply_schema as apply_sqlite_schema, delete_widget as delete_sqlite, get_widget, insert_widget,
    open as open_sqlite, probe as probe_sqlite,
};
{% elsif db == "sqlite-postgres" %}
/// Remote sqlx engine this layout pairs with SQLite.
pub const REMOTE_ENGINE: &str = "postgres";

/// Postgres store this adaptor reads and writes.
pub use store_postgres::Store as PostgresStore;
pub use store_postgres::delete_widget as delete_postgres;
pub use store_postgres::open as open_postgres;
pub use store_postgres::probe as probe_postgres;
/// SQLite store this adaptor reads and writes.
pub use store_sqlite::Store as SqliteStore;
pub use store_sqlite::{
    apply_schema as apply_sqlite_schema, delete_widget as delete_sqlite, get_widget, insert_widget,
    open as open_sqlite, probe as probe_sqlite,
};
{% endif %}
