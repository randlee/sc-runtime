//! EventSink time flush. [REQ-AI-0035, NFR-AI-0001, ANC-008, D6]
//!
//! Stream tests use a paused clock and explicit `advance` calls. They poll
//! `recv` once per step, so idle-runtime auto-advance cannot satisfy an assertion.
//! The SQLite run-loop test resumes the clock before awaiting its real writer.
use super::*;
use crate::adapter::TEXT_FLUSH_DELAY;
use futures::{FutureExt, poll};
use std::{pin::pin, task::Poll, time::Duration};

const MS: fn(u64) -> Duration = Duration::from_millis;

fn text(text: &str) -> BackendEvent {
    BackendEvent::TextDelta { text: text.into() }
}

#[test]
fn the_flush_delay_is_100_ms() {
    assert_eq!(TEXT_FLUSH_DELAY, MS(100));
}

#[tokio::test(start_paused = true)]
async fn short_text_is_delivered_at_100_ms_and_not_at_99_ms() {
    let (sink, mut stream) = event_channel();
    sink.send(text("hello")).unwrap();
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(99)).await;
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1)).await;
    assert_eq!(poll!(recv.as_mut()), Poll::Ready(Some(text("hello"))));
}

#[tokio::test(start_paused = true)]
async fn the_deadline_runs_from_the_first_unflushed_text_and_later_text_does_not_extend_it() {
    let (sink, mut stream) = event_channel();
    sink.send(text("a")).unwrap();
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(50)).await;
    sink.send(text("b")).unwrap();
    tokio::time::advance(MS(49)).await;
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1)).await;
    assert_eq!(poll!(recv.as_mut()), Poll::Ready(Some(text("ab"))));
}

#[tokio::test(start_paused = true)]
async fn a_flush_starts_a_fresh_deadline_for_the_next_text() {
    let (sink, mut stream) = event_channel();
    sink.send(text("a")).unwrap();
    {
        let mut recv = pin!(stream.recv());
        assert!(poll!(recv.as_mut()).is_pending());
        tokio::time::advance(MS(100)).await;
        assert_eq!(poll!(recv.as_mut()), Poll::Ready(Some(text("a"))));
    }
    sink.send(text("b")).unwrap();
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(99)).await;
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1)).await;
    assert_eq!(poll!(recv.as_mut()), Poll::Ready(Some(text("b"))));
}

#[tokio::test(start_paused = true)]
async fn four_kib_flushes_at_once_and_leaves_no_stray_timer() {
    let (sink, mut stream) = event_channel();
    let block = "x".repeat(4096);
    sink.send(text(&block)).unwrap();
    assert_eq!(stream.recv().now_or_never(), Some(Some(text(&block))));
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1000)).await;
    assert!(poll!(recv.as_mut()).is_pending());
}

#[tokio::test(start_paused = true)]
async fn text_precedes_a_non_text_event_with_no_time_passing() {
    let (sink, mut stream) = event_channel();
    sink.send(text("before")).unwrap();
    sink.send(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    assert_eq!(stream.recv().now_or_never(), Some(Some(text("before"))));
    assert_eq!(
        stream.recv().now_or_never(),
        Some(Some(BackendEvent::Finished(RunOutcome::Completed)))
    );
    // The flush left no pending text for the deadline to deliver.
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1000)).await;
    assert!(poll!(recv.as_mut()).is_pending());
}

#[tokio::test(start_paused = true)]
async fn queued_events_precede_text_delivered_by_the_deadline() {
    let (sink, mut stream) = event_channel();
    let block = "x".repeat(4096);
    sink.send(text(&block)).unwrap();
    sink.send(text("tail")).unwrap();
    tokio::time::advance(MS(100)).await;
    assert_eq!(stream.recv().now_or_never(), Some(Some(text(&block))));
    assert_eq!(stream.recv().now_or_never(), Some(Some(text("tail"))));
}

#[tokio::test(start_paused = true)]
async fn the_stream_ends_when_every_sink_is_dropped_even_with_a_deadline_armed() {
    let (sink, mut stream) = event_channel();
    sink.send(text("lost")).unwrap();
    drop(sink);
    assert_eq!(stream.recv().now_or_never(), Some(None));
}

// Through the run loop: `drive` awaits `recv` for the whole run, so the time
// flush bounds the delay to the event log (D6).
//
// The sqlite layer sets a 30-minute deadline timer on every read and write, so
// a paused clock that meets an idle runtime (any database await) auto-advances
// past it and fails the call. The clock is therefore paused only across the
// steps that never park the runtime (emit, advance, poll) and resumed before the
// first database await. Presence is observed through the `Notify` the run loop
// signals after each commit, then read back with `events_after`. Absence before
// 100 ms cannot be observed here (no commit can finish while the clock is paused
// and the runtime never parks), so the stream tests above own that assertion.
#[tokio::test]
async fn run_loop_commits_short_text_once_the_clock_reaches_100_ms() {
    let _guard = hexide_testing::HangGuard::new();
    let (_dir, db) = database();
    let fixture = FixtureAdapter::new(Vec::new());
    let ai = service(db, fixture.clone()).await;
    let id = create(&ai).await.session_id;
    ai.send(send(id, "r1", "question")).await.unwrap();
    let changed = ai.slot(id).lock().await.changed.clone();
    // Consume any permit stored before the text exists.
    changed.notified().now_or_never();
    let mut committed = pin!(changed.notified());
    committed.as_mut().enable();
    tokio::time::pause();
    fixture.emit(text("short reply")).unwrap();
    tokio::time::advance(TEXT_FLUSH_DELAY).await;
    tokio::time::resume();
    committed.await;
    let rows = events(&ai, id).await;
    assert!(rows.iter().any(|row| matches!(
        &row.payload,
        EventPayload::TextDelta { text } if text == "short reply"
    )));
    fixture
        .emit(BackendEvent::Finished(RunOutcome::Completed))
        .unwrap();
    wait(&ai, id, |snapshot| {
        snapshot.runs[0].state == RunState::Completed
    })
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_waiting_receiver_is_woken_when_text_arms_the_deadline() {
    let (sink, mut stream) = event_channel();
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    sink.send(text("armed after recv")).unwrap();
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(99)).await;
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1)).await;
    assert_eq!(
        poll!(recv.as_mut()),
        Poll::Ready(Some(text("armed after recv")))
    );
}

#[tokio::test(start_paused = true)]
async fn cancelling_recv_preserves_the_first_text_deadline() {
    let (sink, mut stream) = event_channel();
    sink.send(text("retained")).unwrap();
    {
        let mut recv = pin!(stream.recv());
        assert!(poll!(recv.as_mut()).is_pending());
        tokio::time::advance(MS(50)).await;
        assert!(poll!(recv.as_mut()).is_pending());
    }
    let mut recv = pin!(stream.recv());
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(49)).await;
    assert!(poll!(recv.as_mut()).is_pending());
    tokio::time::advance(MS(1)).await;
    assert_eq!(poll!(recv.as_mut()), Poll::Ready(Some(text("retained"))));
}
