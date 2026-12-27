use sc_error::Error;
use serde_json::Value;

/// The sc-error/1 document as a serde value.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct ErrorDocument {
    pub schema: String,
    pub code: String,
    pub class: String,
    pub severity: String,
    pub message: String,
    pub details: Value,
    pub hints: Vec<String>,
    pub cause: Vec<Value>,
}

impl From<&Error> for ErrorDocument {
    fn from(error: &Error) -> Self {
        serde_json::from_str(&error.to_json()).expect("sc-error/1 output is valid JSON")
    }
}

impl ErrorDocument {
    /// The document's JSON text.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = Vec::new();
        let mut serializer = serde_json::Serializer::with_formatter(&mut out, ScFormatter);
        serde::Serialize::serialize(self, &mut serializer).expect("document serializes");
        String::from_utf8(out).expect("serde_json writes UTF-8")
    }
}

/// serde_json spells U+0008 and U+000C as `\b` and `\f`; sc-error writes them
/// as `\u0008` and `\u000c`. Matching it keeps `to_json` byte-equal.
struct ScFormatter;

impl serde_json::ser::Formatter for ScFormatter {
    // serde_json's float text is version-dependent (`1e+21` vs `1e21`);
    // sc-error writes `{:?}`. Values in a `Value` are always finite.
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        write!(writer, "{value:?}")
    }

    fn write_char_escape<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        escape: serde_json::ser::CharEscape,
    ) -> std::io::Result<()> {
        use serde_json::ser::CharEscape;
        match escape {
            CharEscape::Backspace => writer.write_all(b"\\u0008"),
            CharEscape::FormFeed => writer.write_all(b"\\u000c"),
            CharEscape::Quote => writer.write_all(b"\\\""),
            CharEscape::ReverseSolidus => writer.write_all(b"\\\\"),
            CharEscape::Solidus => writer.write_all(b"\\/"),
            CharEscape::LineFeed => writer.write_all(b"\\n"),
            CharEscape::CarriageReturn => writer.write_all(b"\\r"),
            CharEscape::Tab => writer.write_all(b"\\t"),
            CharEscape::AsciiControl(byte) => write!(writer, "\\u{byte:04x}"),
        }
    }
}
