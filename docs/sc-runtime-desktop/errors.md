# Desktop error codes

Desktop APIs return `sc_error::Error`. Use `sc_runtime_desktop::codes::DesktopError::of(&error)` or the
constants in `sc_runtime_desktop::codes` to identify desktop-owned failures.
Transport and host errors retain their original codes.

| Code | Class | Meaning |
|---|---|---|
| `DESKTOP.HOST_FAILED` | `UNAVAILABLE` | The host panicked, stopped before binding, or missed its shutdown deadline. |
| `DESKTOP.OUTCOME_UNKNOWN` | `UNAVAILABLE` | A request timed out and may have completed; verify its outcome before retrying. |
