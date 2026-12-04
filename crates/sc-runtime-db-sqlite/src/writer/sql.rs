//! SQL text is built lazily on native workers, once per row shape per thread.
use sc_storage::{StorageError, StorageRow, validate_row_type};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RowType {
    pub(super) table: &'static str,
    pub(super) columns: &'static [&'static str],
    pub(super) keys: &'static [&'static str],
}
pub(super) struct RowSql {
    pub(super) write: String,
    #[cfg(feature = "async")]
    pub(super) insert: String,
    pub(super) delete: String,
    pub(super) select: String,
    pub(super) key: String,
    pub(super) count: String,
    pub(super) ties: String,
}
thread_local! {
    static SQL: RefCell<HashMap<RowType, Rc<RowSql>>> = RefCell::new(HashMap::new());
}
impl RowType {
    #[cfg(feature = "async")]
    pub(super) fn from_description(row: sc_storage::RowDescription) -> Self {
        Self {
            table: row.table,
            columns: row.columns,
            keys: row.key_columns,
        }
    }
    pub(super) fn of<T: StorageRow>() -> Result<Self, StorageError> {
        validate_row_type::<T>()?;
        Ok(Self {
            table: T::TABLE,
            columns: T::COLUMNS,
            keys: T::KEY_COLUMNS,
        })
    }
    pub(super) fn statements(&self) -> Rc<RowSql> {
        SQL.with_borrow_mut(|cache| {
            Rc::clone(cache.entry(*self).or_insert_with(|| Rc::new(self.build())))
        })
    }
    fn build(&self) -> RowSql {
        let table = quote(self.table);
        let columns = names(self.columns);
        let predicate = self
            .keys
            .iter()
            .map(|key| format!("{} COLLATE BINARY IS ?", quote(key)))
            .collect::<Vec<_>>()
            .join(" AND ");
        let binds = vec!["?"; self.columns.len()].join(",");
        let updates = self
            .columns
            .iter()
            .map(|c| format!("{}=excluded.{}", quote(c), quote(c)))
            .collect::<Vec<_>>()
            .join(",");
        let identity = self
            .keys
            .iter()
            .map(|key| {
                format!(
                    "{table}.{} COLLATE BINARY IS excluded.{} COLLATE BINARY",
                    quote(key),
                    quote(key)
                )
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let select = format!("SELECT {columns} FROM {table}");
        RowSql {
            #[cfg(feature = "async")]
            insert: format!("INSERT INTO {table} ({columns}) VALUES ({binds})"),
            write: format!(
                "INSERT INTO {table} ({columns}) VALUES ({binds}) ON CONFLICT ({}) DO UPDATE SET {updates} WHERE {identity}",
                names(self.keys)
            ),
            delete: format!("DELETE FROM {table} WHERE {predicate}"),
            key: format!("{select} WHERE {predicate}"),
            select,
            count: format!("SELECT COUNT(*) FROM {table}"),
            ties: self
                .keys
                .iter()
                .map(|k| format!("{} COLLATE BINARY ASC", quote(k)))
                .collect::<Vec<_>>()
                .join(","),
        }
    }
}
pub(super) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}
fn names(columns: &[&str]) -> String {
    columns
        .iter()
        .map(|c| quote(c))
        .collect::<Vec<_>>()
        .join(",")
}
