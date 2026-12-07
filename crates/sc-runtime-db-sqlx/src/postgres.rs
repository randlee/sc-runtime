//! Engine-specific sc-storage adapter.
use crate::common::{invalid, key_filter, row_type, values};
use futures_util::future::BoxFuture;
use sc_storage::{
    Dir, Filter, Query, Reader, StorageError as E, StorageErrorKind as K, StorageRow,
    StorageValue as V, Transactional, Tx, Writer,
};
use sqlx::{PgConnection, Postgres};
use sqlx::{Row, ValueRef};

const CONFLICTS: &[&str] = &["40001", "40P01"];
async fn begin(pool: &sqlx::PgPool) -> Result<sqlx::Transaction<'static, Postgres>, E> {
    let mut tx = pool.begin().await.map_err(driver)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *tx)
        .await
        .map_err(driver)?;
    Ok(tx)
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
query_ops!(Postgres, PgConnection);
const EMPTY_INSERT: &str = " DEFAULT VALUES";
fn insert_tail<T: StorageRow>(b: &mut sqlx::QueryBuilder<Postgres>, upsert: bool) {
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
    } else if T::GENERATED_KEY {
        b.push(format!(" RETURNING {}", names(T::KEY_COLUMNS)));
    }
}
async fn finish_insert(
    b: &mut sqlx::QueryBuilder<Postgres>,
    c: &mut PgConnection,
    generated: bool,
    key: Vec<V>,
) -> Result<Vec<V>, E> {
    if generated {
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
insert_ops!(Postgres, PgConnection);
async fn upsert<T: StorageRow>(c: &mut PgConnection, row: &T) -> Result<(), E> {
    insert_with_mode(c, row, true).await.map(|_| ())
}
engine_store!(PostgresStore, PostgresTx, sqlx::PgPool, Postgres, '"');
