//! Project environment sources for the daemon invocation registry.

use sc_config::{AppName, DirectoryCache, StandardContext, StandardLayers};
use sc_invoke::{Env, EnvSource, EnvSources};
use std::path::Path;

pub(crate) fn register(sources: &mut EnvSources) -> Result<(), sc_error::Error> {
    let name = AppName::new(crate::APP_NAME)?;
    let context = StandardContext::new(name.clone(), vec![name], vec![]);
    let cache = DirectoryCache::new(move || StandardLayers::new(context.clone()).project().local());
    sources.register(Box::new(DotEnv(cache.clone())))?;
    sources.register(Box::new(ConfigEnv(cache)))?;
    Ok(())
}

struct DotEnv(DirectoryCache);

impl EnvSource for DotEnv {
    fn name(&self) -> &str {
        "dotenv"
    }

    fn source(&self, cwd: &Path) -> Result<Env, sc_error::Error> {
        self.0
            .dotenv(cwd)?
            .iter()
            .map(|(key, value)| {
                let key = key
                    .to_str()
                    .ok_or_else(|| sc_invoke::codes::env_source_failed("dotenv"))?;
                let value = value
                    .to_str()
                    .ok_or_else(|| sc_invoke::codes::env_source_failed("dotenv"))?;
                Ok((key.to_owned(), value.to_owned()))
            })
            .collect()
    }
}

struct ConfigEnv(DirectoryCache);

impl EnvSource for ConfigEnv {
    fn name(&self) -> &str {
        "config"
    }

    fn source(&self, cwd: &Path) -> Result<Env, sc_error::Error> {
        let mut values = DotEnv(self.0.clone()).source(cwd)?;
        let resolved = self.0.get(cwd)?;
        if let Some(table) = resolved.value.get("env") {
            let entries: Env = serde_json::from_value(table.clone())
                .map_err(|_| sc_config::codes::deserialize("env must be a string map"))?;
            values.extend(entries);
        }
        Ok(values)
    }
}

#[cfg(test)]
pub(crate) fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("project directory");
    let app = crate::APP_NAME;
    let dir = root.path().join(format!(".{app}"));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(
        root.path().join(".env"),
        "from_dotenv=dotenv\nshared=dotenv\n",
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{app}.json")),
        r#"{"env":{"from_config":"config","shared":"config"},"unrelated":"excluded"}"#,
    )
    .unwrap();
    std::fs::write(
        dir.join(format!("{app}.local.json")),
        r#"{"env":{"shared":"local"}}"#,
    )
    .unwrap();
    root
}
