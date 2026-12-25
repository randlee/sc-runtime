use crate::{AsyncHostFn, Host, HostCtx, State, error, source, value};
use monty::{FunctionCall, RunProgress};
use monty_types::{
    ExcType, MontyException, MontyObject, OsFunctionCall, PrintWriter, ResourceLimits,
    ResourceTracker,
};
use sc_invoke::{Env, ErrorKind, InvokeError, Job, Output};
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn tracker_limits(d: Duration, mut l: ResourceLimits) -> ResourceLimits {
    l.max_feed_duration = Some(l.max_feed_duration.map_or(d, |c| c.min(d)));
    l
}

pub(super) fn deadline_at(started: Instant, timeout: Duration) -> Result<Instant, InvokeError> {
    validate_timeout(timeout)?;
    Ok(started + timeout)
}

fn validate_timeout(timeout: Duration) -> Result<(), InvokeError> {
    if timeout < Duration::from_millis(1) || timeout > Duration::from_secs(86_400) {
        return Err(error(
            ErrorKind::InvalidSpec,
            "timeout must be 1 ms through 24 hours",
        ));
    }
    Ok(())
}

/// Outcome of running the script on the blocking worker.
pub(crate) enum Step {
    Done(Output),
    /// The script called an async host function; the caller awaits it off the
    /// worker and then calls [`State::finish`].
    Await(Box<Pending>),
}
/// A suspended script (`Send` but not `Sync`) plus the host call to await.
pub(crate) struct Pending {
    pub(crate) suspended: Suspended,
    pub(crate) host: HostCall,
}
pub(crate) struct Suspended {
    call: FunctionCall,
    suspensions: usize,
}
pub(crate) struct HostCall {
    handler: AsyncHostFn,
    arg: Value,
}
impl HostCall {
    /// Awaits the host function; cancel and deadline abandon the future.
    pub(crate) async fn wait(
        &self,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Value, InvokeError> {
        let ctx = HostCtx {
            env,
            deadline,
            cancel,
        };
        let guarded = async {
            let mut future = protected(|| Ok((self.handler)(&ctx, self.arg.clone())))?;
            std::future::poll_fn(|cx| match protected(|| Ok(future.as_mut().poll(cx))) {
                Ok(poll) => poll,
                Err(failure) => std::task::Poll::Ready(Err(failure)),
            })
            .await
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(error(ErrorKind::Cancelled, "Monty invocation cancelled")),
            reply = tokio::time::timeout_at(tokio::time::Instant::from_std(ctx.deadline), guarded) => {
                reply.map_err(|_| error(ErrorKind::TimedOut, "Monty invocation timed out"))?
            },
        }
    }
}

impl State {
    /// Synchronous entry point; async host functions need `Invoker::invoke`.
    #[cfg(test)]
    pub(crate) fn execute_at(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Output, InvokeError> {
        match self.begin(job, input, env, cancel, deadline)? {
            Step::Done(output) => Ok(output),
            Step::Await(_) => Err(error(
                ErrorKind::InvalidSpec,
                "asynchronous host functions require Invoker::invoke",
            )),
        }
    }
    pub(crate) fn begin(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Step, InvokeError> {
        protected(|| self.run(job, input, env, cancel, deadline))
    }
    /// Resumes a script suspended at an async host call and runs it to the
    /// next async host call or completion.
    pub(crate) fn finish(
        &self,
        pending: Suspended,
        reply: &Value,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Step, InvokeError> {
        protected(|| {
            let progress = self.resume_call(pending.call, reply, cancel, deadline)?;
            self.drive(progress, pending.suspensions, env, cancel, deadline)
        })
    }
    fn run(
        &self,
        job: &Job,
        input: &Value,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Step, InvokeError> {
        checkpoint(cancel, Instant::now(), deadline)?;
        let program = self.compiled(source(&job.spec)?)?;
        checkpoint(cancel, Instant::now(), deadline)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        let tracker = ResourceTracker::new(tracker_limits(remaining, self.limits.clone()));
        let progress = self.step(deadline, || {
            program.start(
                self.hosts
                    .keys()
                    .map(|name| MontyObject::function(name.clone(), None))
                    .chain([value::into_monty(input)])
                    .collect(),
                tracker,
                PrintWriter::Disabled,
            )
        })?;
        self.drive(progress, 0, env, cancel, deadline)
    }
    fn resume_call(
        &self,
        mut call: FunctionCall,
        reply: &Value,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<RunProgress, InvokeError> {
        checkpoint(cancel, Instant::now(), deadline)?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        call.tracker_mut()
            .tighten_limits(&tracker_limits(remaining, self.limits.clone()));
        self.step(deadline, || {
            call.resume(value::into_monty(reply), PrintWriter::Disabled)
        })
    }
    fn drive(
        &self,
        mut progress: RunProgress,
        mut suspensions: usize,
        env: &Env,
        cancel: &CancellationToken,
        deadline: Instant,
    ) -> Result<Step, InvokeError> {
        loop {
            checkpoint(cancel, Instant::now(), deadline)?;
            suspensions += usize::from(!matches!(progress, RunProgress::Complete(_)));
            if suspensions > self.limits.max_suspensions {
                return Err(error(
                    ErrorKind::Panicked,
                    "Monty suspension limit exceeded",
                ));
            }
            progress = match progress {
                RunProgress::FunctionCall(call) => {
                    let (host, arg) = self.host(&call)?;
                    match host {
                        Host::Sync(handler) => {
                            let ctx = HostCtx {
                                env,
                                deadline,
                                cancel,
                            };
                            let reply = handler(&ctx, arg)?;
                            self.resume_call(call, &reply, cancel, deadline)?
                        }
                        Host::Async(handler) => {
                            return Ok(Step::Await(Box::new(Pending {
                                host: HostCall {
                                    handler: handler.clone(),
                                    arg,
                                },
                                suspended: Suspended { call, suspensions },
                            })));
                        }
                    }
                }
                RunProgress::NameLookup(lookup) => {
                    return Err(error(
                        ErrorKind::InvalidSpec,
                        format!("unregistered function or name: {}", lookup.name),
                    ));
                }
                RunProgress::OsCall(call) => {
                    let reply = environment(&call.function_call, env)?;
                    self.step(deadline, || call.resume(reply, PrintWriter::Disabled))?
                }
                RunProgress::ResolveFutures(_) => {
                    return Err(error(
                        ErrorKind::InvalidSpec,
                        "unregistered asynchronous operation",
                    ));
                }
                RunProgress::Complete(result) => return output(result).map(Step::Done),
            };
        }
    }
    fn step(
        &self,
        deadline: Instant,
        run: impl FnOnce() -> Result<RunProgress, MontyException>,
    ) -> Result<RunProgress, InvokeError> {
        let deadline = self.limits.max_turn_duration.map_or(deadline, |limit| {
            deadline.min(Instant::now().checked_add(limit).unwrap_or(deadline))
        });
        run().map_err(|error| exception(error, Instant::now(), deadline))
    }
    fn host(&self, call: &FunctionCall) -> Result<(&Host, Value), InvokeError> {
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
        let arg = value::into_json(call.args.arg(0).expect("checked argument"))?;
        Ok((handler, arg))
    }
}
fn checkpoint(
    cancel: &CancellationToken,
    now: Instant,
    deadline: Instant,
) -> Result<(), InvokeError> {
    if cancel.is_cancelled() {
        Err(error(ErrorKind::Cancelled, "Monty invocation cancelled"))
    } else if now >= deadline {
        Err(error(ErrorKind::TimedOut, "Monty invocation timed out"))
    } else {
        Ok(())
    }
}
fn exception(exception: MontyException, now: Instant, deadline: Instant) -> InvokeError {
    let kind = if exception.exc_type() == ExcType::TimeoutError && now >= deadline {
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
fn protected<T>(f: impl FnOnce() -> Result<T, InvokeError>) -> Result<T, InvokeError> {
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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    struct DropFlag(Arc<AtomicBool>);
    impl Drop for DropFlag {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn pending_host_future_is_dropped_at_deadline() {
        let dropped = Arc::new(AtomicBool::new(false));
        let flag = dropped.clone();
        let call = HostCall {
            handler: Arc::new(move |_, _| {
                let guard = DropFlag(flag.clone());
                Box::pin(async move {
                    let _guard = guard;
                    std::future::pending().await
                })
            }),
            arg: Value::Null,
        };
        let deadline = (tokio::time::Instant::now() + Duration::from_millis(50)).into_std();
        let failure = call
            .wait(&Env::new(), &CancellationToken::new(), deadline)
            .await
            .unwrap_err();
        assert_eq!(failure.kind, ErrorKind::TimedOut);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn pending_host_future_is_dropped_on_cancellation() {
        let dropped = Arc::new(AtomicBool::new(false));
        let flag = dropped.clone();
        let call = HostCall {
            handler: Arc::new(move |ctx, _| {
                let guard = DropFlag(flag.clone());
                Box::pin(async move {
                    let _guard = guard;
                    ctx.cancel.cancel();
                    std::future::pending().await
                })
            }),
            arg: Value::Null,
        };
        let failure = call
            .wait(
                &Env::new(),
                &CancellationToken::new(),
                Instant::now() + Duration::from_secs(60),
            )
            .await
            .unwrap_err();
        assert_eq!(failure.kind, ErrorKind::Cancelled);
        assert!(dropped.load(Ordering::SeqCst));
    }
    #[test]
    fn tracker_limits_apply_the_job_deadline_and_keep_the_stricter_bound() {
        let job_deadline = Duration::from_secs(5);
        assert_eq!(
            tracker_limits(job_deadline, ResourceLimits::default()).max_feed_duration,
            Some(job_deadline)
        );
        let configured = Duration::from_secs(2);
        assert_eq!(
            tracker_limits(
                job_deadline,
                ResourceLimits::default().max_feed_duration(configured)
            )
            .max_feed_duration,
            Some(configured)
        );
    }
    #[test]
    fn timeout_classification_uses_controlled_deadline_boundaries() {
        let before = Instant::now();
        let deadline = before + Duration::from_nanos(1);
        for (now, expected) in [
            (before, ErrorKind::Panicked),
            (deadline, ErrorKind::TimedOut),
            (deadline + Duration::from_nanos(1), ErrorKind::TimedOut),
        ] {
            let raised = MontyException::new(ExcType::TimeoutError, Some("script failure".into()));
            let original = raised.to_string();
            let error = exception(raised, now, deadline);
            assert_eq!(error.kind, expected);
            assert_eq!(error.message, original);
        }
        let raised = MontyException::new(ExcType::ValueError, Some("script failure".into()));
        assert_eq!(
            exception(raised, deadline, deadline).kind,
            ErrorKind::Panicked
        );
    }
    #[test]
    fn runtime_panic_boundary_has_required_prefix() {
        let error = protected::<Output>(|| panic!("private runtime boundary probe")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Panicked);
        assert_eq!(
            error.message,
            "runtime panic: private runtime boundary probe"
        );
    }
    #[test]
    fn timeout_and_cancel_checkpoints_are_controlled_inputs() {
        let token = CancellationToken::new();
        let now = Instant::now();
        let later = now + Duration::from_millis(1);
        checkpoint(&token, now, later).unwrap();
        for observed in [now, later] {
            assert_eq!(
                checkpoint(&token, observed, now).unwrap_err().kind,
                ErrorKind::TimedOut
            );
        }
        token.cancel();
        for deadline in [now, later] {
            assert_eq!(
                checkpoint(&token, now, deadline).unwrap_err().kind,
                ErrorKind::Cancelled
            );
        }
    }
}
