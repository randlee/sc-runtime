# sc-cron

An async scheduler using `sc-storage` and `sc-invoke`. Applications supply storage,
registered invokers, and `CronApp` callbacks for per-run environments and results.
The library does not depend on a database client or a Monty implementation.

`Cron::add`, `list`, `remove`, `set_enabled`, and `trigger` manage schedules;
`run` waits for due occurrences; on shutdown it cancels active jobs and joins them for up to a 5-second grace.
Expressions accept six or seven fields and the cron aliases; five-field crontab
expressions are rejected. An expression with no remaining occurrence is accepted
with `next_due_at = Timestamp::MAX_UTC`; scheduled execution never starts it,
while manual trigger remains available.

## Storage

`Cron<S>` requires `Writer<Schedule> + Transactional`. Applications create the
`sc_cron_schedules` table with a generated integer `id`, text `name`, and text
`body` containing the serialized schedule. For SQLite:

```sql
CREATE TABLE sc_cron_schedules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    body TEXT NOT NULL
);
```

Admission counts all rows, including disabled rows, and inserts within one
transaction. `with_max_schedules` sets a nonzero limit; the library default is
unlimited. Deleting frees capacity. Lowering a limit leaves existing rows intact.
IDs come from the storage adapter; there is no sequence table.

The persisted due cursor advances before invocation, including skipped overlaps.
Catchup runs once after a restart. Completion updates `last_run_at` and
`last_error` without changing that cursor. Trigger also leaves the cursor intact.
A completion-write failure still delivers the original result to `CronApp` and
returns the storage error.

## Logging

`with_log` accepts a canonical log receiver and `LogLevel`. `All` emits an event
per run with schedule id, outcome, duration and output lines; `Errors` emits only
failures with the original run error; `Off` emits nothing. Environment maps are
not logged. Output lines are delivered to the app and receiver, never persisted
in the schedule row. The generated daemon chooses its logging default.

## Verification

```sh
cargo test -p sc-cron --locked
cargo clippy -p sc-cron --all-targets --locked -- -D warnings
```

Tests drive clocks, cancellation and competing transactions using explicit gates.
The timeout is a failure-only hang backstop. Private storage doubles test logic;
SQLite persistence/transactions and process environment delivery use real engines.
Invoker and callback panics remain bugs outside the `Result<Output, InvokeError>`
contract; the scheduler does not manufacture invocation errors from them.
