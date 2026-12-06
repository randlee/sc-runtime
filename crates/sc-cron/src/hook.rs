//! Hook targets: a Rust [`Job`], or a Python module run as a child process.
//!
//! A schedule's worker runs the row's [`HookTarget`]. The Rust target is the
//! worker's [`Job`]. The Python target is `python3 <module> cron.tick` or
//! `python3 <module> cron.stop`, started from a fresh temporary working
//! directory once for each hook event:
//!
//! - `cron.stop` before every run, asking whether to go on, and
//! - `cron.tick` for the run itself, if the answer was to continue.
//!
//! Each event gets one JSON object on stdin:
//!
//! ```json
//! {"protocol": "sc-cron.hook.v1", "event": "cron.tick", "schedule": "name",
//!  "payload": {}, "deadline": "2026-10-25T00:00:30.000000Z"}
//! ```
//!
//! `deadline` is the run's deadline as a UTC instant. A `cron.stop` hook
//! answers on stdout with one JSON object,
//! `{"action": "continue" | "disable" | "delete", "reason": "..."}`; `reason`
//! is required for `disable` and `delete`. Anything it prints besides that
//! object belongs on stderr. A `cron.tick` hook succeeds by exiting 0.
//!
//! # Bounds
//!
//! Every hook is killed, with everything it started, at the schedule's
//! timeout capped by the time left before the run's deadline
//! (REQ-CRON-0013); see [`kill_budget`]. Its stdout and stderr are each kept up
//! to [`MAX_HOOK_OUTPUT_BYTES`] and the rest is discarded.

use crate::constants::CODE_HOST_REPLY;
use crate::constants::HOOK_PROTOCOL;
use crate::constants::MAX_HOOK_OUTPUT_BYTES;
use crate::constants::STDERR_IN_MESSAGE;
use crate::constants::STOP_REPLY_RECOVERY;

use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::clock::wall_after;
use crate::process::{Capped, ChildEnv, ChildSpec, TempCwd, supervise_with_correlation};
use crate::{Clock, CronError, Job, RunOutcome, RunTimeout, ScheduleName, StopDecision, Timestamp};

/// The start of `stderr` copied into a stored failure message.
///
/// At most [`STDERR_IN_MESSAGE`] bytes, on a char boundary, after trim.
/// A compose child's stderr uses this same slice.
#[must_use]
pub(crate) fn stderr_in_message(stderr: &str) -> &str {
    let trimmed = stderr.trim();
    let cut = trimmed.floor_char_boundary(STDERR_IN_MESSAGE);
    trimmed.get(..cut).unwrap_or_default()
}

/// The target a launch actually runs: the worker's job, or a built Python hook.
#[derive(Clone)]
pub(crate) enum ResolvedTarget {
    /// The worker's [`Job`].
    Rust(Arc<dyn Job>),
    /// A Python file, run as a child process.
    Python(PythonHook),
}

/// The event a hook is asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookEvent {
    /// The run itself: `cron.tick`.
    Tick,
    /// The stop check before a run: `cron.stop`.
    Stop,
}

impl HookEvent {
    #[cfg(feature = "monty")]
    pub(crate) const fn function_name(self) -> &'static str {
        match self {
            Self::Tick => crate::constants::TICK_FN,
            Self::Stop => crate::constants::STOP_FN,
        }
    }

    /// Returns the event name sent to the hook.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tick => "cron.tick",
            Self::Stop => "cron.stop",
        }
    }
}

/// A Python file run as `python3 <module> cron.tick` or `cron.stop`.
///
/// # Examples
///
/// ```
/// use sc_cron::PythonHook;
///
/// let hook = PythonHook::new("hooks/cron_hook.py")?;
/// assert!(hook.module().ends_with("hooks/cron_hook.py"));
/// assert!(PythonHook::new("-c").is_err());
/// # Ok::<(), sc_cron::CronError>(())
/// ```
#[derive(Clone)]
pub struct PythonHook {
    logger: sc_command::observability::SharedCanonicalLog,
    correlation: crate::RunCorrelation,
    program: PathBuf,
    module: PathBuf,
    env: ChildEnv,
}

impl std::fmt::Debug for PythonHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PythonHook")
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}
impl PartialEq for PythonHook {
    fn eq(&self, other: &Self) -> bool {
        self.program == other.program && self.module == other.module && self.env == other.env
    }
}
impl Eq for PythonHook {}

impl PythonHook {
    /// Validates `module` and makes a relative path absolute.
    ///
    /// The hook runs in a temporary directory, so a relative path is resolved
    /// against the process's current directory once, here.
    ///
    /// # Errors
    ///
    /// [`CronError::InvalidSpec`] if `module` breaks [`crate::HookTarget::python`]'s
    /// rules, or the working directory cannot be read for a relative path.
    pub fn new(module: impl AsRef<Path>) -> Result<Self, CronError> {
        Self::new_with_logger(module, crate::noop_logger())
    }

    /// Validates a Python hook using a shared best-effort canonical logger.
    ///
    /// # Errors
    /// Returns the same validation errors as `new`.
    pub fn new_with_logger(
        module: impl AsRef<Path>,
        logger: sc_command::observability::SharedCanonicalLog,
    ) -> Result<Self, CronError> {
        let crate::HookTarget::Python { module } = crate::HookTarget::python(module)? else {
            return Err(CronError::InvalidSpec("module path is empty".to_owned()));
        };
        let module = if module.is_absolute() {
            module
        } else {
            let cwd = std::env::current_dir().map_err(|error| {
                CronError::InvalidSpec(format!(
                    "module {} is relative and the working directory is unavailable: {error}",
                    module.display()
                ))
            })?;
            cwd.join(module)
        };
        let python = if cfg!(windows) { "python" } else { "python3" };
        Ok(Self {
            program: crate::process::resolve_program(Path::new(python))
                .unwrap_or_else(|_| PathBuf::from(python)),
            logger,
            correlation: None,
            module,
            env: ChildEnv::Only {
                keep: vec![],
                set: vec![],
            },
        })
    }

    pub(crate) fn with_correlation(mut self, correlation: crate::RunCorrelation) -> Self {
        self.correlation = correlation;
        self
    }

    /// Runs `program` instead of `python3`.
    ///
    /// The schedule hook uses `python3`. Tests pass a missing path here to
    /// show a start failure.
    #[must_use]
    pub fn with_program(mut self, program: impl Into<PathBuf>) -> Self {
        let program = program.into();
        self.program = crate::process::resolve_program(&program).unwrap_or(program);
        self
    }

    /// The same hook, started with `env` (REQ-CRON-0018).
    ///
    /// The default is empty [`ChildEnv::Only`]. A trusted direct caller may
    /// explicitly choose [`ChildEnv::Inherit`].
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_cron::PythonHook;
    /// use sc_cron::process::ChildEnv;
    ///
    /// let hook = PythonHook::new("pkg/hook.py")?
    ///     .with_env(ChildEnv::Only { keep: vec!["PATH".into()], set: vec![] });
    /// assert!(matches!(hook.env(), ChildEnv::Only { .. }));
    /// # Ok::<(), sc_cron::CronError>(())
    /// ```
    #[must_use]
    pub fn with_env(mut self, env: ChildEnv) -> Self {
        self.env = env;
        self
    }

    /// Returns the environment the hook starts with.
    #[must_use]
    pub fn env(&self) -> &ChildEnv {
        &self.env
    }

    /// Returns the absolute module path passed to `python3`.
    #[must_use]
    pub fn module(&self) -> &Path {
        &self.module
    }

    /// Runs the hook once for `call` and returns what it did.
    ///
    /// The hook is killed after the smaller of the timeout and time left, measured on `clock`'s
    /// monotonic timeline, and the budget is waited out through that clock. A
    /// run whose deadline has already passed starts nothing and reports
    /// [`HookStatus::TimedOut`].
    ///
    /// # Errors
    ///
    /// [`CronError::InvalidSpec`] if the temporary directory cannot be made or
    /// the interpreter cannot be started. A hook that starts and fails is
    /// not an error here: it is the [`HookOutput`].
    pub async fn invoke<C: Clock + ?Sized>(
        &self,
        clock: &C,
        call: &HookCall<'_>,
    ) -> Result<HookOutput, CronError> {
        let now = clock.monotonic_now();
        let budget = kill_budget(call.timeout.get(), call.deadline, now);
        if budget.is_zero() {
            return Ok(HookOutput::timed_out());
        }
        let left = call.deadline.saturating_duration_since(now);
        let deadline = Timestamp::from_datetime(wall_after(clock.now(), left));
        self.run(call, deadline, clock.sleep_until_monotonic(now + budget))
            .await
    }

    /// Runs the hook, killing it when `expiry` completes.
    pub(crate) async fn run(
        &self,
        call: &HookCall<'_>,
        deadline: Timestamp,
        expiry: impl Future<Output = ()>,
    ) -> Result<HookOutput, CronError> {
        let input = request(call, deadline).to_string();
        let cwd = TempCwd::new()
            .map_err(|error| CronError::HookFailed(format!("no temporary directory: {error}")))?;
        let spec = ChildSpec {
            program: &self.program,
            args: vec![self.module.clone().into(), call.event.as_str().into()],
            cwd: cwd.path(),
            input: input.as_bytes(),
            env: self.env.clone(),
        };
        let captured = supervise_with_correlation(
            &spec,
            MAX_HOOK_OUTPUT_BYTES,
            expiry,
            Arc::clone(&self.logger),
            self.correlation.clone(),
            false,
        )
        .await
        .map(|(captured, _)| captured)
        .map_err(|error| {
            CronError::HookFailed(format!(
                "{} {} {}: {error}",
                self.program.display(),
                self.module.display(),
                call.event.as_str()
            ))
        })?;
        let text = |capped: Capped| {
            (
                String::from_utf8_lossy(&capped.bytes).into_owned(),
                capped.truncated,
            )
        };
        let ((stdout, stdout_truncated), (stderr, stderr_truncated)) =
            (text(captured.stdout), text(captured.stderr));
        Ok(HookOutput {
            status: captured
                .status
                .map_or(HookStatus::TimedOut, HookStatus::Exited),
            stdout,
            stderr,
            stdout_truncated,
            stderr_truncated,
        })
    }
}

/// One hook invocation: the event, the schedule it is for and its bounds.
#[derive(Clone, Copy, Debug)]
pub struct HookCall<'a> {
    /// The event being asked about.
    pub event: HookEvent,
    /// The schedule the hook runs for.
    pub schedule: &'a ScheduleName,
    /// The schedule's payload, sent as is.
    pub payload: &'a Value,
    /// The schedule's timeout.
    pub timeout: RunTimeout,
    /// The run's deadline, on the clock's monotonic timeline.
    pub deadline: Instant,
}

/// What a hook did.
#[derive(Clone, PartialEq, Eq)]
pub struct HookOutput {
    /// How it ended.
    pub status: HookStatus,
    /// Its stdout, up to [`MAX_HOOK_OUTPUT_BYTES`] (invalid UTF-8 replaced).
    pub stdout: String,
    /// Its stderr, up to [`MAX_HOOK_OUTPUT_BYTES`] (invalid UTF-8 replaced).
    pub stderr: String,
    /// Whether stdout had more than was kept.
    pub stdout_truncated: bool,
    /// Whether stderr had more than was kept.
    pub stderr_truncated: bool,
}

impl std::fmt::Debug for HookOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HookOutput")
            .field("status", &self.status)
            .field("stdout_bytes", &self.stdout.len())
            .field("stderr_bytes", &self.stderr.len())
            .field("stdout_truncated", &self.stdout_truncated)
            .field("stderr_truncated", &self.stderr_truncated)
            .finish()
    }
}

impl HookOutput {
    fn timed_out() -> Self {
        Self {
            status: HookStatus::TimedOut,
            stdout: String::new(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }

    /// What this output of a `cron.stop` hook decides (REQ-CRON-0005, REQ-CRON-0018).
    ///
    /// `Ok` with the decision when the hook exited 0 and printed one of the
    /// three actions; otherwise `Err` with the outcome to record for a run
    /// that is skipped: [`RunOutcome::TimedOut`] for a hook killed at its
    /// timeout, [`RunOutcome::Failed`] for a non-zero exit, or
    /// [`RunOutcome::Failed`] for a reply that is not one of the actions.
    /// That parse failure is `stop check: HOST_REPLY:` then the parse error
    /// and the recovery sentence. A caller that runs a [`PythonHook`] inside
    /// its own [`Job`] applies the protocol's rules with this, without copying
    /// them.
    ///
    /// # Errors
    ///
    /// The outcome of a stop check that did not decide, as above.
    #[cfg(test)]
    pub(crate) fn stop_decision(&self) -> Result<StopDecision, RunOutcome> {
        self.stop_decision_with_redacted_errors(&crate::environment::EnvironmentSnapshot::default())
    }

    /// Redacts errors; successful disable/delete reasons remain raw until delivery.
    fn stop_decision_with_redacted_errors(
        &self,
        environment: &crate::environment::EnvironmentSnapshot,
    ) -> Result<StopDecision, RunOutcome> {
        let outcome = self.run_outcome_redacted(environment);
        if outcome != RunOutcome::Ok {
            return Err(outcome.with_stop_check());
        }
        parse_reply(self).map_err(|why| {
            let why = environment.redact(&why);
            RunOutcome::Failed {
                code: Some(CODE_HOST_REPLY),
                message: format!("stop check: {why}"),
                recovery: Some(STOP_REPLY_RECOVERY),
            }
        })
    }

    /// The outcome of this output of a `cron.tick` hook (REQ-CRON-0013, REQ-CRON-0018).
    ///
    /// Exit 0 is [`RunOutcome::Ok`], a kill at the timeout
    /// [`RunOutcome::TimedOut`], any other exit [`RunOutcome::Failed`] with
    /// the start of its stderr.
    #[must_use]
    #[cfg(test)]
    pub(crate) fn run_outcome(&self) -> RunOutcome {
        self.run_outcome_redacted(&crate::environment::EnvironmentSnapshot::default())
    }

    fn run_outcome_redacted(
        &self,
        environment: &crate::environment::EnvironmentSnapshot,
    ) -> RunOutcome {
        match &self.status {
            HookStatus::TimedOut => RunOutcome::TimedOut,
            HookStatus::Exited(status) if status.success() => RunOutcome::Ok,
            HookStatus::Exited(status) => {
                // A snapshot value can straddle the capture boundary, so no
                // truncated prefix is safe to persist as a diagnostic.
                let redacted = if self.stderr_truncated {
                    String::new()
                } else {
                    environment.redact(&self.stderr)
                };
                let shown = stderr_in_message(&redacted);
                let message = if shown.is_empty() {
                    format!("hook exited with {status}")
                } else {
                    format!("hook exited with {status}: {shown}")
                };
                RunOutcome::Failed {
                    code: None,
                    message,
                    recovery: None,
                }
            }
        }
    }
}

/// How a hook ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HookStatus {
    /// It exited, or was ended by a signal, on its own.
    Exited(ExitStatus),
    /// It was killed, with everything it started, at its timeout.
    TimedOut,
}

/// The kill time for a hook: `timeout`, capped by the time left before `deadline`.
///
/// Every hook a schedule starts gets this (REQ-CRON-0013), so the hook for the
/// stop check and the hook for the run both end by the run's deadline.
/// `now` is on the same timeline as `deadline`; a deadline already passed
/// gives zero.
#[must_use]
fn kill_budget(timeout: Duration, deadline: Instant, now: Instant) -> Duration {
    timeout.min(deadline.saturating_duration_since(now))
}

/// The JSON object a hook reads: Python on stdin, Monty as the function argument.
pub(crate) fn request(call: &HookCall<'_>, deadline: Timestamp) -> Value {
    json!({
        "protocol": HOOK_PROTOCOL,
        "event": call.event.as_str(),
        "schedule": call.schedule.as_str(),
        "payload": call.payload,
        "deadline": deadline.to_string(),
    })
}

/// What the worker does with one run of a Python target.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Run the tick hook.
    Run,
    /// Skip this run with this outcome; the schedule stays active and enabled.
    Skip(RunOutcome),
    /// The stop check said to disable the schedule.
    Disable(String),
    /// The stop check said to end the schedule.
    Delete(String),
}

/// Runs the `cron.stop` hook and reads its reply (REQ-CRON-0005).
///
/// A hook that cannot be started, exits non-zero, prints a reply that is not
/// one of the three actions, or is killed at its timeout does not decide:
/// the run is skipped and the schedule left as it is.
pub(crate) async fn stop_step<C: Clock + ?Sized>(
    hook: &PythonHook,
    clock: &C,
    call: &HookCall<'_>,
    environment: &crate::environment::EnvironmentSnapshot,
) -> Step {
    match hook.invoke(clock, call).await {
        Ok(output) => match output.stop_decision_with_redacted_errors(environment) {
            Ok(StopDecision::Continue) => Step::Run,
            Ok(StopDecision::Disable(reason)) => Step::Disable(environment.redact(&reason)),
            Ok(StopDecision::Delete(reason)) => Step::Delete(environment.redact(&reason)),
            Err(outcome) => Step::Skip(outcome),
        },
        Err(_) => Step::Skip(RunOutcome::Failed {
            code: Some(crate::constants::CODE_HOOK_FAILED),
            message: "stop check: Python hook could not start".into(),
            recovery: Some(crate::constants::HOOK_START_RECOVERY),
        }),
    }
}

/// What the `cron.stop` hook's result means.
#[cfg(test)]
fn stop_outcome(result: Result<HookOutput, CronError>) -> Step {
    let output = match result {
        Ok(output) => output,
        Err(error) => {
            return Step::Skip(error.recorded().with_stop_check());
        }
    };
    match output.stop_decision() {
        Ok(StopDecision::Continue) => Step::Run,
        Ok(StopDecision::Disable(reason)) => Step::Disable(reason),
        Ok(StopDecision::Delete(reason)) => Step::Delete(reason),
        Err(outcome) => Step::Skip(outcome),
    }
}

/// Runs the `cron.tick` hook: exit 0 is [`RunOutcome::Ok`].
pub(crate) async fn tick_outcome<C: Clock + ?Sized>(
    hook: &PythonHook,
    clock: &C,
    call: &HookCall<'_>,
    environment: &crate::environment::EnvironmentSnapshot,
) -> RunOutcome {
    match hook.invoke(clock, call).await {
        Ok(output) => output.run_outcome_redacted(environment),
        Err(_) => RunOutcome::Failed {
            code: Some(crate::constants::CODE_HOOK_FAILED),
            message: "Python hook could not start".into(),
            recovery: Some(crate::constants::HOOK_START_RECOVERY),
        },
    }
}

/// What the `cron.tick` hook's result means.
#[cfg(test)]
fn tick_result(result: Result<HookOutput, CronError>) -> RunOutcome {
    match result {
        Err(error) => error.recorded(),
        Ok(output) => output.run_outcome(),
    }
}

/// Reads a stop hook's stdout as `{"action": ..., "reason": ...}`.
fn parse_reply(output: &HookOutput) -> Result<StopDecision, String> {
    if output.stdout_truncated {
        return Err(format!(
            "reply is longer than {MAX_HOOK_OUTPUT_BYTES} bytes"
        ));
    }
    let reply: Value = serde_json::from_str(output.stdout.trim())
        .map_err(|error| format!("reply is not JSON: {error}"))?;
    parse_reply_value(&reply)
}

pub(crate) fn parse_reply_value(reply: &Value) -> Result<StopDecision, String> {
    let action = reply
        .get("action")
        .and_then(Value::as_str)
        .ok_or("reply has no string \"action\"")?;
    let reason = match reply.get("reason") {
        None | Some(Value::Null) => None,
        Some(Value::String(reason)) if !reason.trim().is_empty() => Some(reason.clone()),
        Some(_) => return Err("\"reason\" is not a non-empty string".to_owned()),
    };
    let needs_reason = || {
        reason
            .clone()
            .ok_or(format!("action {action:?} needs a \"reason\""))
    };
    match action {
        "continue" => Ok(StopDecision::Continue),
        "disable" => needs_reason().map(StopDecision::Disable),
        "delete" => needs_reason().map(StopDecision::Delete),
        _ => Err("unknown action; expected continue, disable or delete".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn truncated_stderr_never_exposes_a_partial_snapshot_value() {
        let secret = "capture-boundary-secret";
        let snapshot = crate::environment::EnvironmentSnapshot::with_test_value("TOKEN", secret);
        let root = tempfile::tempdir().unwrap();
        let module = root.path().join("boundary.py");
        std::fs::write(
            &module,
            format!(
                "import sys\nsys.stderr.write(' ' * {} + '{}')\nsys.exit(7)\n",
                MAX_HOOK_OUTPUT_BYTES - 7,
                secret,
            ),
        )
        .unwrap();
        let clock = crate::ManualClock::new("2026-10-25T00:00:00Z".parse().unwrap());
        let name = crate::ScheduleName::new("boundary").unwrap();
        let payload = serde_json::json!({});
        let call = HookCall {
            event: HookEvent::Tick,
            schedule: &name,
            payload: &payload,
            timeout: RunTimeout::new(crate::ManualClock::HANG_GUARD).unwrap(),
            deadline: clock.monotonic_now() + crate::ManualClock::HANG_GUARD,
        };
        let output = tokio::time::timeout(
            crate::ManualClock::HANG_GUARD,
            PythonHook::new(&module).unwrap().invoke(&clock, &call),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(output.stderr_truncated);
        assert!(
            output.stderr.ends_with(&secret[..7]),
            "direct caller retains raw captured output"
        );
        let outcome = output.run_outcome_redacted(&snapshot).to_string();
        assert!(
            !outcome.contains(&secret[..7]),
            "partial snapshot value leaked: {outcome}"
        );
        assert!(outcome.contains("hook exited with"));
    }

    #[tokio::test]
    async fn stop_decisions_redact_environment_values() {
        let snapshot =
            crate::environment::EnvironmentSnapshot::with_test_value("TOKEN", "private-value");
        let root = tempfile::tempdir().unwrap();
        let clock = crate::ManualClock::new("2026-10-25T00:00:00Z".parse().unwrap());
        let name = crate::ScheduleName::new("redaction").unwrap();
        let payload = serde_json::json!({});
        for action in ["disable", "delete"] {
            let path = root.path().join(format!("{action}.py"));
            std::fs::write(&path, format!("import json\nprint(json.dumps({{'action':'{action}','reason':'reason private-value'}}))\n")).unwrap();
            let hook = PythonHook::new(&path).unwrap();
            let call = HookCall {
                event: HookEvent::Stop,
                schedule: &name,
                payload: &payload,
                timeout: RunTimeout::new(crate::ManualClock::HANG_GUARD).unwrap(),
                deadline: clock.monotonic_now() + crate::ManualClock::HANG_GUARD,
            };
            let decision = tokio::time::timeout(
                crate::ManualClock::HANG_GUARD,
                stop_step(&hook, &clock, &call, &snapshot),
            )
            .await
            .unwrap();
            let expected = "reason [REDACTED_ENV]".to_owned();
            assert_eq!(
                decision,
                if action == "disable" {
                    Step::Disable(expected)
                } else {
                    Step::Delete(expected)
                }
            );
        }
    }

    #[tokio::test]
    async fn kill_budget_wait_is_driven_by_the_manual_clock() {
        let root = tempfile::tempdir().unwrap();
        let module = root.path().join("wait.py");
        std::fs::write(&module, "import threading\nthreading.Event().wait()\n").unwrap();
        let clock = crate::ManualClock::new("2026-10-25T00:00:00Z".parse().unwrap());
        let name = crate::ScheduleName::new("clock-driven").unwrap();
        let payload = serde_json::json!({});
        let call = HookCall {
            event: HookEvent::Tick,
            schedule: &name,
            payload: &payload,
            timeout: RunTimeout::new(Duration::from_secs(5)).unwrap(),
            deadline: clock.monotonic_now() + Duration::from_secs(5),
        };
        let hook = PythonHook::new(&module).unwrap();
        let run = hook.invoke(&clock, &call);
        tokio::pin!(run);
        tokio::select! {
            result = &mut run => panic!("hook ended without a clock park: {result:?}"),
            () = clock.wait_parks_above(0) => {}
        }
        clock.advance(chrono::Duration::seconds(5));
        let output = tokio::time::timeout(crate::ManualClock::HANG_GUARD, run)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(output.status, HookStatus::TimedOut);
    }

    #[test]
    fn identifier_examples() {
        assert!(crate::environment::is_identifier("_hook2"));
        assert!(!crate::environment::is_identifier("2hook"));
        assert!(!crate::environment::is_identifier(""));
        assert!(!crate::environment::is_identifier("a-b"));
    }

    #[tokio::test]
    async fn resolved_python_hook_retains_the_run_correlation_and_exact_logger() {
        let logger: sc_command::observability::SharedCanonicalLog =
            Arc::new(sc_command::observability::RecordingCanonicalLog::new(
                sc_observability_types::ServiceName::new("python-context").unwrap(),
            ));
        let scheduler = crate::Scheduler::new_with_logger(
            Arc::new(crate::CronStorage::new(
                crate::test_adapter::TestAdapter::default(),
                crate::ScheduleLimits::default(),
            )),
            Arc::new(crate::SystemClock),
            Arc::new(crate::SystemJitter),
            logger.clone(),
        );
        let mut spec = crate::ScheduleSpec::new(
            "python-context",
            "* * * * *",
            std::time::Duration::from_secs(1),
            serde_json::json!({}),
        )
        .unwrap();
        spec.hook = crate::HookTarget::python("context-hook.py").unwrap();
        let row = scheduler.start_async(spec).await.unwrap();
        let correlation =
            crate::correlation::run_correlation(&row, row.next_run_at.map(|at| at.as_datetime()));
        struct Idle;
        #[async_trait::async_trait]
        impl crate::Job for Idle {
            async fn run(&self, _: &serde_json::Value, _: std::time::Instant) -> RunOutcome {
                RunOutcome::Ok
            }
            async fn should_stop(&self, _: &serde_json::Value) -> crate::StopDecision {
                crate::StopDecision::Continue
            }
        }
        let job: Arc<dyn crate::Job> = Arc::new(Idle);
        let ResolvedTarget::Python(hook) =
            crate::worker::resolve(&job, &row, &logger, correlation.clone()).unwrap()
        else {
            panic!("Python target");
        };
        assert!(Arc::ptr_eq(&hook.logger, &logger));
        assert!(correlation.is_some());
        assert_eq!(hook.correlation, correlation);
        assert!(
            PythonHook::new("context-hook.py")
                .unwrap()
                .correlation
                .is_none()
        );
    }

    fn reply(stdout: &str) -> HookOutput {
        HookOutput {
            status: HookStatus::TimedOut,
            stdout: stdout.to_owned(),
            stderr: String::new(),
            stdout_truncated: false,
            stderr_truncated: false,
        }
    }

    /// An output that exited with `code`, saying `stdout`.
    #[cfg(unix)]
    fn exited(code: i32, stdout: &str) -> HookOutput {
        use std::os::unix::process::ExitStatusExt;
        HookOutput {
            status: HookStatus::Exited(ExitStatus::from_raw(code << 8)),
            ..reply(stdout)
        }
    }

    fn killed() -> HookOutput {
        reply("")
    }

    #[test]
    fn a_stop_hook_killed_at_its_timeout_is_recorded_timed_out_and_skips_the_run() {
        assert_eq!(stop_outcome(Ok(killed())), Step::Skip(RunOutcome::TimedOut));
    }

    #[test]
    fn a_tick_hook_killed_at_its_timeout_is_recorded_timed_out() {
        assert_eq!(tick_result(Ok(killed())), RunOutcome::TimedOut);
    }

    #[test]
    fn a_hook_that_cannot_start_skips_the_stop_check_and_fails_the_tick() {
        let error = || Err(CronError::HookFailed("no interpreter".to_owned()));
        assert!(matches!(
            stop_outcome(error()),
            Step::Skip(why @ RunOutcome::Failed { .. }) if why.to_string().strip_prefix("failed: ").expect("failed detail").starts_with("stop check: ")
        ));
        assert!(matches!(tick_result(error()), RunOutcome::Failed { .. }));
    }

    #[cfg(unix)]
    #[test]
    fn a_stop_hook_that_exits_non_zero_decides_nothing_whatever_it_printed() {
        let step = stop_outcome(Ok(exited(2, r#"{"action": "delete", "reason": "x"}"#)));
        assert!(
            matches!(&step, Step::Skip(why @ RunOutcome::Failed { .. }) if why.to_string().strip_prefix("failed: ").expect("failed detail").contains("exit status: 2")),
            "{step:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_malformed_stop_reply_names_host_reply_and_recovery() {
        let Err(outcome @ RunOutcome::Failed { .. }) = exited(0, "not-json").stop_decision() else {
            panic!("a reply that is not JSON does not decide");
        };
        let rendered = outcome.to_string();
        let why = rendered.strip_prefix("failed: ").expect("failed detail");
        let prefix = format!("stop check: {CODE_HOST_REPLY}: reply is not JSON: ");
        let suffix = format!("; {STOP_REPLY_RECOVERY}");
        assert!(why.starts_with(&prefix), "{why}");
        assert!(why.ends_with(&suffix), "{why}");
        assert!(why.len() > prefix.len() + suffix.len(), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn a_zero_exit_stop_hook_is_read_for_its_action() {
        assert_eq!(
            stop_outcome(Ok(exited(0, r#"{"action": "continue"}"#))),
            Step::Run
        );
        assert_eq!(
            stop_outcome(Ok(exited(0, r#"{"action": "disable", "reason": "r"}"#))),
            Step::Disable("r".into())
        );
        assert_eq!(
            stop_outcome(Ok(exited(0, r#"{"action": "delete", "reason": "r"}"#))),
            Step::Delete("r".into())
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_tick_hook_is_ok_on_exit_zero_and_failed_with_its_stderr_otherwise() {
        assert_eq!(tick_result(Ok(exited(0, ""))), RunOutcome::Ok);
        let mut failed = exited(3, "");
        failed.stderr = "boom\n".into();
        assert_eq!(
            tick_result(Ok(failed)),
            RunOutcome::Failed {
                code: None,
                message: "hook exited with exit status: 3: boom".into(),
                recovery: None
            }
        );
    }

    #[test]
    fn kill_budget_is_the_timeout_capped_by_the_time_left() {
        let now = Instant::now();
        let deadline = now + Duration::from_secs(10);
        // Plenty of time left: the row's timeout rules.
        assert_eq!(
            kill_budget(Duration::from_secs(4), deadline, now),
            Duration::from_secs(4)
        );
        // Less time left than the timeout: the deadline rules.
        assert_eq!(
            kill_budget(Duration::from_secs(30), deadline, now),
            Duration::from_secs(10)
        );
        assert_eq!(
            kill_budget(
                Duration::from_secs(30),
                deadline,
                now + Duration::from_secs(7)
            ),
            Duration::from_secs(3)
        );
        // Deadline passed: nothing left.
        assert_eq!(
            kill_budget(
                Duration::from_secs(30),
                deadline,
                deadline + Duration::from_secs(1)
            ),
            Duration::ZERO
        );
    }

    #[test]
    fn stop_replies_name_each_action() {
        assert_eq!(
            parse_reply(&reply(r#"{"action": "continue"}"#)),
            Ok(StopDecision::Continue)
        );
        assert_eq!(
            parse_reply(&reply(r#"{"action": "continue", "reason": "ok"}"#)),
            Ok(StopDecision::Continue)
        );
        assert_eq!(
            parse_reply(&reply("  {\"action\":\"disable\",\"reason\":\"quiet\"}\n")),
            Ok(StopDecision::Disable("quiet".into()))
        );
        assert_eq!(
            parse_reply(&reply(r#"{"action": "delete", "reason": "done"}"#)),
            Ok(StopDecision::Delete("done".into()))
        );
    }

    #[test]
    fn malformed_stop_replies_are_refused_not_guessed() {
        for bad in [
            "",
            "continue",
            "[]",
            r#"{"action": "stop", "reason": "x"}"#,
            r#"{"action": 1}"#,
            r#"{"action": "disable"}"#,
            r#"{"action": "delete", "reason": ""}"#,
            r#"{"action": "delete", "reason": 3}"#,
            r#"{"action": "continue", "reason": 17}"#,
            r#"{"action": "continue", "reason": ""}"#,
            r#"{"reason": "x"}"#,
        ] {
            assert!(parse_reply(&reply(bad)).is_err(), "{bad:?}");
        }
        let mut cut = reply(r#"{"action": "continue"}"#);
        cut.stdout_truncated = true;
        assert!(parse_reply(&cut).is_err());
    }

    #[test]
    fn a_module_path_is_validated_once() {
        let file = std::env::temp_dir().join("hook.py");
        assert!(PythonHook::new(&file).is_ok());
        assert!(PythonHook::new("hooks/job.py").is_ok());
        for module in ["", "-c", "-m"] {
            assert!(PythonHook::new(module).is_err(), "{module:?}");
        }
        let long = "a".repeat(1025);
        assert!(PythonHook::new(&long).is_err());
    }

    #[test]
    fn the_request_is_one_object_with_the_protocol_members() {
        let name = ScheduleName::new("sync").expect("name");
        let payload = json!({"scope": "a"});
        let call = HookCall {
            event: HookEvent::Stop,
            schedule: &name,
            payload: &payload,
            timeout: RunTimeout::new(Duration::from_secs(5)).expect("timeout"),
            deadline: Instant::now(),
        };
        let stamp: Timestamp = "2026-10-25T00:00:30.000000Z".parse().expect("stamp");
        assert_eq!(
            request(&call, stamp),
            json!({
                "protocol": "sc-cron.hook.v1",
                "event": "cron.stop",
                "schedule": "sync",
                "payload": {"scope": "a"},
                "deadline": "2026-10-25T00:00:30.000000Z",
            })
        );
    }
}
