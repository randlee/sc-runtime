//! Shared engine-neutral adapter fixtures and acceptance cases.
//! Factories supply empty stores and create their own engine-specific schema.
use crate::{Filter, StorageRow, StorageValue as V, codes};
use sc_error::Error as E;
use sc_lint_attributes::sc_lint as sc_record;
#[derive(Clone, Debug, PartialEq)]
#[sc_record(record("REQ-STO-0006"))]
pub struct Item {
    pub id: i64,
    pub label: String,
    pub score: Option<i64>,
    pub ratio: f64,
}
impl StorageRow for Item {
    const TABLE: &'static str = "conformance_items";
    const COLUMNS: &'static [&'static str] = &["id", "label", "score", "ratio"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Integer(self.id),
            V::Text(self.label.clone()),
            self.score.map_or(V::Null, V::Integer),
            V::Real(self.ratio),
        ])
    }
    fn decode(v: Vec<V>) -> Result<Self, E> {
        match <Vec<V> as TryInto<[V; 4]>>::try_into(v) {
            Ok([V::Integer(id), V::Text(label), score, V::Real(ratio)]) => {
                let score = match score {
                    V::Null => None,
                    V::Integer(x) => Some(x),
                    _ => return Err(codes::invalid("bad score")),
                };
                Ok(Self {
                    id,
                    label,
                    score,
                    ratio,
                })
            }
            _ => Err(codes::invalid("bad item")),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
#[sc_record(record("REQ-STO-0006"))]
pub struct Pair {
    pub tenant: String,
    pub sequence: i64,
    pub payload: Vec<u8>,
}
impl StorageRow for Pair {
    const TABLE: &'static str = "conformance_pairs";
    const COLUMNS: &'static [&'static str] = &["sequence", "payload", "tenant"];
    const KEY_COLUMNS: &'static [&'static str] = &["tenant", "sequence"];
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![
            V::Integer(self.sequence),
            V::Blob(self.payload.clone()),
            V::Text(self.tenant.clone()),
        ])
    }
    fn decode(v: Vec<V>) -> Result<Self, E> {
        match <Vec<V> as TryInto<[V; 3]>>::try_into(v) {
            Ok([V::Integer(sequence), V::Blob(payload), V::Text(tenant)]) => Ok(Self {
                tenant,
                sequence,
                payload,
            }),
            _ => Err(codes::invalid("bad pair")),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
#[sc_record(record("REQ-STO-0006"))]
pub struct Generated {
    pub id: i64,
    pub label: String,
}
impl StorageRow for Generated {
    const TABLE: &'static str = "conformance_generated";
    const COLUMNS: &'static [&'static str] = &["id", "label"];
    const KEY_COLUMNS: &'static [&'static str] = &["id"];
    const GENERATED_KEY: bool = true;
    fn encode(&self) -> Result<Vec<V>, E> {
        Ok(vec![V::Integer(self.id), V::Text(self.label.clone())])
    }
    fn decode(v: Vec<V>) -> Result<Self, E> {
        match <Vec<V> as TryInto<[V; 2]>>::try_into(v) {
            Ok([V::Integer(id), V::Text(label)]) => Ok(Self { id, label }),
            _ => Err(codes::invalid("bad generated row")),
        }
    }
}
/// Seed these rows before invoking a reader-only suite.
#[sc_record(record("REQ-STO-0006"))]
pub fn reader_rows() -> Vec<Item> {
    vec![
        item(1, "alpha", Some(10)),
        item(2, "beta", Some(20)),
        item(3, "amber", None),
        item(4, "Beta", Some(20)),
    ]
}
pub(crate) fn item(id: i64, label: &str, score: Option<i64>) -> Item {
    Item {
        id,
        label: label.into(),
        score,
        ratio: 1.25,
    }
}
pub(crate) fn pair() -> Pair {
    Pair {
        tenant: "t-'é".into(),
        sequence: 9,
        payload: vec![0, 255],
    }
}
// Same sequence values force the text bytes to distinguish each composite key.
pub(crate) fn bytewise_pairs() -> Vec<Pair> {
    ["a ", "A ", "a", "A"]
        .into_iter()
        .flat_map(|tenant| {
            [2, 1].into_iter().map(move |sequence| Pair {
                tenant: tenant.into(),
                sequence,
                payload: vec![tenant.as_bytes()[0], tenant.len() as u8, sequence as u8],
            })
        })
        .collect()
}
pub(crate) fn conflict() -> E {
    codes::write_conflict("controlled write conflict")
}
pub(crate) fn cases() -> Vec<(Filter, Vec<i64>)> {
    vec![
        (Filter::all().eq("score", V::Integer(20)), vec![2, 4]),
        (Filter::all().ne("score", V::Integer(20)), vec![1]),
        (Filter::all().lt("score", V::Integer(20)), vec![1]),
        (Filter::all().le("score", V::Integer(10)), vec![1]),
        (Filter::all().gt("score", V::Integer(10)), vec![2, 4]),
        (Filter::all().ge("score", V::Integer(20)), vec![2, 4]),
        (
            Filter::all().r#in("id", vec![V::Integer(1), V::Integer(3)]),
            vec![1, 3],
        ),
        (Filter::all().r#in("id", vec![]), vec![]),
        (
            Filter::all().like("label", V::Text("b%".into())),
            vec![2, 4],
        ),
        (Filter::all().is_null("score"), vec![3]),
        (Filter::all().is_not_null("score"), vec![1, 2, 4]),
        (
            Filter::all()
                .ge("score", V::Integer(20))
                .lt("id", V::Integer(4)),
            vec![2],
        ),
        (Filter::all().eq("score", V::Null), vec![]),
    ]
}
macro_rules! conformance_suite {
    ($($async:ident)?; $($wait:tt)*) => {
    /// Reader-only conformance; seed reader_rows() through the adapter's write port first.
    #[sc_record(record("REQ-STO-0006"))]
    pub $($async)? fn run_reader_suite<R: Reader<Item>>(reader: &R) -> Result<(), E> {
        assert_eq!(Reader::<Item>::count(reader, &Filter::all())$($wait)*?, 4);
        assert_eq!(
            Reader::<Item>::get(reader, &[V::Integer(2)])$($wait)*?,
            Some(reader_rows()[1].clone())
        );
        assert!(
            Reader::<Item>::get(reader, &[V::Integer(999)])
                $($wait)*?
                .is_none()
        );
        for (filter, expected) in cases() {
            let rows =
                Reader::<Item>::select(reader, &Query::new(filter.clone()).order("id", Dir::Asc))
                    $($wait)*?;
            assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), expected);
            assert_eq!(
                Reader::<Item>::count(reader, &filter)$($wait)*?,
                expected.len() as u64
            );
        }
        let q = Query::new(Filter::all().is_not_null("score"))
            .order("score", Dir::Desc)
            .order("id", Dir::Desc)
            .offset(1)
            .limit(1);
        assert_eq!(
            Reader::<Item>::select(reader, &q)
                $($wait)*?
                .iter()
                .map(|r| r.id)
                .collect::<Vec<_>>(),
            vec![2]
        );
        assert_eq!(Reader::<Item>::count(reader, q.filter())$($wait)*?, 3);
        assert!(
            Reader::<Item>::select(reader, &Query::new(Filter::all()).order("absent", Dir::Asc))
                $($wait)*
                .is_err()
        );
        Ok(())
    }
    // Regression for case-folding or PAD SPACE indexes that collapse distinct text keys.
    $($async)? fn bytewise_composite_keys<A: Writer<Pair>>(store: &A) -> Result<(), E> {
        let mut expected = bytewise_pairs();
        for row in &expected {
            let key = vec![V::Text(row.tenant.clone()), V::Integer(row.sequence)];
            assert_eq!(Writer::<Pair>::insert(store, row)$($wait)*?, key);
            assert_eq!(Reader::<Pair>::get(store, &key)$($wait)*?, Some(row.clone()));
        }
        expected.sort_by(|a, b| {
            a.tenant
                .as_bytes()
                .cmp(b.tenant.as_bytes())
                .then(a.sequence.cmp(&b.sequence))
        });
        let query = Query::new(Filter::all())
            .order("tenant", Dir::Asc)
            .order("sequence", Dir::Asc);
        assert_eq!(Reader::<Pair>::select(store, &query)$($wait)*?, expected);
        for tenant in ["A", "A ", "a", "a "] {
            assert_eq!(
                Reader::<Pair>::count(store, &Filter::all().eq("tenant", V::Text(tenant.into())))
                    $($wait)*?,
                2
            );
        }
        let mut changed = expected[0].clone();
        changed.payload = vec![9, 0, 255];
        Writer::<Pair>::upsert(store, &changed)$($wait)*?;
        expected[0] = changed.clone();
        assert_eq!(Reader::<Pair>::select(store, &query)$($wait)*?, expected);
        let key = vec![V::Text(changed.tenant), V::Integer(changed.sequence)];
        assert!(Writer::<Pair>::delete(store, &key)$($wait)*?);
        assert!(!Writer::<Pair>::delete(store, &key)$($wait)*?);
        assert!(Reader::<Pair>::get(store, &key)$($wait)*?.is_none());
        expected.remove(0);
        assert_eq!(Reader::<Pair>::select(store, &query)$($wait)*?, expected);
        assert_eq!(
            Writer::<Pair>::delete_where(store, &Filter::all().eq("tenant", V::Text("a ".into())))
                $($wait)*?,
            2
        );
        expected.retain(|row| row.tenant != "a ");
        assert_eq!(Reader::<Pair>::select(store, &query)$($wait)*?, expected);
        assert_eq!(
            Writer::<Pair>::delete_where(store, &Filter::all())$($wait)*?,
            expected.len() as u64
        );
        assert_eq!(Reader::<Pair>::count(store, &Filter::all())$($wait)*?, 0);
        Ok(())
    }
    $($async)? fn writer_cases<A: Writer<Item> + Writer<Pair> + Writer<Generated> + Transactional>(store: A) -> Result<(), E> {
        bytewise_composite_keys(&store)$($wait)*?;
        let first = item(1, "first-'é", Some(7));
        assert_eq!(
            Writer::<Item>::insert(&store, &first)$($wait)*?,
            vec![V::Integer(1)]
        );
        assert!(Writer::<Item>::insert(&store, &first)$($wait)*.is_err());
        let mut changed = first.clone();
        changed.label = "replacement".into();
        Writer::<Item>::upsert(&store, &changed)$($wait)*?;
        assert_eq!(
            Reader::<Item>::get(&store, &[V::Integer(1)])$($wait)*?,
            Some(changed)
        );
        let paired = pair();
        let pair_key = vec![V::Text(paired.tenant.clone()), V::Integer(paired.sequence)];
        assert_eq!(Writer::<Pair>::insert(&store, &paired)$($wait)*?, pair_key);
        assert_eq!(Reader::<Pair>::get(&store, &pair_key)$($wait)*?, Some(paired));
        let g = Generated {
            id: 0,
            label: "generated".into(),
        };
        let generated = Writer::<Generated>::insert(&store, &g)$($wait)*?;
        assert!(matches!(generated.as_slice(), [V::Integer(_)]));
        let stored = Reader::<Generated>::get(&store, &generated)
            $($wait)*?
            .ok_or_else(|| codes::invalid("inserted generated row missing"))?;
        assert_eq!(vec![V::Integer(stored.id)], generated);
        assert_eq!(stored.label, g.label);
        assert!(Writer::<Item>::delete(&store, &[V::Integer(1)])$($wait)*?);
        assert!(!Writer::<Item>::delete(&store, &[V::Integer(1)])$($wait)*?);
        assert!(
            Reader::<Item>::get(&store, &[V::Integer(1)])
                $($wait)*?
                .is_none()
        );
        Ok(())
    }
    $($async)? fn reader_cases<A: Writer<Item> + Writer<Pair> + Writer<Generated> + Transactional>(store: A) -> Result<(), E> {
        for row in reader_rows() {
            Writer::<Item>::insert(&store, &row)$($wait)*?;
        }
        run_reader_suite(&store)$($wait)*?;
        assert_eq!(
            Writer::<Item>::delete_where(&store, &Filter::all().ge("score", V::Integer(20)))
                $($wait)*?,
            2
        );
        assert_eq!(Reader::<Item>::count(&store, &Filter::all())$($wait)*?, 2);
        Ok(())
    }
    $($async)? fn transaction_cases<A: Writer<Item> + Writer<Pair> + Writer<Generated> + Transactional>(store: A) -> Result<(), E> {
        Transactional::transaction(&store, |tx| {
            producer!({
                let row = item(1, "tx", Some(1));
                tx.insert(&row)$($wait)*?;
                tx.insert(&pair())$($wait)*?;
                assert_eq!(tx.count::<Item>(&Filter::all())$($wait)*?, 1);
                assert_eq!(
                    tx.select::<Item>(&Query::new(Filter::all()))$($wait)*?.len(),
                    1
                );
                let mut row = tx
                    .get::<Item>(&[V::Integer(1)])
                    $($wait)*?
                    .ok_or_else(|| codes::invalid("tx read missing"))?;
                row.label = "tx updated".into();
                tx.upsert(&row)$($wait)*?;
                assert_eq!(
                    tx.delete_where::<Item>(&Filter::all().eq("id", V::Integer(999)))
                        $($wait)*?,
                    0
                );
                Ok(())
            })
        })
        $($wait)*?;
        assert_eq!(
            Reader::<Item>::get(&store, &[V::Integer(1)])
                $($wait)*?
                .map(|r| r.label),
            Some("tx updated".into())
        );
        let rollback: Result<(), E> = Transactional::transaction(&store, |tx| {
            producer!({
                tx.insert(&item(2, "rollback", None))$($wait)*?;
                let mut p = pair();
                p.sequence = 10;
                tx.insert(&p)$($wait)*?;
                Err(codes::invalid("producer failed"))
            })
        })
        $($wait)*;
        let rollback = rollback.unwrap_err();
        assert_eq!(rollback.class(), codes::INVALID_INPUT);
        assert_eq!(rollback.code().wire(), "STO.INVALID");
        assert!(!StorageError::of(&rollback).unwrap().retryable());
        assert!(
            Reader::<Item>::get(&store, &[V::Integer(2)])
                $($wait)*?
                .is_none()
        );
        assert!(
            Reader::<Pair>::get(&store, &[V::Text("t-'é".into()), V::Integer(10)])
                $($wait)*?
                .is_none()
        );
        Transactional::transaction(&store, |tx| {
            producer!({
                assert!(tx.delete::<Item>(&[V::Integer(1)])$($wait)*?);
                Ok(())
            })
        })
        $($wait)*?;
        assert!(
            Reader::<Item>::get(&store, &[V::Integer(1)])
                $($wait)*?
                .is_none()
        );
        Ok(())
    }
    $($async)? fn retry_cases<A: Writer<Item> + Writer<Pair> + Writer<Generated> + Transactional>(store: A) -> Result<(), E> {
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let attempts = calls.clone();
        Transactional::transaction(&store, move |tx| {
            let attempts = attempts.clone();
            producer!({
                tx.insert(&item(1, "retry", None))$($wait)*?;
                if attempts.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                    return Err(conflict());
                }
                Ok(())
            })
        })
        $($wait)*?;
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert_eq!(Reader::<Item>::count(&store, &Filter::all())$($wait)*?, 1);

        // REQ-STO-0113: inspect the error returned after the adapter exhausts retries.
        let exhausted: Result<(), E> = Transactional::transaction(&store, |_| {
            producer!({ Err(conflict()) })
        })$($wait)*;
        let error = exhausted.unwrap_err();
        assert_eq!(error.code(), codes::WRITE_CONFLICT);
        assert_eq!(error.class(), codes::CONFLICT);
        let variant = StorageError::of(&error).unwrap();
        assert!(matches!(variant, StorageError::WriteConflict { .. }));
        assert!(variant.retryable());
        Ok(())
    }
    /// Runs the writer, key-shape, predicate, paging and transaction acceptance cases.
    #[sc_record(record("REQ-STO-0006"))]
    pub $($async)? fn run_suite<A, F>(make: F) -> Result<(), E>
    where
        A: Writer<Item> + Writer<Pair> + Writer<Generated> + Transactional,
        F: Fn() -> A,
    {
        writer_cases(make())$($wait)*?;
        reader_cases(make())$($wait)*?;
        transaction_cases(make())$($wait)*?;
        retry_cases(make())$($wait)*
    }
    };
}
#[cfg(feature = "async")]
pub use crate::asynchronous::conformance::{
    run_reader_suite as run_async_reader_suite, run_suite as run_async_suite,
};
#[cfg(feature = "sync")]
pub use crate::sync::conformance::{
    run_reader_suite as run_sync_reader_suite, run_suite as run_sync_suite,
};
pub(crate) use conformance_suite;
