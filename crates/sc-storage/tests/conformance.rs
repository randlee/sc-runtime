//! Runs the conformance suite against an in-memory model of the record
//! semantics. The model is not a database adapter and proves no engine
//! conforms: it proves that the suite's expected rows agree with the recorded
//! semantics and that its assertions fail on a store that breaks them.
#![cfg(all(feature = "conformance", any(feature = "async", feature = "blocking")))]

use sc_storage::{
    Condition, Filter, FilterOperator as Op, Order, StorageError, StorageRow, StorageValue as V,
    conformance::{Item, Pair},
    key_values, validate_key,
};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::Mutex;

/// One recorded rule the model breaks, to prove the suite notices.
#[derive(Clone, Copy, PartialEq)]
enum Fault {
    NullsLast,
    FoldCase,
    KeepReplaced,
    TiesDescending,
    DeleteAlwaysTrue,
    SkipColumnCheck,
    NullEqualsNull,
}

#[derive(Default)]
struct Model {
    tables: Mutex<BTreeMap<&'static str, Vec<Vec<V>>>>,
    fault: Option<Fault>,
}

fn compare(left: &V, right: &V, fold: bool) -> Option<Ordering> {
    match (left, right) {
        (V::Integer(left), V::Integer(right)) => Some(left.cmp(right)),
        (V::Real(left), V::Real(right)) => left.partial_cmp(right),
        (V::Text(left), V::Text(right)) if fold => {
            Some(left.to_lowercase().cmp(&right.to_lowercase()))
        }
        (V::Text(left), V::Text(right)) => Some(left.as_bytes().cmp(right.as_bytes())),
        (V::Blob(left), V::Blob(right)) => Some(left.cmp(right)),
        _ => None,
    }
}

fn index<T: StorageRow>(column: &str) -> usize {
    T::COLUMNS.iter().position(|name| *name == column).unwrap()
}

fn key_of<T: StorageRow>(row: &[V]) -> Vec<V> {
    let key = T::KEY_COLUMNS.iter();
    key.map(|column| row[index::<T>(column)].clone()).collect()
}

impl Model {
    fn with(fault: Fault) -> Self {
        Self {
            fault: Some(fault),
            ..Self::default()
        }
    }

    fn has(&self, fault: Fault) -> bool {
        self.fault == Some(fault)
    }

    fn rows<T: StorageRow>(&self) -> Vec<Vec<V>> {
        let tables = self.tables.lock().unwrap();
        tables.get(T::TABLE).cloned().unwrap_or_default()
    }

    fn meets<T: StorageRow>(&self, condition: &Condition, row: &[V]) -> bool {
        let stored = &row[index::<T>(condition.column())];
        let fold = self.has(Fault::FoldCase);
        let is = |value: &V, wanted: &[Ordering]| {
            compare(stored, value, fold).is_some_and(|order| wanted.contains(&order))
        };
        let (less, equal, greater) = (Ordering::Less, Ordering::Equal, Ordering::Greater);
        let values = condition.values();
        match condition.operator() {
            Op::IsNull => *stored == V::Null,
            Op::IsNotNull => *stored != V::Null,
            Op::In => values.iter().any(|value| is(value, &[equal])),
            Op::Eq if self.has(Fault::NullEqualsNull) && values[0] == V::Null => *stored == V::Null,
            Op::Eq => is(&values[0], &[equal]),
            Op::Lt => is(&values[0], &[less]),
            Op::Le => is(&values[0], &[less, equal]),
            Op::Gt => is(&values[0], &[greater]),
            Op::Ge => is(&values[0], &[greater, equal]),
            other => panic!("the model does not know {other:?}"),
        }
    }

    fn selected<T: StorageRow>(&self, filter: &Filter) -> Result<Vec<Vec<V>>, StorageError> {
        if !self.has(Fault::SkipColumnCheck) {
            filter.validate::<T>()?;
        } else if filter.validate::<T>().is_err() {
            return Ok(Vec::new());
        }
        let mut rows = self.rows::<T>();
        rows.retain(|row| filter.conditions().iter().all(|c| self.meets::<T>(c, row)));
        Ok(rows)
    }

    fn ordered(&self, left: &V, right: &V, descending: bool) -> Ordering {
        let fold = self.has(Fault::FoldCase);
        let null_first = !self.has(Fault::NullsLast);
        let ascending = match (left, right) {
            (V::Null, V::Null) => Ordering::Equal,
            (V::Null, _) if null_first => Ordering::Less,
            (V::Null, _) => Ordering::Greater,
            (_, V::Null) if null_first => Ordering::Greater,
            (_, V::Null) => Ordering::Less,
            _ => compare(left, right, fold).unwrap(),
        };
        if descending {
            ascending.reverse()
        } else {
            ascending
        }
    }

    fn key_order<T: StorageRow>(&self, left: &[V], right: &[V]) -> Ordering {
        let pairs = key_of::<T>(left).into_iter().zip(key_of::<T>(right));
        let order = pairs
            .map(|(left, right)| compare(&left, &right, false).unwrap())
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal);
        if self.has(Fault::TiesDescending) {
            order.reverse()
        } else {
            order
        }
    }

    fn read<T: StorageRow>(&self, key: &[V]) -> Result<Option<T>, StorageError> {
        validate_key::<T>(key)?;
        let found = self
            .rows::<T>()
            .into_iter()
            .find(|row| key_of::<T>(row) == key);
        found.map(T::decode).transpose()
    }

    fn read_all<T: StorageRow>(&self) -> Result<Vec<T>, StorageError> {
        self.rows::<T>().into_iter().map(T::decode).collect()
    }

    fn write<T: StorageRow>(&self, row: &T) -> Result<(), StorageError> {
        let key = key_values(row)?;
        let mut tables = self.tables.lock().unwrap();
        let rows = tables.entry(T::TABLE).or_default();
        if !self.has(Fault::KeepReplaced) {
            rows.retain(|stored| key_of::<T>(stored) != key);
        }
        rows.push(row.encode()?);
        Ok(())
    }

    fn read_where<T: StorageRow>(
        &self,
        filter: &Filter,
        order: &Order,
        limit: NonZeroU32,
    ) -> Result<Vec<T>, StorageError> {
        let mut rows = self.selected::<T>(filter)?;
        if self.has(Fault::SkipColumnCheck) && order.validate::<T>().is_err() {
            return Ok(Vec::new());
        }
        order.validate::<T>()?;
        let column = index::<T>(order.column());
        rows.sort_by(|left, right| {
            self.ordered(&left[column], &right[column], order.is_descending())
                .then_with(|| self.key_order::<T>(left, right))
        });
        rows.truncate(usize::try_from(limit.get()).unwrap());
        rows.into_iter().map(T::decode).collect()
    }

    fn count<T: StorageRow>(&self, filter: &Filter) -> Result<u64, StorageError> {
        Ok(self.selected::<T>(filter)?.len() as u64)
    }

    fn delete<T: StorageRow>(&self, key: &[V]) -> Result<bool, StorageError> {
        validate_key::<T>(key)?;
        let mut tables = self.tables.lock().unwrap();
        let rows = tables.entry(T::TABLE).or_default();
        let before = rows.len();
        rows.retain(|stored| key_of::<T>(stored) != key);
        Ok(rows.len() < before || self.has(Fault::DeleteAlwaysTrue))
    }
}

#[test]
fn rows_decode_what_they_encode_and_refuse_other_values() {
    let item = Item {
        id: 7,
        label: "label".into(),
        score: None,
        ratio: 1.5,
    };
    assert_eq!(Item::decode(item.encode().unwrap()).unwrap(), item);
    let pair = Pair {
        tenant: "north".into(),
        sequence: 2,
        payload: vec![0, 255],
    };
    assert_eq!(Pair::decode(pair.encode().unwrap()).unwrap(), pair);
    let mut wrong = item.encode().unwrap();
    wrong[2] = V::Text("not a score".into());
    assert_eq!(Item::decode(wrong).unwrap_err().code(), "STO.INVALID_VALUE");
    let short = Pair::decode(vec![V::Null]).unwrap_err();
    assert_eq!(short.code(), "STO.INVALID_VALUE");
}

#[test]
fn create_statements_name_each_table_and_column_for_each_engine() {
    use sc_storage::conformance::{
        MYSQL_CREATE_STATEMENTS, POSTGRES_CREATE_STATEMENTS, SQLITE_CREATE_STATEMENTS,
    };
    let tables = [(Item::TABLE, Item::COLUMNS), (Pair::TABLE, Pair::COLUMNS)];
    for (statements, quote) in [
        (SQLITE_CREATE_STATEMENTS, '"'),
        (POSTGRES_CREATE_STATEMENTS, '"'),
        (MYSQL_CREATE_STATEMENTS, '`'),
    ] {
        assert_eq!(statements.len(), tables.len());
        for (statement, (table, columns)) in statements.iter().zip(tables) {
            let quoted = |name: &str| format!("{quote}{name}{quote}");
            assert!(statement.starts_with(&format!("CREATE TABLE {} (", quoted(table))));
            assert!(columns.iter().all(|name| statement.contains(&quoted(name))));
        }
    }
}

#[cfg(feature = "async")]
mod async_suite {
    use super::*;
    use sc_storage::{Storage, conformance as suite};
    use std::future::{Future, ready};
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    impl<T: StorageRow> Storage<T> for Model {
        fn read(&self, key: &[V]) -> impl Future<Output = Result<Option<T>, StorageError>> + Send {
            ready(Model::read(self, key))
        }
        fn read_all(&self) -> impl Future<Output = Result<Vec<T>, StorageError>> + Send {
            ready(Model::read_all(self))
        }
        fn write(&self, row: &T) -> impl Future<Output = Result<(), StorageError>> + Send {
            ready(Model::write(self, row))
        }
        fn read_where(
            &self,
            filter: &Filter,
            order: &Order,
            limit: NonZeroU32,
        ) -> impl Future<Output = Result<Vec<T>, StorageError>> + Send {
            ready(Model::read_where(self, filter, order, limit))
        }
        fn count(&self, filter: &Filter) -> impl Future<Output = Result<u64, StorageError>> + Send {
            ready(Model::count::<T>(self, filter))
        }
        fn delete(&self, key: &[V]) -> impl Future<Output = Result<bool, StorageError>> + Send {
            ready(Model::delete::<T>(self, key))
        }
    }

    /// Polls once: every future of the model is ready, so nothing waits.
    fn run(future: impl Future<Output = Result<(), StorageError>> + Send) {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(result) => result.unwrap(),
            Poll::Pending => panic!("a suite function waited on the in-memory model"),
        }
    }

    macro_rules! suite_tests {
        ($($name:ident),* $(,)?) => {$(
            #[test]
            fn $name() {
                run(suite::$name(&Model::default()));
            }
        )*};
    }

    suite_tests!(
        write_read_replace_read_all,
        two_column_key_write_read_replace_read_all,
        text_with_quote_round_trips,
        read_where_one_condition_descending_limit,
        read_where_two_conditions,
        read_where_each_operator,
        is_null_and_is_not_null,
        text_byte_order,
        null_order_column_place,
        delete_keeps_row_sharing_first_key,
        equal_order_column_ascending_key,
        count_each_filter,
        delete_true_then_false,
        unknown_column_is_refused,
    );

    macro_rules! fault_tests {
        ($($test:ident: $fault:ident breaks $name:ident),* $(,)?) => {$(
            #[test]
            #[should_panic(expected = "assertion")]
            fn $test() {
                run(suite::$name(&Model::with(Fault::$fault)));
            }
        )*};
    }

    fault_tests!(
        kept_replaced_row_fails: KeepReplaced breaks write_read_replace_read_all,
        kept_replaced_pair_fails: KeepReplaced breaks two_column_key_write_read_replace_read_all,
        null_equal_to_null_fails_the_read: NullEqualsNull breaks read_where_each_operator,
        null_equal_to_null_fails_the_count: NullEqualsNull breaks count_each_filter,
        folded_case_fails: FoldCase breaks text_byte_order,
        null_last_ascending_fails: NullsLast breaks null_order_column_place,
        descending_key_ties_fail: TiesDescending breaks equal_order_column_ascending_key,
        delete_always_true_fails: DeleteAlwaysTrue breaks delete_true_then_false,
        unchecked_column_fails: SkipColumnCheck breaks unknown_column_is_refused,
    );

    #[test]
    #[should_panic(expected = "needs its table empty")]
    fn a_table_that_is_not_empty_is_refused() {
        let model = Model::default();
        run(suite::delete_true_then_false(&model));
        run(suite::write_read_replace_read_all(&model));
        run(suite::count_each_filter(&model));
    }
}

#[cfg(feature = "blocking")]
mod blocking_suite {
    use super::*;
    use sc_storage::blocking::{BlockingStorage, conformance as suite};

    impl<T: StorageRow> BlockingStorage<T> for Model {
        fn read(&self, key: &[V]) -> Result<Option<T>, StorageError> {
            Model::read(self, key)
        }
        fn read_all(&self) -> Result<Vec<T>, StorageError> {
            Model::read_all(self)
        }
        fn write(&self, row: &T) -> Result<(), StorageError> {
            Model::write(self, row)
        }
        fn read_where(
            &self,
            filter: &Filter,
            order: &Order,
            limit: NonZeroU32,
        ) -> Result<Vec<T>, StorageError> {
            Model::read_where(self, filter, order, limit)
        }
        fn count(&self, filter: &Filter) -> Result<u64, StorageError> {
            Model::count::<T>(self, filter)
        }
        fn delete(&self, key: &[V]) -> Result<bool, StorageError> {
            Model::delete::<T>(self, key)
        }
    }

    #[test]
    fn read_where_count_delete_match_async() {
        suite::read_where_count_delete_match_async(&Model::default()).unwrap();
    }

    #[test]
    fn each_broken_rule_fails_the_blocking_function() {
        for fault in [
            Fault::NullsLast,
            Fault::NullEqualsNull,
            Fault::DeleteAlwaysTrue,
        ] {
            let model = Model::with(fault);
            let outcome = std::panic::catch_unwind(move || {
                suite::read_where_count_delete_match_async(&model)
            });
            assert!(outcome.is_err());
        }
    }
}
