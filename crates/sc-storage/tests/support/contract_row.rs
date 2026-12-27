use sc_lint_attributes::sc_lint as sc_record;
use sc_storage::{StorageError, StorageRow, StorageValue as V, codes};

#[derive(Debug, PartialEq)]
#[sc_record(record("REQ-STO-0002"))]
pub struct Record<const LAYOUT: u8 = 0> {
    pub tenant: String,
    pub sequence: i64,
    pub payload: Vec<u8>,
}

#[sc_record(record("REQ-STO-0004"))]
pub fn invalid_value() -> sc_error::Error {
    codes::invalid("invalid encoded row")
}

impl<const LAYOUT: u8> StorageRow for Record<LAYOUT> {
    const TABLE: &'static str = "consumer_events";
    const COLUMNS: &'static [&'static str] = match LAYOUT {
        2 => &["sequence", "sequence", "tenant"],
        7 => &["sequence", "payload", "other"],
        _ => &["sequence", "payload", "tenant"],
    };
    const KEY_COLUMNS: &'static [&'static str] = match LAYOUT {
        1 => &[],
        3 => &["missing"],
        4 => &["tenant", "tenant"],
        7 => &["other", "sequence"],
        _ => &["tenant", "sequence"],
    };
    fn encode(&self) -> Result<Vec<V>, sc_error::Error> {
        let mut values = vec![
            V::Integer(self.sequence),
            V::Blob(self.payload.clone()),
            V::Text(self.tenant.clone()),
        ];
        if LAYOUT == 5 {
            values.pop();
        }
        if LAYOUT == 6 {
            values[1] = V::Real(f64::NAN);
        }
        Ok(values)
    }
    fn decode(values: Vec<V>) -> Result<Self, sc_error::Error> {
        match <Vec<V> as TryInto<[V; 3]>>::try_into(values) {
            Ok([V::Integer(sequence), V::Blob(payload), V::Text(tenant)]) => Ok(Self {
                tenant,
                sequence,
                payload,
            }),
            _ => Err(invalid_value()),
        }
    }
}

#[sc_record(record("REQ-STO-0004"))]
pub fn assert_error<T: std::fmt::Debug>(result: Result<T, sc_error::Error>, code: &str) {
    let error = result.unwrap_err();
    assert_eq!(error.code().wire(), code);
    assert_eq!(error.class(), codes::INVALID_INPUT);
    assert!(!StorageError::of(&error).unwrap().retryable());
    assert!(!error.fields().hints.is_empty());
}
