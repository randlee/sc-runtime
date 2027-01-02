//! Named environment sources and deterministic environment merging.
use crate::{Env, JobKind, codes};
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, collections::BTreeMap, fmt, path::Path, sync::Arc};

/// A saved job environment. Serialized values are preserved; debug output lists names only.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JobEnv(Env);

impl JobEnv {
    /// Wrap a saved environment map.
    #[must_use]
    pub fn new(values: Env) -> Self {
        Self(values)
    }
    /// Access saved values for environment resolution. Do not log the result.
    #[must_use]
    pub fn expose(&self) -> &Env {
        &self.0
    }
    /// List saved variable names without revealing values.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}
impl fmt::Debug for JobEnv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("JobEnv")
            .field(&self.0.keys().collect::<Vec<_>>())
            .finish()
    }
}

/// A registered source name. `map` selects map-only resolution.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EnvSourceName(String);
impl EnvSourceName {
    /// Validate a source name.
    pub fn new(name: impl Into<String>) -> Result<Self, sc_error::Error> {
        let name = name.into();
        if name.is_empty() || name.contains('\0') {
            return Err(codes::invalid_spec(
                "environment source name is empty or contains NUL",
            ));
        }
        Ok(Self(name))
    }
    /// Registered name or the reserved `map` selector.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for EnvSourceName {
    type Error = sc_error::Error;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}
impl From<EnvSourceName> for String {
    fn from(value: EnvSourceName) -> Self {
        value.0
    }
}

/// A registered directory-based source. This callback may block.
pub trait EnvSource: Send + Sync {
    fn name(&self) -> &str;
    fn source(&self, cwd: &Path) -> Result<Env, sc_error::Error>;
}

/// Named sources and per-invoker defaults; `map` is reserved for no source.
#[derive(Default, Clone)]
pub struct EnvSources {
    sources: BTreeMap<EnvSourceName, Arc<dyn EnvSource>>,
    defaults: BTreeMap<JobKind, EnvSourceName>,
}
impl EnvSources {
    /// Create an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Register a source under its own distinct name.
    pub fn register(&mut self, source: Box<dyn EnvSource>) -> Result<(), sc_error::Error> {
        let name = EnvSourceName::new(source.name())?;
        if name.as_str() == "map" || self.sources.contains_key(&name) {
            return Err(codes::duplicate_env_source(name.as_str()));
        }
        self.sources.insert(name, Arc::from(source));
        Ok(())
    }
    /// Unregister a source; jobs still naming it fail on resolution.
    pub fn remove(&mut self, name: &EnvSourceName) -> bool {
        self.sources.remove(name).is_some()
    }
    /// Set a kind's default, including the `map` selector.
    pub fn set_default(
        &mut self,
        kind: JobKind,
        name: EnvSourceName,
    ) -> Result<(), sc_error::Error> {
        if name.as_str() != "map" && !self.sources.contains_key(&name) {
            return Err(codes::unknown_env_source(name.as_str()));
        }
        self.defaults.insert(kind, name);
        Ok(())
    }
    /// Find a registered source by name.
    #[must_use]
    pub fn get(&self, name: &EnvSourceName) -> Option<&dyn EnvSource> {
        self.sources.get(name).map(AsRef::as_ref)
    }
    /// Resolve source, selected daemon names, saved job map and caller map, in that order.
    pub async fn resolve<'a>(
        &self,
        kind: &JobKind,
        cwd: Option<&Path>,
        selected: Option<&EnvSourceName>,
        passthrough: &[String],
        job: &JobEnv,
        caller: &'a Env,
    ) -> Result<Cow<'a, Env>, sc_error::Error> {
        let selected = selected.or_else(|| self.defaults.get(kind));
        let selected = selected.filter(|name| name.as_str() != "map");
        if selected.is_none() && passthrough.is_empty() && job.0.is_empty() {
            return Ok(Cow::Borrowed(caller));
        }
        let mut merged = Env::new();
        if let Some(name) = selected {
            let source = self
                .sources
                .get(name)
                .cloned()
                .ok_or_else(|| codes::unknown_env_source(name.as_str()))?;
            let cwd = cwd
                .filter(|path| path.is_absolute())
                .ok_or_else(|| codes::invalid_spec("environment source cwd must be absolute"))?
                .to_owned();
            let values = tokio::task::spawn_blocking(move || source.source(&cwd))
                .await
                .map_err(|_| codes::env_source_failed(name.as_str()))?
                .map_err(|error| codes::env_source_failed(name.as_str()).with_source(error))?;
            overlay(&mut merged, &values);
        }
        let mut inherited = Env::new();
        for key in passthrough {
            if key.is_empty() || key.contains(['=', '\0']) {
                return Err(codes::invalid_spec("invalid environment passthrough name"));
            }
            match std::env::var(key) {
                Ok(value) => {
                    inherited.insert(key.clone(), value);
                }
                Err(std::env::VarError::NotPresent) => {}
                Err(std::env::VarError::NotUnicode(_)) => {
                    return Err(codes::invalid_spec("environment value is not Unicode"));
                }
            }
        }
        overlay(&mut merged, &inherited);
        overlay(&mut merged, &job.0);
        overlay(&mut merged, caller);
        Ok(Cow::Owned(merged))
    }
}

fn overlay(target: &mut Env, layer: &Env) {
    for (key, value) in layer {
        let folded = key.to_lowercase();
        if let Some(existing) = target
            .keys()
            .find(|existing| existing.to_lowercase() == folded)
            .cloned()
        {
            target.remove(&existing);
        }
        target.insert(key.clone(), value.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Source {
        name: &'static str,
        values: Env,
        panic: bool,
    }
    impl EnvSource for Source {
        fn name(&self) -> &str {
            self.name
        }
        fn source(&self, _: &Path) -> Result<Env, sc_error::Error> {
            assert!(!self.panic, "private source panic");
            Ok(self.values.clone())
        }
    }
    fn source(name: &'static str, values: &[(&str, &str)]) -> Box<dyn EnvSource> {
        Box::new(Source {
            name,
            values: values
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            panic: false,
        })
    }
    fn name(s: &str) -> EnvSourceName {
        EnvSourceName::new(s).unwrap()
    }

    // Adapted from the scratch merge test: source < daemon < job < caller.
    #[tokio::test]
    async fn overlays_order_and_no_ambient_inheritance() {
        let mut sources = EnvSources::new();
        sources
            .register(source(
                "base",
                &[("KEY", "source"), ("BASE", "base"), ("PATH", "source")],
            ))
            .unwrap();
        let kind = JobKind::new("process").unwrap();
        let job = JobEnv::new(Env::from([("key".into(), "job".into())]));
        let caller = Env::from([("KeY".into(), "caller".into())]);
        let dir = tempfile::tempdir().unwrap();
        let result = sources
            .resolve(
                &kind,
                Some(dir.path()),
                Some(&name("base")),
                &["PATH".into(), "SC_INVOKE_MISSING_8D7A2".into()],
                &job,
                &caller,
            )
            .await
            .unwrap();
        assert_eq!(result.get("KeY").unwrap(), "caller");
        assert!(!result.contains_key("KEY") && !result.contains_key("key"));
        assert_eq!(result.get("BASE").unwrap(), "base");
        if let Ok(path) = std::env::var("PATH") {
            assert_eq!(result.get("PATH"), Some(&path));
        }
        assert!(!result.contains_key("SC_INVOKE_MISSING_8D7A2"));
    }
    #[test]
    fn controlled_layers_preserve_each_winner_and_its_casing() {
        let source = Env::from([
            ("source_only".into(), "source".into()),
            ("HOST".into(), "source".into()),
            ("JOB".into(), "source".into()),
            ("CALLER".into(), "source".into()),
        ]);
        let host = Env::from([
            ("host".into(), "host".into()),
            ("JOB".into(), "host".into()),
            ("CALLER".into(), "host".into()),
        ]);
        let job = Env::from([
            ("job".into(), "job".into()),
            ("CALLER".into(), "job".into()),
        ]);
        let caller = Env::from([("caller".into(), "caller".into())]);
        let mut merged = Env::new();
        for layer in [&source, &host, &job, &caller] {
            overlay(&mut merged, layer);
        }
        assert_eq!(
            merged,
            Env::from([
                ("source_only".into(), "source".into()),
                ("host".into(), "host".into()),
                ("job".into(), "job".into()),
                ("caller".into(), "caller".into())
            ])
        );
    }
    // Adapted from the scratch compatibility and invalid-name test.
    #[tokio::test]
    async fn old_spec_and_invalid_names() {
        assert!(crate::spec::process(&serde_json::json!({"argv":["tool"]})).is_ok());
        let sources = EnvSources::new();
        let error = sources
            .resolve(
                &JobKind::new("process").unwrap(),
                None,
                None,
                &["BAD=NAME".into()],
                &JobEnv::default(),
                &Env::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code(), codes::INVALID_SPEC);
    }
    #[tokio::test]
    async fn defaults_map_and_removed_source() {
        let mut sources = EnvSources::new();
        sources.register(source("one", &[("x", "1")])).unwrap();
        for n in ["two", "three", "four"] {
            sources.register(source(n, &[("name", n)])).unwrap();
        }
        for n in ["two", "three", "four"] {
            let selected = name(n);
            let registered = sources.get(&selected).unwrap();
            assert_eq!(
                registered
                    .source(Path::new("."))
                    .unwrap()
                    .get("name")
                    .unwrap(),
                n
            );
        }
        assert!(sources.register(source("map", &[])).is_err());
        let kind = JobKind::new("process").unwrap();
        sources.set_default(kind.clone(), name("one")).unwrap();
        let other_kind = JobKind::new("python").unwrap();
        sources
            .set_default(other_kind.clone(), name("two"))
            .unwrap();
        let caller = Env::new();
        let empty = JobEnv::default();
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            sources
                .resolve(&other_kind, Some(dir.path()), None, &[], &empty, &caller)
                .await
                .unwrap()
                .get("name")
                .unwrap(),
            "two"
        );
        assert_eq!(
            sources
                .resolve(
                    &kind,
                    Some(dir.path()),
                    Some(&name("three")),
                    &[],
                    &empty,
                    &caller
                )
                .await
                .unwrap()
                .get("name")
                .unwrap(),
            "three"
        );
        let result = sources
            .resolve(&kind, None, Some(&name("map")), &[], &empty, &caller)
            .await
            .unwrap();
        assert!(matches!(result, Cow::Borrowed(_)));
        assert_eq!(
            sources
                .resolve(&kind, Some(dir.path()), None, &[], &empty, &caller)
                .await
                .unwrap()
                .get("x")
                .unwrap(),
            "1"
        );
        assert!(sources.remove(&name("one")));
        for _ in 0..2 {
            assert_eq!(
                sources
                    .resolve(&kind, None, None, &[], &empty, &caller)
                    .await
                    .unwrap_err()
                    .code(),
                codes::UNKNOWN_ENV_SOURCE
            );
        }
    }
    #[tokio::test]
    async fn named_source_requires_absolute_cwd() {
        let mut sources = EnvSources::new();
        sources.register(source("cwd", &[])).unwrap();
        let kind = JobKind::new("process").unwrap();
        for cwd in [None, Some(Path::new("."))] {
            let error = sources
                .resolve(
                    &kind,
                    cwd,
                    Some(&name("cwd")),
                    &[],
                    &JobEnv::default(),
                    &Env::new(),
                )
                .await
                .unwrap_err();
            assert_eq!(error.code(), codes::INVALID_SPEC);
        }
    }
    #[tokio::test]
    async fn source_failure_preserves_typed_cause() {
        struct Failing;
        impl EnvSource for Failing {
            fn name(&self) -> &str {
                "failing"
            }
            fn source(&self, _: &Path) -> Result<Env, sc_error::Error> {
                Err(codes::invalid_spec("source detail"))
            }
        }
        let mut sources = EnvSources::new();
        sources.register(Box::new(Failing)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let error = sources
            .resolve(
                &JobKind::new("process").unwrap(),
                Some(dir.path()),
                Some(&name("failing")),
                &[],
                &JobEnv::default(),
                &Env::new(),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code(), codes::ENV_SOURCE_FAILED);
        let cause = std::error::Error::source(&error)
            .unwrap()
            .downcast_ref::<sc_error::Error>()
            .unwrap();
        assert_eq!(cause.code(), codes::INVALID_SPEC);
    }
    #[tokio::test]
    async fn panic_is_typed_and_does_not_break_later_resolution() {
        let mut sources = EnvSources::new();
        sources
            .register(Box::new(Source {
                name: "panic",
                values: Env::new(),
                panic: true,
            }))
            .unwrap();
        sources.register(source("ok", &[("ok", "yes")])).unwrap();
        let kind = JobKind::new("process").unwrap();
        let empty = JobEnv::default();
        let caller = Env::new();
        let dir = tempfile::tempdir().unwrap();
        let error = sources
            .resolve(
                &kind,
                Some(dir.path()),
                Some(&name("panic")),
                &[],
                &empty,
                &caller,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code(), codes::ENV_SOURCE_FAILED);
        assert!(!error.to_json().contains("private source panic"));
        assert_eq!(
            sources
                .resolve(
                    &kind,
                    Some(dir.path()),
                    Some(&name("ok")),
                    &[],
                    &empty,
                    &caller
                )
                .await
                .unwrap()
                .get("ok")
                .unwrap(),
            "yes"
        );
    }
    #[test]
    fn job_env_serializes_values_but_debug_redacts_them() {
        let job = JobEnv::new(Env::from([("TOKEN".into(), "secret-value".into())]));
        let debug = format!("{job:?}");
        assert!(debug.contains("TOKEN"));
        assert!(!debug.contains("secret-value"));
        let json = serde_json::to_string(&job).unwrap();
        assert_eq!(serde_json::from_str::<JobEnv>(&json).unwrap(), job);
    }
}
