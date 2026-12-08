# Generated application

## SQLite schema

For SQLite layouts, `service::apply_sqlite_schema` applies the application's
widget table and any component table statements through `SharedDb::apply_schema`.
The store runs it when opening the application database.
