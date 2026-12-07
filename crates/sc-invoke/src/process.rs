//! Adapted from crates/sc-cron/src/process.rs at f7712de: tree ownership,
//! process-wrap containment, concurrent feed/drain/wait, and OS-bound reaping.
//! Cron logging, inherited environment, TempCwd, and public helpers are removed.
use crate::ErrorKind;
#[cfg(windows)]
use process_wrap::tokio::JobObject;
#[cfg(unix)]
use process_wrap::tokio::ProcessGroup;
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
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
    pub status: Option<ExitStatus>,
    pub stdout: Capped,
    pub stderr: Capped,
    pub stopped: Option<(ErrorKind, String)>,
}
struct Tree {
    child: Box<dyn ChildWrapper>,
    reaped: bool,
}
impl Drop for Tree {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.child.start_kill();
        }
    }
}
pub(crate) async fn supervise(
    spec: &ChildSpec<'_>,
    expiry: impl Future<Output = ErrorKind>,
) -> io::Result<Captured> {
    let mut tree = spawn_tree(spec)?;
    let stdin = tree.child.stdin().take();
    let stdout = tree.child.stdout().take();
    let stderr = tree.child.stderr().take();
    let (mut out, mut err) = (Capped::default(), Capped::default());
    let finished = {
        let io = async {
            let (status, (), out_error, err_error) = tokio::join!(
                tree.child.wait(),
                feed(stdin, spec.input),
                drain(stdout, &mut out),
                drain(stderr, &mut err),
            );
            let status = status?;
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
            let _ = tree.child.start_kill();
            tree.reaped = true;
            Ok(Captured {
                status: Some(status),
                stdout: out,
                stderr: err,
                stopped: None,
            })
        }
        Err(kind) => {
            let message = match reap_killed(&mut tree).await {
                Ok(()) => "invoke stopped".to_owned(),
                Err(error) => format!("invoke stopped; {error}"),
            };
            Ok(Captured {
                status: None,
                stdout: out,
                stderr: err,
                stopped: Some((kind, message)),
            })
        }
    }
}
fn spawn_tree(spec: &ChildSpec<'_>) -> io::Result<Tree> {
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
    command.wrap(KillOnDrop);
    #[cfg(unix)]
    command.wrap(ProcessGroup::leader());
    #[cfg(windows)]
    command.wrap(JobObject);
    Ok(Tree {
        child: command.spawn()?,
        reaped: false,
    })
}
struct ReapTimer {
    cancel: Option<std::sync::mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for ReapTimer {
    fn drop(&mut self) {
        self.cancel.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
async fn reap_killed(tree: &mut Tree) -> io::Result<()> {
    let kill_error = tree.child.start_kill().err();
    let (cancel, cancelled) = std::sync::mpsc::channel();
    let (bound, bounded) = tokio::sync::oneshot::channel();
    let thread = std::thread::Builder::new()
        .name("sc-invoke-reap-bound".into())
        .spawn(move || {
            if matches!(
                cancelled.recv_timeout(std::time::Duration::from_secs(5)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                let _ = bound.send(());
            }
        });
    let thread = match thread {
        Ok(thread) => thread,
        Err(error) => {
            return termination_result(
                kill_error,
                Err(io::Error::other(format!(
                    "reap bound could not start: {error}"
                ))),
            );
        }
    };
    let _timer = ReapTimer {
        cancel: Some(cancel),
        thread: Some(thread),
    };
    let reaped = reap_status(
        async {
            tree.child.wait().await?;
            tree.reaped = true;
            Ok(())
        },
        async {
            let _ = bounded.await;
        },
    )
    .await;
    termination_result(kill_error, reaped)
}
async fn reap_status(
    wait: impl Future<Output = io::Result<()>>,
    bound: impl Future<Output = ()>,
) -> io::Result<()> {
    tokio::select! {
        biased;
        status = wait => status.map_err(|error| io::Error::other(format!("reap failed: {error}"))),
        () = bound => Err(io::Error::new(io::ErrorKind::TimedOut, "child not reaped within 5 seconds")),
    }
}
fn termination_result(kill: Option<io::Error>, reap: io::Result<()>) -> io::Result<()> {
    match (kill, reap) {
        (None, Ok(())) => Ok(()),
        (Some(kill), Ok(())) => Err(io::Error::other(format!("kill failed: {kill}"))),
        (None, Err(reap)) => Err(reap),
        (Some(kill), Err(reap)) => Err(io::Error::other(format!("kill failed: {kill}; {reap}"))),
    }
}

async fn feed(stdin: Option<tokio::process::ChildStdin>, input: &[u8]) {
    let Some(mut stdin) = stdin else { return };
    let _ = stdin.write_all(input).await;
    let _ = stdin.shutdown().await;
}
#[derive(Default)]
pub(crate) struct Capped {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}
async fn drain<R: AsyncRead + Unpin>(pipe: Option<R>, sink: &mut Capped) -> io::Result<()> {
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

    #[tokio::test]
    async fn kill_and_reap_errors_are_named() {
        let error = reap_status(future::pending(), future::ready(()))
            .await
            .unwrap_err();
        assert!(error.to_string().contains("not reaped within 5 seconds"));
        let error = termination_result(Some(io::Error::other("denied")), Err(error)).unwrap_err();
        assert!(error.to_string().contains("kill failed: denied"));
        assert!(error.to_string().contains("not reaped"));
        let error = termination_result(Some(io::Error::other("denied")), Ok(())).unwrap_err();
        assert!(error.to_string().contains("kill failed: denied"));
    }

    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn controlled_timeout_uses_real_native_group_termination_path() {
        use std::time::Duration;
        use tokio::io::AsyncReadExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let script = format!(
            "import os,socket; s=socket.create_connection(('127.0.0.1',{port})); pid=os.fork(); s.sendall(b'C' if pid==0 else b'P'); s.recv(1)"
        );
        let (expire, expired) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let env = crate::Env::new();
            let spec = ChildSpec {
                program: Path::new("/usr/bin/python3"),
                args: vec!["-c".into(), script.into()],
                cwd: Path::new("/"),
                input: b"null",
                env: &env,
            };
            supervise(&spec, async {
                expired.await.unwrap();
                ErrorKind::TimedOut
            })
            .await
            .unwrap()
        });
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(1800), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut ready = [0; 2];
        tokio::time::timeout(Duration::from_secs(1800), stream.read_exact(&mut ready))
            .await
            .unwrap()
            .unwrap();
        ready.sort();
        assert_eq!(&ready, b"CP");
        expire.send(()).unwrap();
        let captured = task.await.unwrap();
        assert!(matches!(captured.stopped, Some((ErrorKind::TimedOut, _))));
        assert!(captured.status.is_none());
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(1800), stream.read_u8())
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::UnexpectedEof
        );
    }
}
