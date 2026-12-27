# Error codes by crate

Use the wire code to identify a failure and its class to group related
failures. A call can also propagate errors from another crate. See the
[0.9.0 upgrade guide](../upgrade/0.9.0.md) for response examples.

| Area | Published crates |
|---|---|
| Configuration and commands | [sc-config](sc-config.md), [sc-command](sc-command.md) |
| Connections and hosting | [sc-transport](../sc-transport/errors.md), [sc-runtime](../sc-runtime/errors.md), [sc-runtime-desktop](../sc-runtime-desktop/errors.md) |
| Storage | [sc-storage](sc-storage.md), [sc-runtime-db-sqlite](sc-runtime-db-sqlite.md), [sc-runtime-db-sqlx](sc-runtime-db-sqlx.md) |
| Jobs and scripts | [sc-invoke](sc-invoke.md), [monty-invoke](monty-invoke.md), [sc-script](sc-script.md), [sc-cron](sc-cron.md) |
| Build support | [sc-record-attr](sc-record-attr.md) |
