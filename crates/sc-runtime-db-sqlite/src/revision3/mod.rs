//! Revision-3 ports on the existing owned native transaction driver.
use crate::{
    transaction::Driver,
    writer::ops::{ReadOp, WriteOp},
};
use sc_storage::{
    Dir, Filter, Query, StorageError as E, StorageErrorKind as K, StorageRow, StorageValue as V,
};
#[cfg(feature = "async")]
#[path = "async.rs"]
pub(crate) mod asynchronous;
pub(crate) mod raw_guard;
#[cfg(feature = "sync")]
#[path = "sync.rs"]
pub mod sync;
fn invalid(message: impl Into<String>) -> E {
    E::new(
        K::Other,
        "STO.INVALID",
        message,
        false,
        "Correct the row, filter or query.",
    )
}

pub(crate) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
pub(crate) fn names(columns: &[&str]) -> String {
    columns
        .iter()
        .map(|c| quote(c))
        .collect::<Vec<_>>()
        .join(",")
}
pub(crate) fn row_type<T: StorageRow>() -> Result<(), E> {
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
pub(crate) fn encoded<T: StorageRow>(row: &T) -> Result<Vec<V>, E> {
    row_type::<T>()?;
    let values = row.encode()?;
    if values.len() != T::COLUMNS.len() {
        return Err(invalid("encoded width differs from columns"));
    }
    values.iter().try_for_each(V::validate)?;
    Ok(values)
}
pub(crate) fn key_sql<T: StorageRow>(key: &[V]) -> Result<String, E> {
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
pub(crate) fn select_sql<T: StorageRow>(query: &Query) -> Result<(String, Vec<V>), E> {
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
    let key = rows.pop().ok_or_else(|| invalid("missing inserted key"))?;
    if T::GENERATED_KEY && !matches!(key.as_slice(), [V::Integer(_)]) {
        return Err(invalid("generated key is not one integer"));
    }
    Ok(key)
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

// SQLite UNIQUE permits multiple NULLs; storage keys still identify one row.
fn nullable_key<T: StorageRow>(row: &T) -> Result<Option<Vec<V>>, E> {
    if T::GENERATED_KEY {
        return Ok(None);
    }
    let values = encoded(row)?;
    let key: Vec<_> = T::KEY_COLUMNS
        .iter()
        .map(|k| {
            T::COLUMNS
                .iter()
                .position(|c| c == k)
                .map(|i| values[i].clone())
                .ok_or_else(|| invalid("missing key"))
        })
        .collect::<Result<_, _>>()?;
    Ok(key.iter().any(|v| matches!(v, V::Null)).then_some(key))
}
fn duplicate_key() -> E {
    E::new(
        K::Constraint,
        crate::constants::CODE_SQLITE,
        "full storage key already exists",
        false,
        "Use upsert to replace the existing row, or choose another full key.",
    )
}

// A single statement exposes its original cause after a confirmed rollback.
// An uncertain rollback stays the terminal adapter error.
fn statement_result<T>(result: Result<T, E>) -> Result<T, E> {
    result.map_err(|e| {
        use std::error::Error;
        if e.kind() == K::RolledBack
            && let Some(cause) = e.source().and_then(|s| s.downcast_ref::<E>())
        {
            return cause.clone();
        }
        e
    })
}
