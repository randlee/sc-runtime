#![cfg(feature = "server")]

#[cfg(not(unix))]
#[test]
#[ignore = "requires POSIX ulimit to isolate descriptor exhaustion"]
fn accept_error_recovers_when_descriptor_capacity_returns() {
    panic!("descriptor fault injection requires POSIX ulimit");
}

#[cfg(unix)]
struct Readable(tokio::sync::Notify);
#[cfg(unix)]
impl std::task::Wake for Readable {
    fn wake(self: std::sync::Arc<Self>) {
        self.0.notify_one();
    }
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn accept_error_recovers_when_descriptor_capacity_returns() {
    use std::future::Future;
    use std::sync::Arc;
    use std::task::{Context, Waker};

    // Only the owned child exhausts descriptors. subprocess.run kills and
    // physically reaps it on the hang-only guard, including a broken driver.
    if std::env::var_os("SC_TRANSPORT_ACCEPT_CHILD").is_none() {
        let output = std::process::Command::new("python3")
            .arg("-c")
            .arg("import subprocess, sys; sys.exit(subprocess.run(['sh', '-c', 'ulimit -n 64 || exit 125; exec \"$@\"', 'accept-error-child', *sys.argv[1:]], timeout=1800).returncode)")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "accept_error_recovers_when_descriptor_capacity_returns", "--nocapture"])
            .env("SC_TRANSPORT_ACCEPT_CHILD", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "owned accept test failed:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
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
    // Poll only on the dependency's readiness/backoff wakes. Paused Tokio time
    // drives its timer; the parent owns the real-time hang guard for native I/O.
    loop {
        if accepting.as_mut().poll(&mut context).is_ready() {
            break;
        }
        readable.0.notified().await;
    }
    drop(accepting);
    assert_eq!(listener.local_endpoint().unwrap(), endpoint);
}
