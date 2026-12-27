use crate::{
    SqlValue,
    error::{prepare_error, writer_error},
};
use rusqlite::{Connection, params_from_iter};
use sc_storage::compat::StorageError;

pub(crate) fn execute_sql(
    connection: &Connection,
    sql: &str,
    params: &[SqlValue],
) -> Result<u64, StorageError> {
    let changed = connection
        .prepare_cached(sql)
        .map_err(prepare_error)?
        .execute(params_from_iter(params))
        .map_err(writer_error)?;
    Ok(u64::try_from(changed).unwrap_or(u64::MAX))
}
