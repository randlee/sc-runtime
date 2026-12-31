# sc-invoke errors

- `INVOKE.INVALID_SPEC` — Check the job parameters.
- `INVOKE.UNKNOWN_KIND` — No invoker handles this job kind.
- `INVOKE.DUPLICATE_KIND` — Another invoker already handles this kind.
- `INVOKE.SPAWN_FAILED` — The process could not start.
- `INVOKE.EXITED` — The process returned a failure status.
- `INVOKE.KILLED` — The process was terminated.
- `INVOKE.BAD_OUTPUT` — The result did not match the expected format.
- `INVOKE.PANICKED` — The invoker caught a panic.
- `INVOKE.TIMED_OUT` — The job exceeded its time limit.
- `INVOKE.CANCELLED` — The job was cancelled.
- `INVOKE.DUPLICATE_ENV_SOURCE` — The environment source name is reserved or already registered.
- `INVOKE.UNKNOWN_ENV_SOURCE` — The selected environment source is not registered.
- `INVOKE.ENV_SOURCE_FAILED` — The selected environment source failed.
