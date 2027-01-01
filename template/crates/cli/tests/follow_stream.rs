//! Generated CLI `--follow` uses the paged events operation.
#![cfg(feature = "ai")]

use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

async fn read_request(socket: &mut tokio::net::TcpStream) -> (String, serde_json::Value) {
    let mut request = BufReader::new(socket);
    let mut first = String::new();
    request.read_line(&mut first).await.unwrap();
    let mut content_length = 0;
    loop {
        let mut line = String::new();
        request.read_line(&mut line).await.unwrap();
        if line == "\r\n" || line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            content_length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; content_length];
    request.read_exact(&mut body).await.unwrap();
    let value = serde_json::from_slice(&body).unwrap();
    (first, value)
}

async fn write_page(socket: &mut tokio::net::TcpStream, page: serde_json::Value) {
    let body = serde_json::to_vec(&page).unwrap();
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    socket.write_all(response.as_bytes()).await.unwrap();
    socket.write_all(&body).await.unwrap();
}

#[tokio::test]
async fn generated_cli_follow_posts_events_after_with_advancing_cursor() {
    let _guard = hexide_testing::HangGuard::new();
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let endpoint = format!("tcp:{}", listener.local_addr().unwrap());
    let (release_second_page, second_page_released) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let (request, body) = read_request(&mut socket).await;
        assert!(request.starts_with("POST /ops/ai.events_after HTTP/1.1"));
        assert_eq!(body["session_id"], 42);
        assert_eq!(body["cursor"], 7);
        write_page(
            &mut socket,
            serde_json::json!({
                "ok": true,
                "data": {
                    "events": [{"seq": 8, "kind": "text_delta", "data": {"text": "hi"}}],
                    "next_cursor": 8,
                    "has_more": true,
                    "version": 1,
                }
            }),
        )
        .await;
        drop(socket);

        second_page_released.await.unwrap();

        let (mut socket, _) = listener.accept().await.unwrap();
        let (request, body) = read_request(&mut socket).await;
        assert!(request.starts_with("POST /ops/ai.events_after HTTP/1.1"));
        assert_eq!(body["session_id"], 42);
        assert_eq!(body["cursor"], 8);
        write_page(
            &mut socket,
            serde_json::json!({
                "ok": true,
                "data": {
                    "events": [{"seq": 9, "kind": "run_finished", "data": {"state": "succeeded"}}],
                    "next_cursor": 9,
                    "has_more": false,
                    "version": 1,
                }
            }),
        )
        .await;
    });

    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_{{project-name}}"))
        .args([
            "--endpoint",
            &endpoint,
            "--json",
            "ai",
            "events-after",
            "--session-id",
            "42",
            "--cursor",
            "7",
            "--follow",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let first = output.next_line().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&first).unwrap(),
        serde_json::json!({"seq": 8, "kind": "text_delta", "data": {"text": "hi"}})
    );
    assert!(child.try_wait().unwrap().is_none());
    release_second_page.send(()).unwrap();
    let second = output.next_line().await.unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&second).unwrap(),
        serde_json::json!({"seq": 9, "kind": "run_finished", "data": {"state": "succeeded"}})
    );
    let status = child.wait().await.unwrap();
    assert!(status.success());
    server.await.unwrap();
    assert!(output.next_line().await.unwrap().is_none());
}
