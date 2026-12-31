//! Phase N scratch writer. Publish or dispatch only after append returns Ok.
use super::{E, Observer, SharedDb, SharedReadPoolConfig, StorageRow, V};
use sc_storage::{Dir, Filter, Query, Reader, Transactional, Tx, codes};
use std::sync::Arc;
use tokio::sync::oneshot;

#[derive(Debug, PartialEq)]
struct Event {
    session: i64,
    seq: i64,
    body: String,
}

impl StorageRow for Event {
    const TABLE: &'static str = "events";
    const COLUMNS: &'static [&'static str] = &["session", "seq", "body"];
    const KEY_COLUMNS: &'static [&'static str] = &["session", "seq"];

    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Integer(self.session),
            V::Integer(self.seq),
            V::Text(self.body.clone()),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, E> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Integer(session), V::Integer(seq), V::Text(body)]) => {
                Ok(Self { session, seq, body })
            }
            _ => Err(codes::schema_mismatch("invalid event")),
        }
    }
}

#[derive(Debug, PartialEq)]
struct Projection {
    session: i64,
    last_seq: i64,
    latest: String,
}

impl StorageRow for Projection {
    const TABLE: &'static str = "sessions";
    const COLUMNS: &'static [&'static str] = &["session", "last_seq", "latest"];
    const KEY_COLUMNS: &'static [&'static str] = &["session"];

    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Integer(self.session),
            V::Integer(self.last_seq),
            V::Text(self.latest.clone()),
        ])
    }

    fn decode(values: Vec<V>) -> Result<Self, E> {
        match <[V; 3]>::try_from(values) {
            Ok([V::Integer(session), V::Integer(last_seq), V::Text(latest)]) => Ok(Self {
                session,
                last_seq,
                latest,
            }),
            _ => Err(codes::schema_mismatch("invalid session")),
        }
    }
}

async fn append_in(tx: &mut impl Tx, session: i64, body: String) -> Result<i64, E> {
    let last = tx
        .get::<Projection>(&[V::Integer(session)])
        .await?
        .map_or(0, |p| p.last_seq);
    let seq = last
        .checked_add(1)
        .ok_or_else(|| codes::invalid("sequence exhausted"))?;
    tx.insert(&Event {
        session,
        seq,
        body: body.clone(),
    })
    .await?;
    tx.upsert(&Projection {
        session,
        last_seq: seq,
        latest: body,
    })
    .await?;
    Ok(seq)
}

async fn append(db: &SharedDb, session: i64, body: &str) -> Result<i64, E> {
    db.transaction(|tx| Box::pin(append_in(tx, session, body.to_owned())))
        .await
}

fn database() -> (tempfile::TempDir, SharedDb) {
    let dir = tempfile::tempdir().unwrap();
    let db = SharedDb::new(
        dir.path().join("sessions.sqlite"),
        Arc::new(Observer),
        SharedReadPoolConfig::default(),
    )
    .unwrap();
    db.apply_schema(
        "CREATE TABLE events(session INTEGER NOT NULL, seq INTEGER NOT NULL,
            body TEXT NOT NULL, PRIMARY KEY(session, seq));
         CREATE TABLE sessions(session INTEGER PRIMARY KEY, last_seq INTEGER NOT NULL,
            latest TEXT NOT NULL CHECK(length(latest) > 0));",
    )
    .unwrap();
    (dir, db)
}

async fn assert_history(db: &SharedDb, session: i64, expected: &[&str]) {
    let query = Query::new(Filter::all().eq("session", V::Integer(session))).order("seq", Dir::Asc);
    let events = Reader::<Event>::select(db, &query).await.unwrap();
    assert_eq!(events.len(), expected.len());
    for (seq, (event, body)) in (1_i64..).zip(events.iter().zip(expected)) {
        assert_eq!(
            (event.session, event.seq, event.body.as_str()),
            (session, seq, *body)
        );
    }
    let projection = Reader::<Projection>::get(db, &[V::Integer(session)])
        .await
        .unwrap();
    assert_eq!(
        projection,
        expected.last().map(|body| Projection {
            session,
            last_seq: i64::try_from(expected.len()).unwrap(),
            latest: (*body).to_owned()
        })
    );
}

#[tokio::test]
async fn projection_rejection_rolls_back_event_and_reuses_sequence() {
    let (_dir, db) = database();
    assert_eq!(append(&db, 1, "seed").await.unwrap(), 1);
    // Only the projection rejects an empty body, after the event insert.
    assert_eq!(
        append(&db, 1, "").await.unwrap_err().code(),
        codes::CONSTRAINT
    );
    assert_history(&db, 1, &["seed"]).await;
    assert_eq!(append(&db, 1, "next").await.unwrap(), 2);
    assert_history(&db, 1, &["seed", "next"]).await;
}

#[tokio::test]
async fn queued_append_commits_before_conflict_replay_without_gaps() {
    let (_dir, db) = database();
    assert_eq!(append(&db, 1, "seed").await.unwrap(), 1);
    assert_eq!(append(&db, 2, "independent").await.unwrap(), 1);

    // Test-only fault injection around the same producer. Hold the writer after
    // both writes until the competing BEGIN is queued on the shared bridge.
    let (staged, ready) = oneshot::channel();
    let (release, queued) = oneshot::channel();
    let mut first = Some((staged, queued));
    let retrying = db.transaction(move |tx| {
        let gate = first.take();
        Box::pin(async move {
            let seq = append_in(tx, 1, "replayed".into()).await?;
            if let Some((staged, queued)) = gate {
                staged.send(seq).unwrap();
                queued.await.unwrap();
                return Err(codes::write_conflict("injected after both writes"));
            }
            Ok(seq)
        })
    });
    let competing = async {
        assert_eq!(ready.await.unwrap(), 2);
        assert_history(&db, 1, &["seed"]).await;
        let mut next = std::pin::pin!(append(&db, 1, "queued"));
        // The bridge is occupied. Drive the enqueue explicitly, without
        // relying on task scheduling, then let the first attempt roll back.
        assert!(futures::poll!(tokio::task::unconstrained(&mut next)).is_pending());
        release.send(()).unwrap();
        next.await
    };
    let (replayed, queued) = tokio::join!(retrying, competing);
    assert_eq!(queued.unwrap(), 2);
    assert_eq!(replayed.unwrap(), 3);
    assert_history(&db, 1, &["seed", "queued", "replayed"]).await;
    assert_history(&db, 2, &["independent"]).await;
}

#[tokio::test]
async fn concurrent_first_appends_number_each_session_independently() {
    let (_dir, db) = database();
    let inputs = [(1, "a"), (2, "x"), (1, "b"), (2, "y"), (1, "c")];
    let mut committed = futures::future::join_all(inputs.into_iter().map(|(session, body)| {
        let db = db.clone();
        async move { (session, append(&db, session, body).await.unwrap(), body) }
    }))
    .await;
    // Check every receipt against the log without assuming a winner.
    committed.sort_unstable();
    assert_eq!(
        committed
            .iter()
            .map(|&(s, n, _)| (s, n))
            .collect::<Vec<_>>(),
        [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]
    );
    for session in [1, 2] {
        let bodies: Vec<_> = committed
            .iter()
            .filter(|r| r.0 == session)
            .map(|r| r.2)
            .collect();
        assert_history(&db, session, &bodies).await;
    }
}
