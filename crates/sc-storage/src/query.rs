use crate::{StorageRow, StorageValue, codes};
use sc_lint_attributes::sc_lint as sc_record;
#[derive(Clone, Copy, Debug)]
#[sc_record(record("REQ-STO-0103"))]
pub enum Dir {
    Asc,
    Desc,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[sc_record(record("REQ-STO-0103"))]
pub enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Like,
    IsNull,
    IsNotNull,
}
macro_rules! value_filters {
    ($($name:ident => $op:ident),*) => { $(
        pub fn $name(self, col: &str, value: StorageValue) -> Self {
            self.push(col, Op::$op, vec![value])
        }
    )* };
}
#[derive(Clone, Debug, Default)]
#[sc_record(record("REQ-STO-0103"))]
pub struct Filter(Vec<(String, Op, Vec<StorageValue>)>);
impl Filter {
    pub fn all() -> Self {
        Self::default()
    }
    fn push(mut self, col: &str, op: Op, values: Vec<StorageValue>) -> Self {
        self.0.push((col.into(), op, values));
        self
    }
    value_filters!(eq => Eq, ne => Ne, lt => Lt, le => Le, gt => Gt, ge => Ge, like => Like);
    pub fn r#in(self, col: &str, values: Vec<StorageValue>) -> Self {
        self.push(col, Op::In, values)
    }
    pub fn is_null(self, col: &str) -> Self {
        self.push(col, Op::IsNull, vec![])
    }
    pub fn is_not_null(self, col: &str) -> Self {
        self.push(col, Op::IsNotNull, vec![])
    }
    pub fn terms(&self) -> impl Iterator<Item = (&str, Op, &[StorageValue])> {
        self.0
            .iter()
            .map(|(c, o, v)| (c.as_str(), *o, v.as_slice()))
    }
    /// Builds the full primary-key predicate in declared key order.
    pub fn key<T: StorageRow>(keys: &[StorageValue]) -> Result<Self, sc_error::Error> {
        T::check()?;
        if keys.len() != T::KEY_COLUMNS.len() || keys.contains(&StorageValue::Null) {
            return Err(codes::invalid("invalid key width or NULL part"));
        }
        keys.iter().try_for_each(StorageValue::validate)?;
        Ok(T::KEY_COLUMNS
            .iter()
            .zip(keys)
            .fold(Self::all(), |f, (c, v)| f.eq(c, v.clone())))
    }
    pub fn validate<T: StorageRow>(&self) -> Result<(), sc_error::Error> {
        T::check()?;
        for (column, _, values) in &self.0 {
            if !T::COLUMNS.contains(&column.as_str()) {
                return Err(codes::invalid("unknown filter column"));
            }
            values.iter().try_for_each(StorageValue::validate)?;
        }
        Ok(())
    }
}
#[derive(Clone, Debug)]
#[sc_record(record("REQ-STO-0103"))]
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
    pub fn validate<T: StorageRow>(&self) -> Result<(), sc_error::Error> {
        self.filter.validate::<T>()?;
        if self
            .order
            .iter()
            .any(|(c, _)| !T::COLUMNS.contains(&c.as_str()))
        {
            return Err(codes::invalid("unknown order column"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod null_key_tests {
    use super::*;
    use crate::conformance::Item;

    #[test]
    fn null_key_is_refused_for_lookup() {
        assert_eq!(
            Filter::key::<Item>(&[StorageValue::Null])
                .unwrap_err()
                .code()
                .wire(),
            "STO.INVALID"
        );
    }

    #[test]
    fn null_key_is_refused_for_encoded_rows() {
        assert_eq!(
            Item::key_values(&[StorageValue::Null])
                .unwrap_err()
                .code()
                .wire(),
            "STO.INVALID"
        );
    }
}
