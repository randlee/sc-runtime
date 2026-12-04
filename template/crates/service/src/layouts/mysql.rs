use sc_runtime_db_sqlx::{MySqlDatabase, MySqlOpenOptions};

type Database = MySqlDatabase;

async fn open_database(url: &str) -> Result<Database, StorageError> {
    store_mysql::setup(url).await?;
    MySqlDatabase::open(url, MySqlOpenOptions::default()).await
}

#[cfg(test)]
fn server_database_url() -> &'static str {
    "MYSQL_DATABASE_URL"
}

include!("server.rs");
