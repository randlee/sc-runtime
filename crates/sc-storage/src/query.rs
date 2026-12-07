use crate::{StorageError, StorageRow, StorageValue};
use sc_lint_attributes::sc_lint;
#[derive(Clone, Copy, Debug)]
#[sc_lint(record("REQ-STO-0103"))]
pub enum Dir {
    Asc,
    Desc,
}
#[derive(Clone, Debug, Default)]
#[sc_lint(record("REQ-STO-0103"))]
pub struct Filter(Vec<(String, &'static str, Vec<StorageValue>)>);
impl Filter {
    pub fn all() -> Self {
        Self::default()
    }
    fn push(mut self, col: &str, op: &'static str, values: Vec<StorageValue>) -> Self {
        self.0.push((col.into(), op, values));
        self
    }
    pub fn eq(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "eq", vec![v])
    }
    pub fn ne(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "ne", vec![v])
    }
    pub fn lt(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "lt", vec![v])
    }
    pub fn le(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "le", vec![v])
    }
    pub fn gt(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "gt", vec![v])
    }
    pub fn ge(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "ge", vec![v])
    }
    pub fn r#in(self, col: &str, values: Vec<StorageValue>) -> Self {
        self.push(col, "in", values)
    }
    pub fn like(self, col: &str, v: StorageValue) -> Self {
        self.push(col, "like", vec![v])
    }
    pub fn is_null(self, col: &str) -> Self {
        self.push(col, "is_null", vec![])
    }
    pub fn is_not_null(self, col: &str) -> Self {
        self.push(col, "is_not_null", vec![])
    }
    pub fn terms(&self) -> impl Iterator<Item = (&str, &str, &[StorageValue])> {
        self.0
            .iter()
            .map(|(c, o, v)| (c.as_str(), *o, v.as_slice()))
    }
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError> {
        for (column, _, values) in &self.0 {
            if !T::COLUMNS.contains(&column.as_str()) {
                return Err(StorageError::invalid("STO.COLUMN", "unknown filter column"));
            }
            values.iter().try_for_each(StorageValue::validate)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
#[sc_lint(record("REQ-STO-0103"))]
pub struct Query {
    filter: Filter,
    order: Vec<(String, Dir)>,
    limit: Option<u64>,
    offset: u64,
}
impl Query {
    pub fn new(filter: Filter) -> Self {
        Self {
            filter,
            order: vec![],
            limit: None,
            offset: 0,
        }
    }
    pub fn order(mut self, col: &str, dir: Dir) -> Self {
        self.order.push((col.into(), dir));
        self
    }
    pub fn limit(mut self, count: u64) -> Self {
        self.limit = Some(count);
        self
    }
    pub fn offset(mut self, count: u64) -> Self {
        self.offset = count;
        self
    }
    pub fn filter(&self) -> &Filter {
        &self.filter
    }
    pub fn ordering(&self) -> &[(String, Dir)] {
        &self.order
    }
    pub fn page(&self) -> (Option<u64>, u64) {
        (self.limit, self.offset)
    }
    pub fn validate<T: StorageRow>(&self) -> Result<(), StorageError> {
        self.filter.validate::<T>()?;
        if self
            .order
            .iter()
            .any(|(c, _)| !T::COLUMNS.contains(&c.as_str()))
        {
            return Err(StorageError::invalid("STO.COLUMN", "unknown order column"));
        }
        Ok(())
    }
}
