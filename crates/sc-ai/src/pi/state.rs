use sc_error::Error;

pub(super) fn version(text: &str) -> Result<(), Error> {
    let mut words = text.split_whitespace();
    let found = if words.next() == Some("pi") {
        words.next().unwrap_or("unknown")
    } else {
        "unknown"
    };
    crate::version::check(found, super::MIN_PI_VERSION).map_err(|e| e.error("pi"))
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn minimum_and_newer_versions_are_accepted() {
        for text in ["pi 0.9.0 (abc)", "pi 0.10.0 (abc)", "pi 1.0.0"] {
            assert!(version(text).is_ok(), "{text}");
        }
        for text in ["pi 0.8.9", "pi unknown", "", "pi 0.9.0.1"] {
            assert_eq!(
                version(text).unwrap_err().code(),
                crate::error::BACKEND_VERSION_UNSUPPORTED
            );
        }
    }
}
