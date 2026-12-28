# sc-cron errors

| Code | Class | Guidance |
|---|---|---|
| `CRON.INVALID_CRON` | `ARGUMENT` (sc-error standard) | Correct the schedule expression. |
| `CRON.NOT_FOUND` | `SCHEDULE_MISSING` | No schedule has the requested ID. |
| `CRON.LIMIT_REACHED` | `CONFLICT` | Remove a schedule before adding another. |

Storage and job failures keep their [storage](sc-storage.md) or [invocation](sc-invoke.md) codes.
