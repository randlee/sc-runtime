//! The live store workflows set REQUIRE_* and must execute this proof on their databases.
use super::*;
use futures::FutureExt;
use sc_runtime_db_sqlx::{MySqlStore, PostgresStore};
use sc_storage::Writer;
use sqlx::{
    mysql::{MySqlConnectOptions, MySqlPoolOptions},
    postgres::PgPoolOptions,
};
use std::sync::atomic::{AtomicUsize, Ordering};

fn url(variable: &str, required: &str) -> Option<String> {
    let value = std::env::var(variable)
        .ok()
        .filter(|value| !value.is_empty());
    assert!(
        value.is_some() || std::env::var(required).as_deref() != Ok("1"),
        "{required}=1 but {variable} is unset"
    );
    if value.is_none() {
        eprintln!("skipping: {variable} is unset; live SQL proof requires its database");
    }
    value
}
fn name() -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    format!(
        "sc_ai_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
async fn append<S: AiStore>(store: &S, session: SessionId, text: &str) -> Result<u64, Error> {
    store
        .transaction(|tx| {
            let text = text.to_owned();
            Box::pin(async move {
                append_in(tx, session, None, EventPayload::TextDelta { text }, 1).await
            })
        })
        .await
}
async fn proof<S: AiStore>(store: &S) {
    let session = Session {
        id: SessionId(0),
        request_id: RequestId::new("live-sql-seed"),
        profile: "fixture".into(),
        backend: BackendName::new("fixture"),
        workspace: None,
        title: None,
        native_ref: None,
        decision_token: DecisionToken::new("fixture-only"),
        last_seq: 0,
        created_ms: 0,
    };
    let id =
        SessionId(generated(&Writer::<Session>::insert(store, &session).await.unwrap()).unwrap());
    for request in ["LIVE-SQL-SEED", "live-sql-seed "] {
        let mut distinct = session.clone();
        distinct.request_id = RequestId::new(request);
        Writer::<Session>::insert(store, &distinct).await.unwrap();
    }
    let exact = Filter::all().eq("request_id", V::Text("live-sql-seed".into()));
    assert_eq!(Reader::<Session>::count(store, &exact).await.unwrap(), 1);
    let mut attempts = 0;
    store
        .transaction(|tx| {
            attempts += 1;
            let attempt = attempts;
            Box::pin(async move {
                append_in(
                    tx,
                    id,
                    None,
                    EventPayload::TextDelta {
                        text: "retry".into(),
                    },
                    0,
                )
                .await?;
                if attempt == 1 {
                    Err(sc_storage::codes::write_conflict(
                        "controlled transaction replay",
                    ))
                } else {
                    Ok(())
                }
            })
        })
        .await
        .unwrap();
    assert_eq!(attempts, 2);
    let (a, b, c, d) = tokio::join!(
        append(store, id, "a"),
        append(store, id, "b"),
        append(store, id, "c"),
        append(store, id, "d")
    );
    for result in [a, b, c, d] {
        result.unwrap();
    }
    let rows = Reader::<Event>::select(store, &Query::new(by_session(id)).order("seq", Dir::Asc))
        .await
        .unwrap();
    assert_eq!(
        rows.iter().map(|row| row.seq).collect::<Vec<_>>(),
        [1, 2, 3, 4, 5]
    );
    let projection = Reader::<Session>::get(store, &key(id.0))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(projection.last_seq, 5);
    let mut texts = rows
        .into_iter()
        .map(|row| match row.payload {
            EventPayload::TextDelta { text } => text,
            _ => panic!("text event"),
        })
        .collect::<Vec<_>>();
    texts.sort();
    assert_eq!(texts, ["a", "b", "c", "d", "retry"]);
}

#[tokio::test]
async fn postgres_gapless_append_and_atomic_projection() {
    let _guard = hexide_testing::HangGuard::new();
    let Some(url) = url("POSTGRES_DATABASE_URL", "REQUIRE_POSTGRES") else {
        return;
    };
    let admin = PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .expect("Postgres admin connection");
    let schema = name();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&admin)
        .await
        .unwrap();
    let search_path = schema.clone();
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .after_connect(move |connection, _| {
            let search_path = search_path.clone();
            Box::pin(async move {
                sqlx::query("SELECT set_config('search_path', $1, false)")
                    .bind(search_path)
                    .execute(connection)
                    .await
                    .map(|_| ())
            })
        })
        .connect(&url)
        .await
        .unwrap();
    sqlx::raw_sql(crate::POSTGRES_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let result = std::panic::AssertUnwindSafe(proof(&PostgresStore::new(pool.clone())))
        .catch_unwind()
        .await;
    pool.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

#[tokio::test]
async fn mysql_gapless_append_and_atomic_projection() {
    let _guard = hexide_testing::HangGuard::new();
    let Some(url) = url("MYSQL_DATABASE_URL", "REQUIRE_MYSQL") else {
        return;
    };
    let options = url.parse::<MySqlConnectOptions>().expect("valid MySQL URL");
    let admin = MySqlPoolOptions::new()
        .max_connections(1)
        .connect_with(options.clone())
        .await
        .expect("MySQL admin connection");
    let database = name();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE DATABASE {database} CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin"
    )))
    .execute(&admin)
    .await
    .unwrap();
    let pool = MySqlPoolOptions::new()
        .max_connections(4)
        .connect_with(options.database(&database))
        .await
        .unwrap();
    sqlx::raw_sql(crate::MYSQL_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    let result = std::panic::AssertUnwindSafe(proof(&MySqlStore::new(pool.clone())))
        .catch_unwind()
        .await;
    pool.close().await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!("DROP DATABASE {database}")))
        .execute(&admin)
        .await
        .unwrap();
    admin.close().await;
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
