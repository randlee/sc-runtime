//! Stable codes emitted by sc-command.

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        NOT_FOUND = "The named item does not exist.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
        UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
        INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
    }
    pub enum CommandError;

    ENVELOPE_DISCRIMINANT(detail) wire "ENVELOPE.DISCRIMINANT"
        => INVALID_INPUT, Error, "invalid envelope: {detail}",
           "Send version, ok, data, and error. Success sets error to JSON null. Failure sets data to JSON null.";

    ENVELOPE_SERIALIZATION wire "ENVELOPE.SERIALIZATION"
        => INTERNAL, Error, "the response payload could not be serialized to JSON",
           "Return a payload that serializes to JSON.";

    INPUT_INVALID(detail) wire "INPUT.INVALID"
        => INVALID_INPUT, Error, "{detail}",
           "Correct the input to match the operation's schema.";

    OPS_DUPLICATE_NAME(name) wire "OPS.DUPLICATE_NAME"
        => INVALID_INPUT, Error, "operation name `{name}` is registered twice",
           "Register each operation name once.";

    OPS_SCHEMA_COMPONENT_COLLISION(name) wire "OPS.SCHEMA_COMPONENT_COLLISION"
        => CONFLICT, Error, "OpenAPI schema component `{name}` has conflicting definitions",
           "Give each schema type a unique component name.";
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;

#[cfg(all(test, feature = "server"))]
#[path = "../../../docs/upgrade/responses.rs"]
mod upgrade_responses;
