use std::sync::atomic::{AtomicU64, Ordering};

pub(super) fn fresh_database_name(prefix: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{}_{n}", std::process::id())
}

pub(super) fn enforce_live_database(gate: Result<bool, &'static str>) -> bool {
    match gate {
        Ok(run) => run,
        Err(message) => panic!("{message}"),
    }
}

pub(super) fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    bytes.iter().enumerate().all(|(index, byte)| match index {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_hexdigit(),
    })
}
