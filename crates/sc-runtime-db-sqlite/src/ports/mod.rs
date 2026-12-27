//! Revision-3 ports on the existing owned native transaction driver.
use crate::{
    transaction::Driver,
    writer::ops::{ReadOp, RowType, WriteOp},
};
#[cfg(test)]
use sc_storage::compat::StorageErrorKind as K;
use sc_storage::{
    Dir, Filter, Op, Query, StorageRow, StorageValue as V, compat::StorageError as E,
};
#[macro_use]
mod body;
use crate::sql::{names, quote};
#[cfg(feature = "async")]
#[path = "async.rs"]
pub(crate) mod asynchronous;
#[cfg(feature = "sync")]
#[path = "sync.rs"]
pub mod sync;
fn select_by_key_sql<T: StorageRow>(key: &[V]) -> Result<String, E> {
    Filter::key::<T>(key)?;
    Ok(format!(
        "SELECT {} FROM {} WHERE {}",
        names(T::COLUMNS),
        quote(T::TABLE),
        RowType::of::<T>().predicate()
    ))
}
fn filter_sql<T: StorageRow>(filter: &Filter) -> Result<(String, Vec<V>), E> {
    filter.validate::<T>()?;
    Ok(render_filter(filter))
}
fn render_filter(filter: &Filter) -> (String, Vec<V>) {
    let mut parts = Vec::new();
    let mut params = Vec::new();
    for (column, operator, values) in filter.terms() {
        let col = format!("{} COLLATE BINARY", quote(column));
        let symbol = match operator {
            Op::IsNull => "IS NULL",
            Op::IsNotNull => "IS NOT NULL",
            Op::In if values.is_empty() => {
                parts.push("0".into());
                continue;
            }
            Op::In => {
                parts.push(format!("{col} IN ({})", vec!["?"; values.len()].join(",")));
                params.extend_from_slice(values);
                continue;
            }
            Op::Eq => "=",
            Op::Ne => "!=",
            Op::Lt => "<",
            Op::Le => "<=",
            Op::Gt => ">",
            Op::Ge => ">=",
            Op::Like => "LIKE",
        };
        let part = format!(
            "{col} {symbol}{}",
            if values.is_empty() { "" } else { " ?" }
        );
        parts.push(part);
        params.extend_from_slice(values);
    }
    (
        if parts.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", parts.join(" AND "))
        },
        params,
    )
}
pub(crate) fn select_sql<T: StorageRow>(query: &Query) -> Result<(String, Vec<V>), E> {
    query.validate::<T>()?;
    let (filter, mut values) = render_filter(query.filter());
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
                .map_err(|_| sc_storage::codes::invalid("limit exceeds SQLite integer"))?
                .unwrap_or(-1),
        ));
        values.push(V::Integer(i64::try_from(offset).map_err(|_| {
            sc_storage::codes::invalid("offset exceeds SQLite integer")
        })?));
    }
    Ok((sql, values))
}
fn insert_sql<T: StorageRow>(row: &T) -> Result<(String, Vec<V>), E> {
    let values = row.values()?;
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
            [V::Integer(n)] => {
                u64::try_from(*n).map_err(|_| sc_storage::codes::invalid("negative count"))
            }
            _ => Err(sc_storage::codes::invalid("invalid count")),
        },
        _ => Err(sc_storage::codes::invalid("missing count")),
    }
}
fn inserted<T: StorageRow>(mut rows: Vec<Vec<V>>) -> Result<Vec<V>, E> {
    if rows.len() != 1 {
        return Err(sc_storage::codes::invalid("insert returned no unique row"));
    }
    let key = rows
        .pop()
        .ok_or_else(|| sc_storage::codes::invalid("missing inserted key"))?;
    if T::GENERATED_KEY && !matches!(key.as_slice(), [V::Integer(_)]) {
        return Err(sc_storage::codes::invalid(
            "generated key is not one integer",
        ));
    }
    Ok(key)
}

#[cfg(test)]
mod lock_tests;
