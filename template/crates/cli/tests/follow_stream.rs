//! Real CLI stdout is released by server frames, never by a timer or EOF.
{% if ai %}#![cfg(feature = "ai")]{% else %}#![cfg(any())]{% endif %}

use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

#[tokio::test]
async fn follow_writes_before_completion_and_exits_on_unknown_with_stream_open() {
    let _guard = hexide_testing::HangGuard::new();
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,0)).await.unwrap();
    let endpoint = format!("tcp:{}",listener.local_addr().unwrap());
    let (release, gate) = tokio::sync::oneshot::channel();
    let (finished, done) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = BufReader::new(&mut socket).lines();
        assert_eq!(request.next_line().await.unwrap().unwrap(), "GET /ai/sessions/42/events?cursor=7 HTTP/1.1");
        while !request.next_line().await.unwrap().unwrap().is_empty() {}
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n").await.unwrap();
        let mut gate = Some(gate);
        for (index, kind) in ["text_delta", "outcome_unknown"].into_iter().enumerate() {
            if index == 1 { gate.take().unwrap().await.unwrap(); }
            let seq = index + 8;
            let data = serde_json::json!({"seq":seq,"kind":kind});
            let frame = format!("id: {seq}\nevent: ai.event\ndata: {data}\n\n");
            socket.write_all(format!("{:x}\r\n", frame.len()).as_bytes()).await.unwrap();
            socket.write_all(frame.as_bytes()).await.unwrap();
            socket.write_all(b"\r\n").await.unwrap();
        }
        // No final HTTP chunk: the client must stop on the Unknown event.
        done.await.unwrap();
    });
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_{{project-name}}"))
        .args(["--endpoint",&endpoint,"--json","ai","events-after","--session-id","42","--cursor","7","--follow"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).spawn().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let first: serde_json::Value = serde_json::from_str(&output.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(first,serde_json::json!({"seq":8,"kind":"text_delta"}));
    assert!(child.try_wait().unwrap().is_none());
    release.send(()).unwrap();
    let last: serde_json::Value = serde_json::from_str(&output.next_line().await.unwrap().unwrap()).unwrap();
    assert_eq!(last,serde_json::json!({"seq":9,"kind":"outcome_unknown"}));
    assert!(child.wait().await.unwrap().success());
    assert!(output.next_line().await.unwrap().is_none());
    finished.send(()).unwrap();
    server.await.unwrap();
}
