//! Committed-event tail for application-owned SSE routes.
use crate::{Ai, AiStore, Event, EventsAfterRequest, MAX_PAGE, SessionId};
use futures::{Stream, stream};
use sc_error::Error;
use std::collections::VecDeque;
use tokio::{select, sync::broadcast};
use tokio_util::sync::CancellationToken;

struct Tail<S> {
    ai: Ai<S>,
    session: SessionId,
    cursor: u64,
    changes: broadcast::Receiver<SessionId>,
    drain: CancellationToken,
    buffered: VecDeque<Event>,
    #[cfg(test)]
    hooks: TestHooks,
}
#[cfg(test)]
#[derive(Default)]
struct TestHooks {
    idle: Option<tokio::sync::oneshot::Sender<()>>,
    ignored: Option<tokio::sync::oneshot::Sender<()>>,
    hold: Option<tokio::sync::oneshot::Receiver<()>>,
}
impl<S: AiStore> Tail<S> {
    fn new(ai: Ai<S>, session: SessionId, cursor: u64, drain: CancellationToken) -> Self {
        let changes = ai.events.subscribe();
        Self {
            ai,
            session,
            cursor,
            changes,
            drain,
            buffered: VecDeque::new(),
            #[cfg(test)]
            hooks: TestHooks::default(),
        }
    }
    fn into_stream(self) -> impl Stream<Item = Result<Event, Error>> + Send + 'static {
        stream::unfold(Some(self), |state| async move {
            let mut tail = state?;
            loop {
                if let Some(event) = tail.buffered.pop_front() {
                    tail.cursor = event.seq;
                    return Some((Ok(event), Some(tail)));
                }
                if tail.drain.is_cancelled() {
                    return None;
                }
                let page = match tail
                    .ai
                    .events_after(EventsAfterRequest {
                        session_id: tail.session,
                        cursor: tail.cursor,
                        limit: Some(MAX_PAGE),
                    })
                    .await
                {
                    Ok(page) => page,
                    Err(error) => return Some((Err(error), None)),
                };
                tail.buffered = page.events.into();
                if !tail.buffered.is_empty() {
                    continue;
                }
                if tail.drain.is_cancelled() {
                    return None;
                }
                #[cfg(test)]
                if let Some(ready) = tail.hooks.idle.take() {
                    let _ = ready.send(());
                }
                #[cfg(test)]
                if let Some(hold) = tail.hooks.hold.take() {
                    let _ = hold.await;
                }
                loop {
                    select! {
                        () = tail.drain.cancelled() => break,
                        result = tail.changes.recv() => match result {
                            Ok(session) if session != tail.session => {
                                #[cfg(test)]
                                if let Some(ignored) = tail.hooks.ignored.take() {
                                    let _ = ignored.send(());
                                }
                                continue;
                            },
                            Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => break,
                            Err(broadcast::error::RecvError::Closed) => return None,
                        },
                    }
                }
            }
        })
    }
}
impl<S: AiStore> Ai<S> {
    /// Replay committed events after `cursor`, then wait for commits until drain.
    pub fn event_stream(
        &self,
        session: SessionId,
        cursor: u64,
        drain: CancellationToken,
    ) -> impl Stream<Item = Result<Event, Error>> + Send + 'static {
        Tail::new(self.clone(), session, cursor, drain).into_stream()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AdapterRegistry, AiHost, BackendName, CreateRequest, DecisionToken, EventPayload,
        FixtureAdapter, Profile, RequestId, SQLITE_SCHEMA, SendRequest,
    };
    use futures::StreamExt;
    use sc_runtime_db_sqlite::{
        SharedDb, SharedReadPoolConfig, SqliteObservability, SqliteObservabilityEvent,
    };
    use sc_storage::Transactional;
    use std::{collections::BTreeMap, sync::Arc};

    struct Observer;
    impl SqliteObservability for Observer {
        fn emit(&self, _: SqliteObservabilityEvent) -> Result<(), Error> {
            Ok(())
        }
    }
    struct Host;
    impl AiHost for Host {
        fn now_ms(&self) -> i64 {
            1
        }
        fn new_token(&self) -> DecisionToken {
            DecisionToken::new("fixture-token")
        }
    }
    async fn service() -> (tempfile::TempDir, SharedDb, Ai<SharedDb>, SessionId) {
        let dir = tempfile::tempdir().unwrap();
        let db = SharedDb::new(
            dir.path().join("ai.sqlite"),
            Arc::new(Observer),
            SharedReadPoolConfig::default(),
        )
        .unwrap();
        db.apply_schema(SQLITE_SCHEMA).unwrap();
        let name = BackendName::new("fixture");
        let profiles = BTreeMap::from([(
            "local".into(),
            Profile {
                model: None,
                backend: name.clone(),
                launch: sc_invoke::LaunchSpec::default(),
                workspace: None,
                permission: crate::PermissionMode::Ask,
            },
        )]);
        let adapters = AdapterRegistry::new().with(name, Arc::new(FixtureAdapter::default()));
        let ai = Ai::new(
            db.clone(),
            profiles,
            adapters,
            sc_invoke::EnvSources::new(),
            Arc::new(Host),
        )
        .await
        .unwrap();
        let session = ai
            .create(CreateRequest {
                request_id: RequestId::new("create"),
                profile: "local".into(),
                title: None,
            })
            .await
            .unwrap()
            .session_id;
        (dir, db, ai, session)
    }
    async fn seed(db: &SharedDb, session: SessionId, count: usize) {
        db.transaction(move |tx| {
            Box::pin(async move {
                for index in 0..count {
                    let payload = if index == 501 {
                        EventPayload::ApprovalRequested {
                            approval_id: crate::ApprovalId::from(7),
                            kind: crate::ApprovalKind::Command,
                            summary: "pending".into(),
                        }
                    } else {
                        EventPayload::TextDelta {
                            text: index.to_string(),
                        }
                    };
                    crate::store::append_in(tx, session, None, payload, 1).await?;
                }
                Ok(())
            })
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn replay_pages_after_cursor_once_and_flushes_on_drain() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, db, ai, session) = service().await;
        seed(&db, session, 503).await;
        let drain = CancellationToken::new();
        let mut stream = Box::pin(ai.event_stream(session, 1, drain.clone()));
        for expected in 2..=503 {
            assert_eq!(stream.next().await.unwrap().unwrap().seq, expected);
        }
        drain.cancel();
        assert!(stream.next().await.is_none());

        let drain = CancellationToken::new();
        let mut stream = Box::pin(ai.event_stream(session, 1, drain.clone()));
        assert_eq!(stream.next().await.unwrap().unwrap().seq, 2);
        drain.cancel();
        for expected in 3..=501 {
            assert_eq!(stream.next().await.unwrap().unwrap().seq, expected);
        }
        assert!(stream.next().await.is_none());
        let reconnect_drain = CancellationToken::new();
        let mut reconnect = Box::pin(ai.event_stream(session, 501, reconnect_drain.clone()));
        let approval = reconnect.next().await.unwrap().unwrap();
        assert_eq!(approval.seq, 502);
        assert!(
            matches!(approval.payload, EventPayload::ApprovalRequested { approval_id, .. } if approval_id == crate::ApprovalId::from(7))
        );
        assert_eq!(reconnect.next().await.unwrap().unwrap().seq, 503);
        reconnect_drain.cancel();
        assert!(reconnect.next().await.is_none());
    }
    #[tokio::test]
    async fn idle_stream_wakes_after_committed_append() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, _db, ai, session) = service().await;
        let (ready, waiting) = tokio::sync::oneshot::channel();
        let mut tail = Tail::new(ai.clone(), session, 0, CancellationToken::new());
        tail.hooks.idle = Some(ready);
        let mut stream = Box::pin(tail.into_stream());
        let next = tokio::spawn(async move { stream.next().await });
        waiting.await.unwrap();
        ai.send(SendRequest {
            session_id: session,
            request_id: RequestId::new("send"),
            text: "hello".into(),
        })
        .await
        .unwrap();
        let event = next.await.unwrap().unwrap().unwrap();
        assert_eq!(event.seq, 1);
        assert!(matches!(event.payload, EventPayload::UserMessage { ref text } if text == "hello"));
    }
    #[tokio::test]
    async fn another_session_commit_does_not_yield() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, _db, ai, session) = service().await;
        let other = ai
            .create(CreateRequest {
                request_id: RequestId::new("other"),
                profile: "local".into(),
                title: None,
            })
            .await
            .unwrap()
            .session_id;
        let (ready, waiting) = tokio::sync::oneshot::channel();
        let (ignored, filtered) = tokio::sync::oneshot::channel();
        let mut tail = Tail::new(ai.clone(), session, 0, CancellationToken::new());
        tail.hooks.idle = Some(ready);
        tail.hooks.ignored = Some(ignored);
        let mut stream = Box::pin(tail.into_stream());
        let next = tokio::spawn(async move { stream.next().await });
        waiting.await.unwrap();
        ai.send(SendRequest {
            session_id: other,
            request_id: RequestId::new("other-send"),
            text: "other".into(),
        })
        .await
        .unwrap();
        filtered.await.unwrap();
        assert!(!next.is_finished());
        ai.send(SendRequest {
            session_id: session,
            request_id: RequestId::new("own-send"),
            text: "mine".into(),
        })
        .await
        .unwrap();
        let event = next.await.unwrap().unwrap().unwrap();
        assert_eq!(event.session_id, session);
        assert!(matches!(event.payload, EventPayload::UserMessage { ref text } if text == "mine"));
    }
    #[tokio::test]
    async fn lagged_receiver_requeries_persisted_events() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, db, ai, session) = service().await;
        let (ready, waiting) = tokio::sync::oneshot::channel();
        let (release, hold) = tokio::sync::oneshot::channel();
        let mut tail = Tail::new(ai.clone(), session, 0, CancellationToken::new());
        tail.hooks.idle = Some(ready);
        tail.hooks.hold = Some(hold);
        let mut stream = Box::pin(tail.into_stream());
        let next = tokio::spawn(async move { stream.next().await });
        waiting.await.unwrap();
        seed(&db, session, 1).await;
        for _ in 0..257 {
            ai.events.send(SessionId::from(-1)).unwrap();
        }
        release.send(()).unwrap();
        let event = next.await.unwrap().unwrap().unwrap();
        assert_eq!(event.session_id, session);
        assert_eq!(event.seq, 1);
    }
    #[tokio::test]
    async fn drain_ends_an_idle_stream() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, _db, ai, session) = service().await;
        let drain = CancellationToken::new();
        let (ready, waiting) = tokio::sync::oneshot::channel();
        let mut tail = Tail::new(ai.clone(), session, 0, drain.clone());
        tail.hooks.idle = Some(ready);
        let mut stream = Box::pin(tail.into_stream());
        let next = tokio::spawn(async move { stream.next().await });
        waiting.await.unwrap();
        drain.cancel();
        assert!(next.await.unwrap().is_none());
    }
    #[tokio::test]
    async fn missing_session_yields_error_then_ends() {
        let _guard = hexide_testing::HangGuard::new();
        let (_dir, _db, ai, _) = service().await;
        let mut stream =
            Box::pin(ai.event_stream(SessionId(i64::MAX), 0, CancellationToken::new()));
        assert_eq!(
            stream.next().await.unwrap().unwrap_err().code().wire(),
            "AI.SESSION_NOT_FOUND"
        );
        assert!(stream.next().await.is_none());
    }
}
