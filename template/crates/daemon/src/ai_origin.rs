use axum::extract::{Request, State};
use axum::http::{HeaderMap, StatusCode, Uri, uri::Authority};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

pub(crate) async fn guard(
    State(allowed_hosts): State<Vec<String>>,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    let ai_route = path.starts_with("/ops/ai.") || path.starts_with("/ai/sessions/");
    if ai_route && !origin_is_allowed(request.headers(), &allowed_hosts) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

fn origin_is_allowed(headers: &HeaderMap, allowed_hosts: &[String]) -> bool {
    let origins: Vec<_> = headers.get_all("origin").iter().collect();
    let Some(origin) = origins.first() else {
        return true;
    };
    if origins.len() != 1 {
        return false;
    }
    let Some(origin) = origin.to_str().ok().and_then(origin_authority) else {
        return false;
    };
    let hosts: Vec<_> = headers.get_all("host").iter().collect();
    let Some(host) = hosts.first() else {
        return false;
    };
    if hosts.len() != 1 {
        return false;
    }
    let Some(host) = host
        .to_str()
        .ok()
        .and_then(|host| host.parse::<Authority>().ok())
    else {
        return false;
    };
    authorities_match(&origin, &host) && is_allowed_host(&origin, allowed_hosts)
}

fn origin_authority(value: &str) -> Option<Authority> {
    let uri = value.parse::<Uri>().ok()?;
    if !matches!(uri.scheme_str(), Some("http" | "https"))
        || !matches!(uri.path(), "" | "/")
        || uri.query().is_some()
    {
        return None;
    }
    let authority = uri.authority()?;
    (!authority.as_str().contains('@')).then(|| authority.clone())
}

fn authorities_match(left: &Authority, right: &Authority) -> bool {
    left.host().eq_ignore_ascii_case(right.host())
        && left.port_u16() == right.port_u16()
}

fn is_allowed_host(candidate: &Authority, allowed_hosts: &[String]) -> bool {
    allowed_hosts.is_empty()
        || allowed_hosts.iter().any(|entry| {
            let Some(entry) = entry.parse::<Authority>().ok() else {
                return false;
            };
            entry.host().eq_ignore_ascii_case(candidate.host())
                && (entry.port().is_none() || &entry == candidate)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(host: &str, origin: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("host", host.parse().expect("header value"));
        if let Some(origin) = origin {
            headers.insert("origin", origin.parse().expect("header value"));
        }
        headers
    }

    #[test]
    fn native_client_without_origin_uses_runtime_host_check() {
        assert!(origin_is_allowed(&headers("localhost:8080", None), &["localhost".into()]));
    }

    #[test]
    fn browser_origin_must_match_host_and_runtime_allow_list() {
        let allowed = ["localhost".into()];
        assert!(origin_is_allowed(
            &headers("localhost:8080", Some("http://localhost:8080")),
            &allowed,
        ));
        assert!(!origin_is_allowed(
            &headers("localhost:8080", Some("http://other.example")),
            &allowed,
        ));
        assert!(!origin_is_allowed(
            &headers("other.example", Some("http://other.example")),
            &allowed,
        ));
    }
}
