//! Interactive processes. [REQ-INV-0012..0015]
use crate::{
    Env, EnvSourceName, JobEnv, MAX_OUTPUT_BYTES, codes,
    process::{self, Capped, ChildSpec, Tree},
    spec,
};
use sc_error::Error;
use serde::{Deserialize, Serialize};
use std::{fmt, io, path::PathBuf, process::ExitStatus};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, ChildStdout},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

/// Shared launch settings. Profiles can supply defaults before spawning.
/// Serialization retains environment values. Debug omits values and arguments.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaunchSpec {
    /// Absolute executable path or bare launch PATH name. Required at spawn.
    pub program: Option<String>,
    /// Arguments following the program name.
    pub args: Vec<String>,
    /// Absolute existing directory. Required at spawn.
    pub cwd: Option<PathBuf>,
    /// Named environment source for [crate::EnvSources::resolve].
    pub env_source: Option<EnvSourceName>,
    /// Names to copy from the caller's process environment.
    pub env_passthrough: Vec<String>,
    /// Explicit job environment overrides.
    pub env: JobEnv,
}

impl fmt::Debug for LaunchSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchSpec")
            .field("program", &self.program)
            .field("cwd", &self.cwd)
            .field("env_source", &self.env_source)
            .field("env_passthrough", &self.env_passthrough)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

/// Reaped terminal state. Both variants retain at most MAX_OUTPUT_BYTES of stderr.
#[derive(Debug)]
pub enum SessionExit {
    /// The child exited independently, including failure or a signal.
    Exited {
        status: ExitStatus,
        stderr: Vec<u8>,
        stderr_truncated: bool,
    },
    /// The caller cancelled the token or requested termination.
    Cancelled {
        stderr: Vec<u8>,
        stderr_truncated: bool,
    },
}

/// Caller-chosen settings for one session, applied by [spawn_session_with].
/// [REQ-INV-0013]
///
/// The default is the behaviour of [spawn_session]: a standard output line limit
/// of [MAX_OUTPUT_BYTES].
///
/// # Examples
/// ```
/// use sc_invoke::{MAX_OUTPUT_BYTES, SessionOptions};
/// assert_eq!(SessionOptions::default().line_limit(), MAX_OUTPUT_BYTES);
/// assert_eq!(SessionOptions::new().with_line_limit(1 << 20).line_limit(), 1 << 20);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionOptions {
    line_limit: usize,
}

impl SessionOptions {
    /// Options equal to the default: a line limit of [MAX_OUTPUT_BYTES].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            line_limit: MAX_OUTPUT_BYTES,
        }
    }

    /// Set the longest standard output line, in bytes without its terminator,
    /// that [Session::next_line] returns. A longer line ends the read with
    /// `INVOKE.BAD_OUTPUT`. The session buffers up to this many bytes per line.
    #[must_use]
    pub const fn with_line_limit(mut self, bytes: usize) -> Self {
        self.line_limit = bytes;
        self
    }

    /// The configured line limit in bytes.
    #[must_use]
    pub const fn line_limit(&self) -> usize {
        self.line_limit
    }
}

impl Default for SessionOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// A request to the supervisor to signal the group; the answer is the signal result.
type TerminateRequest = oneshot::Sender<io::Result<()>>;

/// A supervised process with no implicit deadline. Drop requests tree termination.
/// If the caller parks a current-thread runtime, cleanup resumes on its next poll
/// or at runtime shutdown, when the guard kills and waits synchronously for up to 5 seconds.
pub struct Session {
    stop: Option<oneshot::Sender<()>>,
    terminate: mpsc::Sender<TerminateRequest>,
    line_limit: usize,
    stdin: Option<ChildStdin>,
    cancel: CancellationToken,
    stdout: BufReader<ChildStdout>,
    partial: Vec<u8>,
    item: usize,
    task: Option<JoinHandle<io::Result<SessionExit>>>,
}

/// Launch with the environment resolved once by the caller via [crate::EnvSources::resolve].
/// The supervisor runs on the current Tokio runtime.
///
/// Standard output lines are limited to [MAX_OUTPUT_BYTES]; use
/// [spawn_session_with] to set another limit.
pub async fn spawn_session(
    spec: &LaunchSpec,
    env: Env,
    cancel: CancellationToken,
) -> Result<Session, Error> {
    spawn_session_with(spec, env, cancel, SessionOptions::default()).await
}

/// Launch like [spawn_session], applying the caller's [SessionOptions].
///
/// # Errors
/// The errors of [spawn_session].
pub async fn spawn_session_with(
    spec: &LaunchSpec,
    env: Env,
    cancel: CancellationToken,
    options: SessionOptions,
) -> Result<Session, Error> {
    let cwd = spec
        .cwd
        .as_deref()
        .filter(|p| p.is_absolute() && p.is_dir())
        .ok_or_else(|| codes::invalid_spec("session cwd must be an absolute existing directory"))?;
    let executable = spec
        .program
        .as_deref()
        .ok_or_else(|| codes::invalid_spec("session program required"))?;
    spec::validate_command(executable, spec.args.iter())?;
    let program = spec::resolve_program(executable).map_err(failure)?;
    let mut tree = process::spawn_session_tree(&ChildSpec {
        program: &program,
        args: spec.args.iter().map(Into::into).collect(),
        cwd,
        input: &[],
        env: &env,
    })
    .map_err(failure)?
    .for_session();
    let stdin = tree.child.stdin().take();
    let stdout = tree
        .child
        .stdout()
        .take()
        .ok_or_else(|| codes::spawn_failed("missing stdout"))?;
    let (stop, dropped) = oneshot::channel();
    let (terminate, requests) = mpsc::channel(1);
    Ok(Session {
        terminate,
        line_limit: options.line_limit,
        stdin,
        cancel: cancel.clone(),
        stdout: BufReader::new(stdout),
        partial: Vec::new(),
        item: 1,
        stop: Some(stop),
        task: Some(tokio::spawn(supervise(tree, cancel, dropped, requests))),
    })
}

fn failure(error: io::Error) -> Error {
    codes::spawn_failed(error.to_string())
}

async fn supervise(
    mut tree: Tree,
    cancel: CancellationToken,
    mut dropped: oneshot::Receiver<()>,
    mut requests: mpsc::Receiver<TerminateRequest>,
) -> io::Result<SessionExit> {
    let stderr = tree.child.stderr().take();
    let mut capture = Capped::default();
    let finish = async {
        // A terminate request only signals; the session still ends through child
        // exit, cancellation or drop, so the loop runs again after answering it.
        let status = loop {
            tokio::select! {
                biased;
                result = tree.child.wait() => break Some(result?),
                _ = spec::stop_reason(None, cancel.clone()) => break None,
                _ = &mut dropped => break None,
                Some(answer) = requests.recv() => {
                    // The requester may have gone; the signal is sent either way.
                    let _ = answer.send(tree.terminate_group());
                }
            }
        };
        if status.is_some() {
            tree.finish();
        } else {
            process::reap_killed(&mut tree).await?;
        }
        Ok(status)
    };
    let (status, ()) = tokio::try_join!(finish, process::drain(stderr, &mut capture))?;
    let Capped {
        bytes: stderr,
        truncated: stderr_truncated,
    } = capture;
    Ok(match status {
        Some(status) => SessionExit::Exited {
            status,
            stderr,
            stderr_truncated,
        },
        None => SessionExit::Cancelled {
            stderr,
            stderr_truncated,
        },
    })
}

impl Session {
    /// Send a line to the child, or return a typed error on cancellation or write failure.
    pub async fn send_line(&mut self, line: &str) -> Result<(), Error> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| codes::invalid_spec("session stdin closed"))?;
        tokio::select! {
            biased;
            _ = self.cancel.cancelled() => Err(codes::cancelled("session write cancelled")),
            result = async {
                stdin.write_all(line.as_bytes()).await?;
                stdin.write_all(b"\n").await
            } => result.map_err(failure),
        }
    }

    /// Read one UTF-8 line without LF or CRLF. Safe to interrupt in select!.
    /// An oversized line ends the stream with INVOKE.BAD_OUTPUT.
    pub async fn next_line(&mut self) -> Result<Option<String>, Error> {
        let limit = self.line_limit;
        let remaining = limit.saturating_add(1).saturating_sub(self.partial.len());
        let n = (&mut self.stdout)
            .take(remaining as u64)
            .read_until(b'\n', &mut self.partial)
            .await
            .map_err(failure)?;
        if n == 0 && self.partial.is_empty() {
            return Ok(None);
        }
        if self.partial.len() == limit.saturating_add(1) && self.partial.last() == Some(&b'\r') {
            if self.stdout.fill_buf().await.map_err(failure)?.first() == Some(&b'\n') {
                self.stdout.consume(1);
                self.partial.pop();
            }
        } else if self.partial.last() == Some(&b'\n') {
            self.partial.pop();
            if self.partial.last() == Some(&b'\r') {
                self.partial.pop();
            }
        }
        if self.partial.len() > limit {
            return Err(codes::bad_output(
                self.item,
                "line exceeds the session line limit",
            ));
        }
        let item = self.item;
        self.item += 1;
        String::from_utf8(std::mem::take(&mut self.partial))
            .map(Some)
            .map_err(|_| codes::bad_output(item, "line is not UTF-8"))
    }

    /// Close unclaimed stdin, discard unread stdout and return the terminal state once.
    pub async fn wait(&mut self) -> Result<SessionExit, Error> {
        let task = self
            .task
            .as_mut()
            .ok_or_else(|| codes::invalid_spec("session already waited"))?;
        process::feed(self.stdin.take(), &[])
            .await
            .map_err(failure)?;
        let mut sink = tokio::io::sink();
        let result = tokio::select! {
            done = &mut *task => done,
            drained = tokio::io::copy(&mut self.stdout, &mut sink) => {
                drained.map_err(failure)?;
                task.await
            }
        };
        self.task = None;
        result
            .map_err(|e| codes::panicked(e.to_string()))?
            .map_err(failure)
    }

    /// Ask the child to stop gracefully, without a hard kill. [REQ-INV-0015]
    ///
    /// Sends SIGTERM to the session's process group on Unix and CTRL_BREAK_EVENT
    /// to it on Windows, then returns. The session still ends the way it does
    /// on child exit: read to end of file and call [Session::wait]. A child that
    /// ignores the signal keeps running until it exits, the token is cancelled,
    /// the session is dropped or [Session::kill] is called. Returns `Ok` when the
    /// session has already ended.
    ///
    /// # Errors
    /// `INVOKE.SPAWN_FAILED` when the operating system refuses the signal.
    pub async fn terminate(&mut self) -> Result<(), Error> {
        let (answer, answered) = oneshot::channel();
        if self.terminate.send(answer).await.is_err() {
            return Ok(());
        }
        match answered.await {
            Ok(result) => {
                result.map_err(|error| failure(io::Error::other(format!("terminate: {error}"))))
            }
            Err(_) => Ok(()),
        }
    }

    /// Request tree termination and wait for cleanup.
    pub async fn kill(&mut self) -> Result<SessionExit, Error> {
        self.stop.take();
        self.wait().await
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn launch_defaults_and_round_trips_with_redacted_debug() {
        assert_eq!(
            serde_json::from_value::<LaunchSpec>(json!({})).unwrap(),
            LaunchSpec::default()
        );
        let value = json!({"program":"tool", "args":["private-arg"], "cwd":"work", "env_source":"local",
            "env_passthrough":["LANG"], "env":{"TOKEN":"private-value"}});
        let spec: LaunchSpec = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(&spec).unwrap(), value);
        let debug = format!("{spec:?}");
        assert!(debug.contains("TOKEN"));
        assert!(!debug.contains("private-"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EnvSource, EnvSources, JobKind};
    use std::{
        fs::File,
        path::Path,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    fn python(script: &str) -> LaunchSpec {
        LaunchSpec {
            program: Some(if cfg!(windows) { "python" } else { "python3" }.into()),
            args: vec!["-I".into(), "-u".into(), "-c".into(), script.into()],
            cwd: Some(std::env::current_dir().unwrap()),
            ..LaunchSpec::default()
        }
    }

    #[tokio::test]
    async fn rejects_missing_program_and_invalid_directories() {
        let dir = tempfile::tempdir().unwrap();
        let mut spec = python("pass");
        for cwd in [None, Some(".".into()), Some(dir.path().join("absent"))] {
            spec.cwd = cwd;
            let err = spawn_session(&spec, Env::new(), CancellationToken::new())
                .await
                .err()
                .unwrap();
            assert_eq!(err.code(), codes::INVALID_SPEC);
        }
        spec.cwd = Some(dir.path().to_owned());
        spec.program = None;
        let err = spawn_session(&spec, Env::new(), CancellationToken::new())
            .await
            .err()
            .unwrap();
        assert_eq!(err.code(), codes::INVALID_SPEC);
    }

    struct Source(Arc<AtomicUsize>, Arc<AtomicUsize>);
    impl EnvSource for Source {
        fn name(&self) -> &str {
            "controlled"
        }
        fn source(&self, _: &Path) -> Result<Env, Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(Env::from([(
                "VALUE".into(),
                self.1.load(Ordering::SeqCst).to_string(),
            )]))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn two_acknowledged_writes_keep_the_spawn_environment_without_a_deadline() {
        let _guard = hexide_testing::HangGuard::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let value = Arc::new(AtomicUsize::new(7));
        let mut sources = EnvSources::new();
        sources
            .register(Box::new(Source(calls.clone(), value.clone())))
            .unwrap();
        let mut spec =
            python("import os,sys\nfor s in sys.stdin: print(s.strip(), os.environ['VALUE'])");
        spec.env_source = Some(EnvSourceName::new("controlled").unwrap());
        let env = sources
            .resolve(
                &JobKind::new("process").unwrap(),
                spec.cwd.as_deref(),
                spec.env_source.as_ref(),
                &spec.env_passthrough,
                &spec.env,
                &Env::new(),
            )
            .await
            .unwrap()
            .into_owned();
        let mut session = spawn_session(&spec, env, CancellationToken::new())
            .await
            .unwrap();
        value.store(8, Ordering::SeqCst);
        for input in ["one", "two"] {
            tokio::time::advance(Duration::from_secs(86400)).await;
            session.send_line(input).await.unwrap();
            assert_eq!(
                session.next_line().await.unwrap().unwrap(),
                format!("{input} 7")
            );
        }
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        drop(session.stdin.take());
        assert_eq!(session.next_line().await.unwrap(), None);
        assert!(
            matches!(session.wait().await.unwrap(),SessionExit::Exited{status,..} if status.success())
        );
    }

    #[tokio::test]
    async fn send_line_reports_cancellation_and_closed_stdin() {
        let _guard = hexide_testing::HangGuard::new();
        let cancel = CancellationToken::new();
        let mut session = ready(cancel.clone()).await;
        cancel.cancel();
        assert_eq!(
            session.send_line("ignored").await.unwrap_err().code(),
            codes::CANCELLED
        );
        assert!(matches!(
            session.wait().await.unwrap(),
            SessionExit::Cancelled { .. }
        ));
        assert_eq!(
            session.send_line("ignored").await.unwrap_err().code(),
            codes::INVALID_SPEC
        );
    }

    #[tokio::test]
    async fn send_line_maps_broken_pipe() {
        let _guard = hexide_testing::HangGuard::new();
        let mut session = spawn_session(
            &python("print('closed')"),
            Env::new(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
        assert_eq!(
            session.next_line().await.unwrap().as_deref(),
            Some("closed")
        );
        let outcome = session.task.take().unwrap().await.unwrap().unwrap();
        assert!(matches!(outcome, SessionExit::Exited { status, .. } if status.success()));
        assert_eq!(
            session.send_line("hello").await.unwrap_err().code(),
            codes::SPAWN_FAILED
        );
    }

    #[tokio::test]
    async fn stdout_is_bounded_per_line_and_stderr_per_session() {
        let _guard = hexide_testing::HangGuard::new();
        let spec = python(
            r#"import sys
sys.stderr.buffer.write(b'e'*70000)
sys.stdout.buffer.write(b'a'*65536+b'\r\n'+b'b'*65536+b'\n'+b'end')"#,
        );
        let mut session = spawn_session(&spec, Env::new(), CancellationToken::new())
            .await
            .unwrap();
        for c in ["a", "b"] {
            assert_eq!(session.next_line().await.unwrap().unwrap(), c.repeat(65536));
        }
        assert_eq!(session.next_line().await.unwrap().as_deref(), Some("end"));
        assert_eq!(session.next_line().await.unwrap(), None);
        let SessionExit::Exited {
            status,
            stderr,
            stderr_truncated,
        } = session.wait().await.unwrap()
        else {
            panic!("unexpected cancellation")
        };
        assert!(status.success() && stderr_truncated);
        assert_eq!(stderr, vec![b'e'; 65536]);
    }

    #[tokio::test]
    async fn oversized_line_fails_even_before_delimiter_or_eof() {
        let _guard = hexide_testing::HangGuard::new();
        let spec = python("import sys; sys.stdout.buffer.write(b'x'*65537); input()");
        let mut session = spawn_session(&spec, Env::new(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            session.next_line().await.unwrap_err().code(),
            codes::BAD_OUTPUT
        );
        assert!(matches!(
            session.kill().await.unwrap(),
            SessionExit::Cancelled { .. }
        ));
    }

    #[tokio::test]
    async fn default_limit_is_unchanged_and_a_raised_limit_accepts_one_mebibyte() {
        let _guard = hexide_testing::HangGuard::new();
        let script = "import sys; sys.stdout.buffer.write(b'm'*1048576+b'\\n'+b'x'*1048577+b'\\n')";
        // Default through spawn_session: a 1 MiB line is refused.
        let mut session = spawn_session(&python(script), Env::new(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            session.next_line().await.unwrap_err().code(),
            codes::BAD_OUTPUT
        );
        session.kill().await.unwrap();
        // Raised limit: exactly 1 MiB passes, one byte more fails.
        let options = SessionOptions::new().with_line_limit(1 << 20);
        let mut session = spawn_session_with(
            &python(script),
            Env::new(),
            CancellationToken::new(),
            options,
        )
        .await
        .unwrap();
        assert_eq!(
            session.next_line().await.unwrap().unwrap(),
            "m".repeat(1 << 20)
        );
        assert_eq!(
            session.next_line().await.unwrap_err().code(),
            codes::BAD_OUTPUT
        );
        session.kill().await.unwrap();
    }

    #[tokio::test]
    async fn lowered_limit_counts_bytes_without_the_terminator() {
        let _guard = hexide_testing::HangGuard::new();
        let spec = python("import sys; sys.stdout.buffer.write(b'abcd\\r\\nabcde\\n')");
        let mut session = spawn_session_with(
            &spec,
            Env::new(),
            CancellationToken::new(),
            SessionOptions::new().with_line_limit(4),
        )
        .await
        .unwrap();
        assert_eq!(session.next_line().await.unwrap().as_deref(), Some("abcd"));
        assert_eq!(
            session.next_line().await.unwrap_err().code(),
            codes::BAD_OUTPUT
        );
        session.kill().await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_sends_sigterm_to_the_group_and_the_session_ends_on_child_exit() {
        let _guard = hexide_testing::HangGuard::new();
        let spec = python(
            r#"import signal,sys
def stop(*_):
    print('terminated', flush=True)
    sys.exit(0)
signal.signal(signal.SIGTERM, stop)
print('ready', flush=True)
signal.pause()"#,
        );
        let mut session = spawn_session(&spec, Env::new(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(session.next_line().await.unwrap().as_deref(), Some("ready"));
        session.terminate().await.unwrap();
        assert_eq!(
            session.next_line().await.unwrap().as_deref(),
            Some("terminated")
        );
        assert_eq!(session.next_line().await.unwrap(), None);
        assert!(
            matches!(session.wait().await.unwrap(), SessionExit::Exited { status, .. } if status.success())
        );
        // Ended sessions accept terminate as a no-op.
        session.terminate().await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn terminate_is_not_a_hard_kill() {
        let _guard = hexide_testing::HangGuard::new();
        let spec = python(
            r#"import signal,sys
signal.signal(signal.SIGTERM, signal.SIG_IGN)
print('ready', flush=True)
for line in sys.stdin: print('alive ' + line.strip(), flush=True)"#,
        );
        let mut session = spawn_session(&spec, Env::new(), CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(session.next_line().await.unwrap().as_deref(), Some("ready"));
        session.terminate().await.unwrap();
        session.send_line("after").await.unwrap();
        assert_eq!(
            session.next_line().await.unwrap().as_deref(),
            Some("alive after")
        );
        assert!(matches!(
            session.kill().await.unwrap(),
            SessionExit::Cancelled { .. }
        ));
    }

    // A grandchild inherits the pipes, acknowledges launch and blocks
    // on stdin. Reaping only the parent leaves stderr open.
    async fn ready(cancel: CancellationToken) -> Session {
        let spec = python(
            r#"import subprocess,sys
p = subprocess.Popen([sys.executable, '-I', '-u', '-c', 'print("ready"); input()'])
p.wait()"#,
        );
        let mut session = spawn_session(&spec, Env::new(), cancel).await.unwrap();
        assert_eq!(session.next_line().await.unwrap().as_deref(), Some("ready"));
        session
    }

    #[tokio::test]
    async fn cancellation_reaps_the_tree_while_stdin_is_held() {
        let _guard = hexide_testing::HangGuard::new();
        let cancel = CancellationToken::new();
        let mut session = ready(cancel.clone()).await;
        cancel.cancel();
        assert!(matches!(
            session.wait().await.unwrap(),
            SessionExit::Cancelled { .. }
        ));
    }

    #[tokio::test]
    async fn already_exited_child_wins_over_cancellation() {
        let _guard = hexide_testing::HangGuard::new();
        let program =
            crate::spec::resolve_program(if cfg!(windows) { "python" } else { "python3" }).unwrap();
        let cwd = std::env::current_dir().unwrap();
        let mut tree = process::spawn_tree(&ChildSpec {
            program: &program,
            args: vec!["-I".into(), "-c".into(), "pass".into()],
            cwd: &cwd,
            input: &[],
            env: &Env::new(),
        })
        .unwrap()
        .for_session();
        assert!(tree.child.wait().await.unwrap().success());
        let cancel = CancellationToken::new();
        cancel.cancel();
        let (_stop, dropped) = oneshot::channel();
        let (_terminate, requests) = mpsc::channel(1);
        assert!(
            matches!(supervise(tree, cancel, dropped, requests).await.unwrap(), SessionExit::Exited { status, .. } if status.success())
        );
    }

    #[tokio::test]
    async fn drop_reaps_the_tree_while_stdin_is_held() {
        let _guard = hexide_testing::HangGuard::new();
        let mut session = ready(CancellationToken::new()).await;
        let task = session.task.take().unwrap();
        drop(session);
        assert!(matches!(
            task.await.unwrap().unwrap(),
            SessionExit::Cancelled { .. }
        ));
    }

    #[test]
    fn runtime_shutdown_reaps_before_session_is_dropped_outside_tokio() {
        let _guard = hexide_testing::HangGuard::new();
        let dir = tempfile::tempdir().unwrap();
        let file = File::create_new(dir.path().join("held")).unwrap();
        let mut spec = python(
            r#"import os
f = open('held','r+b')
if os.name == 'nt':
    import msvcrt
    msvcrt.locking(f.fileno(),msvcrt.LK_NBLCK,1)
else:
    import fcntl
    fcntl.flock(f,fcntl.LOCK_EX)
print('locked')
input()"#,
        );
        spec.cwd = Some(dir.path().to_owned());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let session = rt.block_on(async {
            let mut session = spawn_session(&spec, Env::new(), CancellationToken::new())
                .await
                .unwrap();
            assert_eq!(
                session.next_line().await.unwrap().as_deref(),
                Some("locked")
            );
            session
        });
        assert!(matches!(
            file.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        drop(rt);
        drop(session);
        file.try_lock().unwrap();
    }
}
