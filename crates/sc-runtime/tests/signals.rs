//! Process-signal proofs. They start a daemon only when the isolated-CI marker is set.
#![cfg(feature = "test-util")]

mod common;

#[cfg(unix)]
#[path = "common/child_env.rs"]
mod child_env;

#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::ExitStatus;
#[cfg(unix)]
use std::time::Duration;
#[cfg(unix)]
use tokio::process::Child;

#[cfg(unix)]
use sc_runtime::DaemonConfig;
#[cfg(unix)]
use sc_runtime::testing::DaemonFixture;
#[cfg(unix)]
use utoipa_axum::router::OpenApiRouter;
#[cfg(unix)]
use utoipa_axum::routes;

const CHILD: &str = "SC_RUNTIME_SIGNAL_CHILD";

#[cfg(unix)]
const EPHEMERAL: &str = "SC_RUNTIME_EPHEMERAL_CI";

#[cfg(unix)]
fn refuse_without_isolation() -> bool {
    if std::env::var_os(EPHEMERAL).is_some() {
        false
    } else {
        eprintln!("{EPHEMERAL} is unset; signal test not run");
        true
    }
}

#[cfg(unix)]
#[utoipa::path(get, path = "/slow", responses((status = 200, description = "slow")))]
async fn slow() -> &'static str {
    #[cfg(unix)]
    {
        hold_until_release().await;
    }
    "done"
}

/// Tells the parent the request is in flight, then waits for `release`.
///
/// The wait is one read on the sync socket, so the handler stays inside the
/// request until the parent has delivered the signal.
#[cfg(unix)]
async fn hold_until_release() {
    let path = std::env::var(common::SYNC_SOCK_ENV).expect("sync sock");
    let mut stream = tokio::net::UnixStream::connect(&path)
        .await
        .expect("inflight connect");
    tokio::io::AsyncWriteExt::write_all(&mut stream, b"inflight\n")
        .await
        .expect("inflight");
    tokio::io::AsyncWriteExt::flush(&mut stream)
        .await
        .expect("flush inflight");
    let mut reader = tokio::io::BufReader::new(stream);
    let mut line = String::new();
    let read = tokio::time::timeout(
        common::HANG_GUARD,
        tokio::io::AsyncBufReadExt::read_line(&mut reader, &mut line),
    )
    .await;
    let n = read.expect("release deadline").expect("read release");
    assert!(
        n > 0 && line.starts_with("release"),
        "release line {line:?}"
    );
}

#[cfg(unix)]
fn slow_router(_stores: ()) -> OpenApiRouter {
    OpenApiRouter::new()
        .routes(routes!(slow))
        .route("/events", axum::routing::get(signal_events))
}

#[cfg(unix)]
async fn signal_events() -> axum::response::Sse<
    impl futures_util::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>,
> {
    use futures_util::StreamExt;
    axum::response::Sse::new(
        futures_util::stream::once(async {
            Ok(axum::response::sse::Event::default().data("ready"))
        })
        .chain(futures_util::stream::pending()),
    )
}

#[cfg(unix)]
#[tokio::test]
async fn open_project_sse_client_does_not_hold_sigterm_shutdown() {
    if refuse_without_isolation() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let endpoint = format!("uds:{}", dir.path().join("daemon.sock").display());
    let mut sync = common::ChildSync::bind(dir.path());
    let mut child = ChildGuard::spawn(dir.path(), &endpoint, sync.path());
    expect_sync(
        &mut sync,
        &mut child,
        "ready",
        &endpoint,
        "child never served",
    )
    .await;
    let mut response = http_client(&endpoint)
        .get("http://localhost/events")
        .send()
        .await
        .unwrap();
    let frame = response.chunk().await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&frame).contains("data: ready"));
    child.signal("TERM");
    let status = child.wait_or_kill(common::HANG_GUARD).await;
    assert!(status.success(), "child shutdown failed: {status}");
    assert!(response.chunk().await.unwrap().is_none());
}

/// Non-async child entry. Re-exec must not nest a Tokio runtime inside `#[tokio::test]`.
#[test]
fn child_daemon_main() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("child runtime");
    let ok = runtime.block_on(serve_child()); // allow: child process entry
    std::process::exit(if ok { 0 } else { 1 });
}

#[tokio::test]
#[cfg(unix)]
async fn sigterm_drains_and_releases_the_lock() {
    drive_signal("TERM").await;
}

#[tokio::test]
#[cfg(unix)]
async fn sigint_drains_and_releases_the_lock() {
    drive_signal("INT").await;
}

async fn serve_child() -> bool {
    #[cfg(not(unix))]
    {
        false
    }
    #[cfg(unix)]
    {
        let root = PathBuf::from(std::env::var("SC_RUNTIME_SIGNAL_DIR").expect("dir"));
        let endpoint = std::env::var("SC_RUNTIME_SIGNAL_ENDPOINT").expect("endpoint");
        let sync_sock = PathBuf::from(std::env::var(common::SYNC_SOCK_ENV).expect("sync sock"));
        let endpoint_for_run = endpoint.clone();
        let (bound_tx, bound_rx) = tokio::sync::oneshot::channel();
        let serve = tokio::spawn(async move {
            let mut config = DaemonConfig::default();
            config.transport.instance_root = Some(root);
            config.endpoint_flag = Some(endpoint_for_run);
            sc_runtime::Daemon::builder(&common::app(), &config)
                .stores(|| async { Ok(()) })
                .routes(slow_router)
                .run_with_cleanup_and_bound(
                    move |_| {
                        let _ = bound_tx.send(());
                    },
                    || async {},
                )
                .await
        });
        tokio::time::timeout(common::HANG_GUARD, bound_rx)
            .await
            .expect("listener bound guard")
            .expect("listener bound");
        common::announce_serving(&endpoint, &sync_sock).await;
        matches!(serve.await, Ok(Ok(())))
    }
}

#[cfg(unix)]
struct ChildGuard {
    child: Option<Child>,
}

#[cfg(unix)]
impl ChildGuard {
    fn spawn(dir: &std::path::Path, endpoint: &str, sync_sock: &std::path::Path) -> Self {
        let mut command = child_env::command(std::env::current_exe().expect("exe"));
        command
            .arg("--exact")
            .arg("child_daemon_main")
            .arg("--nocapture")
            .env(EPHEMERAL, "1")
            .env(CHILD, "1")
            .env("SC_RUNTIME_SIGNAL_DIR", dir)
            .env("SC_RUNTIME_SIGNAL_ENDPOINT", endpoint)
            .env(common::SYNC_SOCK_ENV, sync_sock);
        let mut command = tokio::process::Command::from(command);
        command.kill_on_drop(true);
        Self {
            child: Some(command.spawn().expect("spawn")),
        }
    }

    fn signal(&self, signal: &str) {
        let child = self.child.as_ref().expect("child still owned");
        let status = child_env::command("kill")
            .args([
                format!("-{signal}"),
                child.id().expect("child id").to_string(),
            ])
            .status()
            .expect("kill");
        assert!(status.success(), "kill -{signal}");
    }

    async fn wait_or_kill(&mut self, timeout: Duration) -> ExitStatus {
        let child = self.child.as_mut().expect("child still owned");
        let pid = child.id().expect("child id");
        match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => {
                self.child.take();
                status
            }
            Ok(Err(err)) => panic!("wait for child: {err}"),
            Err(_) => {
                child.start_kill().expect("kill timed-out child");
                let status = tokio::time::timeout(common::HANG_GUARD, child.wait())
                    .await
                    .expect("reap guard")
                    .expect("reap child");
                self.child.take();
                panic!("child {pid} did not exit within {timeout:?}; killed ({status})");
            }
        }
    }

    fn try_wait(&mut self) -> Option<ExitStatus> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(Some(status)) => {
                self.child.take();
                Some(status)
            }
            Ok(None) => None,
            Err(err) => panic!("wait for child: {err}"),
        }
    }

    async fn kill_and_reap(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
            tokio::time::timeout(common::HANG_GUARD, child.wait())
                .await
                .expect("killed child reap guard")
                .expect("reap killed child");
        }
    }
}

#[cfg(unix)]
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.start_kill();
        }
    }
}

#[cfg(unix)]
async fn drain_witness(sock: &std::path::Path) -> tokio::io::BufReader<tokio::net::UnixStream> {
    // The idle keep-alive connection closes when axum observes graceful
    // shutdown, while the slow request is still held by the parent.
    let mut witness = tokio::net::UnixStream::connect(&sock)
        .await
        .expect("drain witness connection");
    tokio::io::AsyncWriteExt::write_all(
        &mut witness,
        b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: keep-alive\r\n\r\n",
    )
    .await
    .expect("drain witness request");
    let mut witness = tokio::io::BufReader::new(witness);
    let mut length = None;
    let mut status = false;
    loop {
        let mut line = String::new();
        let count = tokio::time::timeout(
            common::HANG_GUARD,
            tokio::io::AsyncBufReadExt::read_line(&mut witness, &mut line),
        )
        .await
        .expect("witness response guard")
        .expect("witness response");
        assert!(count > 0, "witness closed before response");
        status |= line.starts_with("HTTP/1.1 200 ");
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            assert!(
                !name.eq_ignore_ascii_case("connection")
                    || !value.trim().eq_ignore_ascii_case("close"),
                "witness must remain open"
            );
            if name.eq_ignore_ascii_case("content-length") {
                length = Some(value.trim().parse::<usize>().expect("content length"));
            }
        }
    }
    assert!(status, "witness health request failed");
    let mut body = vec![0; length.expect("health content length")];
    tokio::time::timeout(
        common::HANG_GUARD,
        tokio::io::AsyncReadExt::read_exact(&mut witness, &mut body),
    )
    .await
    .expect("witness body guard")
    .expect("health response body");
    witness
}

#[cfg(unix)]
async fn drive_signal(signal: &str) {
    if refuse_without_isolation() {
        return;
    }
    let dir = tempfile::tempdir().expect("dir");
    let sock = dir.path().join("daemon.sock");
    let endpoint = format!("uds:{}", sock.display());
    let mut sync = common::ChildSync::bind(dir.path());
    let mut child = ChildGuard::spawn(dir.path(), &endpoint, sync.path());
    expect_sync(
        &mut sync,
        &mut child,
        "ready",
        &endpoint,
        "child daemon did not answer /health",
    )
    .await;
    let client = http_client(&endpoint);
    let mut request = tokio::spawn({
        let endpoint = endpoint.clone();
        async move {
            client
                .get(request_url(&endpoint))
                .send()
                .await?
                .text()
                .await
        }
    });
    let mut inflight = expect_sync(
        &mut sync,
        &mut child,
        "inflight",
        &endpoint,
        "request never reached the handler",
    )
    .await;
    let mut witness = drain_witness(&sock).await;
    child.signal(signal);
    let mut byte = [0_u8; 1];
    let count = tokio::time::timeout(
        common::HANG_GUARD,
        tokio::io::AsyncReadExt::read(&mut witness, &mut byte),
    )
    .await
    .expect("drain witness guard")
    .expect("drain witness read");
    assert_eq!(count, 0, "unexpected data on drain witness");
    tokio::io::AsyncWriteExt::write_all(&mut inflight, b"release\n")
        .await
        .expect("release");
    tokio::io::AsyncWriteExt::flush(&mut inflight)
        .await
        .expect("flush release");
    let body = match tokio::time::timeout(common::HANG_GUARD, &mut request).await {
        Ok(Ok(Ok(body))) => body,
        failure => {
            request.abort();
            child.kill_and_reap().await;
            panic!("drain response failed after stopping and reaping the child: {failure:?}");
        }
    };
    assert_eq!(body, "done");
    let finished = child.wait_or_kill(common::HANG_GUARD).await;
    assert!(finished.success(), "child status {finished}");
    assert!(!sock.exists(), "socket file remains");
    let later = sc_transport::Client::new(endpoint.parse().expect("endpoint"))
        .expect("client")
        .get::<String>("/slow")
        .await;
    assert!(later.is_err(), "listener still accepts");
    let mut restarted = DaemonConfig::default();
    restarted.transport.instance_root = Some(dir.path().to_path_buf());
    restarted.endpoint_flag = Some(format!("uds:{}", sock.display()));
    let fixture = DaemonFixture::start_with(
        sc_runtime::Daemon::builder(&common::app(), &(restarted))
            .stores(|| async { Ok(()) })
            .routes(slow_router),
        || async {},
    )
    .await
    .expect("restart");
    fixture.shutdown().await.expect("restart shutdown");
}

#[cfg(unix)]
fn http_client(endpoint: &str) -> reqwest::Client {
    let parsed: sc_transport::Endpoint = endpoint.parse().expect("endpoint");
    common::http(&parsed)
}

#[cfg(unix)]
async fn expect_sync(
    sync: &mut common::ChildSync,
    child: &mut ChildGuard,
    expected: &str,
    endpoint: &str,
    failure: &str,
) -> tokio::net::UnixStream {
    match sync.expect_line(expected, common::CHILD_SYNC_BUDGET).await {
        Ok(stream) => stream,
        Err(err) => {
            if let Some(status) = child.try_wait() {
                panic!("{failure} at {endpoint}: child exited {status} ({err})");
            }
            child.kill_and_reap().await;
            panic!("{failure} at {endpoint} ({err})");
        }
    }
}

#[cfg(unix)]
fn request_url(endpoint: &str) -> String {
    let parsed: sc_transport::Endpoint = endpoint.parse().expect("endpoint");
    common::url(&parsed, "/slow")
}
