# sc-script

Declares the source, access metadata and call timeout of application script endpoints.

```rust
use sc_command::{AccessMode, OpName};
use sc_script::{Script, ScriptEndpoint, DEFAULT_TIMEOUT};

let name = OpName::new("example.script").expect("valid operation name");
let endpoint = ScriptEndpoint::new(name, Script::Monty("scripts/example.py".into()));
assert_eq!(endpoint.access, AccessMode::ReadOnly);
assert_eq!(endpoint.timeout, DEFAULT_TIMEOUT);
```

## Monty endpoints

The source file is read on each call. Its last expression is the JSON response,
and `input` is the request JSON. For example, `scripts/greeting.py` can contain:

```python
{"greeting": greet(input["name"])}
```

Register application host functions on the invoker before giving it to the runner.
Each host function accepts one JSON value and returns one JSON value. Async host
functions are awaited in place and may read the application's shared live data.
The runner adds no host functions or access checks.

```rust,no_run
use monty_invoke::MontyInvoker;
use sc_command::OpName;
use sc_script::{Script, ScriptEndpoint, monty::MontyRunner};
use serde_json::json;
use tokio_util::sync::CancellationToken;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let invoker = MontyInvoker::new(Default::default())
    .with_async_host_fn("greet", |_ctx, name| Box::pin(async move {
        Ok(json!(format!("hi {}", name.as_str().unwrap_or("world"))))
    }))?;
let runner = MontyRunner::new(invoker);
let endpoint = ScriptEndpoint::new(
    OpName::new("example.greeting").ok_or("invalid operation name")?,
    Script::Monty("scripts/greeting.py".into()),
);
let response = runner.call(
    &endpoint, json!({"name": "Ada"}), CancellationToken::new(),
).await?;
assert_eq!(response, json!({"greeting": "hi Ada"}));
runner.shutdown().await;
# Ok(())
# }
```

The endpoint timeout becomes the Monty job's duration limit, including host-call
awaits. Host functions receive the deadline and cancellation token in their host
context. Cancellation ends a call, and dropping its future stops it at the next
step or host call. `shutdown()` cancels in-flight calls with `INVOKE.CANCELLED`,
waits for them to stop, and refuses later calls with `SCRIPT.SHUT_DOWN`. Monty
timeouts and caller cancellations use `INVOKE.TIMED_OUT` and `INVOKE.CANCELLED`,
including before invocation. The runner preserves the invoker's other `INVOKE.*`
codes. For failures originating in the runner, use
`ScriptError::of(&error)` to recover the variant.

## Python endpoints

With feature `python`, `PythonRunner` calls a script's
`handle(input, conn, objects)` function. The application supplies the connection
and named objects; the script uses those objects directly:

```python
def handle(input, conn, objects):
    row = conn.execute(
        "SELECT label FROM items WHERE id = ?", (input["id"],)
    ).fetchone()
    objects["logger"].info("item read")
    return {"label": row[0] if row else None}
```

The application's optional `connect(access, timeout)` callable opens the driver
connection on the Python pool thread; the runner closes it after the call. With
no callable, `conn` is `None`. Python scripts are trusted application code. A
timed-out or cancelled Python call can keep running on its pool thread.

A Python exception returns an `sc_error::Error` with code `SCRIPT.FAILED`
and the exception text as its message. Convert it with
`sc_error_py::ScError::from(&error)` for a Python caller.
