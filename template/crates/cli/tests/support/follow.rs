//! SSE follow is driven by frames and writer flush acknowledgements, never time.
use super::*;
use std::io::Write;
use std::sync::{Arc, Mutex};

struct Capture {
    bytes: Arc<Mutex<Vec<u8>>>,
    flushed: Option<tokio::sync::oneshot::Sender<()>>,
}
impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(signal) = self.flushed.take() {
            let _ = signal.send(());
        }
        Ok(())
    }
}
fn frame(seq: u64, kind: &str) -> String {
    let data = serde_json::json!({"seq":seq,"kind":kind});
    format!("id: {seq}\nevent: ai.event\ndata: {data}\n\n")
}
fn send(tx: &tokio::sync::mpsc::UnboundedSender<Result<String, sc_error::Error>>, frame: &str) {
    for line in frame.split('\n') {
        tx.send(Ok(line.into())).unwrap();
    }
}

#[tokio::test]
async fn follow_flushes_a_nonterminal_event_before_the_terminal_is_available() {
    let _guard = hexide_testing::HangGuard::new();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let lines = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|line| (line, rx))
    });
    let (flushed, ready) = tokio::sync::oneshot::channel();
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let mut output = Capture {
        bytes: bytes.clone(),
        flushed: Some(flushed),
    };
    let task = tokio::spawn(async move { follow_events(lines, 0, &mut output).await });
    send(&tx, &frame(1, "text_delta"));
    ready.await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes.lock().unwrap()).unwrap(),
        serde_json::json!({"kind":"text_delta","seq":1})
    );
    assert!(bytes.lock().unwrap().ends_with(b"\n"));
    assert!(!task.is_finished());
    send(&tx, &frame(2, "run_finished"));
    assert_eq!(task.await.unwrap().unwrap(), ExitCode::SUCCESS);
    assert_eq!(
        String::from_utf8(bytes.lock().unwrap().clone())
            .unwrap()
            .lines()
            .count(),
        2
    );
}

#[tokio::test]
async fn follow_ends_on_unknown_recovery_without_run_finished_or_eof() {
    let _guard = hexide_testing::HangGuard::new();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let lines = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|line| (line, rx))
    });
    send(&tx, &frame(9, "outcome_unknown"));
    let mut output = Vec::new();
    assert_eq!(
        follow_events(lines, 0, &mut output).await.unwrap(),
        ExitCode::SUCCESS
    );
    assert!(
        String::from_utf8(output)
            .unwrap()
            .contains("outcome_unknown")
    );
    drop(tx); // The producer was still open when the follower ended.
}

#[tokio::test]
async fn follow_decodes_multiline_sse_and_omits_events_at_the_resume_cursor() {
    let _guard = hexide_testing::HangGuard::new();
    let input = [
        ": heartbeat\n\nevent: extension\ndata: not JSON\n\n",
        &frame(7, "text_delta"),
        "id: 8\nevent: ai.event\ndata: {\"seq\":8,\ndata: \"kind\":\"run_finished\"}\n\n",
    ]
    .concat();
    let lines = futures_util::stream::iter(input.split('\n').map(|line| Ok(line.into())));
    let mut output = Vec::new();
    follow_events(lines, 7, &mut output).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&output).unwrap(),
        serde_json::json!({"kind":"run_finished","seq":8})
    );
    assert_eq!(String::from_utf8(output).unwrap().lines().count(), 1);
}

struct BrokenOutput;
impl Write for BrokenOutput {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "controlled output failure",
        ))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[tokio::test]
async fn follow_reports_malformed_data_early_eof_and_output_failure_with_sources() {
    let _guard = hexide_testing::HangGuard::new();
    for input in [
        "event: ai.event\ndata: {\n\n",
        "event: ai.event\ndata:\n\n",
        "",
    ] {
        let lines = futures_util::stream::iter(input.split('\n').map(|line| Ok(line.into())));
        let error = follow_events(lines, 0, &mut Vec::new()).await.unwrap_err();
        assert_eq!(error.code(), codes::FOLLOW_FAILED);
        assert_eq!(error.class().name(), "UNAVAILABLE");
        assert!(std::error::Error::source(&error).is_some());
    }
    let input = frame(1, "run_finished");
    let lines = futures_util::stream::iter(input.split('\n').map(|line| Ok(line.into())));
    let error = follow_events(lines, 0, &mut BrokenOutput)
        .await
        .unwrap_err();
    assert_eq!(error.code(), codes::FOLLOW_FAILED);
    assert_eq!(error.class().name(), "UNAVAILABLE");
    assert!(
        std::error::Error::source(&error)
            .unwrap()
            .to_string()
            .contains("controlled output failure")
    );
}
