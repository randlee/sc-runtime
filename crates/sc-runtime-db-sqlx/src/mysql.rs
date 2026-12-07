//! Engine-specific sc-storage adapter.
/// Storage adapter sharing an existing SQLx connection pool.
#[derive(Clone, Debug)]
pub struct MySqlStore {
    pool: sqlx::MySqlPool,
}
impl MySqlStore {
    /// Uses the supplied pool without creating a separate pool.
    pub fn new(pool: sqlx::MySqlPool) -> Self {
        Self { pool }
    }
}
use crate::common::{invalid, key_filter, row_type, values};
use futures_util::future::BoxFuture;
use sc_storage::{
    Dir, Filter, Query, Reader, StorageError as E, StorageErrorKind as K, StorageRow,
    StorageValue as V, Transactional, Tx, Writer,
};
use sqlx::{MySql, MySqlConnection};
use sqlx::{Row, ValueRef};

fn driver(error: sqlx::Error) -> E {
    crate::common::driver(error, CONFLICTS)
}
const CONFLICTS: &[&str] = &["40001", "1213", "1205"];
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
fn quote(s: &str) -> String {
    format!("`{}`", s.replace('`', "``"))
}
fn names(s: &[&str]) -> String {
    s.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",")
}
async fn text_columns<T: StorageRow>(c: &mut MySqlConnection) -> Result<Vec<String>, E> {
    sqlx::query_scalar::<_, String>("SELECT COLUMN_NAME FROM information_schema.columns WHERE table_schema = DATABASE() AND table_name = ? AND collation_name IS NOT NULL").bind(T::TABLE).fetch_all(c).await.map_err(driver)
}
fn ordered_column(name: &str, text_columns: &[String]) -> String {
    if text_columns.iter().any(|column| column == name) {
        format!("BINARY {}", quote(name))
    } else {
        quote(name)
    }
}
value_codec!(MySql, sqlx::mysql::MySqlRow);
fn page(b: &mut sqlx::QueryBuilder<MySql>, q: &Query) -> Result<(), E> {
    let (limit, offset) = q.page();
    if limit.is_some() || offset > 0 {
        b.push(" LIMIT ")
            .push_bind(limit.unwrap_or(i64::MAX as u64))
            .push(" OFFSET ")
            .push_bind(offset);
    }
    Ok(())
}
query_ops!(MySql, MySqlConnection);
async fn insert<T: StorageRow>(c: &mut MySqlConnection, row: &T) -> Result<Vec<V>, E> {
    let vals = values(row)?;
    let key = T::KEY_COLUMNS
        .iter()
        .map(|k| vals[T::COLUMNS.iter().position(|c| c == k).unwrap()].clone())
        .collect::<Vec<_>>();
    let pairs = T::COLUMNS
        .iter()
        .zip(vals.iter())
        .filter(|(col, _)| !T::GENERATED_KEY || !T::KEY_COLUMNS.contains(col))
        .collect::<Vec<_>>();
    let mut b = sqlx::QueryBuilder::<MySql>::new(format!(
        "INSERT INTO {} ({}) VALUES (",
        quote(T::TABLE),
        pairs
            .iter()
            .map(|(c, _)| quote(c))
            .collect::<Vec<_>>()
            .join(",")
    ));
    for (i, (_, v)) in pairs.iter().enumerate() {
        if i > 0 {
            b.push(",");
        }
        bind(&mut b, v)?;
    }
    b.push(")");
    let result = b.build().execute(c).await.map_err(driver)?;
    if T::GENERATED_KEY {
        Ok(vec![V::Integer(
            i64::try_from(result.last_insert_id())
                .map_err(|_| invalid("generated key overflow"))?,
        )])
    } else {
        Ok(key)
    }
}
async fn upsert<T: StorageRow>(c: &mut MySqlConnection, row: &T) -> Result<(), E> {
    let vals = values(row)?;
    let keys = T::KEY_COLUMNS
        .iter()
        .map(|k| vals[T::COLUMNS.iter().position(|c| c == k).unwrap()].clone())
        .collect::<Vec<_>>();
    let key = key_filter::<T>(&keys)?;
    let text_columns = text_columns::<T>(c).await?;
    let mut lookup = sqlx::QueryBuilder::<MySql>::new(format!("SELECT 1 FROM {}", quote(T::TABLE)));
    filter::<T>(&mut lookup, &key, &text_columns)?;
    lookup.push(" FOR UPDATE");
    if lookup
        .build()
        .fetch_optional(&mut *c)
        .await
        .map_err(driver)?
        .is_none()
    {
        return insert(c, row).await.map(|_| ());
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
    filter::<T>(&mut query, &key, &text_columns)?;
    query.build().execute(c).await.map_err(driver)?;
    Ok(())
}
/// Exclusive transaction handle. The adapter retries conflicts at most five times.
pub struct MySqlTx {
    tx: sqlx::Transaction<'static, MySql>,
}
adapter_traits!(MySqlStore, MySqlTx);
