//! Application composition for optional sc-ai support.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path as RoutePath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response, sse::{Event as SseEvent, Sse}};
use axum::routing::get;
use futures_util::StreamExt;
use sc_ai::{AdapterRegistry, Ai, AiHost, BackendName, CodexAdapter, DecisionToken, OllamaAdapter, Profile};
use sc_invoke::EnvSources;

sc_error::error_codes! {
    classes { INTERNAL = "An unexpected internal failure; report the operation and retry." }
    pub enum AiStreamError;
    SERIALIZE wire "AI.STREAM_SERIALIZE"
        => INTERNAL, Error, "AI event could not be encoded", "Report this event with the daemon logs.";
}

include!("ai_store/{{db}}.rs");
#[path = "env_sources.rs"]
mod env_sources;

/// AI service backed by the selected application database.
pub type Service = Ai<AiStore>;

/// Values supplied by the daemon host CLI; these replace matching profile
/// launch settings before the AI service is constructed.
#[derive(Debug, Default)]
pub struct ProfileOverrides {
    pub args: Vec<String>,
    pub env: Vec<String>,
}

struct Host;
impl AiHost for Host {
    fn now_ms(&self) -> i64 {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => i64::try_from(duration.as_millis()).unwrap_or(i64::MAX),
            Err(_) => 0,
        }
    }

    fn new_token(&self) -> DecisionToken {
        DecisionToken::new(uuid::Uuid::new_v4().to_string())
    }
}

/// Builds the AI event-stream routes and their OpenAPI description.
pub fn routes(ai: Service, drain: tokio_util::sync::CancellationToken) -> utoipa_axum::router::OpenApiRouter {
    utoipa_axum::router::OpenApiRouter::with_openapi(stream_openapi())
        .route("/ai/sessions/{session_id}/events", get(session_events))
    .with_state((std::sync::Arc::new(ai), drain))
}

fn stream_openapi() -> utoipa::openapi::OpenApi {
    use utoipa::OpenApi;
    #[derive(OpenApi)]
    #[openapi(paths(session_events))]
    struct AiApi;
    AiApi::openapi()
}

#[derive(serde::Deserialize)]
struct Cursor { cursor: Option<u64> }

#[utoipa::path(
    get,
    path = "/ai/sessions/{session_id}/events",
    params(("session_id" = i64, Path, description = "AI session id"), ("cursor" = Option<u64>, Query, description = "First sequence cursor")),
    responses((status = 200, description = "Committed AI event stream"))
)]
async fn session_events(
    State((ai, drain)): State<(std::sync::Arc<Service>, tokio_util::sync::CancellationToken)>,
    RoutePath(session): RoutePath<i64>,
    Query(query): Query<Cursor>,
    headers: HeaderMap,
) -> Response {
    if !same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let cursor = headers
        .get("last-event-id")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .or(query.cursor)
        .unwrap_or(0);
    let stream = ai
        .event_stream(sc_ai::SessionId::from(session), cursor, drain)
        .map(|result| result.and_then(|event| {
            let seq = event.seq;
            let mut data = serde_json::to_value(event)
                .map_err(|_| sc_error::Error::from(AiStreamError::Serialize {}))?;
            if let Some(object) = data.as_object_mut() {
                object.insert("version".into(), serde_json::json!(sc_ai::EVENT_VERSION));
            }
            let encoded = serde_json::to_string(&data)
                .map_err(|_| sc_error::Error::from(AiStreamError::Serialize {}))?;
            Ok(SseEvent::default().id(seq.to_string()).event("ai.event").data(encoded))
        }));
    Sse::new(stream).into_response()
}

fn same_origin(headers: &HeaderMap) -> bool {
    let Some(host) = headers.get("host").and_then(|value| value.to_str().ok()) else {
        return false;
    };
    let Some(origin) = headers.get("origin").and_then(|value| value.to_str().ok()) else {
        return false;
    };
    let Some(authority) = origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://")) else {
        return false;
    };
    let authority = authority.trim_end_matches('/');
    !authority.is_empty() && !authority.contains('/') && authority.eq_ignore_ascii_case(host)
}

/// Composes AI state and its diagnostic checks over the application database.
///
/// # Errors
/// Returns a configuration, environment-source, or recovery error.
pub async fn compose(
    stores: &service::Stores,
    config: &serde_json::Value,
    overrides: ProfileOverrides,
 ) -> Result<(Service, usize), sc_error::Error> {
    let mut profiles = profiles(config)?;
    let profile_count = profiles.len();
    apply_profile_overrides(&mut profiles, overrides)?;
    let mut adapters = AdapterRegistry::new()
        .with(BackendName::new("codex"), std::sync::Arc::new(CodexAdapter));
    adapters = adapters.with(
        BackendName::new("ollama"),
        std::sync::Arc::new(OllamaAdapter::new(None)?),
    );
    // Add consumer-owned backend adapters here before constructing Ai.
    let sources = env_sources()?;
    let ai = Ai::new(ai_store(stores), profiles, adapters, sources, std::sync::Arc::new(Host)).await?;
    Ok((ai, profile_count))
}

/// Register the AI extension's argument, schema and composition hooks.
pub fn extend(mut extensions: Vec<crate::extensions::Extension>) -> Vec<crate::extensions::Extension> {
    extensions.push(crate::extensions::Extension { args, describe, compose: compose_extension });
    extensions
}

fn args(command: clap::Command) -> clap::Command {
    use clap::{Arg, ArgAction};
    command
        .arg(Arg::new("ai-profile-args").long("ai-profile-args").value_name("PROFILE=JSON_ARRAY").action(ArgAction::Append).help("Replace arguments for a named AI profile"))
        .arg(Arg::new("ai-profile-env").long("ai-profile-env").value_name("PROFILE=KEY=VALUE").action(ArgAction::Append).help("Replace an environment value for a named AI profile"))
}

fn describe(ops: &mut sc_command::Ops<crate::Server>) -> Result<utoipa::openapi::OpenApi, sc_error::Error> {
    sc_ai::describe(ops, crate::ops::surfaces())?;
    Ok(stream_openapi())
}

fn compose_extension<'a>(
    ops: &'a mut sc_command::Ops<crate::Server>, doctors: &'a sc_command::Doctors,
    stores: &'a service::Stores, config_dir: &'a Path, matches: &'a clap::ArgMatches,
    drain: tokio_util::sync::CancellationToken,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<utoipa_axum::router::OpenApiRouter, sc_error::Error>> + Send + 'a>> {
    Box::pin(async move {
        let app = sc_config::AppName::new(crate::APP_NAME)?;
        let values: serde_json::Value = sc_config::Layers::new()
            .push(sc_config::FileSource::new(config_dir.join("default.json")))
            .push(sc_config::FileSource::new(config_dir.join("local.json")).optional())
            .push(sc_config::EnvSource::new(app.env_prefix(), std::env::vars_os().collect()))
            .load()?;
        let config = values.get("ai").cloned().unwrap_or_default();
        let collect = |name| matches.try_get_many::<String>(name).ok().flatten()
            .map(|items| items.cloned().collect()).unwrap_or_default();
        let overrides = ProfileOverrides { args: collect("ai-profile-args"), env: collect("ai-profile-env") };
        let (ai, count) = compose(stores, &config, overrides).await?;
        doctors.register(ai.clone()).register(ConfigDoctor::new(config_dir)).register(ProfileCheck::new(count));
        sc_ai::register(ops, crate::ops::surfaces(), ai.clone())?;
        Ok(routes(ai, drain))
    })
}

fn env_sources() -> Result<EnvSources, sc_error::Error> {
    let mut sources = EnvSources::new();
    env_sources::register(&mut sources)?;
    Ok(sources)
}

/// Configured profile values are consumer-editable; none are required.
pub fn profiles(config: &serde_json::Value) -> Result<BTreeMap<String, Profile>, sc_error::Error> {
    serde_json::from_value(config.get("profiles").cloned().unwrap_or_else(|| serde_json::json!({})))
        .map_err(|error| sc_config::codes::deserialize(error.to_string()))
}

fn apply_profile_overrides(
    profiles: &mut BTreeMap<String, Profile>,
    overrides: ProfileOverrides,
) -> Result<(), sc_error::Error> {
    for assignment in overrides.args {
        let (name, encoded_args) = assignment
            .split_once('=')
            .ok_or_else(|| sc_config::codes::deserialize("--ai-profile-args expects PROFILE=JSON_ARRAY"))?;
        let args: Vec<String> = serde_json::from_str(encoded_args)
            .map_err(|_| sc_config::codes::deserialize("--ai-profile-args expects PROFILE=JSON_ARRAY"))?;
        let profile = profiles.get_mut(name)
            .ok_or_else(|| sc_config::codes::deserialize(format!("unknown AI profile `{name}`")))?;
        profile.launch.args = args;
    }
    for assignment in overrides.env {
        let (name, pair) = assignment
            .split_once('=')
            .ok_or_else(|| sc_config::codes::deserialize("--ai-profile-env expects PROFILE=KEY=VALUE"))?;
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| sc_config::codes::deserialize("--ai-profile-env expects PROFILE=KEY=VALUE"))?;
        let profile = profiles.get_mut(name)
            .ok_or_else(|| sc_config::codes::deserialize(format!("unknown AI profile `{name}`")))?;
        let mut env = profile.launch.env.expose().clone();
        env.insert(key.to_owned(), value.to_owned());
        profile.launch.env = sc_invoke::JobEnv::new(env);
    }
    Ok(())
}

/// Checks that configuration can be loaded from its actual directory.
#[derive(Clone)]
pub struct ConfigDoctor { config_dir: PathBuf }
impl ConfigDoctor {
    /// Creates a configuration check for the given directory.
    pub fn new(config_dir: impl Into<PathBuf>) -> Self { Self { config_dir: config_dir.into() } }
}
impl sc_command::Doctor for ConfigDoctor {
    fn name(&self) -> &str { "daemon.config" }
    fn check(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<sc_command::Finding>> + Send + '_>> {
        Box::pin(async move {
            let env = std::env::vars_os().collect();
            let result = crate::composition::load_config(&self.config_dir, env);
            let finding = match result {
                Ok(_) => sc_command::Finding { level: sc_command::DoctorLevel::Ok, message: "daemon configuration resolves".into(), hint: "no action required".into() },
                Err(error) => sc_command::Finding { level: sc_command::DoctorLevel::Error, message: format!("daemon configuration does not resolve: {}", error.code()), hint: "correct config/default.json and retry".into() },
            };
            vec![finding]
        })
    }
}

/// Reports whether AI profiles are configured.
pub struct ProfileCheck { profiles: usize }
impl ProfileCheck { /// Creates a check for the configured profile count.
    pub fn new(profiles: usize) -> Self { Self { profiles } } }
impl sc_command::Doctor for ProfileCheck {
    fn name(&self) -> &str { "ai.profiles_configured" }
    fn check(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = Vec<sc_command::Finding>> + Send + '_>> {
        Box::pin(async move {
            vec![if self.profiles == 0 {
                sc_command::Finding { level: sc_command::DoctorLevel::Warn, message: "no AI profiles are configured".into(), hint: "add an ai.profiles entry to config/default.json".into() }
            } else {
                sc_command::Finding { level: sc_command::DoctorLevel::Ok, message: format!("{} AI profiles configured", self.profiles), hint: "no action required".into() }
            }]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn config_doctor_reads_the_supplied_nondefault_directory() {
        use sc_command::Doctor;
        let root = tempfile::tempdir().expect("project directory");
        let directory = root.path().join("custom-config");
        std::fs::create_dir_all(&directory).expect("config directory");
        std::fs::write(directory.join("default.json"), include_str!("../../../config/default.json"))
            .expect("config file");
        let findings = ConfigDoctor::new(&directory).check().await;
        assert_eq!(findings[0].level, sc_command::DoctorLevel::Ok);
        assert_eq!(findings[0].message, "daemon configuration resolves");
    }

    #[tokio::test]
    async fn environment_source_inclusion_chain_is_map_then_dotenv_then_config() {
        let root = env_sources::project();
        let sources = env_sources().expect("built-in sources");
        let kind = sc_invoke::JobKind::new("ai-session").expect("job kind");
        let resolve = async |source: &str| {
            let configured = profiles(&serde_json::json!({
                "profiles": {"local": {"backend": "codex", "launch": {
                    "cwd": root.path(), "env_source": source, "env": {"shared": "map"}
                }}}
            })).unwrap();
            let launch = &configured["local"].launch;
            sources.resolve(&kind, launch.cwd.as_deref(), launch.env_source.as_ref(),
                &launch.env_passthrough, &launch.env, &sc_invoke::Env::new()).await.unwrap().into_owned()
        };
        let map = resolve("map").await;
        let dotenv = resolve("dotenv").await;
        let config = resolve("config").await;

        assert_eq!(map.get("shared").map(String::as_str), Some("map"));
        assert_eq!(dotenv.get("shared").map(String::as_str), Some("map"));
        assert_eq!(dotenv.get("from_dotenv").map(String::as_str), Some("dotenv"));
        assert_eq!(config.get("shared").map(String::as_str), Some("map"));
        assert_eq!(config.get("from_dotenv").map(String::as_str), Some("dotenv"));
        assert_eq!(config.get("from_config").map(String::as_str), Some("config"));
        assert!(!config.contains_key("unrelated"));
    }

    #[test]
    fn host_cli_profile_overrides_replace_args_and_merge_env() {
        let config = serde_json::json!({
            "profiles": {
                "local": {
                    "backend": "codex",
                    "launch": {"args": ["--configured"], "env": {"MODE": "configured", "KEEP": "yes"}}
                }
            }
        });
        let mut profiles = profiles(&config).expect("profile config");
        apply_profile_overrides(
            &mut profiles,
            ProfileOverrides {
                args: vec!["local=[\"--host\"]".into()],
                env: vec!["local=MODE=host".into()],
            },
        ).expect("valid host overrides");
        let launch = &profiles["local"].launch;
        assert_eq!(launch.args, vec!["--host"]);
        assert_eq!(launch.env.expose().get("MODE").map(String::as_str), Some("host"));
        assert_eq!(launch.env.expose().get("KEEP").map(String::as_str), Some("yes"));
    }
}
