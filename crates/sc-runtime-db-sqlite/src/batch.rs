use crate::SqlValue;
use rusqlite::{Connection, params_from_iter};

pub(crate) fn execute_sql(
    connection: &Connection,
    sql: &str,
    params: &[SqlValue],
) -> Result<u64, rusqlite::Error> {
    let changed = connection.execute(sql, params_from_iter(params))?;
    Ok(u64::try_from(changed).unwrap_or(u64::MAX))
}
