# sc-storage errors

- `STO.CONSTRAINT` — A row violates a constraint.
- `STO.TIMEOUT` — The storage wait timed out.
- `STO.CLOSED` — Reopen the store.
- `STO.UNAVAILABLE` — The storage service is unavailable.
- `STO.CONFLICT` — A concurrent write conflicted with this operation.
- `STO.SCHEMA_MISMATCH` — Check the database schema against the row definition.
- `STO.INVALID` — Correct the input or row description.
- `STO.OTHER` — Inspect the underlying cause.

Only a timeout or write conflict passes `StorageError::retryable()`.
