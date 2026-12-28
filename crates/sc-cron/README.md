# sc-cron

Persistent cron scheduling over the `sc-storage` contract. Schedules are rows
stored through any `sc-storage` adapter (for example `sc-runtime-db-sqlite`);
due jobs run through `sc-invoke` `Invokers`. The crate itself depends on no
database engine and no Monty implementation.

Facade: `Timestamp`, `CronExpr`, `ScheduleId`, `Schedule`, `NewSchedule`,
`CronError`, `CronApp`, `LogLevel`, `Clock`, `Cron`.

## Usage

`Cron<S>` needs a store implementing `Writer<Schedule> + Transactional` and a
`CronApp` that supplies the per-run environment. The store is generic here so
any adapter fits:

```rust
use std::{sync::Arc, time::Duration};

use sc_cron::{Cron, CronApp, CronError, NewSchedule, Schedule, ScheduleId};
use sc_error::Error as InvokeError;
use sc_invoke::{Env, Job, JobKind, Invokers, ProcessInvoker};
use sc_storage::{Transactional, Writer};
use tokio_util::sync::CancellationToken;

struct App;

#[async_trait::async_trait]
impl CronApp for App {
    fn env(&self, schedule: &Schedule) -> Result<Env, InvokeError> {
        Ok(Env::from([("SCHEDULE".into(), schedule.name.clone())]))
    }
}

async fn schedule_and_run<S>(store: S) -> Result<ScheduleId, CronError>
where
    S: Writer<Schedule> + Transactional + 'static,
{
    let mut invokers = Invokers::new();
    invokers.register(Box::new(ProcessInvoker))?;
    let cron = Cron::new(store, Arc::new(invokers), Arc::new(App));

    let id = cron
        .add(NewSchedule {
            name: "nightly".into(),
            cron: "0 0 3 * * *".into(), // six fields: sec min hour dom mon dow
            job: Job {
                kind: JobKind::new("process")?,
                spec: serde_json::json!({"argv": ["/bin/echo", "hello"]}),
                timeout: Duration::from_secs(60),
            },
            input: serde_json::json!({}),
        })
        .await?;

    let cancel = CancellationToken::new();
    let runner = cron.clone();
    let token = cancel.clone();
    tokio::spawn(async move { runner.run(token).await });
    // ... later: cron.trigger(&id).await, cron.set_enabled(&id, false).await ...
    cancel.cancel();
    Ok(id)
}
```

Notes:

- Expressions take six or seven fields or the `@hourly`/`@daily`/`@weekly`/
  `@monthly`/`@yearly` aliases; five-field crontab is rejected.
- Applications create the `sc_cron_schedules` table (`id` generated integer,
  `name` text, `body` text) in their store.
- `with_max_schedules`, `with_clock`, and `with_log` (`LogLevel::{All, Errors,
  Off}`) configure admission, time, and run logging.
- The due cursor advances before invocation; overlapping runs of one schedule
  are skipped; `run` cancels active jobs on shutdown and waits up to 5 seconds.

## Features

None.

## MSRV

Rust 1.98.1.

## License

MIT.
