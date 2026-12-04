#![cfg(all(feature = "server", unix))]

#[path = "common/hang_guard.rs"]
mod hang_guard;

struct Readable(tokio::sync::Notify);
impl std::task::Wake for Readable {
    fn wake(self: std::sync::Arc<Self>) {
        self.0.notify_one();
    }
}

#[tokio::test]
async fn accept_error_recovers_when_descriptor_capacity_returns() {
    use std::future::Future;
    use std::sync::Arc;
    use std::task::{Context, Waker};

    // Only this owned child exhausts descriptors. Capture into a file so no
    // inherited pipe can hold collection open after the child has been reaped.
    if std::env::var_os("SC_TRANSPORT_ACCEPT_CHILD").is_none() {
        use std::io::{Read, Seek};
        use std::process::Stdio;

        let mut captured = tempfile::tempfile().unwrap();
        let mut child = tokio::process::Command::new("/bin/sh")
            .args([
                "-c",
                "ulimit -n 64 || exit 125; exec \"$@\"",
                "accept-error-child",
            ])
            .arg(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "accept_error_recovers_when_descriptor_capacity_returns",
                "--nocapture",
            ])
            .env_clear()
            .env("SC_TRANSPORT_ACCEPT_CHILD", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::from(captured.try_clone().unwrap()))
            .stderr(Stdio::from(captured.try_clone().unwrap()))
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let result = tokio::time::timeout(hang_guard::HANG_GUARD, child.wait()).await;
        if result.is_err() {
            // kill() also waits: runtime teardown cannot leave the child behind.
            child.kill().await.expect("kill and reap hung accept child");
        }
        captured.rewind().unwrap();
        let mut output = String::new();
        captured.read_to_string(&mut output).unwrap();
        let status = result.expect("owned accept test hung").unwrap();
        assert!(status.success(), "owned accept test failed:\n{output}");
        return;
    }

    let mut listener = sc_transport::bind(&"tcp:127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let endpoint = listener.local_endpoint().unwrap();
    let sc_transport::Endpoint::Tcp(address) = endpoint else {
        panic!("TCP")
    };
    let readable = Arc::new(Readable(tokio::sync::Notify::new()));
    let waker = Waker::from(Arc::clone(&readable));
    let mut context = Context::from_waker(&waker);
    let mut accepting = Box::pin(axum::serve::Listener::accept(&mut listener));
    // Register the listener's readiness witness before any client exists.
    assert!(accepting.as_mut().poll(&mut context).is_pending());
    let _client = tokio::net::TcpStream::connect(address).await.unwrap();
    let mut files = Vec::new();
    loop {
        match std::fs::File::open("/dev/null") {
            Ok(file) => {
                files.push(file);
                assert!(files.len() < 256, "child descriptor limit was not applied");
            }
            Err(error) => {
                assert_eq!(error.raw_os_error(), Some(24), "expected EMFILE: {error}");
                break;
            }
        }
    }
    // This wake means the queued connection is readable. The next poll must
    // attempt accept while EMFILE is active, not merely await reactor readiness.
    readable.0.notified().await;
    assert!(accepting.as_mut().poll(&mut context).is_pending());
    drop(files);
    // Some platforms discard a queued connection on EMFILE. A later client
    // must still connect: the listener may not have closed after the error.
    let _later_client = tokio::net::TcpStream::connect(address).await.unwrap();
    // Poll only on the dependency's readiness/backoff wakes, using real time
    // for native I/O. The parent owns a failure-only guard, not an elapsed assertion.
    loop {
        if accepting.as_mut().poll(&mut context).is_ready() {
            break;
        }
        readable.0.notified().await;
    }
    drop(accepting);
    assert_eq!(listener.local_endpoint().unwrap(), endpoint);
}
