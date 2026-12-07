use crate::{
    Env, ErrorKind, InvokeError, Job, Output,
    process::{ChildSpec, supervise},
};
use serde::Deserialize;
use serde_json::Value;
use std::{ffi::OsString, path::PathBuf, time::Duration};
use tokio_util::sync::CancellationToken;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProcessSpec {
    pub argv: Vec<String>,
    pub cwd: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PythonSpec {
    script: String,
    #[serde(default)]
    args: Vec<String>,
    cwd: Option<String>,
    interpreter: Option<String>,
}
fn invalid(message: impl Into<String>) -> InvokeError {
    InvokeError::new(ErrorKind::InvalidSpec, message)
}
pub(crate) fn process(spec: &Value) -> Result<ProcessSpec, InvokeError> {
    validate(ProcessSpec::deserialize(spec).map_err(|e| invalid(e.to_string()))?)
}
fn validate(spec: ProcessSpec) -> Result<ProcessSpec, InvokeError> {
    let first = std::path::Path::new(spec.argv.first().map_or("", String::as_str));
    if first.as_os_str().is_empty()
        || (first.is_relative() && first.components().count() > 1)
        || spec.argv.iter().any(|s| s.contains('\0'))
        || spec.cwd.as_ref().is_some_and(|s| s.contains('\0'))
    {
        return Err(invalid(
            "argv[0] must be an absolute path or a bare name, and no argument may contain NUL",
        ));
    }
    Ok(spec)
}
pub(crate) fn python(spec: &Value) -> Result<ProcessSpec, InvokeError> {
    let spec = PythonSpec::deserialize(spec).map_err(|e| invalid(e.to_string()))?;
    if spec.script.is_empty() {
        return Err(invalid("script must not be empty"));
    }
    let mut argv = vec![
        spec.interpreter.unwrap_or_else(|| "python3".into()),
        spec.script,
    ];
    argv.extend(spec.args);
    validate(ProcessSpec {
        argv,
        cwd: spec.cwd,
    })
}
pub(crate) async fn execute(
    job: &Job,
    launch: ProcessSpec,
    input: &Value,
    env: &Env,
    cancel: CancellationToken,
) -> Result<Output, InvokeError> {
    if !(Duration::from_millis(1)..=Duration::from_secs(86400)).contains(&job.timeout) {
        return Err(invalid("timeout must be 1ms..=24h"));
    }
    if env
        .iter()
        .any(|(key, value)| key.is_empty() || key.contains(['=', '\0']) || value.contains('\0'))
    {
        return Err(invalid("invalid environment entry"));
    }
    if cancel.is_cancelled() {
        return Err(InvokeError::new(ErrorKind::Cancelled, "invoke cancelled"));
    }
    let program = resolve_program(&launch.argv[0])
        .map_err(|e| InvokeError::new(ErrorKind::SpawnFailed, e.to_string()))?;
    let cwd = match launch.cwd {
        Some(path) => PathBuf::from(path),
        None => std::env::current_dir().map_err(|e| invalid(e.to_string()))?,
    };
    let input = serde_json::to_vec(input).map_err(|e| invalid(e.to_string()))?;
    let spec = ChildSpec {
        program: &program,
        args: launch.argv[1..].iter().map(OsString::from).collect(),
        cwd: &cwd,
        input: &input,
        env,
    };
    let expiry = stop_reason(job.timeout, cancel);
    let captured = supervise(&spec, expiry)
        .await
        .map_err(|e| InvokeError::new(ErrorKind::SpawnFailed, e.to_string()))?;
    let status = captured
        .outcome
        .map_err(|(kind, message)| InvokeError::new(kind, message))?;
    if !status.success() {
        return Err(InvokeError::new(
            ErrorKind::Exited {
                code: status.code(),
            },
            String::from_utf8_lossy(&captured.stderr.bytes),
        ));
    }
    if captured.stdout.truncated {
        let item = 1 + captured
            .stdout
            .bytes
            .iter()
            .filter(|&&c| c == b'\n')
            .count();
        return Err(InvokeError::new(
            ErrorKind::BadOutput { item },
            "stdout exceeds MAX_OUTPUT_BYTES",
        ));
    }
    output(&captured.stdout.bytes)
}
fn output(stdout: &[u8]) -> Result<Output, InvokeError> {
    stdout
        .split(|&c| c == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
        .map(|(line, bytes)| {
            serde_json::from_slice::<Value>(bytes)
                .ok()
                .filter(Value::is_object)
                .ok_or_else(|| {
                    InvokeError::new(
                        ErrorKind::BadOutput { item: line + 1 },
                        "stdout line must be a JSON object",
                    )
                })
        })
        .collect()
}
pub(crate) fn resolve_program(program: &str) -> std::io::Result<PathBuf> {
    let program = PathBuf::from(program);
    if program.is_absolute() {
        return Ok(program);
    }
    let cwd = std::env::current_dir()?;
    let path = std::env::var_os("PATH").ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "launch PATH unavailable")
    })?;
    for dir in std::env::split_paths(&path) {
        let candidate = cwd.join(dir).join(&program);
        if candidate.is_file() {
            return Ok(candidate);
        }
        #[cfg(windows)]
        for extension in std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
        {
            let candidate = PathBuf::from(format!("{}{extension}", candidate.display()));
            if candidate.is_file() {
                return Ok(candidate);
            }
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "configured executable not found on launch PATH",
    ))
}

async fn stop_reason(timeout: Duration, cancel: CancellationToken) -> ErrorKind {
    match tokio::time::timeout(timeout, cancel.cancelled()).await {
        Ok(()) => ErrorKind::Cancelled,
        Err(_) => ErrorKind::TimedOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{future::Future, task::Poll};
    #[tokio::test(start_paused = true)]
    async fn timeout_checkpoint_and_cancel_have_controlled_inputs() {
        let cancel = CancellationToken::new();
        let expiry = stop_reason(Duration::from_secs(7), cancel);
        tokio::pin!(expiry);
        std::future::poll_fn(|cx| {
            assert!(expiry.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(7)).await;
        assert_eq!(expiry.await, ErrorKind::TimedOut);
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(
            stop_reason(Duration::from_secs(7), cancel).await,
            ErrorKind::Cancelled
        );
        let cancel = CancellationToken::new();
        let both = stop_reason(Duration::from_secs(7), cancel.clone());
        tokio::pin!(both);
        std::future::poll_fn(|cx| {
            assert!(both.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        tokio::time::advance(Duration::from_secs(7)).await;
        cancel.cancel();
        assert_eq!(both.await, ErrorKind::Cancelled);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn one_millisecond_expiry_stops_a_ready_process_tree() {
        use tokio::io::AsyncReadExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let script = format!(
            "import os,socket,struct\ns=socket.create_connection(('127.0.0.1',{port}))\nr,w=os.pipe()\npid=os.fork()\nif pid == 0:\n os.close(r); os.write(w,b'R'); os.close(w); s.recv(1)\nelse:\n os.close(w); assert os.read(r,1)==b'R'; os.close(r); print(os.getpid(),pid,flush=True); s.sendall(struct.pack('!II',os.getpid(),pid)); s.recv(1)"
        );
        let (start, started) = tokio::sync::oneshot::channel();
        let (armed, ready) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            let env = Env::new();
            let python = resolve_program("python3").unwrap();
            let spec = ChildSpec {
                program: &python,
                args: vec!["-c".into(), script.into()],
                cwd: std::path::Path::new("/"),
                input: b"null",
                env: &env,
            };
            supervise(&spec, async {
                started.await.unwrap();
                let expiry = stop_reason(Duration::from_millis(1), CancellationToken::new());
                tokio::pin!(expiry);
                std::future::poll_fn(|cx| {
                    assert!(expiry.as_mut().poll(cx).is_pending());
                    Poll::Ready(())
                })
                .await;
                armed.send(()).unwrap();
                expiry.await
            })
            .await
            .unwrap()
        });
        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(1800), listener.accept())
            .await
            .unwrap()
            .unwrap();
        let mut witnesses = [0; 8];
        tokio::time::timeout(Duration::from_secs(1800), stream.read_exact(&mut witnesses))
            .await
            .unwrap()
            .unwrap();
        let parent = u32::from_be_bytes(witnesses[..4].try_into().unwrap());
        let grandchild = u32::from_be_bytes(witnesses[4..].try_into().unwrap());
        assert!(parent > 0 && grandchild > 0 && parent != grandchild);
        tokio::time::pause();
        start.send(()).unwrap();
        ready.await.unwrap();
        tokio::time::advance(Duration::from_millis(1)).await;
        // Native reaping uses real time after the controlled 1 ms expiry.
        tokio::time::resume();
        let captured = task.await.unwrap();
        assert!(matches!(captured.outcome, Err((ErrorKind::TimedOut, _))));
        assert_eq!(
            stream.read_u8().await.unwrap_err().kind(),
            std::io::ErrorKind::UnexpectedEof
        );
    }
}
