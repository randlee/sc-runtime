# monty-invoke

[Monty](https://crates.io/crates/monty) implementation of the
[`sc-invoke`](https://crates.io/crates/sc-invoke) `Invoker` interface. It runs
Python source on Monty, an embedded Python interpreter written in Rust, so a
job can execute a script in-process with no external `python` binary.

`MontyInvoker` registers under the job kind `monty`. Its job spec is
`{"source": "<python>"}`; the script sees the JSON input as the global `input`,
and its final expression is the result, which must be a list of JSON objects.

## Key types

- `MontyInvoker`: built with `MontyInvoker::new(ResourceLimits)` (limits come
  from `monty-types`) and extended with `with_host_fn`. It implements
  `sc_invoke::Invoker` (async-only).
- `HostFn`: `Arc<dyn Fn(&HostCtx, serde_json::Value) -> Result<Value,
  InvokeError> + Send + Sync>`, callable from the script by name.
- `HostCtx`: passed to each host function; carries `env`, the call `deadline`
  and the `cancel` token. Host functions are cooperative and must honour them.

Compiled bytecode is cached per invoker by SHA-256 of the source. Every call
starts from a fresh heap. The deadline is fixed at call start; the job timeout
yields `ErrorKind::TimedOut`, and cancellation is observed at the next host
call and yields `ErrorKind::Cancelled`. Script exceptions return
`ErrorKind::Panicked`.

## Example

```rust
use monty_invoke::{HostFn, MontyInvoker};
use monty_types::ResourceLimits;
use sc_invoke::{Env, Invoker, Job, JobKind};
use serde_json::json;
use std::{sync::Arc, time::Duration};
use tokio_util::sync::CancellationToken;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let echo: HostFn = Arc::new(|_ctx, value| Ok(value));
    let invoker = MontyInvoker::new(ResourceLimits::default())
        .with_host_fn("echo", echo)
        .expect("valid host function name");

    let job = Job {
        kind: JobKind::new("monty").unwrap(),
        spec: json!({"source": "[{'n': echo(input['a']) + 1}]"}),
        timeout: Duration::from_secs(5),
    };
    let out = invoker
        .invoke(&job, &json!({"a": 1}), &Env::new(), CancellationToken::new())
        .await
        .expect("script succeeds");
    assert_eq!(out, vec![json!({"n": 2})]);
}
```

Add `monty-types` (same version as Monty) alongside this crate to build
`ResourceLimits`.

## Feature flags

None.

## MSRV

Rust 1.98.1.

## License

MIT
