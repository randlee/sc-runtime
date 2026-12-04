#![cfg(test)]

//! Literal SQL captured from the frozen b75c3e8 filter at verified 04dd5aa.
use super::*;

const FAILURE_GUARD: std::time::Duration = std::time::Duration::from_secs(1800);

fn render(case: &Filter) -> String {
    let mut builder = QueryBuilder::new("SELECT ");
    bind(&mut builder, &StorageValue::Integer(17)).unwrap();
    builder.push(" FROM items");
    filter(&mut builder, case).unwrap();
    builder.sql().as_str().to_owned()
}

#[test]
fn filter_sql_is_stable() {
    let expected = [
        r#"SELECT ? FROM items"#,
        r#"SELECT ? FROM items WHERE `label` = ? AND BINARY `label` = ?"#,
        r#"SELECT ? FROM items WHERE `score` IN (?, ?, ?)"#,
        r#"SELECT ? FROM items WHERE `score` IN (NULL)"#,
        r#"SELECT ? FROM items WHERE `score` IS NULL"#,
        r#"SELECT ? FROM items WHERE `score` = ? AND BINARY `label` > ? AND `score` IS NOT NULL"#,
    ];
    for (case, expected) in crate::shared::filter_cases::fixed_cases()
        .into_iter()
        .zip(expected)
    {
        assert_eq!(render(&case), expected, "{case:?}");
    }
    for case in crate::shared::filter_cases::cases() {
        let _ = render(&case);
    }
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn emitted_key_and_filter_equality_use_the_name_index() {
    indexed_equality_plan(false).await;
}

#[tokio::test]
#[ignore = "requires SC_SQLX_MYSQL_URL and a real MySQL server"]
async fn emitted_equality_uses_case_insensitive_index_with_exact_guard() {
    indexed_equality_plan(true).await;
}

async fn indexed_equality_plan(case_insensitive: bool) {
    use sc_storage::{Condition, FilterOperator, StorageRow};
    use sqlx::{Connection, Executor, Row};
    struct Indexed;
    impl StorageRow for Indexed {
        const TABLE: &'static str = "binary_index_probe";
        const COLUMNS: &'static [&'static str] = &["name", "payload"];
        const KEY_COLUMNS: &'static [&'static str] = &["name"];
        fn encode(&self) -> Result<Vec<StorageValue>, StorageError> {
            unreachable!()
        }
        fn decode(_: Vec<StorageValue>) -> Result<Self, StorageError> {
            unreachable!()
        }
    }
    let url = std::env::var("SC_SQLX_MYSQL_URL").unwrap();
    let (prefix, _) = url.rsplit_once('/').unwrap();
    let mut admin = tokio::time::timeout(FAILURE_GUARD, sqlx::MySqlConnection::connect(&url))
        .await
        .expect("admin connect hang guard")
        .unwrap();
    let id: String = tokio::time::timeout(
        FAILURE_GUARD,
        sqlx::query_scalar("SELECT UUID()").fetch_one(&mut admin),
    )
    .await
    .expect("namespace allocation hang guard")
    .unwrap();
    let name = format!("sc_mysql_plan_{}", id.replace('-', ""));
    tokio::time::timeout(
        FAILURE_GUARD,
        admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
            "CREATE DATABASE `{name}`"
        )))),
    )
    .await
    .expect("admin create hang guard")
    .unwrap();
    let isolated = format!("{prefix}/{name}");
    let mut task = tokio::spawn(async move {
        let mut conn = sqlx::MySqlConnection::connect(&isolated).await.unwrap();
        let ddl = if case_insensitive {
            "CREATE TABLE binary_index_probe (id BIGINT PRIMARY KEY, name VARCHAR(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_ai_ci NOT NULL, payload TEXT NOT NULL, INDEX by_name (name))"
        } else {
            "CREATE TABLE binary_index_probe (id BIGINT PRIMARY KEY, name VARCHAR(128) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin NOT NULL, payload TEXT NOT NULL, INDEX by_name (name))"
        };
        conn.execute(ddl).await.unwrap();
        let mut insert = QueryBuilder::new("INSERT INTO binary_index_probe (id, name, payload) ");
        insert.push_values(0_i64..1024, |mut row, id| {
            let name = if case_insensitive && id == 500 {
                "value".to_owned()
            } else if case_insensitive && id == 501 {
                "VALUE".to_owned()
            } else {
                format!("name-{id:04}")
            };
            row.push_bind(id).push_bind(name.clone()).push_bind(name);
        });
        insert.build().execute(&mut conn).await.unwrap();
        let needle = if case_insensitive {
            "value"
        } else {
            "name-0500"
        };
        let before = sqlx::query("EXPLAIN FORMAT=JSON SELECT payload FROM binary_index_probe FORCE INDEX (by_name) WHERE BINARY name <=> ?")
            .bind(needle).fetch_one(&mut conn).await.unwrap();
        let before: serde_json::Value = serde_json::from_str(&before.get::<String, _>(0)).unwrap();
        assert_eq!(
            before["query_block"]["table"]["access_type"].as_str(),
            Some("ALL")
        );
        let key = [StorageValue::Text(needle.into())];
        let mut read = QueryBuilder::new(
            "SELECT payload FROM binary_index_probe FORCE INDEX (by_name) WHERE ",
        );
        keys(&mut read, sc_storage::row_description::<Indexed>(), &key).unwrap();
        let mut delete = QueryBuilder::new("DELETE FROM binary_index_probe WHERE ");
        keys(&mut delete, sc_storage::row_description::<Indexed>(), &key).unwrap();
        let mut filtered =
            QueryBuilder::new("SELECT payload FROM binary_index_probe FORCE INDEX (by_name)");
        let condition =
            Condition::new::<Indexed>("name", FilterOperator::Eq, key.to_vec()).unwrap();
        filter(&mut filtered, &Filter::new(vec![condition]).unwrap()).unwrap();
        for (label, sql) in [
            ("read", read.sql().as_str()),
            ("delete", delete.sql().as_str()),
            ("filter", filtered.sql().as_str()),
        ] {
            let explain = format!("EXPLAIN FORMAT=JSON {sql}");
            let mut query = sqlx::query(sqlx::AssertSqlSafe(explain.as_str()));
            for _ in 0..sql.matches('?').count() {
                query = query.bind(needle);
            }
            let row = query.fetch_one(&mut conn).await.unwrap();
            let plan: serde_json::Value = serde_json::from_str(&row.get::<String, _>(0)).unwrap();
            let table = &plan["query_block"]["table"];
            assert_eq!(table["key"].as_str(), Some("by_name"), "{label}: {plan}");
            assert_eq!(
                table["access_type"].as_str(),
                Some(if label == "delete" { "range" } else { "ref" }),
                "{label}: {plan}"
            );
            if label == "delete" {
                assert_eq!(
                    table["rows_examined_per_scan"].as_u64(),
                    Some(if case_insensitive { 2 } else { 1 }),
                    "{label}: {plan}"
                );
            }
        }
        if case_insensitive {
            let rows = filtered.build().fetch_all(&mut conn).await.unwrap();
            let values: Vec<String> = rows.iter().map(|row| row.get(0)).collect();
            assert_eq!(values, vec!["value"]);
        }
        conn.close().await.unwrap();
    });
    let result = tokio::time::timeout(FAILURE_GUARD, &mut task).await;
    if result.is_err() {
        task.abort();
        let _ = tokio::time::timeout(FAILURE_GUARD, task)
            .await
            .expect("task cancellation hang guard");
    }
    tokio::time::timeout(
        FAILURE_GUARD,
        admin.execute(sqlx::query(sqlx::AssertSqlSafe(format!(
            "DROP DATABASE `{name}`"
        )))),
    )
    .await
    .expect("admin drop hang guard")
    .unwrap();
    result.expect("plan test hang guard").unwrap();
}
