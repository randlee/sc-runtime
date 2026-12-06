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
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub stopped: Option<ErrorKind>,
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
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let finished = {
        let io = async {
            let (status, (), out_error, err_error) = tokio::join!(
                tree.child.wait(),
                feed(stdin, spec.input),
                drain(stdout, &mut out, usize::MAX),
                drain(stderr, &mut err, 4096),
            );
            Ok::<_, io::Error>((status?, out_error?.or(err_error?)))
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
            let (status, _) = result?;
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
            reap_killed(&mut tree).await?;
            Ok(Captured {
                status: None,
                stdout: out,
                stderr: err,
                stopped: Some(kind),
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
    tree.child.start_kill()?;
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
        })?;
    let _timer = ReapTimer {
        cancel: Some(cancel),
        thread: Some(thread),
    };
    tokio::select! {
        biased;
        status = tree.child.wait() => { status?; tree.reaped = true; Ok(()) },
        _ = bounded => Err(io::Error::new(io::ErrorKind::TimedOut, "killed child could not be reaped")),
    }
}
async fn feed(stdin: Option<tokio::process::ChildStdin>, input: &[u8]) {
    let Some(mut stdin) = stdin else { return };
    let _ = stdin.write_all(input).await;
    let _ = stdin.shutdown().await;
}
async fn drain<R: AsyncRead + Unpin>(
    pipe: Option<R>,
    sink: &mut Vec<u8>,
    cap: usize,
) -> io::Result<Option<()>> {
    let Some(mut pipe) = pipe else {
        return Ok(None);
    };
    let mut chunk = vec![0_u8; 8 * 1024];
    loop {
        match pipe.read(&mut chunk).await {
            Ok(0) => return Ok(None),
            Ok(n) => sink.extend_from_slice(&chunk[..n.min(cap.saturating_sub(sink.len()))]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}
