use std::ffi::OsStr;

#[cfg(windows)]
use std::net::Ipv4Addr;

use sc_transport::{
    AppName, Endpoint, TransportConfig, TransportError, instance_root, resolve_endpoint,
    resolve_endpoints,
};

fn app(name: &str) -> AppName {
    AppName::new(name).unwrap_or_else(|err| panic!("{err}"))
}

fn config() -> TransportConfig {
    TransportConfig::default()
}

#[test]
fn flag_beats_environment_and_config() {
    let mut cfg = config();
    cfg.endpoint = Some("tcp:127.0.0.1:3".to_owned());
    let endpoint = resolve_endpoint(
        &app("app-a"),
        Some(OsStr::new("tcp:127.0.0.1:1")),
        Some(OsStr::new("tcp:127.0.0.1:2")),
        &cfg,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(endpoint, "tcp:127.0.0.1:1".parse::<Endpoint>().unwrap());
}

#[test]
fn environment_beats_config() {
    let mut cfg = config();
    cfg.endpoint = Some("tcp:127.0.0.1:3".to_owned());
    let endpoint = resolve_endpoint(
        &app("app-a"),
        None,
        Some(OsStr::new("tcp:127.0.0.1:2")),
        &cfg,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(endpoint, "tcp:127.0.0.1:2".parse::<Endpoint>().unwrap());
}

#[test]
fn config_is_used_when_it_is_the_only_source() {
    let mut cfg = config();
    cfg.endpoint = Some("uds:configured.sock".to_owned());
    let endpoint =
        resolve_endpoint(&app("app-a"), None, None, &cfg).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(endpoint, Endpoint::Uds("configured.sock".into()));
}

#[cfg(unix)]
#[test]
fn explicit_instance_root_is_the_unix_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = config();
    cfg.instance_root = Some(dir.path().to_path_buf());
    let endpoint =
        resolve_endpoint(&app("app-a"), None, None, &cfg).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(endpoint, Endpoint::Uds(dir.path().join("daemon.sock")));
}

#[cfg(windows)]
#[test]
fn windows_default_uses_configured_port() {
    let mut cfg = config();
    cfg.tcp_port = Some(4242);
    let endpoint =
        resolve_endpoint(&app("app-a"), None, None, &cfg).unwrap_or_else(|err| panic!("{err}"));
    let Endpoint::Tcp(addr) = endpoint else {
        panic!("expected tcp");
    };
    assert_eq!(addr.ip(), Ipv4Addr::LOCALHOST);
    assert_eq!(addr.port(), 4242);
}

#[test]
fn unparseable_flag_does_not_fall_through() {
    let mut cfg = config();
    cfg.endpoint = Some("tcp:127.0.0.1:3".to_owned());
    let err = resolve_endpoint(
        &app("app-a"),
        Some(OsStr::new("not-an-endpoint")),
        Some(OsStr::new("tcp:127.0.0.1:2")),
        &cfg,
    )
    .expect_err("bad flag");
    assert!(matches!(err, TransportError::InvalidEndpoint { .. }));
    assert_eq!(err.code(), "TRANSPORT.INVALID_ENDPOINT");
}

#[test]
fn empty_flag_does_not_fall_through() {
    let err = resolve_endpoint(
        &app("app-a"),
        Some(OsStr::new("")),
        Some(OsStr::new("tcp:127.0.0.1:2")),
        &config(),
    )
    .expect_err("empty flag");
    assert!(matches!(err, TransportError::InvalidEndpoint { .. }));
}

#[test]
fn endpoint_text_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let uds = Endpoint::Uds(dir.path().join("my sock"));
    let tcp: Endpoint = "tcp:127.0.0.1:9".parse().unwrap();
    let ipv6: Endpoint = "tcp:[::1]:9".parse().unwrap();
    for endpoint in [uds, tcp, ipv6] {
        let text = endpoint.to_string();
        let parsed: Endpoint = text.parse().unwrap();
        assert_eq!(parsed, endpoint);
    }
    assert_eq!(
        Endpoint::Uds(dir.path().join("my sock")).to_string(),
        format!("uds:{}", dir.path().join("my sock").display())
    );
    assert_eq!(
        "tcp:127.0.0.1:9".parse::<Endpoint>().unwrap().to_string(),
        "tcp:127.0.0.1:9"
    );
}

#[test]
fn default_instance_root_is_stable_and_app_specific() {
    let first = instance_root(&app("app-a")).unwrap_or_else(|err| panic!("{err}"));
    let second = instance_root(&app("app-a")).unwrap_or_else(|err| panic!("{err}"));
    let other = instance_root(&app("app-b")).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(first, second);
    assert_ne!(first, other);
}

#[test]
fn config_type_deserializes() {
    fn assert_de<T: serde::de::DeserializeOwned>() {}
    assert_de::<TransportConfig>();
    let parsed: TransportConfig =
        serde_json::from_str(r#"{"tcp_port":9,"endpoint":"tcp:127.0.0.1:9"}"#).unwrap();
    assert_eq!(parsed.tcp_port, Some(9));
    assert_eq!(parsed.endpoint.as_deref(), Some("tcp:127.0.0.1:9"));
}

#[test]
fn transport_config_endpoints_deserialize_with_empty_default() {
    assert!(config().endpoints.is_empty());
    let parsed: TransportConfig =
        serde_json::from_str(r#"{"endpoints":["uds:a","tcp:127.0.0.1:9"]}"#).unwrap();
    assert_eq!(parsed.endpoints, ["uds:a", "tcp:127.0.0.1:9"]);
}

#[test]
fn resolve_endpoints_precedence_and_single_compat() {
    let app = app("app-a");
    let mut cfg = config();
    cfg.endpoint = Some("tcp:127.0.0.1:8".to_owned());
    cfg.endpoints = vec!["tcp:127.0.0.1:7".to_owned()];

    let flags = [OsStr::new("uds:/flags.sock"), OsStr::new("tcp:127.0.0.1:1")];
    let from_flags = resolve_endpoints(
        &app,
        &flags,
        Some(OsStr::new("tcp:127.0.0.1:2,tcp:127.0.0.1:3")),
        &cfg,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        from_flags,
        [
            Endpoint::Uds("/flags.sock".into()),
            "tcp:127.0.0.1:1".parse::<Endpoint>().unwrap()
        ]
    );

    let from_environment = resolve_endpoints(
        &app,
        &[],
        Some(OsStr::new("tcp:127.0.0.1:2,tcp:127.0.0.1:3")),
        &cfg,
    )
    .unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        from_environment,
        [
            "tcp:127.0.0.1:2".parse::<Endpoint>().unwrap(),
            "tcp:127.0.0.1:3".parse::<Endpoint>().unwrap()
        ]
    );

    cfg.endpoint = None;
    let from_config =
        resolve_endpoints(&app, &[], None, &cfg).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(
        from_config,
        ["tcp:127.0.0.1:7".parse::<Endpoint>().unwrap()]
    );

    cfg.endpoints = vec!["tcp:127.0.0.1:7".to_owned(), "uds:second.sock".to_owned()];
    assert_eq!(
        resolve_endpoint(&app, None, None, &cfg).unwrap_or_else(|err| panic!("{err}")),
        "tcp:127.0.0.1:7".parse::<Endpoint>().unwrap()
    );

    cfg.endpoint = Some("uds:legacy.sock".to_owned());
    cfg.endpoints.clear();
    assert_eq!(
        resolve_endpoint(&app, None, None, &cfg).unwrap_or_else(|err| panic!("{err}")),
        Endpoint::Uds("legacy.sock".into())
    );
}

#[test]
fn resolve_endpoints_rejects_duplicates() {
    let flags = [OsStr::new("tcp:127.0.0.1:9"), OsStr::new("tcp:127.0.0.1:9")];
    let err =
        resolve_endpoints(&app("app-a"), &flags, None, &config()).expect_err("duplicate endpoint");
    assert!(matches!(err, TransportError::DuplicateEndpoint { .. }));
    assert_eq!(err.code(), "TRANSPORT.DUPLICATE_ENDPOINT");
    assert!(err.detail().contains("tcp:127.0.0.1:9"));
    assert!(err.recovery().contains("Remove duplicate endpoints"));
}

#[test]
fn resolve_endpoints_rejects_comma_in_uds_path() {
    let err = resolve_endpoints(
        &app("app-a"),
        &[],
        Some(OsStr::new("uds:/tmp/socket,with-comma")),
        &config(),
    )
    .expect_err("comma in a UDS path is parsed as a list separator");
    assert!(matches!(err, TransportError::InvalidEndpoint { .. }));
    assert_eq!(err.code(), "TRANSPORT.INVALID_ENDPOINT");
}

#[test]
fn resolve_endpoints_rejects_endpoint_and_endpoints_conflict() {
    let mut cfg = config();
    cfg.endpoint = Some("uds:single.sock".to_owned());
    cfg.endpoints = vec!["tcp:127.0.0.1:9".to_owned()];

    let err =
        resolve_endpoints(&app("app-a"), &[], None, &cfg).expect_err("both config fields set");
    let TransportError::InvalidEndpoint { source, detail, .. } = &err else {
        panic!("expected InvalidEndpoint, got {err:?}");
    };
    assert!(source.contains("endpoint ="), "{source}");
    assert!(source.contains("endpoints ="), "{source}");
    assert!(detail.contains("TransportConfig.endpoint"), "{detail}");
    assert!(detail.contains("TransportConfig.endpoints"), "{detail}");
}

#[cfg(unix)]
#[test]
fn resolve_endpoints_without_overrides_returns_one_unix_default() {
    let root = std::path::PathBuf::from("/fixed/instance-root");
    let mut cfg = config();
    cfg.instance_root = Some(root.clone());

    let endpoints =
        resolve_endpoints(&app("app-a"), &[], None, &cfg).unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(endpoints, [Endpoint::Uds(root.join("daemon.sock"))]);
    assert!(matches!(endpoints.first(), Some(Endpoint::Uds(_))));
}

#[test]
#[ignore = "run only by endpoint_list_from_environment_in_owned_child"]
fn endpoint_list_environment_child() {
    let app = app("app-a");
    let config = config();
    let resolved = sc_transport::resolve_endpoints_from_env(&app, &[], &config)
        .expect("environment endpoints");
    assert_eq!(
        resolved,
        vec![
            "tcp:127.0.0.1:101".parse::<Endpoint>().unwrap(),
            "tcp:127.0.0.1:102".parse::<Endpoint>().unwrap(),
        ]
    );
    let flags = [OsStr::new("tcp:127.0.0.1:103")];
    assert_eq!(
        sc_transport::resolve_endpoints_from_env(&app, &flags, &config).unwrap(),
        vec!["tcp:127.0.0.1:103".parse::<Endpoint>().unwrap()]
    );
    assert_eq!(
        sc_transport::resolve_endpoint_from_env(&app, None, &config).unwrap(),
        resolved[0]
    );
}

#[path = "common/hang_guard.rs"]
mod hang_guard;

#[tokio::test]
async fn endpoint_list_from_environment_in_owned_child() {
    use std::io::{Read, Seek};
    use std::process::Stdio;

    let mut output = tempfile::tempfile().expect("capture file");
    let mut child = tokio::process::Command::new(std::env::current_exe().expect("test executable"))
        .args([
            "--ignored",
            "--exact",
            "endpoint_list_environment_child",
            "--nocapture",
        ])
        .env("SC_ENDPOINT", "tcp:127.0.0.1:101,tcp:127.0.0.1:102")
        .stdin(Stdio::null())
        .stdout(Stdio::from(output.try_clone().expect("stdout capture")))
        .stderr(Stdio::from(output.try_clone().expect("stderr capture")))
        .kill_on_drop(true)
        .spawn()
        .expect("spawn child");
    let result = tokio::time::timeout(hang_guard::HANG_GUARD, child.wait()).await;
    if result.is_err() {
        child.kill().await.expect("kill and reap timed-out child");
    }
    output.rewind().expect("rewind capture");
    let mut captured = String::new();
    output.read_to_string(&mut captured).expect("read capture");
    assert!(
        result
            .expect("child exceeded hang guard")
            .expect("wait for child")
            .success(),
        "child failed:\n{captured}"
    );
}
