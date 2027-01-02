//! Response envelope `{version, ok, data, error}`.

use serde::de::{self, DeserializeOwned, MapAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::fmt::{self, Display};

use crate::ENVELOPE_VERSION;
#[cfg(feature = "schema")]
use crate::constants::ENVELOPE_KEYS;
use sc_error::Error;
pub use sc_error_http::ErrorDocument;

/// sc-ai-cli response envelope.
///
/// Success carries `data` and writes `error` as JSON `null`. Failure carries
/// an [`ErrorDocument`] and writes `data` as JSON `null`. Constructors stamp
/// [`ENVELOPE_VERSION`]. Deserialization keeps the `version` string from the
/// input. An `ok` flag that disagrees with the other field, or an object that
/// does not have exactly the four keys, is rejected with
/// [`crate::codes::ENVELOPE_DISCRIMINANT`] in the error.
#[derive(Debug, Clone, PartialEq)]
pub enum Envelope<T> {
    /// `ok` is true and `data` is `T`.
    Success {
        /// Contract version read or written for this value.
        version: String,
        /// Successful payload. JSON `null` is a valid `T` such as `()` or `None`.
        data: T,
    },
    /// `ok` is false and `error` is the operation error.
    Failure {
        /// Contract version read or written for this value.
        version: String,
        /// Operation error.
        error: Box<ErrorDocument>,
    },
}

impl<T> Envelope<T> {
    /// Builds a success envelope at [`ENVELOPE_VERSION`].
    #[must_use]
    pub fn success(data: T) -> Self {
        Self::Success {
            version: ENVELOPE_VERSION.to_owned(),
            data,
        }
    }

    /// Builds a failure envelope at [`ENVELOPE_VERSION`].
    #[must_use]
    pub fn failure(error: ErrorDocument) -> Self {
        Self::Failure {
            version: ENVELOPE_VERSION.to_owned(),
            error: Box::new(error),
        }
    }

    /// Contract version stored on this value.
    #[must_use]
    pub fn version(&self) -> &str {
        match self {
            Self::Success { version, .. } | Self::Failure { version, .. } => version,
        }
    }

    /// Reports whether this value is the success case.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        matches!(self, Self::Success { .. })
    }

    /// Returns the payload when this value is the success case.
    #[must_use]
    pub fn data(&self) -> Option<&T> {
        match self {
            Self::Success { data, .. } => Some(data),
            Self::Failure { .. } => None,
        }
    }

    /// Returns the error when this value is the failure case.
    #[must_use]
    pub fn error(&self) -> Option<&ErrorDocument> {
        match self {
            Self::Failure { error, .. } => Some(error.as_ref()),
            Self::Success { .. } => None,
        }
    }

    /// Consumes the envelope and returns the success payload or its error document.
    ///
    /// `version` is not part of the result. A caller that still needs the
    /// contract version reads [`version`](Self::version) before calling this
    /// method.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the envelope is the failure case. The error is the
    /// [`ErrorDocument`] the envelope carried.
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_command::Envelope;
    ///
    /// let envelope = Envelope::success("ready");
    /// assert_eq!(envelope.into_result(), Ok("ready"));
    /// ```
    pub fn into_result(self) -> Result<T, Box<ErrorDocument>> {
        match self {
            Self::Success { data, .. } => Ok(data),
            Self::Failure { error, .. } => Err(error),
        }
    }
}

impl<T> From<Result<T, Error>> for Envelope<T> {
    fn from(result: Result<T, Error>) -> Self {
        match result {
            Ok(data) => Self::success(data),
            Err(error) => Self::failure(ErrorDocument::from(&error)),
        }
    }
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    version: &'a str,
    ok: bool,
    data: Option<&'a T>,
    error: Option<&'a ErrorDocument>,
}

// Serde structs also accept positional sequences. Require maps at both
// object boundaries while retaining duplicate-field checks on raw JSON.
struct MapOnly<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for MapOnly<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MapVisitor<T>(std::marker::PhantomData<T>);

        impl<'de, T: Deserialize<'de>> Visitor<'de> for MapVisitor<T> {
            type Value = MapOnly<T>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(MapOnly)
            }
        }

        deserializer.deserialize_map(MapVisitor(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeWire {
    version: String,
    ok: bool,
    data: Value,
    #[serde(deserialize_with = "required_nullable")]
    error: Option<MapOnly<ErrorDocument>>,
}

impl<T: Serialize> Serialize for Envelope<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let wire = match self {
            Self::Success { version, data } => EnvelopeRef {
                version,
                ok: true,
                data: Some(data),
                error: None,
            },
            Self::Failure { version, error } => EnvelopeRef {
                version,
                ok: false,
                data: None,
                error: Some(error.as_ref()),
            },
        };
        wire.serialize(serializer)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Envelope<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let MapOnly(wire) = MapOnly::<EnvelopeWire>::deserialize(deserializer)
            .map_err(|error| de::Error::custom(discriminant(error)))?;
        if wire.ok {
            if wire.error.is_some() {
                return Err(de::Error::custom(discriminant(
                    "ok is true and error is not null",
                )));
            }
            let data = T::deserialize(wire.data).map_err(|e| de::Error::custom(discriminant(e)))?;
            Ok(Self::Success {
                version: wire.version,
                data,
            })
        } else {
            if !wire.data.is_null() {
                return Err(de::Error::custom(discriminant(
                    "ok is false and data is not null",
                )));
            }
            let MapOnly(error) = wire
                .error
                .ok_or_else(|| de::Error::custom(discriminant("ok is false and error is null")))?;
            Ok(Self::Failure {
                version: wire.version,
                error: Box::new(error),
            })
        }
    }
}

fn discriminant(detail: impl Display) -> String {
    let error = crate::codes::envelope_discriminant(detail.to_string());
    format!("{}: {error}", error.code().wire())
}

fn required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

#[cfg(feature = "schema")]
fn envelope_cases(data: Value, error: Value) -> [Value; 2] {
    [
        serde_json::json!({"type":"object", "additionalProperties":false,
             "required":ENVELOPE_KEYS,
             "properties":{"version":{"type":"string"},"ok":{"type":"boolean","enum":[true]},"data":data,"error":{"type":"null"}}}),
        serde_json::json!({"type":"object", "additionalProperties":false,
             "required":ENVELOPE_KEYS,
             "properties":{"version":{"type":"string"},"ok":{"type":"boolean","enum":[false]},"data":{"type":"null"},"error":error}}),
    ]
}

#[cfg(feature = "schema")]
impl<T: schemars::JsonSchema> schemars::JsonSchema for Envelope<T> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("Envelope_{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let cases = envelope_cases(
            generator.subschema_for::<T>().to_value(),
            generator
                .subschema_for::<crate::sc_error_schema::ScError>()
                .to_value(),
        );
        serde_json::Map::from_iter([("oneOf".into(), Value::Array(cases.into()))]).into()
    }
}

#[cfg(feature = "schema")]
impl<T: utoipa::ToSchema + schemars::JsonSchema> utoipa::__dev::ComposeSchema for Envelope<T> {
    fn compose(
        _: Vec<utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>>,
    ) -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{OneOfBuilder, Ref};
        OneOfBuilder::new()
            .item(Ref::from_schema_name(envelope_success_schema_name::<T>()))
            .item(Ref::from_schema_name("EnvelopeFailure"))
            .into()
    }
}

#[cfg(feature = "schema")]
fn envelope_payload_schema_name<T: utoipa::ToSchema + schemars::JsonSchema>() -> String {
    let name = T::name();
    if name != "Vec" {
        return name.into_owned();
    }

    let item_name = vec_item_schema_name::<T>().unwrap_or_else(|| name.into_owned());
    format!("Vec_{item_name}")
}

#[cfg(feature = "schema")]
fn vec_item_schema_name<T: utoipa::ToSchema + schemars::JsonSchema>() -> Option<String> {
    use utoipa::openapi::{
        RefOr,
        schema::{ArrayItems, Schema},
    };

    if let RefOr::T(Schema::Array(array)) = T::schema()
        && let ArrayItems::RefOrSchema(item) = array.items
        && let RefOr::Ref(reference) = *item
        && let Some(name) = reference.ref_location.rsplit('/').next()
        && !name.is_empty()
    {
        return sanitize_component_name(name);
    }

    let mut generator = schemars::SchemaGenerator::default();
    let schema = <T as schemars::JsonSchema>::json_schema(&mut generator).to_value();
    if let Some(name) = schema
        .get("items")
        .and_then(|item| item.get("$ref"))
        .and_then(serde_json::Value::as_str)
        .and_then(|reference| reference.rsplit('/').next())
        .filter(|name| !name.is_empty())
    {
        return sanitize_component_name(name);
    }

    sanitize_component_name(<T as schemars::JsonSchema>::schema_name().as_ref())
        .or_else(|| sanitize_component_name(T::name().as_ref()))
}

#[cfg(feature = "schema")]
fn sanitize_component_name(name: &str) -> Option<String> {
    let mut sanitized = String::with_capacity(name.len());
    let mut separator = false;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            sanitized.push(character);
            separator = false;
        } else if !sanitized.is_empty() && !separator {
            sanitized.push('_');
            separator = true;
        }
    }
    let sanitized = sanitized.trim_matches('_');
    (!sanitized.is_empty()).then(|| sanitized.to_owned())
}

#[cfg(feature = "schema")]
fn envelope_success_schema_name<T: utoipa::ToSchema + schemars::JsonSchema>() -> String {
    format!("EnvelopeSuccess_{}", envelope_payload_schema_name::<T>())
}

#[cfg(feature = "schema")]
pub(crate) fn openapi_object(schema: serde_json::Value) -> utoipa::openapi::schema::Object {
    serde_json::from_value(schema)
        .expect("static wire schemas are checked by all_handwritten_openapi_wire_schemas_convert_without_fallback")
}

#[cfg(feature = "schema")]
impl<T: utoipa::ToSchema + schemars::JsonSchema> utoipa::ToSchema for Envelope<T> {
    fn name() -> std::borrow::Cow<'static, str> {
        format!("Envelope_{}", envelope_payload_schema_name::<T>()).into()
    }

    fn schemas(
        schemas: &mut Vec<(
            String,
            utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>,
        )>,
    ) {
        use utoipa::PartialSchema;

        let [mut success, failure] = envelope_cases(
            serde_json::json!({"type": "null"}),
            serde_json::json!({"$ref": "#/components/schemas/ScError"}),
        )
        .map(openapi_object);
        let payload_schema = T::schema();
        let payload_schema = if T::name() == "Vec" {
            let item_name = vec_item_schema_name::<T>().unwrap_or_else(|| T::name().into_owned());
            match payload_schema {
                utoipa::openapi::RefOr::T(utoipa::openapi::schema::Schema::Array(mut array)) => {
                    array
                        .description
                        .get_or_insert_with(|| format!("A list of {item_name} items."));
                    utoipa::openapi::RefOr::T(utoipa::openapi::schema::Schema::Array(array))
                }
                schema => schema,
            }
        } else {
            payload_schema
        };
        // Keep arbitrary payload components as their native utoipa types.
        success.properties.insert("data".into(), T::schema());
        schemas.extend([
            (envelope_payload_schema_name::<T>(), payload_schema),
            (envelope_success_schema_name::<T>(), success.into()),
            ("EnvelopeFailure".into(), failure.into()),
            ("ScError".into(), crate::sc_error_schema::ScError::schema()),
        ]);
        T::schemas(schemas);
    }
}

#[cfg(all(test, feature = "schema"))]
mod typed_projection_schema {
    use super::Envelope;
    use utoipa::OpenApi;

    #[derive(utoipa::ToSchema, serde::Serialize, schemars::JsonSchema)]
    struct Body {
        value: String,
    }

    #[utoipa::path(post, path = "/typed", responses((status = 200, body = Envelope<Body>)))]
    fn typed_route(value: &str) -> Envelope<Body> {
        Envelope::from(Ok(Body {
            value: value.into(),
        }))
    }

    #[derive(utoipa::OpenApi)]
    #[openapi(paths(typed_route))]
    struct Api;

    // REQ-CMD-0013, NFR-CMD-0010
    #[test]
    fn typed_envelope_schema_validates_both_serialized_results() {
        let spec = serde_json::to_value(Api::openapi()).unwrap();
        let reference = spec["paths"]["/typed"]["post"]["responses"]["200"]["content"]["application/json"]["schema"]["$ref"].as_str().unwrap();
        assert!(reference.contains("Envelope_Body"), "{reference}");
        let schema = serde_json::json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$ref": reference,
            "components": spec["components"]
        });
        let validator = jsonschema::validator_for(&schema).unwrap();
        let failure = Err(crate::codes::input_invalid("bad input"));
        for envelope in [typed_route("typed"), Envelope::from(failure)] {
            let wire = serde_json::to_value(envelope).unwrap();
            validator.validate(&wire).unwrap();
        }
        assert!(!validator.is_valid(&serde_json::json!({
            "version":"1", "ok":true, "data":{"value":42}, "error":null
        })));
    }

    #[test]
    fn actual_typed_path_preserves_generic_envelope_payload_schema() {
        let specification = serde_json::to_value(Api::openapi()).expect("OpenAPI");
        let response = &specification["paths"]["/typed"]["post"]["responses"]["200"];
        assert!(response.to_string().contains("Envelope_Body"));
        let reference = response["content"]["application/json"]["schema"]["$ref"]
            .as_str()
            .expect("typed response schema reference");
        let component = reference
            .strip_prefix("#/components/schemas/")
            .expect("component reference");
        let schema = &specification["components"]["schemas"][component];
        assert_eq!(
            specification["components"]["schemas"]["EnvelopeSuccess_Body"]["properties"]["data"]["properties"]
                ["value"]["type"],
            "string"
        );
        assert_eq!(
            schema["oneOf"][0]["$ref"],
            "#/components/schemas/EnvelopeSuccess_Body"
        );
        assert_eq!(
            schema["oneOf"][1]["$ref"],
            "#/components/schemas/EnvelopeFailure"
        );
        assert_eq!(
            specification["components"]["schemas"]["EnvelopeFailure"]["properties"]["data"]["type"],
            "null"
        );
    }
}

#[cfg(all(test, feature = "schema"))]
mod tests {
    use crate::Envelope;
    use crate::constants::ENVELOPE_KEYS;
    use utoipa::{PartialSchema, ToSchema};

    #[test]
    fn all_handwritten_openapi_wire_schemas_convert_without_fallback() {
        let mut components = Vec::new();
        Envelope::<String>::schemas(&mut components);
        let schemas = components
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>();
        for (name, expected_type) in [
            ("ScError", "object"),
            ("EnvelopeSuccess_String", "object"),
            ("EnvelopeFailure", "object"),
        ] {
            let value = serde_json::to_value(&schemas[name]).unwrap();
            assert_eq!(
                value["type"], expected_type,
                "{name} failed conversion: {value}"
            );
        }
    }

    #[test]
    fn schema_required_lists_match_decoder_keys() {
        let error_json =
            serde_json::to_value(schemars::schema_for!(crate::sc_error_schema::ScError)).unwrap();
        let error_openapi =
            serde_json::to_value(crate::sc_error_schema::ScError::schema()).unwrap();
        let error_keys = serde_json::json!([
            "schema", "code", "class", "severity", "message", "details", "hints", "cause"
        ]);
        assert_eq!(error_json["required"], error_keys);
        assert_eq!(error_openapi["required"], error_keys);

        let envelope_json = serde_json::to_value(schemars::schema_for!(Envelope<String>)).unwrap();
        let mut components = Vec::new();
        Envelope::<String>::schemas(&mut components);
        let envelope_openapi = serde_json::to_value(
            components
                .into_iter()
                .collect::<std::collections::BTreeMap<_, _>>(),
        )
        .unwrap();
        let envelope_keys = serde_json::json!(ENVELOPE_KEYS);
        for index in 0..2 {
            assert_eq!(envelope_json["oneOf"][index]["required"], envelope_keys);
        }
        for name in ["EnvelopeSuccess_String", "EnvelopeFailure"] {
            assert_eq!(envelope_openapi[name]["required"], envelope_keys);
        }
    }
}
