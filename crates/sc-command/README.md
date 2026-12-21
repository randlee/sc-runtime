# sc-command

Lossless JSON response envelope for a CLI or API, part of
[sc-runtime](https://github.com/randlee/sc-runtime). `Envelope<T>` carries
either success data or a structured `OpError` (kind, stable code, message,
details, suggested action) and round-trips through serde without losing
fields. With the `server` feature the same envelope converts to an Axum
response (HTTP status derived from the error kind) and to an rmcp tool result.
The `observability` module defines an application-owned canonical logging
receiver port without linking a logging runtime.

```rust
use sc_command::{Envelope, ErrorKind, OpError};
use sc_observability_types::ErrorCode;

fn main() -> Result<(), serde_json::Error> {
    let error = OpError::new(
        ErrorKind::Unavailable,
        ErrorCode::new_static("DAEMON.NOT_RUNNING"),
        "the daemon is not running",
    )
    .with_suggestion("run my-app daemon start");
    let envelope = Envelope::from(Err::<(), _>(error));

    let value = serde_json::to_value(&envelope)?;
    assert_eq!(value["ok"], false);
    assert_eq!(value["data"], serde_json::Value::Null);
    assert_eq!(value["error"]["suggested_action"], "run my-app daemon start");

    let again: Envelope<()> = serde_json::from_value(value)?;
    assert!(!again.is_ok());
    Ok(())
}
```

`with_suggestion` stores a `sc_observability_types::Remediation`; the wire
field `suggested_action` is that remediation as a JSON string, or `null` when
unset. Use `Envelope::success`, `Envelope::failure`, and
`Envelope::into_result` for the other directions.

## Feature flags

- `default`: none enabled; envelope, `OpError`, `ErrorKind`, `observability`.
- `server`: Axum `IntoResponse` for `Envelope<T>` and the sealed `IntoMcp`
  conversion (`McpError` alias) for rmcp tool results.
- `schema`: JSON Schema (`schemars`) and OpenAPI (`utoipa`) schemas for
  `Envelope<T>`.
- `test-util`: std-only `RecordingCanonicalLog` and `RejectingCanonicalLog`
  receivers for downstream tests; never activates `server`.

## MSRV

Rust 1.98.1.

## License

MIT

## Typed operation registration

Bind operation names in constants so an invalid literal fails to compile.

```
use sc_command::{OpName, op_path};

const WIDGET_CREATE: OpName = match OpName::new("widget.create") {
    Some(name) => name,
    None => panic!("invalid op name"),
};

assert_eq!(op_path(WIDGET_CREATE.as_str()).as_deref(), Some("/ops/widget.create"));
```

```compile_fail,E0080
use sc_command::OpName;

const INVALID: OpName = match OpName::new("widget/create") {
    Some(name) => name,
    None => panic!("invalid op name"),
};
let _ = INVALID;
```

With the `server` feature, add an operation once to register it on HTTP and MCP.
The result gives you an `OpenApiRouter` and a `ToolRouter` you can extend directly.

```
# #[cfg(feature = "server")]
# fn register() -> Result<(), sc_command::OpError> {
use sc_command::{OpName, Ops, Surfaces};

const WIDGET_CREATE: OpName = match OpName::new("widget.create") {
    Some(name) => name,
    None => panic!("invalid op name"),
};
let mut ops = Ops::<()>::new();
#[derive(serde::Deserialize, serde::Serialize, schemars::JsonSchema, utoipa::ToSchema)]
struct Widget {
    name: String,
}
ops.add::<Widget, Widget, _, _>(WIDGET_CREATE, Surfaces::ALL, |widget| async { Ok(widget) });
let routes = ops.build()?;
assert!(routes.http.get_openapi().paths.paths.contains_key("/ops/widget.create"));
# Ok(())
# }
# #[cfg(feature = "server")]
# register().unwrap();
```

## MCP App views

With `server`, bind a view URI at compile time and use the rmcp helpers:

```rust
# #[cfg(feature = "server")]
# {
use sc_command::mcp_app::{ViewUri, resource};
const VIEW: ViewUri = match ViewUri::new("ui://weather/view.html") { Some(v) => v, None => panic!("invalid view URI") };
let resource = resource(&VIEW, "weather");
# }
```

An invalid literal is rejected when bound in a constant:

```compile_fail
use sc_command::mcp_app::ViewUri;
const VIEW: ViewUri = match ViewUri::new("https://x") { Some(v) => v, None => panic!("invalid view URI") };
```
