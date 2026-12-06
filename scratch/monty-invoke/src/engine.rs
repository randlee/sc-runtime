use crate::{HostCtx, State, error, source, value};
use monty::{FunctionCall, RunProgress};
use monty_types::{
    ExcType, MontyException, MontyObject, OsFunctionCall, PrintWriter, ResourceTracker,
};
use sc_invoke::{Env, ErrorKind, InvokeError, Job, Output};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

impl State {
    pub(crate) fn execute_at(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
        started: Instant,
    ) -> Result<Output, InvokeError> {
        protected(|| self.run(job, input, env, cancel, started))
    }
    fn run(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
        started: Instant,
    ) -> Result<Output, InvokeError> {
        if job.kind.as_str() != "monty" {
            return Err(error(ErrorKind::UnknownKind, job.kind.as_str()));
        }
        if job.timeout < Duration::from_millis(1) || job.timeout > Duration::from_secs(86_400) {
            return Err(error(
                ErrorKind::InvalidSpec,
                "timeout must be 1 ms through 24 hours",
            ));
        }
        let deadline = started + job.timeout;
        checkpoint(cancel, deadline)?;
        let program = self.compiled(source(&job.spec)?)?;
        checkpoint(cancel, deadline)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let mut limits = self.limits.clone();
        limits.max_feed_duration = Some(job.timeout);
        let mut tracker = ResourceTracker::new(limits);
        tracker.set_max_feed_duration(remaining);
        let progress = program
            .start(
                vec![value::into_monty(input)],
                tracker,
                PrintWriter::Disabled,
            )
            .map_err(exception)?;
        self.drive(progress, env, cancel, deadline)
    }
    fn drive(
        &self,
        mut progress: RunProgress,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Output, InvokeError> {
        let mut suspensions = 0;
        loop {
            checkpoint(cancel, deadline)?;
            if let RunProgress::Complete(result) = progress {
                return output(result);
            }
            suspensions += 1;
            if suspensions > self.limits.max_suspensions {
                return Err(error(
                    ErrorKind::Panicked,
                    "Monty suspension limit exceeded",
                ));
            }
            progress = match progress {
                RunProgress::FunctionCall(mut call) => {
                    let ctx = HostCtx {
                        env,
                        deadline,
                        cancel,
                    };
                    let reply = self.host(&call, &ctx)?;
                    checkpoint(cancel, deadline)?;
                    call.tracker_mut()
                        .set_max_feed_duration(deadline.saturating_duration_since(Instant::now()));
                    call.resume(value::into_monty(&reply), PrintWriter::Disabled)
                        .map_err(exception)?
                }
                RunProgress::NameLookup(lookup) if self.hosts.contains_key(&lookup.name) => {
                    let function = MontyObject::function(lookup.name.clone(), None);
                    lookup
                        .resume(function, PrintWriter::Disabled)
                        .map_err(exception)?
                }
                RunProgress::NameLookup(lookup) => {
                    return Err(error(
                        ErrorKind::InvalidSpec,
                        format!("unregistered function or name: {}", lookup.name),
                    ));
                }
                RunProgress::OsCall(call) => {
                    let reply = environment(&call.function_call, env)?;
                    call.resume(reply, PrintWriter::Disabled)
                        .map_err(exception)?
                }
                RunProgress::ResolveFutures(_) => {
                    return Err(error(
                        ErrorKind::InvalidSpec,
                        "unregistered asynchronous operation",
                    ));
                }
                RunProgress::Complete(_) => unreachable!(),
            };
        }
    }
    fn host(&self, call: &FunctionCall, ctx: &HostCtx<'_>) -> Result<Value, InvokeError> {
        let handler = self.hosts.get(&call.function_name).ok_or_else(|| {
            error(
                ErrorKind::InvalidSpec,
                format!("unregistered function: {}", call.function_name),
            )
        })?;
        if call.args.kwargs().len() != 0 || call.args.args().len() != 1 {
            return Err(error(
                ErrorKind::InvalidSpec,
                "host functions take one positional JSON value",
            ));
        }
        handler(
            ctx,
            value::into_json(call.args.arg(0).expect("checked argument"))?,
        )
    }
}
fn checkpoint(cancel: &CancellationToken, deadline: Instant) -> Result<(), InvokeError> {
    if cancel.is_cancelled() {
        Err(error(ErrorKind::Cancelled, "Monty invocation cancelled"))
    } else if Instant::now() >= deadline {
        Err(error(ErrorKind::TimedOut, "Monty invocation timed out"))
    } else {
        Ok(())
    }
}
fn exception(exception: MontyException) -> InvokeError {
    let kind = if exception.exc_type() == ExcType::TimeoutError {
        ErrorKind::TimedOut
    } else {
        ErrorKind::Panicked
    };
    error(kind, exception.to_string())
}
fn environment(call: &OsFunctionCall, env: &Env) -> Result<MontyObject, InvokeError> {
    match call {
        OsFunctionCall::Getenv(args) => Ok(env.get(&args.key).map_or_else(
            || args.default.clone(),
            |value| MontyObject::string(value.clone()),
        )),
        OsFunctionCall::GetEnviron => Ok(MontyObject::dict(env.iter().map(|(name, value)| {
            (
                MontyObject::string(name.clone()),
                MontyObject::string(value.clone()),
            )
        }))),
        _ => Err(error(
            ErrorKind::InvalidSpec,
            "Monty OS operations are denied",
        )),
    }
}
fn output(result: MontyObject) -> Result<Output, InvokeError> {
    let invalid = |item, message| error(ErrorKind::BadOutput { item }, message);
    let reference = result.as_ref();
    if reference.type_name() != "list" {
        return Err(invalid(0, "Monty result must be a list of objects"));
    }
    let mut values = Vec::new();
    for (index, item) in reference
        .items()
        .expect("list items")
        .into_iter()
        .enumerate()
    {
        if item.type_name() != "dict" {
            return Err(invalid(index + 1, "Monty output entry must be an object"));
        }
        values.push(value::into_json(item)?);
    }
    let bytes = serde_json::to_vec(&values).map_err(|_| invalid(0, "Monty output is not JSON"))?;
    if bytes.len() > sc_invoke::MAX_OUTPUT_BYTES {
        return Err(invalid(0, "Monty output exceeds MAX_OUTPUT_BYTES"));
    }
    Ok(values)
}
fn protected(f: impl FnOnce() -> Result<Output, InvokeError>) -> Result<Output, InvokeError> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(result) => result,
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("Monty runtime panicked");
            Err(error(
                ErrorKind::Panicked,
                format!("runtime panic: {message}"),
            ))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_panic_boundary_has_required_prefix() {
        let error = protected(|| panic!("private runtime boundary probe")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Panicked);
        assert_eq!(
            error.message,
            "runtime panic: private runtime boundary probe"
        );
    }
    #[test]
    fn timeout_and_cancel_checkpoints_are_controlled_inputs() {
        let token = CancellationToken::new();
        assert_eq!(
            checkpoint(&token, Instant::now() - Duration::from_secs(1))
                .unwrap_err()
                .kind,
            ErrorKind::TimedOut
        );
        token.cancel();
        assert_eq!(
            checkpoint(&token, Instant::now() + Duration::from_secs(60))
                .unwrap_err()
                .kind,
            ErrorKind::Cancelled
        );
    }
}
