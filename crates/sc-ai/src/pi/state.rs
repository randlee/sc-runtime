use sc_error::Error;

pub(super) fn version(text: &str) -> Result<(), Error> {
    let mut words = text.split_whitespace();
    let found = if words.next() == Some("pi") {
        words.next().unwrap_or("unknown")
    } else {
        "unknown"
    };
    let mut parts = found.split('.');
    let parsed = (|| {
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        parts.next().is_none().then_some((major, minor, patch))
    })();
    match parsed {
        Some(version) if version >= super::MIN_PI_VERSION => Ok(()),
        Some(_) => Err(crate::error::backend_version_unsupported(
            "pi", "0.9.0", found,
        )),
        None => Err(crate::error::backend_version_unsupported(
            "pi", "0.9.0", "unknown",
        )),
    }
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
