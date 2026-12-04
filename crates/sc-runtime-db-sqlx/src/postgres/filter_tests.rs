#![cfg(test)]

//! Frozen filter renderer from b75c3e8, before the w2.11 extraction.
use super::*;
use sc_storage::FilterOperator;

fn before_filter(b: &mut QueryBuilder<Postgres>, f: &Filter) -> Result<(), StorageError> {
    if f.conditions().is_empty() {
        return Ok(());
    }
    b.push(" WHERE ");
    for (i, c) in f.conditions().iter().enumerate() {
        if i != 0 {
            b.push(" AND ");
        }
        let name = quote(c.column());
        let text = c
            .values()
            .iter()
            .any(|v| matches!(v, StorageValue::Text(_)));
        b.push(name);
        if text {
            b.push(" COLLATE \"C\"");
        }
        match c.operator() {
            FilterOperator::IsNull => {
                b.push(" IS NULL");
            }
            FilterOperator::IsNotNull => {
                b.push(" IS NOT NULL");
            }
            FilterOperator::In => {
                if c.values().is_empty() {
                    b.push(" IN (NULL)");
                } else {
                    b.push(" IN (");
                    for (n, v) in c.values().iter().enumerate() {
                        if n > 0 {
                            b.push(", ");
                        }
                        bind(b, v)?;
                    }
                    b.push(")");
                }
            }
            op => {
                b.push(match op {
                    FilterOperator::Eq => " = ",
                    FilterOperator::Lt => " < ",
                    FilterOperator::Le => " <= ",
                    FilterOperator::Gt => " > ",
                    FilterOperator::Ge => " >= ",
                    _ => return Err(invalid("unsupported filter operator")),
                });
                if let Some(v) = c.values().first() {
                    bind(b, v)?;
                } else {
                    return Err(invalid("missing filter operand"));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn filter_sql_matches_before_extraction() {
    for filter_case in crate::shared::filter_cases::cases() {
        let mut before = QueryBuilder::new("SELECT ");
        bind(&mut before, &StorageValue::Integer(17)).unwrap();
        before.push(" FROM items");
        let mut after = QueryBuilder::new("SELECT ");
        bind(&mut after, &StorageValue::Integer(17)).unwrap();
        after.push(" FROM items");
        before_filter(&mut before, &filter_case).unwrap();
        filter(&mut after, &filter_case).unwrap();
        assert_eq!(
            after.sql().as_str(),
            before.sql().as_str(),
            "{filter_case:?}"
        );
    }
}
