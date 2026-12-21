/// A dotted operation name made of two or more nonempty segments of `[a-z0-9_]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct OpName(&'static str);

impl OpName {
    /// Validates a static operation name. In a const item, callers can reject invalid literals
    /// at compile time. See the crate-level example.
    pub const fn new(name: &'static str) -> Option<Self> {
        if valid(name) { Some(Self(name)) } else { None }
    }

    /// Returns the original dotted name.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

const fn valid(name: &str) -> bool {
    let mut remaining = name.as_bytes();
    let mut empty = true;
    let mut dotted = false;
    while let Some((&byte, rest)) = remaining.split_first() {
        match byte {
            b'.' if !empty => {
                empty = true;
                dotted = true;
            }
            b'a'..=b'z' | b'0'..=b'9' | b'_' => empty = false,
            _ => return false,
        }
        remaining = rest;
    }
    dotted && !empty
}

/// Returns the HTTP path for a valid dotted operation name.
pub fn op_path(name: &str) -> Option<String> {
    valid(name).then(|| format!("/ops/{name}"))
}

/// Returns the MCP tool name for a dotted operation name.
pub fn tool_name(name: &OpName) -> String {
    name.as_str().replace('.', "_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_name_rejects_invalid() {
        const INVALID: [Option<OpName>; 6] = [
            OpName::new(""),
            OpName::new("widget"),
            OpName::new(".create"),
            OpName::new("widget."),
            OpName::new("widget..create"),
            OpName::new("Widget.create"),
        ];
        assert_eq!(INVALID, [None; 6]);
        const VALID: Option<OpName> = OpName::new("widget_2.create_v1");
        assert_eq!(VALID.expect("valid literal").as_str(), "widget_2.create_v1");
    }

    #[test]
    fn op_path_is_one_segment() {
        for name in ["widget.create", "widget.v2.get", "a0._1"] {
            let path = op_path(name).expect("valid operation");
            assert_eq!(path, format!("/ops/{name}"));
            assert_eq!(path.trim_start_matches("/ops").matches('/').count(), 1);
        }
    }

    #[test]
    fn op_path_rejects_slash_and_percent() {
        assert_eq!(op_path("widget.get/other"), None);
        assert_eq!(op_path("widget.get%2Fother"), None);
    }
}
