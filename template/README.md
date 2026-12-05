# Generated application

## SQLite schema

For SQLite layouts, `service::apply_sqlite_schema` applies the application's
widget table and any component table statements through `SharedDb::apply_schema`.
The store runs it when opening the application database. When cron is enabled,
the daemon also applies `sc_cron::SQLITE_SCHEMA` to that same `SharedDb` on each
scheduler start before opening `CronStorage`.
