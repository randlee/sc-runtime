//! HTTP client over a resolved endpoint.

use crate::constants::{BODY_PREVIEW_LIMIT, CONNECT_TIMEOUT, REQUEST_TIMEOUT};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::endpoint::Endpoint;
use crate::error::TransportError;

/// HTTP client for one resolved [`Endpoint`].
///
/// `new` does not contact the daemon. `get` and `post` report an unreachable
/// daemon as [`TransportError::DaemonNotRunning`] and do not spawn a process
/// or retry. Response bodies are deserialized as the caller-chosen `T` for
/// every HTTP status. A body that is not `T` is [`TransportError::ResponseDecode`]
/// and keeps a bounded preview of that body.
///
/// # Examples
///
/// ```no_run
/// # #[tokio::main]
/// # async fn main() -> Result<(), sc_error::Error> {
/// let endpoint = "tcp:127.0.0.1:9".parse()?;
/// let client = sc_transport::Client::new(endpoint)?;
/// #[derive(serde::Deserialize)]
/// struct Body {
///     ok: bool,
/// }
/// let body: Body = client.get("/health").await?;
/// # let _ = body;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct Client {
    endpoint: Endpoint,
    http: reqwest::Client,
    base: String,
    headers: reqwest::header::HeaderMap,
    request_timeout: std::time::Duration,
}

impl Client {
    /// Builds a reqwest client for `endpoint`.
    ///
    /// A UDS endpoint uses `reqwest::ClientBuilder::unix_socket`. A TCP
    /// endpoint uses `http://<socket-addr>`. The call does not connect.
    /// Uses the default two-second connect and request timeouts. Override the
    /// request timeout with [`Self::with_request_timeout`] when the daemon
    /// allows a longer handler deadline.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Request`] when the reqwest client cannot be
    /// built, or on a non-Unix target when `endpoint` is a UDS path.
    pub fn new(endpoint: Endpoint) -> Result<Self, sc_error::Error> {
        Self::with_timeouts(endpoint, CONNECT_TIMEOUT, REQUEST_TIMEOUT)
    }

    /// Sets the whole-request timeout while keeping the default connect policy.
    ///
    /// This timeout covers sending and receiving JSON requests. It does not
    /// apply to [`Self::get_lines`].
    /// `Client::new` continues to use the default request timeout unless this
    /// method is called.
    #[must_use]
    pub fn with_request_timeout(mut self, request_timeout: std::time::Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }

    /// Builds a client with caller-supplied failure guards for integration tests.
    ///
    /// # Errors
    /// Returns the same construction errors as [`Self::new`].
    #[cfg(feature = "test-hooks")]
    pub fn new_with_test_timeouts(
        endpoint: Endpoint,
        connect: std::time::Duration,
        request: std::time::Duration,
    ) -> Result<Self, sc_error::Error> {
        Self::with_timeouts(endpoint, connect, request)
    }

    fn with_timeouts(
        endpoint: Endpoint,
        connect: std::time::Duration,
        request: std::time::Duration,
    ) -> Result<Self, sc_error::Error> {
        let builder = reqwest::Client::builder().connect_timeout(connect);
        let (builder, base) = match &endpoint {
            Endpoint::Tcp(addr) => (builder, format!("http://{addr}")),
            Endpoint::Uds(path) => {
                #[cfg(unix)]
                {
                    (
                        builder.unix_socket(path.clone()),
                        "http://localhost".to_owned(),
                    )
                }
                #[cfg(not(unix))]
                {
                    let _ = path;
                    return Err(TransportError::request(
                        endpoint,
                        "UDS endpoints are not supported on this platform",
                    ));
                }
            }
        };
        let http = builder
            .build()
            .map_err(|err| TransportError::request(endpoint.clone(), err.to_string()))?;
        Ok(Self {
            endpoint,
            http,
            base,
            headers: reqwest::header::HeaderMap::new(),
            request_timeout: request,
        })
    }

    /// Sets a default header sent on every later request.
    ///
    /// The CLI uses this for `x-request-id`. `name` is a static header name.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::Request`] when `name` or `value` is not a valid header.
    pub fn with_header(mut self, name: &'static str, value: &str) -> Result<Self, sc_error::Error> {
        let header_value = reqwest::header::HeaderValue::from_str(value)
            .map_err(|err| TransportError::request(self.endpoint.clone(), err.to_string()))?;
        let header_name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
            .map_err(|err| TransportError::request(self.endpoint.clone(), err.to_string()))?;
        self.headers.insert(header_name, header_value);
        Ok(self)
    }

    /// Sends `GET path` and deserializes the JSON body as `T`.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::DaemonNotRunning`] when the UDS path is
    /// missing or the connection is refused, [`TransportError::TimedOut`] when
    /// the request times out, [`TransportError::ResponseDecode`] when the body
    /// bytes are not `T` (with a bounded `body_preview`), and
    /// [`TransportError::Request`] for any other client failure, including a
    /// failure to read the body after headers arrived.
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, sc_error::Error> {
        self.send_inner(
            self.http
                .get(request_url(&self.base, path))
                .timeout(self.request_timeout),
        )
        .await
    }

    /// Streams UTF-8 lines from a successful GET, without a whole-request deadline.
    ///
    /// The connect timeout and default headers still apply. LF and CRLF are
    /// removed. Empty lines and a final unterminated line are preserved.
    /// The stream owns its response. Drop it to stop reading.
    ///
    /// # Errors
    /// Connection and body failures use the same classification as [`Self::get`].
    /// Non-2xx responses return [`TransportError::ResponseDecode`] with a bounded
    /// preview. Invalid UTF-8 and lines over 1 MiB end the stream with that error.
    pub async fn get_lines(
        &self,
        path: &str,
    ) -> Result<
        impl futures::Stream<Item = Result<String, sc_error::Error>> + Send + use<>,
        sc_error::Error,
    > {
        let mut response = self
            .send(self.http.get(request_url(&self.base, path)))
            .await?;
        let status = response.status();
        if !status.is_success() {
            let mut preview = Vec::new();
            while preview.len() <= BODY_PREVIEW_LIMIT {
                let Some(chunk) = response
                    .chunk()
                    .await
                    .map_err(|e| classify(&self.endpoint, e))?
                else {
                    break;
                };
                preview.extend(chunk.iter().take(BODY_PREVIEW_LIMIT + 1 - preview.len()));
            }
            return Err(TransportError::response_decode(
                status.as_u16(),
                status.to_string(),
                body_preview(&preview),
            ));
        }
        Ok(response_lines(response, self.endpoint.clone()))
    }

    /// Sends a GET with a controlled whole-request expiry in integration tests.
    ///
    /// # Errors
    /// Returns the same errors as [`Self::get`].
    #[cfg(feature = "test-hooks")]
    pub async fn get_with_test_expiry<T: DeserializeOwned>(
        &self,
        path: &str,
        expiry: impl std::future::Future<Output = ()>,
    ) -> Result<T, sc_error::Error> {
        tokio::select! {
            biased;
            result = self.send_inner(self.http.get(request_url(&self.base, path))) => result,
            () = expiry => Err(self.request_timed_out()),
        }
    }

    /// Sends `POST path` with `body` as JSON and deserializes the response as `T`.
    ///
    /// # Errors
    ///
    /// See [`Client::get`]. A serialization failure of `body` is
    /// [`TransportError::Request`].
    pub async fn post<T: DeserializeOwned, B: Serialize>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T, sc_error::Error> {
        self.send_inner(
            self.http
                .post(request_url(&self.base, path))
                .json(body)
                .timeout(self.request_timeout),
        )
        .await
    }

    #[cfg(feature = "test-hooks")]
    fn request_timed_out(&self) -> sc_error::Error {
        TransportError::timed_out(self.endpoint.clone(), "request deadline elapsed")
    }

    async fn send_inner<T: DeserializeOwned>(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<T, sc_error::Error> {
        read_json(&self.endpoint, self.send(request).await?).await
    }

    async fn send(
        &self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, sc_error::Error> {
        request
            .headers(self.headers.clone())
            .send()
            .await
            .map_err(|err| classify(&self.endpoint, err))
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("endpoint", &self.endpoint)
            .finish()
    }
}

fn request_url(base: &str, path: &str) -> String {
    let base = base.trim_end_matches('/');
    let path = path.trim_start_matches('/');
    format!("{base}/{path}")
}

async fn read_json<T: DeserializeOwned>(
    endpoint: &Endpoint,
    response: reqwest::Response,
) -> Result<T, sc_error::Error> {
    let status = response.status().as_u16();
    // Body-read failures have the same classification as send failures.
    let bytes = response
        .bytes()
        .await
        .map_err(|err| classify(endpoint, err))?;
    serde_json::from_slice::<T>(&bytes).map_err(|err| {
        TransportError::response_decode(status, err.to_string(), body_preview(&bytes))
    })
}

fn response_lines(
    response: reqwest::Response,
    endpoint: Endpoint,
) -> impl futures::Stream<Item = Result<String, sc_error::Error>> + Send {
    const MAX_LINE: usize = 1024 * 1024;
    let status = response.status().as_u16();
    futures::stream::try_unfold(
        (response, endpoint, None),
        move |(mut response, endpoint, mut pending)| async move {
            let mut line = Vec::new();
            loop {
                let chunk = match pending.take() {
                    Some(bytes) => bytes,
                    None => match response.chunk().await.map_err(|e| classify(&endpoint, e))? {
                        Some(bytes) => bytes,
                        None if line.is_empty() => return Ok(None),
                        None => break,
                    },
                };
                let end = chunk.iter().position(|&b| b == b'\n');
                let part = &chunk[..end.unwrap_or(chunk.len())];
                // Allow a trailing CR while waiting for LF in the next chunk.
                let remaining = MAX_LINE + 1 - line.len();
                line.extend_from_slice(&part[..part.len().min(remaining)]);
                if line.len() > MAX_LINE && (line.last() != Some(&b'\r') || part.len() > remaining)
                {
                    break;
                }
                if let Some(i) = end {
                    if line.last() == Some(&b'\r') {
                        line.pop();
                    }
                    pending = (i + 1 < chunk.len()).then(|| chunk.slice(i + 1..));
                    break;
                }
            }
            if line.len() > MAX_LINE {
                return Err(TransportError::response_decode(
                    status,
                    "line exceeds 1 MiB",
                    body_preview(&line),
                ));
            }
            let text = String::from_utf8(line).map_err(|e| {
                TransportError::response_decode(status, e.to_string(), body_preview(e.as_bytes()))
            })?;
            Ok(Some((text, (response, endpoint, pending))))
        },
    )
}

fn body_preview(bytes: &[u8]) -> String {
    let truncated = bytes.len() > BODY_PREVIEW_LIMIT;
    let shown = &bytes[..bytes.len().min(BODY_PREVIEW_LIMIT)];
    let mut preview = String::from_utf8_lossy(shown).into_owned();
    if truncated {
        preview.push_str("...");
    }
    preview
}

fn classify(endpoint: &Endpoint, err: reqwest::Error) -> sc_error::Error {
    let cause = err.to_string();
    if err.is_timeout() {
        TransportError::timed_out(endpoint.clone(), cause)
    } else if is_daemon_down(&err) {
        TransportError::daemon_not_running(endpoint.clone(), cause)
    } else {
        TransportError::request(endpoint.clone(), cause)
    }
}

fn is_daemon_down(err: &reqwest::Error) -> bool {
    matches!(
        io_kind(err),
        Some(std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused)
    )
}

fn io_kind(err: &reqwest::Error) -> Option<std::io::ErrorKind> {
    let mut current = Some(err as &(dyn std::error::Error + 'static));
    while let Some(item) = current {
        if let Some(io) = item.downcast_ref::<std::io::Error>() {
            return Some(io.kind());
        }
        current = item.source();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::body_preview;

    #[test]
    fn production_timeouts_and_handler_deadline_match_policy() {
        let client = super::Client::new(crate::Endpoint::Tcp(([127, 0, 0, 1], 0).into())).unwrap();
        assert_eq!(super::CONNECT_TIMEOUT, std::time::Duration::from_secs(2));
        assert_eq!(client.request_timeout, std::time::Duration::from_secs(2));

        let client = client.with_request_timeout(crate::HANDLER_TIMEOUT);
        assert_eq!(client.request_timeout, std::time::Duration::from_secs(30));
    }

    #[tokio::test(start_paused = true)]
    async fn configured_request_timeout_expires_a_pending_request() {
        struct Pending;
        impl reqwest::dns::Resolve for Pending {
            fn resolve(&self, _: reqwest::dns::Name) -> reqwest::dns::Resolving {
                Box::pin(std::future::pending())
            }
        }
        let mut client = super::Client::new(crate::Endpoint::Tcp(([127, 0, 0, 1], 0).into()))
            .unwrap()
            .with_request_timeout(std::time::Duration::ZERO);
        client.http = reqwest::Client::builder()
            .no_proxy()
            .dns_resolver(std::sync::Arc::new(Pending))
            .build()
            .unwrap();
        client.base = "http://controlled.invalid".into();
        let error = tokio::time::timeout(
            hexide_testing::HANG_GUARD,
            client.get::<serde_json::Value>("/doc"),
        )
        .await
        .expect("failure-only guard: configured request deadline must end pending DNS")
        .expect_err("zero configured deadline expires a pending request");

        assert!(matches!(
            crate::TransportError::of(&error),
            Some(crate::TransportError::TimedOut { .. })
        ));
        assert_eq!(error.code().wire(), "TRANSPORT.TIMED_OUT");
    }

    // The resolver supplies the connect error before any socket can be opened.
    // The request still exercises reqwest's error chain and our real classifier.
    #[tokio::test(start_paused = true)]
    async fn refused_connect_error_is_daemon_not_running() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        struct Refusing(Arc<AtomicUsize>);
        impl reqwest::dns::Resolve for Refusing {
            fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
                assert_eq!(name.as_str(), "controlled.invalid");
                self.0.fetch_add(1, Ordering::SeqCst);
                Box::pin(async {
                    Err(std::io::Error::new(
                        std::io::ErrorKind::ConnectionRefused,
                        "controlled connection refusal",
                    )
                    .into())
                })
            }
        }
        let endpoint = crate::Endpoint::Tcp(([127, 0, 0, 1], 0).into());
        let calls = Arc::new(AtomicUsize::new(0));
        let http = reqwest::Client::builder()
            .no_proxy()
            .dns_resolver(Arc::new(Refusing(Arc::clone(&calls))))
            .build()
            .unwrap();
        let client = super::Client {
            endpoint: endpoint.clone(),
            http,
            base: "http://controlled.invalid".into(),
            headers: reqwest::header::HeaderMap::new(),
            request_timeout: super::REQUEST_TIMEOUT,
        };
        let error = client
            .get::<serde_json::Value>("/doc")
            .await
            .expect_err("refused");
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "one controlled connection attempt"
        );
        match crate::TransportError::of(&error) {
            Some(crate::TransportError::DaemonNotRunning { endpoint: got }) => {
                assert_eq!(error.code(), crate::codes::DAEMON_NOT_RUNNING);
                assert_eq!(got, endpoint.to_string());
                let cause = std::error::Error::source(&error)
                    .unwrap()
                    .downcast_ref::<crate::TransportCause>()
                    .unwrap();
                assert!(!cause.as_str().is_empty());
            }
            other => panic!("expected DaemonNotRunning, got {other:?}"),
        }
        let rendered = format!("{error:?}");
        assert!(!rendered.contains("suggested_action"));
        assert!(!rendered.contains("my-app"));
        assert!(!rendered.contains("other-app"));
    }

    #[test]
    fn preview_keeps_a_bounded_lossy_prefix() {
        let long = vec![b'a'; 600];
        let preview = body_preview(&long);
        assert_eq!(preview, format!("{}...", "a".repeat(512)));
        assert_eq!(body_preview(&[0xff]), "\u{FFFD}");
    }
}
