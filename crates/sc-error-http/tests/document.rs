use sc_error::{Error, Ulid, error_codes};
use sc_error_http::ErrorDocument;

mod codes {
    use super::error_codes;
    error_codes! {
        classes { SAMPLE = "A sample class." }
        WIDE(ratio: f64, big: u64, id: ulid) wire "T.WIDE"
            => SAMPLE, Error, "ratio {ratio} big {big} id {id}", "Retry.";
    }
}

fn wide(ratio: f64) -> Error {
    codes::wide(
        ratio,
        u64::MAX,
        Ulid::from(0x0156_3E3A_B5D3_D676_4C61_EFB9_9302_BD5B),
    )
}

fn sample() -> Error {
    let inner = codes::wide(0.1, 9_223_372_036_854_775_808, Ulid::from(1))
        .with_source(std::io::Error::other("disk gone"));
    wide(1.5e-7).with_hint("second hint").with_source(inner)
}

#[test]
fn round_trip_is_byte_equal_with_float_u64_ulid_and_nested_cause() {
    let error = sample();
    let text = error.to_json();
    let doc: ErrorDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(doc, ErrorDocument::from(&error));
    assert_eq!(doc.to_json(), text, "deserialize->serialize byte equality");
    assert_eq!(doc.details["big"], serde_json::json!(u64::MAX));
    assert_eq!(doc.details["big"].as_u64(), Some(u64::MAX));
    assert_eq!(doc.details["id"], "01ARZ3NDEKTSV4RRFFQ69G5FAV");
    assert_eq!(doc.cause.len(), 1);
    assert_eq!(doc.cause[0]["schema"], "sc-error/1");
    assert_eq!(
        doc.cause[0]["details"]["big"].as_u64(),
        Some(9_223_372_036_854_775_808)
    );
    assert_eq!(doc.cause[0]["cause"][0]["message"], "disk gone");
}

#[test]
fn floats_survive_exactly_across_awkward_values() {
    for value in [
        0.1,
        1.0,
        1.5e-7,
        1e21,
        1e16,
        123_456_789.123_456_79,
        f64::MIN_POSITIVE,
        f64::MAX,
        5e-324,
        0.30000000000000004,
        2.2250738585072014e-308,
        1.7976931348623157e300,
    ] {
        let text = wide(value).to_json();
        let doc: ErrorDocument = serde_json::from_str(&text).unwrap();
        assert_eq!(doc.to_json(), text, "value {value:?}");
        assert_eq!(
            doc.details["ratio"].as_f64(),
            Some(value),
            "value {value:?}"
        );
    }
}

#[test]
fn control_character_escapes_are_byte_equal() {
    let error = codes::wide(1.0, 1, Ulid::from(1))
        .with_message("a\u{8}b\u{c}c\u{1f}d\te\u{7f}f\u{2028}\u{1F600}");
    let text = error.to_json();
    let doc: ErrorDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(doc.to_json(), text);
}

#[test]
fn details_keep_insertion_order() {
    let error = wide(2.0)
        .with_field("zeta", 1_i64)
        .with_field("alpha", 2_i64);
    let text = error.to_json();
    let doc: ErrorDocument = serde_json::from_str(&text).unwrap();
    assert_eq!(doc.to_json(), text);
}
