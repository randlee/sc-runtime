//! Revision-3 ports on the existing owned native transaction driver.
use crate::{
    transaction::Driver,
    writer::ops::{ReadOp, ReadOutput, WriteOp},
};
use h_storage::{
    Dir, Filter, Query, StorageError as E, StorageErrorKind as K, StorageRow, StorageValue as V,
};
#[cfg(feature = "async")]
#[path = "async.rs"]
mod port;
#[cfg(feature = "sync")]
#[path = "sync.rs"]
mod port;
pub use port::{SqlReader, SqlWriter};
/// The exclusive owned command handle of one native SQLite transaction.
pub struct SqliteTx {
    driver: Driver,
    pending: bool,
}
pub(crate) mod raw_guard;
const ATTEMPTS: usize = 5;
fn invalid(message: impl Into<String>) -> E {
    E::new(
        K::Other,
        "STO.INVALID",
        message,
        false,
        "Correct the row, filter or query.",
    )
}
fn error(error: sc_storage::StorageError) -> E {
    use sc_storage::StorageErrorKind as Old;
    let kind = match error.kind() {
        Old::Constraint => K::Constraint,
        Old::Timeout => K::Timeout,
        Old::Closed => K::Closed,
        Old::Unavailable => K::Unavailable,
        Old::Conflict => K::Conflict,
        Old::RolledBack => K::RolledBack,
        Old::SchemaMismatch => K::SchemaMismatch,
        _ => K::Other,
    };
    E::new(
        kind,
        error.code(),
        error.to_string(),
        error.retryable(),
        error.recovery(),
    )
    .with_source(error)
}
fn legacy(values: &[V]) -> Result<Vec<sc_storage::StorageValue>, E> {
    values
        .iter()
        .map(|v| {
            v.validate()?;
            Ok(match v {
                V::Null => sc_storage::StorageValue::Null,
                V::Integer(v) => sc_storage::StorageValue::Integer(*v),
                V::Real(v) => sc_storage::StorageValue::Real(*v),
                V::Text(v) => sc_storage::StorageValue::Text(v.clone()),
                V::Blob(v) => sc_storage::StorageValue::Blob(v.clone()),
                _ => return Err(invalid("unknown value")),
            })
        })
        .collect()
}
fn output(output: ReadOutput) -> Result<Vec<Vec<V>>, E> {
    let ReadOutput::Rows(rows) = output else {
        return Err(invalid("expected rows"));
    };
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|v| {
                    Ok(match v {
                        sc_storage::StorageValue::Null => V::Null,
                        sc_storage::StorageValue::Integer(v) => V::Integer(v),
                        sc_storage::StorageValue::Real(v) => V::Real(v),
                        sc_storage::StorageValue::Text(v) => V::Text(v),
                        sc_storage::StorageValue::Blob(v) => V::Blob(v),
                        _ => return Err(invalid("unknown native value")),
                    })
                })
                .collect()
        })
        .collect()
}
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
fn names(columns: &[&str]) -> String {
    columns
        .iter()
        .map(|c| quote(c))
        .collect::<Vec<_>>()
        .join(",")
}
fn row_type<T: StorageRow>() -> Result<(), E> {
    let unique = |names: &[&str]| {
        names
            .iter()
            .enumerate()
            .all(|(i, n)| !names[..i].contains(n))
    };
    if T::TABLE.is_empty()
        || T::KEY_COLUMNS.is_empty()
        || !unique(T::COLUMNS)
        || !unique(T::KEY_COLUMNS)
        || T::KEY_COLUMNS.iter().any(|k| !T::COLUMNS.contains(k))
        || T::GENERATED_KEY && T::KEY_COLUMNS.len() != 1
    {
        return Err(invalid("invalid row description"));
    }
    Ok(())
}
fn encoded<T: StorageRow>(row: &T) -> Result<Vec<V>, E> {
    row_type::<T>()?;
    let values = row.encode()?;
    if values.len() != T::COLUMNS.len() {
        return Err(invalid("encoded width differs from columns"));
    }
    values.iter().try_for_each(V::validate)?;
    Ok(values)
}
fn key_sql<T: StorageRow>(key: &[V]) -> Result<String, E> {
    row_type::<T>()?;
    if key.len() != T::KEY_COLUMNS.len() {
        return Err(invalid("key width differs from key columns"));
    }
    key.iter().try_for_each(V::validate)?;
    Ok(format!(
        " WHERE {}",
        T::KEY_COLUMNS
            .iter()
            .map(|k| format!("{} COLLATE BINARY IS ?", quote(k)))
            .collect::<Vec<_>>()
            .join(" AND ")
    ))
}
fn filter_sql<T: StorageRow>(filter: &Filter) -> Result<(String, Vec<V>), E> {
    row_type::<T>()?;
    filter.validate::<T>()?;
    let mut parts = Vec::new();
    let mut params = Vec::new();
    for (column, operator, values) in filter.terms() {
        let col = format!("{} COLLATE BINARY", quote(column));
        let part = match operator {
            "is_null" => format!("{col} IS NULL"),
            "is_not_null" => format!("{col} IS NOT NULL"),
            "in" if values.is_empty() => "0".into(),
            "in" => format!("{col} IN ({})", vec!["?"; values.len()].join(",")),
            op => {
                let symbol = match op {
                    "eq" => "=",
                    "ne" => "!=",
                    "lt" => "<",
                    "le" => "<=",
                    "gt" => ">",
                    "ge" => ">=",
                    "like" => "LIKE",
                    _ => return Err(invalid("unknown operator")),
                };
                format!("{col} {symbol} ?")
            }
        };
        parts.push(part);
        params.extend_from_slice(values);
    }
    Ok((
        if parts.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", parts.join(" AND "))
        },
        params,
    ))
}
fn select_sql<T: StorageRow>(query: &Query) -> Result<(String, Vec<V>), E> {
    query.validate::<T>()?;
    let (filter, mut values) = filter_sql::<T>(query.filter())?;
    let mut sql = format!(
        "SELECT {} FROM {}{filter}",
        names(T::COLUMNS),
        quote(T::TABLE)
    );
    if !query.ordering().is_empty() {
        sql += &format!(
            " ORDER BY {}",
            query
                .ordering()
                .iter()
                .map(|(c, d)| format!(
                    "{} COLLATE BINARY {}",
                    quote(c),
                    match d {
                        Dir::Asc => "ASC",
                        Dir::Desc => "DESC",
                    }
                ))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
    let (limit, offset) = query.page();
    if limit.is_some() || offset != 0 {
        sql += " LIMIT ? OFFSET ?";
        values.push(V::Integer(
            limit
                .map(i64::try_from)
                .transpose()
                .map_err(|_| invalid("limit exceeds SQLite integer"))?
                .unwrap_or(-1),
        ));
        values.push(V::Integer(
            i64::try_from(offset).map_err(|_| invalid("offset exceeds SQLite integer"))?,
        ));
    }
    Ok((sql, values))
}
fn insert_sql<T: StorageRow>(row: &T) -> Result<(String, Vec<V>), E> {
    let values = encoded(row)?;
    let pairs: Vec<_> = T::COLUMNS
        .iter()
        .zip(values)
        .filter(|(c, _)| !T::GENERATED_KEY || !T::KEY_COLUMNS.contains(c))
        .collect();
    let sql = if pairs.is_empty() {
        format!("INSERT INTO {} DEFAULT VALUES", quote(T::TABLE))
    } else {
        format!(
            "INSERT INTO {} ({}) VALUES ({})",
            quote(T::TABLE),
            pairs
                .iter()
                .map(|(c, _)| quote(c))
                .collect::<Vec<_>>()
                .join(","),
            vec!["?"; pairs.len()].join(",")
        )
    };
    Ok((
        format!("{sql} RETURNING {}", names(T::KEY_COLUMNS)),
        pairs.into_iter().map(|(_, v)| v).collect(),
    ))
}
fn count_row(rows: Vec<Vec<V>>) -> Result<u64, E> {
    match rows.as_slice() {
        [row] => match row.as_slice() {
            [V::Integer(n)] => u64::try_from(*n).map_err(|_| invalid("negative count")),
            _ => Err(invalid("invalid count")),
        },
        _ => Err(invalid("missing count")),
    }
}
fn inserted<T: StorageRow>(mut rows: Vec<Vec<V>>) -> Result<Vec<V>, E> {
    if rows.len() != 1 {
        return Err(invalid("insert returned no unique row"));
    }
    let key = rows.pop().unwrap();
    if T::GENERATED_KEY && !matches!(key.as_slice(), [V::Integer(_)]) {
        return Err(invalid("generated key is not one integer"));
    }
    Ok(key)
}
fn description<T: StorageRow>() -> sc_storage::RowDescription {
    sc_storage::RowDescription {
        table: T::TABLE,
        columns: T::COLUMNS,
        key_columns: T::KEY_COLUMNS,
    }
}
fn terminal<R>(
    result: Result<R, E>,
    terminal: Result<crate::transaction::Terminal, sc_storage::StorageError>,
) -> Result<R, E> {
    match terminal {
        Ok(_) => result,
        Err(e) => Err(error(e)),
    }
}
fn exhausted(error: E) -> E {
    E::new(
        K::Conflict,
        error.code(),
        error.to_string(),
        true,
        error.recovery(),
    )
    .with_source(error)
}
