//! Engine-specific sc-storage adapter.

use futures_util::future::BoxFuture;
use sc_storage::{
    Dir, Filter, Op, Query, Reader, StorageError as E, StorageRow, StorageValue as V,
    Transactional, Tx, Writer,
};
use sqlx::{MySql, MySqlConnection};
use sqlx::{Row, ValueRef};

// MySQL errors are classified by error number: 1213 is a deadlock.
const CONFLICTS: &[&str] = &["1213"];
fn error_code(e: &dyn sqlx::error::DatabaseError) -> Option<String> {
    Some(
        e.downcast_ref::<sqlx::mysql::MySqlDatabaseError>()
            .number()
            .to_string(),
    )
}
async fn begin(pool: &sqlx::MySqlPool) -> Result<sqlx::Transaction<'static, MySql>, E> {
    let mut connection = pool.acquire().await.map_err(driver)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *connection)
        .await
        .map_err(driver)?;
    sqlx::Transaction::begin(connection, None)
        .await
        .map_err(driver)
}
async fn text_columns<T: StorageRow>(c: &mut MySqlConnection) -> Result<Vec<String>, E> {
    sqlx::query_scalar::<_, String>("SELECT COLUMN_NAME FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ? AND collation_name IS NOT NULL").bind(T::TABLE).fetch_all(c).await.map(|names| names.into_iter().filter(|name| !T::KEY_COLUMNS.contains(&name.as_str())).collect()).map_err(driver)
}
fn ordered_column(name: &str, text_columns: &[String]) -> String {
    if text_columns.iter().any(|column| column == name) {
        format!("BINARY {}", quote(name))
    } else {
        quote(name)
    }
}
// LIKE folds case through an explicit case-insensitive, accent-sensitive collation.
const LIKE: &str = " LIKE ";
fn like_column(name: &str, _: &[String]) -> String {
    format!("{} COLLATE utf8mb4_0900_as_ci", quote(name))
}
value_codec!(MySql, sqlx::mysql::MySqlRow);
query_ops!(MySql, MySqlConnection);
const EMPTY_INSERT: &str = " () VALUES ()";
fn insert_tail<T: StorageRow>(_: &mut sqlx::QueryBuilder<MySql>, _: bool) {}
async fn finish_insert(
    b: &mut sqlx::QueryBuilder<MySql>,
    c: &mut MySqlConnection,
    generated: bool,
    key: Vec<V>,
) -> Result<Vec<V>, E> {
    let result = b.build().execute(c).await.map_err(driver)?;
    if generated {
        Ok(vec![V::Integer(
            i64::try_from(result.last_insert_id())
                .map_err(|_| E::invalid("generated key overflow"))?,
        )])
    } else {
        Ok(key)
    }
}
insert_ops!(MySql, MySqlConnection);
async fn upsert<T: StorageRow>(c: &mut MySqlConnection, vals: &[V]) -> Result<(), E> {
    let key = Filter::key::<T>(&T::key_values(vals)?)?;
    let text_columns = text_columns::<T>(c).await?;
    let mut lookup = sqlx::QueryBuilder::<MySql>::new(format!("SELECT 1 FROM {}", quote(T::TABLE)));
    filter(&mut lookup, &key, &text_columns)?;
    lookup.push(" FOR UPDATE");
    if lookup
        .build()
        .fetch_optional(&mut *c)
        .await
        .map_err(driver)?
        .is_none()
    {
        return insert_with_mode::<T>(c, vals, true).await.map(|_| ());
    }
    let updates = T::COLUMNS
        .iter()
        .zip(vals.iter())
        .filter(|(col, _)| !T::KEY_COLUMNS.contains(col))
        .collect::<Vec<_>>();
    if updates.is_empty() {
        return Ok(());
    }
    let mut query = sqlx::QueryBuilder::<MySql>::new(format!("UPDATE {} SET ", quote(T::TABLE)));
    for (i, (column, value)) in updates.iter().enumerate() {
        if i > 0 {
            query.push(",");
        }
        query.push(quote(column)).push(" = ");
        bind(&mut query, value)?;
    }
    filter(&mut query, &key, &text_columns)?;
    query.build().execute(c).await.map_err(driver)?;
    Ok(())
}
engine_store!(MySqlStore, MySqlTx, sqlx::MySqlPool, MySql, '`');

#[cfg(test)]
mod sql_text_tests {
    use super::*;
    use sqlx::Execute;

    struct SqlRow {
        id: i64,
        label: String,
    }

    impl StorageRow for SqlRow {
        const TABLE: &'static str = "widget";
        const COLUMNS: &'static [&'static str] = &["id", "label"];
        const KEY_COLUMNS: &'static [&'static str] = &["id"];

        fn encode(&self) -> Result<Vec<V>, E> {
            Ok(vec![V::Integer(self.id), V::Text(self.label.clone())])
        }

        fn decode(values: Vec<V>) -> Result<Self, E> {
            match values.as_slice() {
                [V::Integer(id), V::Text(label)] => Ok(Self {
                    id: *id,
                    label: label.clone(),
                }),
                _ => Err(E::new(
                    sc_storage::StorageErrorKind::Other,
                    "TEST.SQL_ROW",
                    "invalid SQL test row",
                    false,
                    "fix the test input",
                )),
            }
        }
    }

    #[test]
    fn insert_sql_uses_mysql_placeholders_and_identifier_quotes() {
        let row = SqlRow {
            id: 7,
            label: "seven".into(),
        };
        let values = row.encode().unwrap();
        let mut query =
            sqlx::QueryBuilder::<MySql>::new(format!("INSERT INTO {}", quote(SqlRow::TABLE)));
        query.push(format!(" ({}) VALUES (", names(SqlRow::COLUMNS)));
        for (index, value) in values.iter().enumerate() {
            if index > 0 {
                query.push(",");
            }
            bind(&mut query, value).unwrap();
        }
        query.push(")");

        assert_eq!(
            query.build().sql(),
            "INSERT INTO `widget` (`id`,`label`) VALUES (?,?)"
        );
    }
}
