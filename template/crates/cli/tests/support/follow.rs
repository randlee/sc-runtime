//! Deterministic tests for the paged `events_after` follow loop.
use super::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

fn response(events: Vec<Value>, next_cursor: u64, has_more: bool) -> Value {
    serde_json::json!({
        "ok": true,
        "data": {
            "events": events,
            "next_cursor": next_cursor,
            "has_more": has_more,
        }
    })
}

fn event(seq: u64, kind: &str) -> Value {
    serde_json::json!({"seq": seq, "kind": kind})
}

#[tokio::test(start_paused = true)]
async fn follow_polls_pages_with_advancing_cursor_and_stops_on_terminal_event() {
    let pages = Arc::new(Mutex::new(VecDeque::from([
        response(vec![event(5, "text_delta")], 5, true),
        response(Vec::new(), 5, false),
        response(vec![event(6, "run_finished")], 6, false),
    ])));
    let cursors = Arc::new(Mutex::new(Vec::new()));
    let mut output = Vec::new();
    let started = tokio::time::Instant::now();

    let result = follow_pages(4, std::time::Duration::from_secs(1), &mut output, {
        let pages = pages.clone();
        let cursors = cursors.clone();
        move |cursor| {
            cursors.lock().unwrap().push(cursor);
            let page = pages.lock().unwrap().pop_front().expect("scripted page");
            async move { Ok(page) }
        }
    })
    .await;

    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
    assert_eq!(started.elapsed(), std::time::Duration::from_secs(1));
    assert_eq!(*cursors.lock().unwrap(), [4, 5, 5]);
    let output = String::from_utf8(output).unwrap();
    let events: Vec<Value> = output
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events, [event(5, "text_delta"), event(6, "run_finished")]);
    assert!(pages.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn follow_reads_another_page_immediately_when_server_reports_more() {
    let pages = Arc::new(Mutex::new(VecDeque::from([
        response(vec![event(8, "text_delta")], 8, true),
        response(vec![event(9, "outcome_unknown")], 9, false),
    ])));
    let cursors = Arc::new(Mutex::new(Vec::new()));
    let mut output = Vec::new();
    let started = tokio::time::Instant::now();

    let result = follow_pages(7, std::time::Duration::from_secs(1), &mut output, {
        let pages = pages.clone();
        let cursors = cursors.clone();
        move |cursor| {
            cursors.lock().unwrap().push(cursor);
            let page = pages.lock().unwrap().pop_front().expect("scripted page");
            async move { Ok(page) }
        }
    })
    .await;

    assert_eq!(result.unwrap(), ExitCode::SUCCESS);
    assert_eq!(started.elapsed(), std::time::Duration::ZERO);
    assert_eq!(*cursors.lock().unwrap(), [7, 8]);
}
