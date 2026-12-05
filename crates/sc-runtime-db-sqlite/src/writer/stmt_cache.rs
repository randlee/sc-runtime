use rusqlite::{CachedStatement, Connection, Result as SqlResult};

#[derive(Debug, Default)]
pub(crate) struct WriterStatementCache;

fn cached<'a>(connection: &'a Connection, sql: &str) -> SqlResult<CachedStatement<'a>> {
    connection.prepare_cached(sql)
}
