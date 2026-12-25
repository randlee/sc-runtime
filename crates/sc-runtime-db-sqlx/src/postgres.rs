//! Engine-specific sc-storage adapter.

use futures_util::future::BoxFuture;
use sc_storage::{
    Dir, Filter, Op, Query, Reader, StorageError as E, StorageRow, StorageValue as V,
    Transactional, Tx, Writer,
};
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, types::Oid};
use sqlx::{
    PgConnection, PgPool as Pool, Postgres as Db, Row, ValueRef, encode::IsNull, error::BoxDynError,
};

type Postgres = Db;
struct PgNull;
type Null = PgNull;
impl sqlx::Type<Postgres> for PgNull {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(Oid(0))
    }
}
impl<'q> sqlx::Encode<'q, Postgres> for PgNull {
    fn encode_by_ref(&self, _: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        Ok(IsNull::Yes)
    }
}

pub(crate) const CONFLICTS: &[&str] = &["40001", "40P01"];
async fn begin(pool: &sqlx::PgPool) -> Result<sqlx::Transaction<'static, Postgres>, E> {
    let mut tx = pool.begin().await.map_err(driver)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL SERIALIZABLE")
        .execute(&mut *tx)
        .await
        .map_err(driver)?;
    Ok(tx)
}
async fn text_columns<T: StorageRow>(c: &mut PgConnection) -> Result<Vec<String>, E> {
    sqlx::query_scalar::<_, String>("SELECT column_name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = $1 AND data_type IN ('text', 'character varying', 'character')").bind(T::TABLE).fetch_all(c).await.map(|names| names.into_iter().filter(|name| !T::KEY_COLUMNS.contains(&name.as_str())).collect()).map_err(driver)
}
fn ordered_column(name: &str, text_columns: &[String]) -> String {
    if text_columns.iter().any(|column| column == name) {
        format!("{} COLLATE \"C\"", quote(name))
    } else {
        quote(name)
    }
}
// LIKE folds ASCII case only: ILIKE under the byte-order "C" collation.
const LIKE: &str = " ILIKE ";
fn like_column(name: &str, text_columns: &[String]) -> String {
    ordered_column(name, text_columns)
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
async fn upsert<T: StorageRow>(c: &mut PgConnection, vals: &[V]) -> Result<(), E> {
    insert_with_mode::<T>(c, vals, true).await.map(|_| ())
}
engine_store!(PostgresStore, PostgresTx, Pool, Db, '"', Null);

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
    fn insert_sql_uses_postgres_placeholders_and_identifier_quotes() {
        let row = SqlRow {
            id: 7,
            label: "seven".into(),
        };
        let values = row.encode().unwrap();
        let mut query =
            sqlx::QueryBuilder::<Postgres>::new(format!("INSERT INTO {}", quote(SqlRow::TABLE)));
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
            "INSERT INTO \"widget\" (\"id\",\"label\") VALUES ($1,$2)"
        );
    }
    struct TextKeyRow;

    impl StorageRow for TextKeyRow {
        const TABLE: &'static str = "sqlx_text_key_collation";
        const COLUMNS: &'static [&'static str] = &["name", "label"];
        const KEY_COLUMNS: &'static [&'static str] = &["name"];

        fn encode(&self) -> Result<Vec<V>, E> {
            Ok(Vec::new())
        }

        fn decode(_: Vec<V>) -> Result<Self, E> {
            Ok(Self)
        }
    }

    #[tokio::test]
    async fn text_key_columns_keep_their_index_collation() {
        let Ok(url) = std::env::var("POSTGRES_DATABASE_URL") else {
            assert!(
                std::env::var_os("REQUIRE_POSTGRES").is_none(),
                "POSTGRES_DATABASE_URL required"
            );
            return;
        };
        let mut c = <PgConnection as sqlx::Connection>::connect(&url)
            .await
            .unwrap();
        for sql in [
            "DROP TABLE IF EXISTS sqlx_text_key_collation",
            "CREATE TABLE sqlx_text_key_collation (name TEXT PRIMARY KEY, label TEXT)",
        ] {
            sqlx::query(sql).execute(&mut c).await.unwrap();
        }
        let text_columns = text_columns::<TextKeyRow>(&mut c).await.unwrap();
        sqlx::query("DROP TABLE sqlx_text_key_collation")
            .execute(&mut c)
            .await
            .unwrap();
        assert_eq!(ordered_column("name", &text_columns), "\"name\"");
        assert_eq!(
            ordered_column("label", &text_columns),
            "\"label\" COLLATE \"C\""
        );
    }
}
