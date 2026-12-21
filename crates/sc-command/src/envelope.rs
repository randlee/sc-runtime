//! Response envelope `{version, ok, data, error}`.

use serde::de::{self, DeserializeOwned};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::ENVELOPE_VERSION;
#[cfg(feature = "schema")]
use crate::constants::ENVELOPE_KEYS;
use crate::error::OpErrorWire;
use crate::error::discriminant;
use crate::error::{MapOnly, OpError};

/// sc-ai-cli response envelope.
///
/// Success carries `data` and writes `error` as JSON `null`. Failure carries
/// [`OpError`] and writes `data` as JSON `null`. Constructors stamp
/// [`ENVELOPE_VERSION`]. Deserialization keeps the `version` string from the
/// input. An `ok` flag that disagrees with the other field, or an object that
/// does not have exactly the four keys, is rejected with
/// [`crate::DISCRIMINANT_CODE`] in the error.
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
        error: OpError,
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
    pub fn failure(error: OpError) -> Self {
        Self::Failure {
            version: ENVELOPE_VERSION.to_owned(),
            error,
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
    pub fn error(&self) -> Option<&OpError> {
        match self {
            Self::Failure { error, .. } => Some(error),
            Self::Success { .. } => None,
        }
    }

    /// Consumes the envelope and returns the success payload or the operation error.
    ///
    /// `version` is not part of the result. A caller that still needs the
    /// contract version reads [`version`](Self::version) before calling this
    /// method.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the envelope is the failure case. The error is the
    /// [`OpError`] the envelope carried.
    ///
    /// # Examples
    ///
    /// ```
    /// use sc_command::Envelope;
    ///
    /// let envelope = Envelope::success("ready");
    /// assert_eq!(envelope.into_result(), Ok("ready"));
    /// ```
    pub fn into_result(self) -> Result<T, OpError> {
        match self {
            Self::Success { data, .. } => Ok(data),
            Self::Failure { error, .. } => Err(error),
        }
    }
}

impl<T> From<Result<T, OpError>> for Envelope<T> {
    fn from(result: Result<T, OpError>) -> Self {
        match result {
            Ok(data) => Self::success(data),
            Err(error) => Self::failure(error),
        }
    }
}

#[derive(Serialize)]
struct EnvelopeRef<'a, T> {
    version: &'a str,
    ok: bool,
    data: Option<&'a T>,
    error: Option<&'a OpError>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnvelopeWire {
    version: String,
    ok: bool,
    data: Value,
    #[serde(deserialize_with = "required_nullable")]
    error: Option<MapOnly<OpErrorWire>>,
}

fn required_nullable<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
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
                error: Some(error),
            },
        };
        wire.serialize(serializer)
    }
}

impl<'de, T: DeserializeOwned> Deserialize<'de> for Envelope<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = MapOnly::<EnvelopeWire>::deserialize(deserializer)
            .map_err(|error| de::Error::custom(discriminant(error)))?;
        let wire = wire.0;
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
            let error = wire
                .error
                .ok_or_else(|| de::Error::custom(discriminant("ok is false and error is null")))?;
            Ok(Self::Failure {
                version: wire.version,
                error: OpError::from_wire(error.0).map_err(de::Error::custom)?,
            })
        }
    }
}

#[cfg(feature = "schema")]
fn envelope_schema(data: Value, error: Value) -> serde_json::Map<String, Value> {
    serde_json::Map::from_iter([(
        "oneOf".into(),
        serde_json::json!([
            {"type":"object", "additionalProperties":false,
             "required":ENVELOPE_KEYS,
             "properties":{"version":{"type":"string"},"ok":{"type":"boolean","enum":[true]},"data":data,"error":{"type":"null"}}},
            {"type":"object", "additionalProperties":false,
             "required":ENVELOPE_KEYS,
             "properties":{"version":{"type":"string"},"ok":{"type":"boolean","enum":[false]},"data":{"type":"null"},"error":error}}
        ]),
    )])
}

#[cfg(feature = "schema")]
impl<T: schemars::JsonSchema> schemars::JsonSchema for Envelope<T> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("Envelope_{}", T::schema_name()).into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let value = envelope_schema(
            generator.subschema_for::<T>().to_value(),
            generator.subschema_for::<OpError>().to_value(),
        );
        schemars::Schema::from(value)
    }
}

#[cfg(feature = "schema")]
impl<T: utoipa::ToSchema> utoipa::__dev::ComposeSchema for Envelope<T> {
    fn compose(
        _: Vec<utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>>,
    ) -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        use utoipa::openapi::schema::{OneOfBuilder, Ref};
        OneOfBuilder::new()
            .item(Ref::from_schema_name(format!(
                "EnvelopeSuccess_{}",
                T::name()
            )))
            .item(Ref::from_schema_name("EnvelopeFailure"))
            .into()
    }
}

#[cfg(feature = "schema")]
impl<T: utoipa::ToSchema> utoipa::ToSchema for Envelope<T> {
    fn name() -> std::borrow::Cow<'static, str> {
        format!("Envelope_{}", T::name()).into()
    }

    fn schemas(
        schemas: &mut Vec<(
            String,
            utoipa::openapi::RefOr<utoipa::openapi::schema::Schema>,
        )>,
    ) {
        use utoipa::openapi::schema::{AdditionalProperties, ObjectBuilder, Ref, Type};
        let object = || {
            ENVELOPE_KEYS
                .into_iter()
                .fold(
                    ObjectBuilder::new()
                        .schema_type(Type::Object)
                        .additional_properties(Some(AdditionalProperties::FreeForm(false))),
                    |builder, key| builder.required(key),
                )
                .property("version", <String as utoipa::PartialSchema>::schema())
        };
        let success = object()
            .property(
                "ok",
                ObjectBuilder::new()
                    .schema_type(Type::Boolean)
                    .enum_values(Some([true])),
            )
            .property("data", T::schema())
            .property("error", ObjectBuilder::new().schema_type(Type::Null));
        let failure = object()
            .property(
                "ok",
                ObjectBuilder::new()
                    .schema_type(Type::Boolean)
                    .enum_values(Some([false])),
            )
            .property("data", ObjectBuilder::new().schema_type(Type::Null))
            .property("error", Ref::from_schema_name("OpError"));
        use utoipa::PartialSchema;
        schemas.extend([
            (T::name().into_owned(), T::schema()),
            (format!("EnvelopeSuccess_{}", T::name()), success.into()),
            ("EnvelopeFailure".into(), failure.into()),
            ("OpError".into(), OpError::schema()),
            ("ErrorKind".into(), crate::ErrorKind::schema()),
        ]);
        T::schemas(schemas);
    }
}

#[cfg(all(test, feature = "schema"))]
mod typed_projection_schema {
    use super::Envelope;
    use utoipa::OpenApi;

    #[derive(utoipa::ToSchema)]
    struct Body {
        value: String,
    }

    #[utoipa::path(post, path = "/typed", responses((status = 200, body = Envelope<Body>)))]
    fn typed_route() {}

    #[derive(utoipa::OpenApi)]
    #[openapi(paths(typed_route))]
    struct Api;

    #[test]
    fn actual_typed_path_preserves_generic_envelope_payload_schema() {
        typed_route();
        let body = Body {
            value: "typed".into(),
        };
        assert_eq!(body.value, "typed");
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
