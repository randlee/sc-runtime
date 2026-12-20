use std::collections::BTreeMap;

use sc_command::Envelope;
use serde_json::{Value, json};
use utoipa::ToSchema;

pub fn document() -> String {
    let mut schemas = Vec::new();
    Envelope::<Value>::schemas(&mut schemas);
    let mut schemas: BTreeMap<_, _> = schemas.into_iter().collect();
    let payload_name = <Value as ToSchema>::name();
    schemas.remove(payload_name.as_ref());
    let success = schemas
        .remove(&format!("EnvelopeSuccess_{payload_name}"))
        .expect("generated success component");
    schemas.insert("EnvelopeSuccess".into(), success);
    let mut document = json!({
        "openapi": "3.1.0",
        "info": {"title": "sc-command envelope", "version": "1.0.0"},
        "paths": {},
        "components": {"schemas": schemas}
    });
    document["components"]["schemas"]["Envelope"] = json!({"oneOf": [
        {"$ref": "#/components/schemas/EnvelopeSuccess"},
        {"$ref": "#/components/schemas/EnvelopeFailure"}
    ]});
    document.sort_all_objects();
    serde_json::to_string_pretty(&document).expect("OpenAPI document") + "\n"
}

fn main() {
    print!("{}", document());
}
