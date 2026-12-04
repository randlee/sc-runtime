use sc_runtime_db_sqlx::{PostgresDatabase, PostgresOpenOptions};

type Database = PostgresDatabase;

async fn open_database(url: &str) -> Result<Database, StorageError> {
    store_postgres::setup(url).await?;
    PostgresDatabase::open(url, PostgresOpenOptions::default()).await
}

#[cfg(test)]
fn server_database_url() -> &'static str {
    "POSTGRES_DATABASE_URL"
}

include!("server.rs");
