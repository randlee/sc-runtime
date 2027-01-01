mod common;
use hexide_testing::HANG_GUARD;

use sc_transport::{Client, Endpoint, TransportError};
use serde::{Deserialize, Serialize};

fn guarded_client(endpoint: Endpoint) -> Result<Client, sc_error::Error> {
    Client::new_with_test_timeouts(endpoint, HANG_GUARD, HANG_GUARD)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Named {
    name: String,
}

#[tokio::test]
async fn header_names_are_validated_and_valid_headers_are_sent() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let endpoint = Endpoint::Tcp(([127, 0, 0, 1], 0).into());
    for name in ["", "bad name", "bad\nname"] {
        let error = guarded_client(endpoint.clone())
            .unwrap()
            .with_header(name, "value")
            .expect_err("invalid header name");
        assert!(matches!(
            TransportError::of(&error),
            Some(TransportError::Request { .. })
        ));
        assert_eq!(error.code().wire(), "TRANSPORT.REQUEST");
    }
    let error = guarded_client(endpoint)
        .unwrap()
        .with_header("x-valid", "bad\nvalue")
        .expect_err("invalid header value");
    assert!(matches!(
        TransportError::of(&error),
        Some(TransportError::Request { .. })
    ));
    assert_eq!(error.code().wire(), "TRANSPORT.REQUEST");

    hexide_testing::await_guarded(
        async {
            let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
                .await
                .unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut bytes = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let count = stream.read(&mut bytes).await.unwrap();
                    assert_ne!(count, 0, "request ended before its headers");
                    request.extend_from_slice(&bytes[..count]);
                }
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                    )
                    .await
                    .unwrap();
                String::from_utf8(request).unwrap()
            });
            let client = guarded_client(Endpoint::Tcp(address))
                .unwrap()
                .with_header("X-Request-Id", "test-123")
                .unwrap();
            let _: serde_json::Value = client.get("/doc").await.unwrap();
            let request = server.await.unwrap().to_ascii_lowercase();
            assert!(
                request
                    .lines()
                    .any(|line| line.trim() == "x-request-id: test-123"),
                "{request}"
            );
        },
        &"header request hang guard",
    )
    .await;
}

#[cfg(unix)]
fn assert_down(err: &sc_error::Error, endpoint: &Endpoint) {
    match TransportError::of(err) {
        Some(TransportError::DaemonNotRunning { endpoint: got }) => {
            assert_eq!(err.code(), sc_transport::codes::DAEMON_NOT_RUNNING);
            assert_eq!(got, endpoint.to_string());
            let cause = std::error::Error::source(err).unwrap();
            assert!(!cause.to_string().is_empty());
        }
        other => panic!("expected DaemonNotRunning, got {other:?}"),
    }
    let rendered = format!("{err:?}");
    assert!(!rendered.contains("suggested_action"));
    assert!(!rendered.contains("my-app"));
    assert!(!rendered.contains("other-app"));
}

#[cfg(unix)]
async fn uds_endpoint(name: &str) -> (tempfile::TempDir, Endpoint, tokio::net::UnixListener) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    (dir, Endpoint::Uds(path), listener)
}

#[tokio::test]
#[cfg(unix)]
async fn post_and_get_over_uds() {
    let (_dir, endpoint, listener) = uds_endpoint("daemon.sock").await;
    let server = common::spawn_unix(listener);
    let client = guarded_client(endpoint).unwrap();
    let echoed: Named = client
        .post(
            "/echo",
            &Named {
                name: "widget".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(echoed.name, "widget");
    let fixed: Named = client.get("/doc").await.unwrap();
    assert_eq!(fixed.name, "fixed");
    server.abort();
}

#[tokio::test]
async fn post_and_get_over_tcp() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = common::spawn_tcp(listener);
    let client = guarded_client(Endpoint::Tcp(addr)).unwrap();
    let echoed: Named = client
        .post(
            "/echo",
            &Named {
                name: "widget".to_owned(),
            },
        )
        .await
        .unwrap();
    assert_eq!(echoed.name, "widget");
    let fixed: Named = client.get("/doc").await.unwrap();
    assert_eq!(fixed.name, "fixed");
    server.abort();
}

#[tokio::test]
async fn undecodable_body_is_not_daemon_not_running() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = common::spawn_tcp(listener);
    let client = guarded_client(Endpoint::Tcp(addr)).unwrap();
    let err = client.get::<Named>("/bad").await.expect_err("not json");
    match TransportError::of(&err) {
        Some(TransportError::ResponseDecode {
            status,
            ref body_preview,
            ..
        }) => {
            assert_eq!(status, 200);
            assert!(body_preview.contains("not json"), "{body_preview}");
        }
        other => panic!("expected ResponseDecode, got {other:?}"),
    }
    assert!(!matches!(
        TransportError::of(&err),
        Some(TransportError::DaemonNotRunning { .. })
    ));
    assert_eq!(err.code().wire(), "TRANSPORT.RESPONSE_DECODE");
    server.abort();
}

#[tokio::test]
async fn non_success_status_still_deserializes() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = common::spawn_tcp(listener);
    let client = guarded_client(Endpoint::Tcp(addr)).unwrap();
    let body: Named = client.get("/missing").await.unwrap();
    assert_eq!(body.name, "missing");
    server.abort();
}

#[tokio::test]
async fn controlled_expiry_preserves_response_without_applying_request_timeout() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind listener");
    let endpoint = Endpoint::Tcp(listener.local_addr().expect("listener address"));
    let server = common::spawn_tcp(listener);
    let client = guarded_client(endpoint)
        .expect("guarded client")
        .with_request_timeout(std::time::Duration::ZERO);
    let response = hexide_testing::await_guarded(
        client.get_with_test_expiry::<Named>("/doc", std::future::pending()),
        &"response hang guard",
    )
    .await
    .expect("response decoded before controlled expiry");
    assert_eq!(response.name, "fixed");
    server.abort();
    let _ = server.await;
}

#[tokio::test]
async fn hung_route_times_out() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind listener");
    let addr = listener.local_addr().expect("listener address");
    let (entered, observed) = tokio::sync::oneshot::channel();
    let (release, released) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let (mut stream, _) = listener.accept().await.expect("accept request");
        let mut request = [0_u8; 1024];
        assert!(stream.read(&mut request).await.expect("read request") > 0);
        entered.send(()).unwrap();
        let _ = released.await;
    });
    let client = guarded_client(Endpoint::Tcp(addr)).expect("guarded client");
    let (expire, expired) = tokio::sync::oneshot::channel();
    let request = tokio::spawn(async move {
        client
            .get_with_test_expiry::<Named>("/hang", async {
                let _ = expired.await;
            })
            .await
    });
    hexide_testing::await_guarded(observed, &"server entry guard")
        .await
        .expect("server entry");
    expire.send(()).unwrap();
    let error = hexide_testing::await_guarded(request, &"request guard")
        .await
        .expect("request task")
        .expect_err("hung route");
    assert!(
        matches!(
            TransportError::of(&error),
            Some(TransportError::TimedOut { .. })
        ),
        "{error:?}"
    );
    assert_eq!(error.code().wire(), "TRANSPORT.TIMED_OUT");
    release.send(()).unwrap();
    hexide_testing::await_guarded(server, &"server guard")
        .await
        .expect("server task");
}

#[tokio::test]
#[cfg(unix)]
async fn missing_socket_is_daemon_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = Endpoint::Uds(dir.path().join("missing.sock"));
    let client = guarded_client(endpoint.clone()).unwrap();
    let err = client.get::<Named>("/doc").await.expect_err("missing");
    assert_down(&err, &endpoint);
    let again = guarded_client(endpoint.clone()).unwrap();
    let second = again.get::<Named>("/doc").await.expect_err("missing again");
    assert_down(&second, &endpoint);
}

#[tokio::test]
#[cfg(unix)]
async fn stale_socket_is_daemon_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stale.sock");
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    drop(listener);
    let endpoint = Endpoint::Uds(path);
    let client = guarded_client(endpoint.clone()).unwrap();
    let err = client.get::<Named>("/doc").await.expect_err("stale");
    assert_down(&err, &endpoint);
}

#[tokio::test]
#[cfg(unix)]
async fn directory_path_is_a_connect_failure() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-socket");
    std::fs::create_dir(&path).unwrap();
    let endpoint = Endpoint::Uds(path);
    let client = guarded_client(endpoint).unwrap();
    let err = client.get::<Named>("/doc").await.expect_err("directory");
    assert!(
        matches!(
            TransportError::of(&err),
            Some(TransportError::Request { .. } | TransportError::DaemonNotRunning { .. })
        ),
        "{err:?}"
    );
    assert_ne!(err.code().wire(), "TRANSPORT.RESPONSE_DECODE");
}

#[tokio::test]
async fn body_read_reset_is_not_response_decode() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buf = [0_u8; 1024];
        let _ = stream.read(&mut buf).await;
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n")
            .await;
        drop(stream);
    });
    let endpoint = Endpoint::Tcp(addr);
    let client = guarded_client(endpoint).unwrap();
    let err = client.get::<Named>("/doc").await.expect_err("reset");
    assert!(
        !matches!(
            TransportError::of(&err),
            Some(TransportError::ResponseDecode { .. })
        ),
        "{err:?}"
    );
    assert!(
        matches!(
            TransportError::of(&err),
            Some(
                TransportError::Request { .. }
                    | TransportError::TimedOut { .. }
                    | TransportError::DaemonNotRunning { .. }
            )
        ),
        "{err:?}"
    );
    server.abort();
}

#[tokio::test]
async fn get_lines_delivers_each_line_before_eof_with_configured_headers() {
    use futures::StreamExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let _guard = hexide_testing::HangGuard::new();
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let client = guarded_client(Endpoint::Tcp(listener.local_addr().unwrap()))
        .unwrap()
        .with_header("authorization", "Bearer fixture")
        .unwrap()
        .with_request_timeout(std::time::Duration::ZERO);
    let (advance, mut gate) = tokio::sync::mpsc::channel(1);
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut headers = BufReader::new(&mut socket).lines();
        assert_eq!(
            headers.next_line().await.unwrap().unwrap(),
            "GET /stream?cursor=1 HTTP/1.1"
        );
        let mut authorized = false;
        loop {
            let header = headers.next_line().await.unwrap().unwrap();
            if header.is_empty() {
                break;
            }
            authorized |= header.eq_ignore_ascii_case("authorization: Bearer fixture");
        }
        assert!(authorized);
        socket
            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .await
            .unwrap();
        for chunk in [b"first\r\n\xc3".as_slice(), b"\xa9\n\n", b"last"] {
            gate.recv().await.unwrap();
            socket
                .write_all(format!("{:x}\r\n", chunk.len()).as_bytes())
                .await
                .unwrap();
            socket.write_all(chunk).await.unwrap();
            socket.write_all(b"\r\n").await.unwrap();
        }
        socket.write_all(b"0\r\n\r\n").await.unwrap();
    });
    let lines = client.get_lines("/stream?cursor=1").await.unwrap();
    drop(client);
    let mut lines = std::pin::pin!(lines);
    advance.send(()).await.unwrap();
    assert_eq!(lines.next().await.unwrap().unwrap(), "first");
    advance.send(()).await.unwrap();
    assert_eq!(lines.next().await.unwrap().unwrap(), "é");
    assert_eq!(lines.next().await.unwrap().unwrap(), "");
    advance.send(()).await.unwrap();
    assert_eq!(lines.next().await.unwrap().unwrap(), "last");
    assert!(lines.next().await.is_none());
    server.await.unwrap();
}

#[tokio::test]
async fn get_lines_rejects_status_and_invalid_or_oversized_lines() {
    use axum::{Router, routing::get};
    use futures::StreamExt;

    let _guard = hexide_testing::HangGuard::new();
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let client = guarded_client(Endpoint::Tcp(listener.local_addr().unwrap())).unwrap();
    let app = Router::new()
        .route(
            "/denied",
            get(|| async { (axum::http::StatusCode::FORBIDDEN, "x".repeat(1024)) }),
        )
        .route(
            "/failure",
            get(|| async { (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "failure") }),
        )
        .route("/three", get(|| async { "one\ntwo\nthree\n" }))
        .route("/invalid", get(|| async { vec![0xff_u8, b'\n'] }))
        .route(
            "/long",
            get(|| async { format!("{}\r\n{}\n", "a".repeat(1 << 20), "b".repeat((1 << 20) + 1)) }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let lines = client.get_lines("/three").await.unwrap();
    assert_eq!(
        futures::TryStreamExt::try_collect::<Vec<_>>(lines)
            .await
            .unwrap(),
        ["one", "two", "three"]
    );
    let failure = client.get_lines("/failure").await.err().expect("500");
    assert!(
        matches!(TransportError::of(&failure), Some(TransportError::ResponseDecode {status:500, body_preview}) if body_preview == "failure")
    );
    let denied = client.get_lines("/denied").await.err().expect("403");
    let ordinary = client.get::<Named>("/denied").await.unwrap_err();
    assert_eq!(denied.code(), ordinary.code());
    assert!(
        matches!(TransportError::of(&denied), Some(TransportError::ResponseDecode {status:403, body_preview}) if body_preview == format!("{}...", "x".repeat(512)))
    );
    for path in ["/long", "/invalid"] {
        let mut lines = std::pin::pin!(client.get_lines(path).await.unwrap());
        if path == "/long" {
            assert_eq!(lines.next().await.unwrap().unwrap(), "a".repeat(1 << 20));
        }
        let error = lines.next().await.unwrap().unwrap_err();
        assert_eq!(error.code(), sc_transport::codes::RESPONSE_DECODE);
        assert!(lines.next().await.is_none());
    }
    server.abort();
}

#[cfg(unix)]
#[tokio::test]
async fn get_lines_uses_uds_and_classifies_a_missing_socket() {
    use futures::StreamExt;
    let _guard = hexide_testing::HangGuard::new();
    let (dir, endpoint, listener) = uds_endpoint("lines.sock").await;
    let server = common::spawn_unix(listener);
    let client = guarded_client(endpoint).unwrap();
    let mut lines = std::pin::pin!(client.get_lines("/doc").await.unwrap());
    assert_eq!(lines.next().await.unwrap().unwrap(), r#"{"name":"fixed"}"#);
    assert!(lines.next().await.is_none());
    server.abort();

    let missing = Endpoint::Uds(dir.path().join("missing.sock"));
    let client = guarded_client(missing.clone()).unwrap();
    let err = client
        .get_lines("/doc")
        .await
        .err()
        .expect("missing socket");
    assert_down(&err, &missing);
}
