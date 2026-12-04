#![cfg(test)]

//! Literal SQL captured from the frozen b75c3e8 filter at verified 04dd5aa.
use super::*;

fn render(case: &Filter) -> String {
    let mut builder = QueryBuilder::new("SELECT ");
    bind(&mut builder, &StorageValue::Integer(17)).unwrap();
    builder.push(" FROM items");
    filter(&mut builder, case).unwrap();
    builder.sql().as_str().to_owned()
}

#[test]
fn filter_sql_is_stable() {
    let expected = [
        r#"SELECT $1 FROM items"#,
        r#"SELECT $1 FROM items WHERE "label" COLLATE "C" = $2"#,
        r#"SELECT $1 FROM items WHERE "score" IN ($2, $3, $4)"#,
        r#"SELECT $1 FROM items WHERE "score" IN (NULL)"#,
        r#"SELECT $1 FROM items WHERE "score" IS NULL"#,
        r#"SELECT $1 FROM items WHERE "score" = $2 AND "label" COLLATE "C" > $3 AND "score" IS NOT NULL"#,
    ];
    for (case, expected) in crate::shared::filter_cases::fixed_cases()
        .into_iter()
        .zip(expected)
    {
        assert_eq!(render(&case), expected, "{case:?}");
    }
    for case in crate::shared::filter_cases::cases() {
        let _ = render(&case);
    }
}
