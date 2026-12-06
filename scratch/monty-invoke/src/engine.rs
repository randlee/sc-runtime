use crate::{MontyInvoker, compiled, error, value};
use monty::{FunctionCall, RunProgress};
use monty_types::{
    ExcType, MontyException, MontyObject, OsFunctionCall, PrintWriter, ResourceTracker,
};
use sc_invoke::{Env, ErrorKind, InvokeError, Job, Output};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

impl MontyInvoker {
    pub(crate) fn execute(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
    ) -> Result<Output, InvokeError> {
        match catch_unwind(AssertUnwindSafe(|| self.run(job, input, env, cancel))) {
            Ok(result) => result,
            Err(payload) => {
                let message = payload
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("Monty or host panicked");
                Err(error(ErrorKind::Panicked, message))
            }
        }
    }
    fn run(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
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
        let deadline = Instant::now() + job.timeout;
        checkpoint(cancel, deadline)?;
        let program = compiled(self.source(&job.spec)?)?;
        checkpoint(cancel, deadline)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let mut limits = self.limits.clone();
        limits.max_feed_duration = Some(
            limits
                .max_feed_duration
                .map_or(remaining, |old| old.min(remaining)),
        );
        let progress = program
            .start(
                vec![value::into_monty(input)],
                ResourceTracker::new(limits),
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
                RunProgress::FunctionCall(call) => {
                    let reply = self.host(&call)?;
                    checkpoint(cancel, deadline)?;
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
    fn host(&self, call: &FunctionCall) -> Result<Value, InvokeError> {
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
        handler(value::into_json(
            call.args.arg(0).expect("checked argument"),
        )?)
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
    let Value::Array(values) = value::into_json(result.as_ref())? else {
        return Err(error(
            ErrorKind::BadOutput { line: 1 },
            "Monty result must be a list of objects",
        ));
    };
    for (index, value) in values.iter().enumerate() {
        if !value.is_object() {
            return Err(error(
                ErrorKind::BadOutput { line: index + 1 },
                "Monty output entry must be an object",
            ));
        }
    }
    Ok(values)
}
#[cfg(test)]
mod tests {
    use super::*;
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
