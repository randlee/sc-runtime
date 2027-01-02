use super::*;
use crate::{BackendName, Decision, SessionId, event_channel};
use serde_json::Value;
use std::collections::VecDeque;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::{mpsc, oneshot},
};

pub(crate) struct Plan {
    pub chunks: Vec<Vec<u8>>,
    pub disconnected: Option<oneshot::Sender<()>>,
}
impl Plan {
    pub(crate) fn complete(text: &str) -> Self {
        Self {
            chunks: vec![record(text, true)],
            disconnected: None,
        }
    }
}
pub(crate) fn record(text: &str, done: bool) -> Vec<u8> {
    format!(
        "{}\n",
        serde_json::json!({"message":{"content":text},"done":done})
    )
    .into_bytes()
}

pub(crate) struct Stub {
    pub endpoint: String,
    pub requests: mpsc::UnboundedReceiver<Value>,
    cancel: CancellationToken,
    task: JoinHandle<()>,
}
impl Stub {
    pub(crate) async fn new(plans: Vec<Plan>, show_status: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let (requests, rx) = mpsc::unbounded_channel();
        let plans = Arc::new(tokio::sync::Mutex::new(VecDeque::from(plans)));
        let cancel = CancellationToken::new();
        let signal = cancel.clone();
        let task = tokio::spawn(async move {
            loop {
                let socket = tokio::select! {
                    _ = signal.cancelled() => break,
                    result = listener.accept() => result.unwrap().0,
                };
                let requests = requests.clone();
                let plans = plans.clone();
                let signal = signal.clone();
                tokio::spawn(async move {
                    tokio::select! {
                        _ = signal.cancelled() => {},
                        _ = serve(socket, requests, plans, show_status) => {},
                    }
                });
            }
        });
        Self {
            endpoint,
            requests: rx,
            cancel,
            task,
        }
    }
    pub(crate) fn adapter(&self) -> OllamaAdapter {
        OllamaAdapter::new(Some(&self.endpoint)).unwrap()
    }
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.cancel.cancel();
        self.task.abort();
    }
}

async fn serve(
    mut socket: TcpStream,
    requests: mpsc::UnboundedSender<Value>,
    plans: Arc<tokio::sync::Mutex<VecDeque<Plan>>>,
    show_status: u16,
) {
    let mut input = Vec::new();
    let (header, size) = loop {
        let mut byte = [0];
        if socket.read_exact(&mut byte).await.is_err() {
            return;
        }
        input.extend(byte);
        if input.ends_with(b"\r\n\r\n") {
            let header = String::from_utf8(input.clone()).unwrap();
            let size = header
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().unwrap())
                })
                .unwrap_or(0);
            break (header, size);
        }
        assert!(input.len() < 8192);
    };
    let mut body = vec![0; size];
    if socket.read_exact(&mut body).await.is_err() {
        return;
    }
    if header.starts_with("POST /api/show ") {
        let response = format!(
            "HTTP/1.1 {show_status} Status\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"
        );
        let _ = socket.write_all(response.as_bytes()).await;
        return;
    }
    assert!(header.starts_with("POST /api/chat "));
    requests
        .send(serde_json::from_slice(&body).unwrap())
        .unwrap();
    let plan = plans
        .lock()
        .await
        .pop_front()
        .expect("one controlled response per turn");
    if socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n").await.is_err() { return; }
    for chunk in plan.chunks {
        let prefix = format!("{:x}\r\n", chunk.len());
        if socket.write_all(prefix.as_bytes()).await.is_err()
            || socket.write_all(&chunk).await.is_err()
            || socket.write_all(b"\r\n").await.is_err()
        {
            return;
        }
    }
    if let Some(disconnected) = plan.disconnected {
        let mut byte = [0];
        let result = socket.read(&mut byte).await;
        assert!(
            matches!(result, Ok(0) | Err(_)),
            "client closed active HTTP response"
        );
        let _ = disconnected.send(());
    } else {
        let _ = socket.write_all(b"0\r\n\r\n").await;
    }
}

pub(crate) fn profile() -> Profile {
    Profile {
        backend: BackendName::new("ollama"),
        model: Some("fixture-model".into()),
        launch: sc_invoke::LaunchSpec::default(),
        workspace: None,
        permission: crate::PermissionMode::Ask,
    }
}
async fn handle(stub: &Stub) -> Box<dyn AiSessionHandle> {
    stub.adapter()
        .open(SessionBinding {
            session_id: SessionId::from(1),
            profile: profile(),
            native_ref: None,
            env: sc_invoke::JobEnv::default(),
        })
        .await
        .unwrap()
        .handle
}
fn start(id: i64) -> RunStart {
    RunStart {
        run_id: RunId::from(id),
        history: vec![],
        input: "hello".into(),
    }
}

#[tokio::test]
async fn decoder_handles_every_byte_split_and_final_record_without_newline() {
    let bytes = [record("hé🙂", false), record("there", true)].concat();
    for split in 0..=bytes.len() {
        let (sink, mut stream) = event_channel();
        let mut decoder = wire::Decoder::default();
        let first = decoder.push(&bytes[..split], &sink).unwrap();
        let done = first || decoder.push(&bytes[split..], &sink).unwrap();
        assert!(done);
        sink.send(BackendEvent::Finished(RunOutcome::Completed))
            .unwrap();
        assert_eq!(
            stream.recv().await,
            Some(BackendEvent::TextDelta {
                text: "hé🙂there".into()
            })
        );
        assert_eq!(
            stream.recv().await,
            Some(BackendEvent::Finished(RunOutcome::Completed))
        );
    }
    let (sink, mut stream) = event_channel();
    let mut decoder = wire::Decoder::default();
    let mut bytes = record("last", true);
    bytes.pop();
    assert!(!decoder.push(&bytes, &sink).unwrap());
    decoder.eof(&sink).unwrap();
    sink.send(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    assert_eq!(
        stream.recv().await,
        Some(BackendEvent::TextDelta {
            text: "last".into()
        })
    );
}

#[tokio::test]
async fn native_http_stream_finishes_or_marks_unexpected_eof_unknown() {
    let _guard = hexide_testing::HangGuard::new();
    let mut stub = Stub::new(
        vec![
            Plan {
                chunks: vec![record("a", false), record("b", true)],
                disconnected: None,
            },
            Plan {
                chunks: vec![record("partial", false)],
                disconnected: None,
            },
        ],
        200,
    )
    .await;
    let mut handle = handle(&stub).await;
    for (id, text, outcome) in [
        (1, "ab", RunOutcome::Completed),
        (
            2,
            "partial",
            RunOutcome::Failed {
                code: crate::error::OUTCOME_UNKNOWN,
            },
        ),
    ] {
        let (sink, mut stream) = event_channel();
        handle.start_run(start(id), sink).await.unwrap();
        let request = stub.requests.recv().await.unwrap();
        assert_eq!(request["model"], "fixture-model");
        assert_eq!(request["stream"], true);
        assert_eq!(
            stream.recv().await,
            Some(BackendEvent::TextDelta { text: text.into() })
        );
        assert_eq!(stream.recv().await, Some(BackendEvent::Finished(outcome)));
    }
    handle.close().await.unwrap();
}

#[tokio::test]
async fn native_errors_are_typed_and_do_not_expose_payloads() {
    let _guard = hexide_testing::HangGuard::new();
    let missing = Stub::new(vec![], 404).await;
    assert_eq!(
        missing
            .adapter()
            .check(&profile(), &sc_invoke::Env::new())
            .await
            .unwrap_err()
            .code(),
        crate::error::MODEL_MISSING
    );
    let failed = Stub::new(vec![], 500).await;
    assert_eq!(
        failed
            .adapter()
            .check(&profile(), &sc_invoke::Env::new())
            .await
            .unwrap_err()
            .code(),
        crate::error::BACKEND_UNAVAILABLE
    );
    let stub = Stub::new(
        vec![Plan {
            chunks: vec![b"{\"error\":\"private diagnostic\"}\n".to_vec()],
            disconnected: None,
        }],
        200,
    )
    .await;
    let mut handle = handle(&stub).await;
    let (sink, mut stream) = event_channel();
    handle.start_run(start(1), sink).await.unwrap();
    assert_eq!(
        stream.recv().await,
        Some(BackendEvent::Finished(RunOutcome::Failed {
            code: crate::error::BACKEND_UNAVAILABLE
        }))
    );
    assert_eq!(
        handle
            .decide(ApprovalResolution {
                native_request: "none".into(),
                decision: Decision::Approve
            })
            .await
            .unwrap_err()
            .code(),
        crate::error::COMMAND_CONFLICT
    );
}

#[tokio::test]
async fn check_times_out_after_server_receives_request() {
    let _guard = hexide_testing::HangGuard::new();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let (seen, received) = oneshot::channel();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut bytes = [0; 1024];
        assert!(socket.read(&mut bytes).await.unwrap() > 0);
        seen.send(()).unwrap();
        std::future::pending::<()>().await;
    });
    let adapter = OllamaAdapter::new(Some(&endpoint)).unwrap();
    let check =
        tokio::spawn(async move { adapter.check(&profile(), &sc_invoke::Env::new()).await });
    received.await.unwrap();
    tokio::time::pause();
    tokio::time::advance(CHECK_TIMEOUT).await;
    let error = check.await.unwrap().unwrap_err();
    assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<reqwest::Error>()
            .unwrap()
            .is_timeout()
    );
    server.abort();
}

#[tokio::test]
async fn stalled_chat_times_out_after_last_chunk() {
    let _guard = hexide_testing::HangGuard::new();
    let (disconnected, observed) = oneshot::channel();
    let stub = Stub::new(
        vec![Plan {
            chunks: vec![record("partial", false)],
            disconnected: Some(disconnected),
        }],
        200,
    )
    .await;
    use futures::StreamExt;
    use std::future::Future;
    use std::task::Poll;
    let adapter = stub.adapter();
    let response = adapter
        .client
        .post(adapter.url("/api/chat").unwrap())
        .json(&serde_json::json!({"model":"fixture-model"}))
        .send()
        .await
        .unwrap();
    let mut stream = response.bytes_stream();
    assert!(stream.next().await.unwrap().unwrap().starts_with(b"{"));
    tokio::time::pause();
    let (pending, ready) = oneshot::channel();
    let read = tokio::spawn(async move {
        let next = stream.next();
        tokio::pin!(next);
        let mut pending = Some(pending);
        std::future::poll_fn(|cx| match next.as_mut().poll(cx) {
            Poll::Pending => {
                if let Some(pending) = pending.take() {
                    pending.send(()).unwrap();
                }
                Poll::Pending
            }
            Poll::Ready(result) => Poll::Ready(result),
        })
        .await
    });
    ready.await.unwrap();
    tokio::time::advance(READ_TIMEOUT).await;
    assert!(read.await.unwrap().unwrap().unwrap_err().is_timeout());
    observed.await.unwrap();
}

#[test]
fn decoder_keeps_server_error_detail_and_json_cause() {
    let (sink, _) = event_channel();
    let error = wire::Decoder::default()
        .push(b"{\"error\":\"model rejected\"}\n", &sink)
        .unwrap_err();
    assert_eq!(error.code(), crate::error::BACKEND_UNAVAILABLE);
    assert!(
        error
            .fields()
            .details
            .iter()
            .any(|(key, value)| *key == "backend_error" && value.to_json() == "\"model rejected\"")
    );
    let error = wire::Decoder::default()
        .push(b"{bad}\n", &sink)
        .unwrap_err();
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .is::<serde_json::Error>()
    );
}
