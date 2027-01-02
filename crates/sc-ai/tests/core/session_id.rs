use crate::new_native_session_id;

#[test]
fn native_session_id_is_uuid_text_with_the_ulid_timestamp() {
    let started_ms = 1_700_000_000_123;
    let id = new_native_session_id(started_ms);
    assert_eq!(id.len(), 36);
    assert_eq!(&id[8..9], "-");
    assert_eq!(&id[13..14], "-");
    assert_eq!(&id[18..19], "-");
    assert_eq!(&id[23..24], "-");

    let compact: String = id.chars().filter(|character| *character != '-').collect();
    assert_eq!(compact.len(), 32);
    assert!(
        compact
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    );
    assert!(u128::from_str_radix(&compact, 16).is_ok());

    let bytes = std::array::from_fn(|index| {
        u8::from_str_radix(&compact[index * 2..index * 2 + 2], 16).unwrap()
    });
    let ulid = ulid::Ulid::from_bytes(bytes);
    assert_eq!(ulid.timestamp_ms(), started_ms);
    assert_eq!(&bytes[..6], &started_ms.to_be_bytes()[2..]);
}

#[test]
fn native_session_id_masks_timestamps_to_the_ulid_width() {
    let id = new_native_session_id(u64::MAX);
    let compact: String = id.chars().filter(|character| *character != '-').collect();
    let bytes = std::array::from_fn(|index| {
        u8::from_str_radix(&compact[index * 2..index * 2 + 2], 16).unwrap()
    });
    let ulid = ulid::Ulid::from_bytes(bytes);

    assert_eq!(ulid.timestamp_ms(), (1_u64 << ulid::Ulid::TIME_BITS) - 1);
}
