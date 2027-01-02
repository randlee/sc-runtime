//! Adapted from crates/sc-cron/src/process.rs at f7712de: tree ownership,
//! process-wrap containment, concurrent feed/drain/wait, and bounded reaping.
//! Cron logging, inherited environment, TempCwd, and public helpers are removed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StopReason {
    TimedOut,
    Cancelled,
}
#[cfg(unix)]
use process_wrap::tokio::ProcessGroup;
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
#[cfg(windows)]
use process_wrap::tokio::{CreationFlags, JobObject};
use std::{
    ffi::OsString,
    future::Future,
    io,
    path::Path,
    process::{ExitStatus, Stdio},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};

pub(crate) struct ChildSpec<'a> {
    pub program: &'a Path,
    pub args: Vec<OsString>,
    pub cwd: &'a Path,
    pub input: &'a [u8],
    pub env: &'a crate::Env,
}
pub(crate) struct Captured {
    pub outcome: Result<ExitStatus, (StopReason, String)>,
    pub stdout: Capped,
    pub stderr: Capped,
}
const REAP_GRACE: std::time::Duration = std::time::Duration::from_secs(5);
pub(crate) struct Tree {
    pub(crate) child: Box<dyn ChildWrapper>,
    session: bool,
    kill_started: Option<std::time::Instant>,
    reaped: bool,
}
impl Tree {
    pub(crate) fn for_session(mut self) -> Self {
        self.session = true;
        self
    }
    /// Graceful stop for a session: SIGTERM to the process group on Unix.
    /// A group that no longer exists is not an error.
    #[cfg(unix)]
    pub(crate) fn terminate_group(&self) -> io::Result<()> {
        match self.child.signal(libc::SIGTERM) {
            Err(error) if missing_group(&error) => Ok(()),
            other => other,
        }
    }
    /// Graceful stop for a session: CTRL_BREAK_EVENT to the child's process group on Windows.
    #[cfg(windows)]
    pub(crate) fn terminate_group(&self) -> io::Result<()> {
        let pid = self
            .child
            .id()
            .ok_or_else(|| io::Error::other("child already reaped"))?;
        ctrl_break(pid)
    }
    pub(crate) fn finish(&mut self) {
        let _ = self.child.start_kill();
        self.reaped = true;
    }
}
impl Drop for Tree {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.start_kill();
            // Runtime shutdown can discard the supervisor before its first poll.
            if self.session {
                let start = self.kill_started.unwrap_or_else(std::time::Instant::now);
                while start.elapsed() < REAP_GRACE {
                    match self.child.try_wait() {
                        Ok(None) => std::thread::yield_now(),
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Ok(Some(_)) | Err(_) => break,
                    }
                }
            }
        }
    }
}
/// The one FFI call in this crate; everything else stays safe Rust.
#[cfg(windows)]
#[expect(
    unsafe_code,
    reason = "GenerateConsoleCtrlEvent is an unsafe FFI binding with integer arguments only"
)]
fn ctrl_break(process_group: u32) -> io::Result<()> {
    use windows::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
    // SAFETY: this FFI function accepts only integer event and process-group identifiers;
    // it neither reads nor writes memory, and the child PID identifies its new group.
    unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, process_group) }.map_err(io::Error::from)
}
pub(crate) async fn supervise(
    spec: &ChildSpec<'_>,
    expiry: impl Future<Output = StopReason>,
) -> io::Result<Captured> {
    let mut tree = spawn_tree(spec)?;
    let stdin = tree.child.stdin().take();
    let stdout = tree.child.stdout().take();
    let stderr = tree.child.stderr().take();
    let (mut out, mut err) = (Capped::default(), Capped::default());
    let finished = {
        let io = async {
            let (status, in_error, out_error, err_error) = tokio::join!(
                tree.child.wait(),
                feed(stdin, spec.input),
                drain(stdout, &mut out),
                drain(stderr, &mut err),
            );
            let status = status?;
            in_error?;
            out_error?;
            err_error?;
            Ok::<_, io::Error>(status)
        };
        tokio::pin!(io);
        tokio::select! {
            biased;
            kind = expiry => Err(kind),
            result = &mut io => Ok(result),
        }
    };
    match finished {
        Ok(result) => {
            let status = result?;
            tree.finish();
            Ok(Captured {
                outcome: Ok(status),
                stdout: out,
                stderr: err,
            })
        }
        Err(kind) => {
            let message = match reap_killed(&mut tree).await {
                Ok(()) => "invoke stopped".to_owned(),
                Err(error) => format!("invoke stopped; {error}"),
            };
            Ok(Captured {
                outcome: Err((kind, message)),
                stdout: out,
                stderr: err,
            })
        }
    }
}
pub(crate) fn spawn_tree(spec: &ChildSpec<'_>) -> io::Result<Tree> {
    spawn_tree_mode(spec, false)
}

pub(crate) fn spawn_session_tree(spec: &ChildSpec<'_>) -> io::Result<Tree> {
    spawn_tree_mode(spec, true)
}

fn spawn_tree_mode(spec: &ChildSpec<'_>, session: bool) -> io::Result<Tree> {
    let mut command = CommandWrap::with_new(spec.program, |command| {
        command
            .args(&spec.args)
            .current_dir(spec.cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env_clear()
            .envs(spec.env);
    });
    #[cfg(not(windows))]
    let _ = session;
    command.wrap(KillOnDrop);
    #[cfg(unix)]
    command.wrap(ProcessGroup::leader());
    #[cfg(windows)]
    {
        // The child leads a new process group so CTRL_BREAK_EVENT can address it
        // alone; the job object still contains and kills the whole tree.
        if let Some(flags) = session_creation_flags(session) {
            command.wrap(flags);
        }
        command.wrap(JobObject);
    }
    Ok(Tree {
        child: command.spawn()?,
        reaped: false,
        session: false,
        kill_started: None,
    })
}
#[cfg(windows)]
fn session_creation_flags(session: bool) -> Option<CreationFlags> {
    session.then_some(CreationFlags(
        windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP,
    ))
}

#[cfg(all(test, windows))]
#[test]
fn only_sessions_create_a_new_process_group() {
    use windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
    assert!(session_creation_flags(false).is_none());
    assert_eq!(
        session_creation_flags(true).unwrap().0,
        CREATE_NEW_PROCESS_GROUP
    );
}

pub(crate) async fn reap_killed(tree: &mut Tree) -> io::Result<()> {
    tree.kill_started = Some(std::time::Instant::now());
    let kill_error = kill_error(tree.child.start_kill());
    let reaped = reap_status(async {
        tree.child.wait().await?;
        tree.reaped = true;
        Ok(())
    })
    .await;
    // A completed async attempt has already spent its grace period.
    tree.session = false;
    termination_result(kill_error, reaped)
}
fn kill_error(result: io::Result<()>) -> Option<io::Error> {
    result.err().filter(|error| !missing_group(error))
}
#[cfg(unix)]
fn missing_group(error: &io::Error) -> bool {
    error.raw_os_error() == Some(libc::ESRCH)
}
#[cfg(not(unix))]
fn missing_group(_: &io::Error) -> bool {
    false
}
async fn reap_status(wait: impl Future<Output = io::Result<()>>) -> io::Result<()> {
    tokio::time::timeout(REAP_GRACE, wait)
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "child not reaped within 5 seconds"))?
        .map_err(|error| io::Error::other(format!("reap failed: {error}")))
}
fn termination_result(kill: Option<io::Error>, reap: io::Result<()>) -> io::Result<()> {
    match (kill, reap) {
        (None, Ok(())) => Ok(()),
        (Some(kill), Ok(())) => Err(io::Error::other(format!("kill failed: {kill}"))),
        (None, Err(reap)) => Err(reap),
        (Some(kill), Err(reap)) => Err(io::Error::other(format!("kill failed: {kill}; {reap}"))),
    }
}

pub(crate) async fn feed(
    stdin: Option<tokio::process::ChildStdin>,
    input: &[u8],
) -> io::Result<()> {
    let Some(mut stdin) = stdin else {
        return Ok(());
    };
    feed_result(stdin.write_all(input).await, stdin.shutdown().await)
}

fn feed_result(write: io::Result<()>, shutdown: io::Result<()>) -> io::Result<()> {
    // A child may exit without consuming its input.
    for result in [write, shutdown] {
        if let Err(error) = result
            && error.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(error);
        }
    }
    Ok(())
}
#[derive(Default)]
pub(crate) struct Capped {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}
pub(crate) async fn drain<R: AsyncRead + Unpin>(
    pipe: Option<R>,
    sink: &mut Capped,
) -> io::Result<()> {
    let Some(mut pipe) = pipe else { return Ok(()) };
    let mut chunk = vec![0_u8; 8 * 1024];
    loop {
        match pipe.read(&mut chunk).await {
            Ok(0) => return Ok(()),
            Ok(n) => {
                let kept = n.min(crate::MAX_OUTPUT_BYTES.saturating_sub(sink.bytes.len()));
                sink.bytes.extend_from_slice(&chunk[..kept]);
                sink.truncated |= kept < n;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn feed_ignores_only_broken_pipes_on_write_and_shutdown() {
        use io::ErrorKind::{BrokenPipe, PermissionDenied, WriteZero};
        let failed = |kind: io::ErrorKind| Err(io::Error::from(kind));
        feed_result(Ok(()), Ok(())).unwrap();
        feed_result(failed(BrokenPipe), Ok(())).unwrap();
        feed_result(Ok(()), failed(BrokenPipe)).unwrap();
        assert_eq!(
            feed_result(failed(WriteZero), failed(BrokenPipe))
                .unwrap_err()
                .kind(),
            WriteZero
        );
        assert_eq!(
            feed_result(failed(BrokenPipe), failed(PermissionDenied))
                .unwrap_err()
                .kind(),
            PermissionDenied
        );
    }

    #[tokio::test]
    async fn capture_keeps_exactly_the_limit_while_draining_excess() {
        let (mut writer, reader) = tokio::io::duplex(1024);
        let sent = async {
            writer.write_all(&vec![b'x'; 1024 * 1024]).await.unwrap();
            writer.shutdown().await.unwrap();
        };
        let mut capped = Capped::default();
        let ((), result) = tokio::join!(sent, drain(Some(reader), &mut capped));
        result.unwrap();
        assert_eq!(capped.bytes.len(), crate::MAX_OUTPUT_BYTES);
        assert!(capped.truncated);
    }

    #[tokio::test(start_paused = true)]
    async fn kill_and_reap_errors_are_named() {
        let reaped = reap_status(future::pending());
        tokio::pin!(reaped);
        std::future::poll_fn(|cx| {
            assert!(reaped.as_mut().poll(cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        tokio::time::advance(std::time::Duration::from_secs(6)).await;
        let error = reaped.await.unwrap_err();
        assert!(error.to_string().contains("not reaped within 5 seconds"));
        let error = termination_result(Some(io::Error::other("denied")), Err(error)).unwrap_err();
        assert!(error.to_string().contains("kill failed: denied"));
        assert!(error.to_string().contains("not reaped"));
        let error = termination_result(Some(io::Error::other("denied")), Ok(())).unwrap_err();
        assert!(error.to_string().contains("kill failed: denied"));
        let error = reap_status(async { Err(io::Error::other("wait denied")) })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("reap failed: wait denied"));
    }

    #[test]
    fn only_a_missing_process_group_is_a_benign_kill_failure() {
        assert!(kill_error(Ok(())).is_none());
        #[cfg(unix)]
        assert!(kill_error(Err(io::Error::from_raw_os_error(libc::ESRCH))).is_none());
        assert!(kill_error(Err(io::Error::from(io::ErrorKind::NotFound))).is_some());
        assert_eq!(
            kill_error(Err(io::Error::from(io::ErrorKind::PermissionDenied)))
                .unwrap()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn controlled_timeout_uses_real_native_group_termination_path() {
        use tokio::io::AsyncReadExt;
        let _guard = hexide_testing::HangGuard::new();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let script = format!(
            "import os,socket; s=socket.create_connection(('127.0.0.1',{port})); pid=os.fork(); s.sendall(b'C' if pid==0 else b'P'); s.recv(1)"
        );
        let (expire, expired) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let env = crate::Env::new();
            let python = crate::spec::resolve_program("python3").unwrap();
            let spec = ChildSpec {
                program: &python,
                args: vec!["-c".into(), script.into()],
                cwd: Path::new("/"),
                input: b"null",
                env: &env,
            };
            supervise(&spec, async {
                expired.await.unwrap();
                StopReason::TimedOut
            })
            .await
            .unwrap()
        });
        let (mut stream, _) = hexide_testing::await_guarded(listener.accept(), &"process listener")
            .await
            .unwrap();
        let mut ready = [0; 2];
        hexide_testing::await_guarded(stream.read_exact(&mut ready), &"process handshakes")
            .await
            .unwrap();
        ready.sort();
        assert_eq!(&ready, b"CP");
        expire.send(()).unwrap();
        let captured = task.await.unwrap();
        assert!(matches!(captured.outcome, Err((StopReason::TimedOut, _))));
        assert_eq!(
            hexide_testing::await_guarded(stream.read_u8(), &"process stream EOF")
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}
