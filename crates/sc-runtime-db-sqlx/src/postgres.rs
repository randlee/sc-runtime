//! Engine-specific sc-storage adapter.
/// Storage adapter sharing an existing SQLx connection pool.
#[derive(Clone, Debug)]
pub struct PostgresStore {
    pool: sqlx::PgPool,
}
impl PostgresStore {
    /// Uses the supplied pool without creating a separate pool.
    pub fn new(pool: sqlx::PgPool) -> Self {
        Self { pool }
    }
}
use crate::common::{invalid, key_filter, row_type, values};
use futures_util::future::BoxFuture;
use sc_storage::{
    Dir, Filter, Query, Reader, StorageError as E, StorageErrorKind as K, StorageRow,
    StorageValue as V, Transactional, Tx, Writer,
};
use sqlx::{PgConnection, Postgres};
use sqlx::{Row, ValueRef};

fn driver(error: sqlx::Error) -> E {
    crate::common::driver(error, CONFLICTS)
}
const CONFLICTS: &[&str] = &["40001", "40P01"];
async fn begin(pool: &sqlx::PgPool) -> Result<sqlx::Transaction<'static, Postgres>, E> {
    let mut tx = pool.begin().await.map_err(driver)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *tx)
        .await
        .map_err(driver)?;
    Ok(tx)
}
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}
fn names(s: &[&str]) -> String {
    s.iter().map(|s| quote(s)).collect::<Vec<_>>().join(",")
}
async fn text_columns<T: StorageRow>(c: &mut PgConnection) -> Result<Vec<String>, E> {
    sqlx::query_scalar::<_, String>("SELECT column_name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = $1 AND data_type IN ('text', 'character varying', 'character')").bind(T::TABLE).fetch_all(c).await.map_err(driver)
}
fn ordered_column(name: &str, text_columns: &[String]) -> String {
    if text_columns.iter().any(|column| column == name) {
        format!("{} COLLATE \"C\"", quote(name))
    } else {
        quote(name)
    }
}
value_codec!(Postgres, sqlx::postgres::PgRow);
fn page(b: &mut sqlx::QueryBuilder<Postgres>, q: &Query) -> Result<(), E> {
    let (limit, offset) = q.page();
    if let Some(n) = limit {
        b.push(" LIMIT ")
            .push_bind(i64::try_from(n).map_err(|_| invalid("limit"))?);
    }
    if offset > 0 {
        b.push(" OFFSET ")
            .push_bind(i64::try_from(offset).map_err(|_| invalid("offset"))?);
    }
    Ok(())
}
query_ops!(Postgres, PgConnection);
async fn insert_with_mode<T: StorageRow>(
    c: &mut PgConnection,
    row: &T,
    upsert: bool,
) -> Result<Vec<V>, E> {
    let vals = values(row)?;
    let key = T::KEY_COLUMNS
        .iter()
        .map(|k| vals[T::COLUMNS.iter().position(|c| c == k).unwrap()].clone())
        .collect::<Vec<_>>();
    let pairs = T::COLUMNS
        .iter()
        .zip(vals.iter())
        .filter(|(col, _)| upsert || !T::GENERATED_KEY || !T::KEY_COLUMNS.contains(col))
        .collect::<Vec<_>>();
    let mut b = sqlx::QueryBuilder::<Postgres>::new(format!("INSERT INTO {}", quote(T::TABLE)));
    if pairs.is_empty() {
        b.push(" DEFAULT VALUES");
    } else {
        b.push(format!(
            " ({}) VALUES (",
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
    }
    if upsert {
        let updates = T::COLUMNS
            .iter()
            .filter(|c| !T::KEY_COLUMNS.contains(c))
            .map(|c| format!("{}=EXCLUDED.{}", quote(c), quote(c)))
            .collect::<Vec<_>>();
        if updates.is_empty() {
            b.push(format!(
                " ON CONFLICT ({}) DO NOTHING",
                names(T::KEY_COLUMNS)
            ));
        } else {
            b.push(format!(
                " ON CONFLICT ({}) DO UPDATE SET {}",
                names(T::KEY_COLUMNS),
                updates.join(",")
            ));
        }
    }
    if T::GENERATED_KEY && !upsert {
        b.push(format!(" RETURNING {}", names(T::KEY_COLUMNS)));
        let row = b.build().fetch_one(c).await.map_err(driver)?;
        let id = row
            .try_get::<i64, _>(0)
            .or_else(|_| row.try_get::<i32, _>(0).map(i64::from))
            .or_else(|_| row.try_get::<i16, _>(0).map(i64::from))
            .map_err(driver)?;
        Ok(vec![V::Integer(id)])
    } else {
        b.build().execute(c).await.map_err(driver)?;
        Ok(key)
    }
}
async fn upsert<T: StorageRow>(c: &mut PgConnection, row: &T) -> Result<(), E> {
    insert_with_mode(c, row, true).await.map(|_| ())
}
async fn insert<T: StorageRow>(c: &mut PgConnection, row: &T) -> Result<Vec<V>, E> {
    insert_with_mode(c, row, false).await
}
/// Exclusive transaction handle. The adapter retries conflicts at most five times.
pub struct PostgresTx {
    tx: sqlx::Transaction<'static, Postgres>,
}
adapter_traits!(PostgresStore, PostgresTx);
