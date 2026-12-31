# sc-config

Synchronous layered configuration for JSON, YAML, and TOML, with environment
overrides and per-value provenance. `sc-config` is the configuration crate of
[sc-runtime](https://github.com/randlee/sc-runtime): it merges ordered sources
(files, environment variables, built values) into one JSON value, tracks which
source supplied every leaf, and deserialises the result into your serde type
once. Callers pass environment pairs explicitly. The loader leaves the process
environment unchanged.

Failures return `sc_error::Error`. Use `ConfigError::of(&error)` to match a
configuration variant, `error.code().wire()` for its stable identifier and
`error.code().hint()` for recovery guidance.

```toml
[dependencies]
sc-config = { version = "0.8", features = ["yaml", "toml"] }
```

## Example

```rust,no_run
use sc_config::{EnvSource, FileSource, Layers, Source, ValueSource};
use serde::Deserialize;

#[derive(Deserialize)]
struct Settings {
    port: u16,
}

fn main() -> Result<(), sc_error::Error> {
    let settings: Settings = Layers::new()
        // Lowest layer first; later layers override earlier ones.
        .push(ValueSource::new(
            Source::default("defaults"),
            serde_json::json!({ "port": 7400 }),
        ))
        .push(FileSource::new("config/app.json").optional())
        .push(EnvSource::new("MY_APP__", std::env::vars_os().collect()))
        .load()?;
    println!("{}", settings.port);
    Ok(())
}
```

Objects merge key by key; every other value is replaced. `Layers::resolve()`
returns a `Resolved` whose `rows()` name the source of each leaf, suitable for
a `config show` command.

## Directory configuration and `.env`

Use `DotEnvSource::new(&dir)?.with_prefix("APP_")` as a layer to apply
`APP_` variables from `dir/.env`. Substitutions see only earlier assignments
in the file. For repeated lookups, share a `DirectoryCache` across callers.
It keeps the standard configuration and the `.env` pairs separate. Each
lookup checks file metadata, including paths that were absent. By default
the cache retains up to 64 directories for one hour. Use
`DirectoryCache::with_limits` to change either limit.

```rust,no_run
use sc_config::{AppName, DirectoryCache, StandardContext, StandardLayers};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::current_dir()?;
    let product = AppName::new("tool")?;
    let context = StandardContext::new(AppName::new("sc")?, vec![product], Vec::new());
    let cache = DirectoryCache::new(move || {
        StandardLayers::new(context.clone()).project().local()
    });
    let config = cache.get(&dir)?; // .sc/tool.json and .sc/tool.local.json
    let pairs = cache.dotenv(&dir)?; // empty if .env is missing
    println!("{} config files, {} variables", config.files().len(), pairs.len());
    Ok(())
}
```

## Main items

- `load(AppName)` reads `./config/default.json`, merges optional
  `local.json`, then applies `<APP>__` environment variables.
- `Layers` with `FileSource`, `EnvSource`, `ValueSource`, or your own
  `LayerSource` implementation (report failures with `sc_config::codes::source_failed`).
- `StandardLayers` and `StandardContext` enforce one order for product
  families: defaults, system, user, project, local, env, flags.
- `AppName::env_prefix` turns `my-app` into `MY_APP__`.

## Feature flags

JSON is always supported. Unknown or missing extensions are read as JSON.

- `yaml`: reads `.yaml` and `.yml` (YAML 1.2 core schema, single document).
- `toml`: reads `.toml`.

Both are off by default. Using a disabled format returns
`CFG.UNSUPPORTED_FORMAT`. Cargo feature unification can enable a parser
through another dependency, which changes which files `StandardLayers` probes.

## MSRV

Rust 1.98.1.

## License

MIT
