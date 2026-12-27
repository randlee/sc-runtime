//! Caller-owned store error vectors used by the runtime lifecycle tests.
sc_error::error_codes! {
    classes { INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.", }
    OPEN(detail) wire "STORE.OPEN" => INTERNAL, Error, "{detail}", "";
    CAUSAL(detail) wire "STORE.CAUSAL" => INTERNAL, Error, "{detail}", "";
    TEST_STORES(detail) wire "TEST.STORES" => INTERNAL, Error, "{detail}", "";
    SENTINEL(detail) wire "SENTINEL" => INTERNAL, Error, "{detail}", "";
}

pub fn make(
    code: sc_error::Code,
    message: impl Into<String>,
    hint: impl Into<String>,
    cause: Option<String>,
) -> sc_error::Error {
    let error = sc_error::Error::from_code(code, message.into()).with_hint(hint.into());
    match cause {
        Some(cause) => error.with_source(std::io::Error::other(cause)),
        None => error,
    }
}
