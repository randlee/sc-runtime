# Runtime errors

Fallible runtime APIs return `sc_error::Error`. Use `RuntimeError::of(&error)`
for the generated value view and `std::error::Error::source` for the underlying
store, transport, I/O, or task error. Store failures keep the caller's complete
shared error as the source of `RUNTIME.STORES_FAILED`.

| Code | Class | Meaning |
|---|---|---|
| `RUNTIME.LOCK_HELD` | CONFLICT | Another process holds the instance lock. |
| `RUNTIME.STORES_FAILED` | INTERNAL | The application stores closure failed. |
| `RUNTIME.INSTANCE_FAILED` | UNAVAILABLE | The instance directory or lock could not be prepared. |
| `RUNTIME.ENDPOINT_FAILED` | INVALID_INPUT | The transport endpoint could not be resolved. |
| `RUNTIME.BIND_FAILED` | UNAVAILABLE | The transport listener could not bind. |
| `RUNTIME.SERVE_FAILED` | INTERNAL | Signal registration, serving, or fixture task joining failed. |
| `RUNTIME.ROUTE_CONFLICT` | CONFLICT | A project route overlaps a reserved runtime route. |
| `RUNTIME.UI_DIR_RELATIVE` | INVALID_INPUT | The configured UI directory is relative. |
| `RUNTIME.HOST_ENTRY_INVALID` | INVALID_INPUT | A configured allowed Host authority is invalid. |
| `RUNTIME.HOST_REJECTED` | INVALID_INPUT | The request Host is not allowed. |
| `RUNTIME.REQUEST_TIMEOUT` | UNAVAILABLE | The handler exceeded its request deadline. |
| `RUNTIME.DRAIN_TIMEOUT` | UNAVAILABLE | Shutdown stopped waiting for an in-flight handler. |

The three HTTP failures are rendered as sc-error/1 envelopes by `sc-command`;
Host rejection uses status 400 and either deadline uses status 503.
