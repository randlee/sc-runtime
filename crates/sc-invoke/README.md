# sc-invoke

Async invocation contracts and built-in invokers for process and Python jobs.

`sc-invoke` defines the boundary that schedulers call to run a unit of work:

- `Job` (`kind: JobKind`, JSON `spec`, `timeout: Duration`), `JobKind` (1..=32
  lowercase letters, digits or hyphens), `Env` (`BTreeMap<String, String>`) and
  `Output` (`Vec<serde_json::Value>`, one JSON object per stdout line).
- The `Invoker` trait (`kind`, `validate`, async `invoke` with a
  `CancellationToken`) and the `Invokers` registry (`register` refuses a
  duplicate kind, `get` looks one up by `JobKind`).
- Failures are `sc_error::Error` values. `InvokeError::of(&error)` identifies
  invocation errors as `InvalidSpec`, `UnknownKind`, `DuplicateKind`,
  `SpawnFailed`, `Exited { code, stderr }`, `Killed`, `BadOutput { item, .. }`,
  `Panicked`, `TimedOut` or `Cancelled`. Messages are capped at 4096 bytes.
- `ProcessInvoker` (kind `process`, spec `{"argv": [...], "cwd": ...}`) and
  `PythonInvoker` (kind `python`, spec `{"script", "args", "cwd",
  "interpreter"}`, default interpreter `python3`).

The job `input` is written to the child's stdin as one JSON document. Each of
stdout and stderr retains at most `MAX_OUTPUT_BYTES` (64 KiB) and is drained
past that. The child runs in its own process group (Unix) or job object
(Windows) and is killed on timeout, cancellation or drop. It receives only the
variables in the `Env` you pass.

## Where it fits

`sc-cron` uses these contracts to run scheduled jobs. `monty-invoke` adds a
Monty invoker implementing the same `Invoker` trait; this crate has no Monty
dependency.

## Example

```rust,no_run
use sc_invoke::{Env, Invoker, Job, JobKind, ProcessInvoker};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let job = Job {
        kind: JobKind::new("process")?,
        spec: serde_json::json!({ "argv": ["echo", "{\"ok\":true}"] }),
        timeout: Duration::from_secs(10),
    };
    let invoker = ProcessInvoker;
    invoker.validate(&job.spec)?;
    let output = invoker
        .invoke(&job, &serde_json::json!({}), &Env::new(), CancellationToken::new())
        .await?;
    assert_eq!(output, vec![serde_json::json!({ "ok": true })]);
    Ok(())
}
```

A nonzero exit returns `InvokeError::Exited { code, .. }` with stderr as the
message; signal termination returns `Killed`. Stdout lines that are not JSON
objects return `BadOutput { item, .. }`.

## Feature flags

None. The crate is async only (Tokio).

## MSRV

Rust 1.98.1.

## License

MIT
