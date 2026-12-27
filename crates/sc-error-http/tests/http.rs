use sc_error::{Error, error_codes, standard};
use sc_error_http::{DEFAULT_STATUS, StatusTable, response, status, status_for_class};

mod codes {
    use super::error_codes;
    error_codes! {
        classes { CONFLICT = "c", NOT_FOUND = "n" }
        CLASH wire "T.CLASH" => CONFLICT, Error, "clash", "Retry.";
        MISSING wire "T.MISSING" => NOT_FOUND, Error, "missing", "Look.";
    }
}

static TABLE: &StatusTable = &[(codes::CONFLICT, 409), (codes::NOT_FOUND, 404)];

#[test]
fn status_from_class() {
    assert_eq!(status(&Error::argument("a", "b", "c"), DEFAULT_STATUS), 400);
    assert_eq!(status(&Error::usage("x"), DEFAULT_STATUS), 400);
    assert_eq!(status(&Error::internal("x"), DEFAULT_STATUS), 500);
    assert_eq!(
        status(&codes::clash(), DEFAULT_STATUS),
        500,
        "missing class"
    );
    assert_eq!(status(&codes::clash(), TABLE), 409);
    assert_eq!(status_for_class("NOT_FOUND", TABLE), 404);
    assert_eq!(status_for_class(standard::ARGUMENT.name(), TABLE), 500);
}

#[test]
fn response_body_is_to_json() {
    let error = codes::missing();
    let response = response(&error, TABLE);
    assert_eq!(response.status(), 404);
    assert_eq!(response.headers()["content-type"], "application/json");
    assert_eq!(response.body(), &error.to_json());
}

#[cfg(feature = "axum")]
#[tokio::test]
async fn axum_wrapper_renders_the_same_response() {
    use axum::response::IntoResponse;
    let error = codes::clash();
    let json = error.to_json();
    let reply = sc_error_http::HttpError::with_table(error, TABLE).into_response();
    assert_eq!(reply.status(), 409);
    assert_eq!(reply.headers()["content-type"], "application/json");
    let bytes = axum::body::to_bytes(reply.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(bytes, json.as_bytes());
    let default = sc_error_http::HttpError::from(Error::usage("u")).into_response();
    assert_eq!(default.status(), 400);
}
