//! Native session ids for CLI backends: a UUID made from a ULID's 16 bytes, so the
//! id carries the session start time in its first 48 bits. [REQ-AI-0037, ANC-003]
use std::time::{Duration, UNIX_EPOCH};
use ulid::Ulid;

/// Returns a new native session id for a session that starts at `started_ms`.
///
/// The id is the hyphenated lowercase text of a UUID whose 16 bytes are a new
/// ULID's bytes: the first 48 bits are `started_ms` (milliseconds since the Unix
/// epoch, as `AiHost::now_ms` reports it) and the other 80 bits are random. The
/// UUID version and variant bits are not set. Only new sessions call this; a
/// resumed session passes its stored id to the backend unchanged.
///
/// # Examples
/// ```
/// let id = sc_ai::new_native_session_id(1_700_000_000_000);
/// assert_eq!(id.len(), 36);
/// assert!(id.starts_with("018bcfe5"));
/// ```
#[must_use]
pub fn new_native_session_id(started_ms: u64) -> String {
    uuid_text(Ulid::from_datetime(
        UNIX_EPOCH + Duration::from_millis(started_ms),
    ))
}

fn uuid_text(ulid: Ulid) -> String {
    let b = ulid.to_bytes();
    let mut text = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// The start time, in milliseconds, in the first 48 bits of a native session id.
#[cfg(test)]
pub(crate) fn started_ms(id: &str) -> Option<u64> {
    let hex: String = id.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32 && id.len() == 36)
        .then(|| u64::from_str_radix(&hex[..12], 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_48_bits_are_the_ulid_timestamp() {
        let ulid = Ulid::from_parts(1_700_000_000_123, 0x0123_4567_89ab_cdef_0123);
        let id = uuid_text(ulid);
        assert_eq!(started_ms(&id), Some(ulid.timestamp_ms()));
        assert_eq!(started_ms(&id), Some(1_700_000_000_123));
        // All 16 bytes survive: the UUID text decodes back to the same ULID.
        let bytes: Vec<u8> = id
            .split('-')
            .flat_map(|part| {
                (0..part.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&part[i..i + 2], 16).unwrap())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(Ulid::from_bytes(bytes.try_into().unwrap()), ulid);
    }

    #[test]
    fn a_new_id_has_uuid_shape_and_the_given_start_time() {
        let id = new_native_session_id(1_700_000_000_000);
        let parts: Vec<usize> = id.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert!(
            id.bytes()
                .all(|b| b == b'-' || b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(started_ms(&id), Some(1_700_000_000_000));
        assert_ne!(id, new_native_session_id(1_700_000_000_000));
    }
}
