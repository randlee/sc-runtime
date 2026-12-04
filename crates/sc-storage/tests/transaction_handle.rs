//! Handle projection and refusal tests. The recording driver is not an engine.
#![cfg(feature = "async")]
use sc_storage::{
    AtomicStorage, Filter, Order, RowDescription, StorageError, StorageErrorKind, StorageRow,
    StorageValue as V, Transaction, TransactionDriver, TransactionFuture, TransactionMode as Mode,
    TransactionSpec,
};
use std::{
    future::Future,
    num::NonZeroU32,
    task::{Context, Poll, Waker},
};

fn run<R>(future: impl Future<Output = R> + Send) -> R {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("recording driver must finish in one poll"),
    }
}
fn error() -> StorageError {
    StorageError::new(
        StorageErrorKind::Other,
        "TEST.CODEC",
        "codec error",
        false,
        "Use valid values.",
    )
}
#[derive(Debug, PartialEq)]
struct Row<const KIND: u8 = 0>(i64);
impl<const KIND: u8> StorageRow for Row<KIND> {
    const TABLE: &'static str = if KIND == 1 { "other" } else { "items" };
    const COLUMNS: &'static [&'static str] = if KIND == 1 { &["other_id"] } else { &["id"] };
    const KEY_COLUMNS: &'static [&'static str] = if KIND == 2 { &[] } else { Self::COLUMNS };
    fn encode(&self) -> Result<Vec<V>, StorageError> {
        Ok(match KIND {
            3 => vec![],
            4 => vec![V::Real(f64::NAN)],
            _ => vec![V::Integer(self.0)],
        })
    }
    fn decode(values: Vec<V>) -> Result<Self, StorageError> {
        if KIND == 5 {
            return Err(error());
        }
        match values.as_slice() {
            [V::Integer(id)] => Ok(Self(*id)),
            _ => Err(error()),
        }
    }
}
#[derive(Default)]
struct Driver {
    calls: Vec<(&'static str, RowDescription, Vec<V>)>,
    fail: bool,
}
impl Driver {
    fn record(
        &mut self,
        method: &'static str,
        row: RowDescription,
        values: Vec<V>,
    ) -> Result<(), StorageError> {
        self.calls.push((method, row, values));
        if self.fail { Err(error()) } else { Ok(()) }
    }
}
impl TransactionDriver for Driver {
    fn read<'a>(
        &'a mut self,
        row: RowDescription,
        key: &'a [V],
    ) -> TransactionFuture<'a, Option<Vec<V>>> {
        Box::pin(async move {
            self.record("read", row, key.to_vec())?;
            Ok(Some(vec![V::Integer(1)]))
        })
    }
    fn write<'a>(&'a mut self, row: RowDescription, values: Vec<V>) -> TransactionFuture<'a, ()> {
        Box::pin(async move { self.record("write", row, values) })
    }
    fn insert<'a>(&'a mut self, row: RowDescription, values: Vec<V>) -> TransactionFuture<'a, ()> {
        Box::pin(async move { self.record("insert", row, values) })
    }
    fn delete<'a>(&'a mut self, row: RowDescription, key: &'a [V]) -> TransactionFuture<'a, bool> {
        Box::pin(async move {
            self.record("delete", row, key.to_vec())?;
            Ok(true)
        })
    }
    fn read_where<'a>(
        &'a mut self,
        row: RowDescription,
        _: &'a Filter,
        _: &'a Order,
        _: NonZeroU32,
    ) -> TransactionFuture<'a, Vec<Vec<V>>> {
        Box::pin(async move {
            self.record("read_where", row, vec![])?;
            Ok(vec![vec![V::Integer(1)]])
        })
    }
    fn count<'a>(&'a mut self, row: RowDescription, _: &'a Filter) -> TransactionFuture<'a, u64> {
        Box::pin(async move {
            self.record("count", row, vec![])?;
            Ok(7)
        })
    }
}

#[test]
fn transaction_spec_preserves_owned_name_and_mode() {
    let name = String::from("application operation");
    for mode in [Mode::ReadOnly, Mode::ReadWrite] {
        let spec = TransactionSpec::new(name.clone(), mode);
        assert_eq!(spec.name(), name);
        assert_eq!(spec.mode(), mode);
        assert_eq!(spec.clone().name(), name);
    }
}

#[test]
fn read_only_mutations_return_the_recorded_error_without_driver_calls() {
    let mut driver = Driver::default();
    for operation in 0..3 {
        let failure = {
            let mut tx = Transaction::new(&mut driver, Mode::ReadOnly);
            match operation {
                0 => run(tx.write(&Row::<0>(1))),
                1 => run(tx.insert(&Row::<0>(1))),
                _ => run(tx.delete::<Row>(&[V::Integer(1)])).map(|_| ()),
            }
            .unwrap_err()
        };
        assert_eq!(failure.code(), "STO.READ_ONLY_TRANSACTION");
        assert_eq!(failure.kind(), StorageErrorKind::Other);
        assert!(!failure.retryable());
        assert_eq!(driver.calls.len(), 0);
    }
}

#[test]
fn each_method_projects_row_types_values_and_results_through_one_handle() {
    let mut driver = Driver::default();
    {
        let mut tx = Transaction::new(&mut driver, Mode::ReadWrite);
        run(tx.write(&Row::<0>(1))).unwrap();
        run(tx.insert(&Row::<1>(2))).unwrap();
        assert_eq!(run(tx.read::<Row>(&[V::Integer(1)])).unwrap(), Some(Row(1)));
        assert!(run(tx.delete::<Row<1>>(&[V::Integer(2)])).unwrap());
        let filter = Filter::new(vec![]).unwrap();
        let order = Order::new::<Row>("id", false).unwrap();
        assert_eq!(
            run(tx.read_where::<Row>(&filter, &order, NonZeroU32::new(3).unwrap())).unwrap(),
            [Row(1)]
        );
        assert_eq!(run(tx.count::<Row<1>>(&filter)).unwrap(), 7);
    }
    let methods: Vec<_> = driver.calls.iter().map(|(method, _, _)| *method).collect();
    assert_eq!(
        methods,
        ["write", "insert", "read", "delete", "read_where", "count"]
    );
    assert_eq!(driver.calls[0].1.table, "items");
    assert_eq!(driver.calls[0].1.columns, ["id"]);
    assert_eq!(driver.calls[0].1.key_columns, ["id"]);
    assert_eq!(driver.calls[1].1.table, "other");
    assert_eq!(driver.calls[1].2, [V::Integer(2)]);
    assert_eq!(driver.calls[3].1.key_columns, ["other_id"]);
}

#[test]
fn invalid_inputs_never_reach_the_driver() {
    let mut driver = Driver::default();
    {
        let mut tx = Transaction::new(&mut driver, Mode::ReadWrite);
        assert_eq!(
            run(tx.write(&Row::<2>(1))).unwrap_err().code(),
            "STO.INVALID_ROW_TYPE"
        );
        assert_eq!(
            run(tx.insert(&Row::<3>(1))).unwrap_err().code(),
            "STO.INVALID_VALUE"
        );
        assert_eq!(
            run(tx.write(&Row::<4>(1))).unwrap_err().code(),
            "STO.INVALID_VALUE"
        );
        assert_eq!(
            run(tx.read::<Row>(&[])).unwrap_err().code(),
            "STO.KEY_MISMATCH"
        );
        assert_eq!(
            run(tx.delete::<Row>(&[V::Real(f64::NAN)]))
                .unwrap_err()
                .code(),
            "STO.INVALID_VALUE"
        );
        let condition = sc_storage::Condition::is_null::<Row<1>>("other_id").unwrap();
        let filter = Filter::new(vec![condition]).unwrap();
        assert_eq!(
            run(tx.count::<Row>(&filter)).unwrap_err().code(),
            "STO.UNKNOWN_COLUMN"
        );
        let filter = Filter::new(vec![]).unwrap();
        let order = Order::new::<Row<1>>("other_id", false).unwrap();
        assert_eq!(
            run(tx.read_where::<Row>(&filter, &order, NonZeroU32::new(1).unwrap()))
                .unwrap_err()
                .code(),
            "STO.UNKNOWN_COLUMN"
        );
    }
    assert!(driver.calls.is_empty());
}

#[test]
fn codec_and_driver_failures_keep_their_original_classification() {
    let mut driver = Driver::default();
    let mut tx = Transaction::new(&mut driver, Mode::ReadOnly);
    assert_eq!(
        run(tx.read::<Row<5>>(&[V::Integer(1)])).unwrap_err().code(),
        "TEST.CODEC"
    );
    let mut driver = Driver {
        fail: true,
        ..Default::default()
    };
    let mut tx = Transaction::new(&mut driver, Mode::ReadWrite);
    let error = run(tx.write(&Row::<0>(1))).unwrap_err();
    assert_eq!(error.code(), "TEST.CODEC");
    assert_eq!(error.kind(), StorageErrorKind::Other);
}

// Type-level producer proof only; this port claims no commit/rollback semantics.
struct ProducerPort;
impl AtomicStorage for ProducerPort {
    async fn transaction<R, F>(
        &self,
        spec: &TransactionSpec,
        mut producer: F,
    ) -> Result<R, StorageError>
    where
        R: Send,
        F: for<'a> FnMut(&'a mut Transaction<'_>) -> TransactionFuture<'a, R> + Send,
    {
        let mut driver = Driver::default();
        producer(&mut Transaction::new(&mut driver, spec.mode())).await
    }
}
#[test]
fn producer_can_capture_a_non_static_reference_and_returns_a_send_future() {
    let input = String::from("borrowed input");
    let borrowed = &input;
    let spec = TransactionSpec::new("capture", Mode::ReadOnly);
    let result = run(ProducerPort.transaction(&spec, |tx| {
        let owned = borrowed.clone();
        Box::pin(async move {
            assert_eq!(tx.count::<Row>(&Filter::new(vec![])?).await?, 7);
            Ok(owned)
        })
    }))
    .unwrap();
    assert_eq!(result, input);
}

#[test]
fn upgrade_data_step_lends_handle_and_survives_cloning() {
    let step = sc_storage::UpgradeStep::new("one", "two")
        .with_data_step(|tx| Box::pin(async move { tx.insert(&Row::<0>(7)).await }));
    let cloned = step.clone();
    assert!(format!("{cloned:?}").contains("has_data_step: true"));
    drop(step);
    let mut driver = Driver::default();
    let mut tx = Transaction::new(&mut driver, Mode::ReadWrite);
    run(cloned.data_step().unwrap()(&mut tx)).unwrap();
    assert_eq!(driver.calls.len(), 1);
    assert_eq!(driver.calls[0].0, "insert");
    assert_eq!(driver.calls[0].2, [V::Integer(7)]);
    driver.fail = true;
    let mut tx = Transaction::new(&mut driver, Mode::ReadWrite);
    assert_eq!(
        run(cloned.data_step().unwrap()(&mut tx))
            .unwrap_err()
            .code(),
        "TEST.CODEC"
    );
}
