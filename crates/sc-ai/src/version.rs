//! CLI adapters extract the version from their own wire format before checking it.
type Version = (u32, u32, u32);

pub(crate) fn parse(raw: &str) -> Option<Version> {
    let mut parts = raw.split_whitespace().next()?.split('.');
    let version = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(version)
}

#[derive(Debug, PartialEq)]
pub(crate) struct Unsupported {
    pub(crate) minimum: Version,
    pub(crate) found: String,
}

impl Unsupported {
    pub(crate) fn error(self, backend: &str) -> sc_error::Error {
        let (major, minor, patch) = self.minimum;
        crate::error::backend_version_unsupported(
            backend,
            format!("{major}.{minor}.{patch}"),
            self.found,
        )
    }
}

pub(crate) fn check(raw: &str, minimum: Version) -> Result<(), Unsupported> {
    let found = match parse(raw) {
        Some(version) if version >= minimum => return Ok(()),
        Some(_) => raw,
        None => "unknown",
    };
    Err(Unsupported {
        minimum,
        found: found.into(),
    })
}
