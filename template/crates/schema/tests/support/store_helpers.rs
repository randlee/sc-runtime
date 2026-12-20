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

pub(super) fn live_database_gate(
    url: Option<&str>,
    required: bool,
    missing_message: &'static str,
) -> Result<bool, &'static str> {
    if url.is_some_and(|value| !value.is_empty()) {
        Ok(true)
    } else if required {
        Err(missing_message)
    } else {
        Ok(false)
    }
}

pub(super) fn live_database_enabled(
    url_var: &str,
    require_var: &str,
    missing_message: &'static str,
) -> bool {
    let url = std::env::var(url_var).ok();
    let required = std::env::var(require_var).is_ok_and(|value| value == "1");
    let enabled = enforce_live_database(live_database_gate(
        url.as_deref(),
        required,
        missing_message,
    ));
    if !enabled {
        eprintln!(
            "skipping live tests: {url_var} is unset; set it to run live tests, or {require_var}=1 to fail instead of skipping"
        );
    }
    enabled
}

pub(super) fn replace_database(url: &str, database: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, Some(query)),
        None => (url, None),
    };
    let scheme_end = base.find("://").map_or(0, |index| index + 3);
    let mut out = match base[scheme_end..].find('/') {
        Some(slash) => format!("{}/{}", &base[..scheme_end + slash], database),
        None => format!("{base}/{database}"),
    };
    if let Some(query) = query {
        out.push('?');
        out.push_str(query);
    }
    out
}

pub(super) fn statement_for_ident(
    statement: &str,
    name: &str,
    quote: char,
    suffix: &str,
) -> String {
    assert!(
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| { byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' }),
        "generated database name is an identifier"
    );
    let quoted = format!("{quote}{name}{quote}");
    format!("{statement} {quoted}{suffix}")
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
