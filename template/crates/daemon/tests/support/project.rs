//! Real generated app stores for registration and response tests.

use serde_json::Value;

pub(super) struct Project {
    pub stores: service::Stores,
    #[cfg(feature = "scripts")]
    pub scripts: std::sync::Arc<service::scripts::Scripts>,
    #[cfg(feature = "cron")]
    pub cron: {{project-name | replace: "-", "_"}}_daemon::cron::Scheduler,
    #[cfg(feature = "cron")]
    pub cron_allow_process: Vec<String>,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    pub ai: {{project-name | replace: "-", "_"}}_daemon::ai::Service,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    pub doctors: sc_command::Doctors,
    {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
    pub ai_drain: tokio_util::sync::CancellationToken,
    _instance: tempfile::TempDir,
}

impl Project {
    pub async fn serve(
        &self,
    ) -> Result<sc_runtime::testing::DaemonFixture, Box<dyn std::error::Error>> {
        let stores = {{project-name | replace: "-", "_"}}_daemon::composition::RuntimeStores::new(
            self.stores.clone(),
            #[cfg(feature = "scripts")]
            self.scripts.clone(),
            #[cfg(feature = "cron")]
            Some((self.cron.clone(), self.cron_allow_process.clone())),
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.ai.clone(),
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.doctors.clone(),
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            self.ai_drain.clone(),
        )?;
        let app = sc_transport::AppName::new({{project-name | replace: "-", "_"}}_daemon::APP_NAME)?;
        let mut config = sc_runtime::DaemonConfig::default();
        config.endpoint_flag = Some("tcp:127.0.0.1:0".into());
        Ok(sc_runtime::testing::DaemonFixture::start_with(
            {{project-name | replace: "-", "_"}}_daemon::composition::wire(
                sc_runtime::Daemon::builder(&app, &config)
                    .stores(move || async move { Ok(stores) }),
            ),
            || async {},
        )
        .await?)
    }

    pub async fn open() -> Result<Option<Self>, Box<dyn std::error::Error>> {
        let instance = tempfile::tempdir()?;
        let mut defaults: Value =
            serde_json::from_str(include_str!("../../../../config/default.json"))?;
        for field in ["database", "remote_database"] {
            let variable = defaults[field].as_str().and_then(|dsn| {
                if dsn.starts_with("postgres://") {
                    Some(("POSTGRES_DATABASE_URL", "REQUIRE_POSTGRES"))
                } else if dsn.starts_with("mysql://") {
                    Some(("MYSQL_DATABASE_URL", "REQUIRE_MYSQL"))
                } else {
                    None
                }
            });
            if let Some((variable, required)) = variable {
                match std::env::var(variable) {
                    Ok(url) => defaults[field] = Value::String(url),
                    Err(_) if std::env::var(required).as_deref() == Ok("1") => {
                        return Err(format!("{variable} not set; required by {required}").into());
                    }
                    Err(_) => {
                        eprintln!("{variable} not set; skipping live API response check");
                        return Ok(None);
                    }
                }
            }
        }
        let mut config: {{project-name | replace: "-", "_"}}_daemon::AppConfig = serde_json::from_value(defaults)?;
        config.daemon.transport.instance_root = Some(instance.path().to_path_buf());
        let app = sc_transport::AppName::new({{project-name | replace: "-", "_"}}_daemon::APP_NAME)?;
        let targets = {{project-name | replace: "-", "_"}}_daemon::store_targets(&config, &app)?;
        #[cfg(feature = "scripts")]
        let database = targets.script_database();
        let stores = {{project-name | replace: "-", "_"}}_daemon::open_stores(targets).await?;
        #[cfg(feature = "scripts")]
        let scripts = std::sync::Arc::new({{project-name | replace: "-", "_"}}_daemon::scripts::build(
            {{project-name | replace: "-", "_"}}_daemon::scripts::app(
                &stores,
                {
                    let mut scripts = config.scripts.clone();
                    scripts["directory"] = serde_json::json!(
                        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts")
                    );
                    scripts
                },
                std::sync::Arc::new(
                    sc_command::observability::NoopCanonicalLog::named_or_default(
                        {{project-name | replace: "-", "_"}}_daemon::APP_NAME,
                    ),
                ),
                database,
            )?,
        )?);
        #[cfg(feature = "cron")]
        let (cron, cron_allow_process) = {{project-name | replace: "-", "_"}}_daemon::cron::open(
            &config.cron,
            stores.sqlite_database(),
            std::sync::Arc::new(
                sc_command::observability::NoopCanonicalLog::named_or_default(
                    {{project-name | replace: "-", "_"}}_daemon::APP_NAME,
                ),
            ),
        )?;
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        let ai = {{project-name | replace: "-", "_"}}_daemon::ai::open(
            &stores,
            &config.ai,
            {{project-name | replace: "-", "_"}}_daemon::ai::ProfileOverrides::default(),
        )
        .await?;
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        let doctors = {
            let profiles = {{project-name | replace: "-", "_"}}_daemon::ai::profiles(&config.ai)?;
            sc_command::Doctors::new({{project-name | replace: "-", "_"}}_daemon::ai::doctor_skip(&config.ai)?)
                .register(ai.clone())
                .register({{project-name | replace: "-", "_"}}_daemon::ai::ConfigDoctor::new("config"))
                .register({{project-name | replace: "-", "_"}}_daemon::ai::ProfileCheck::new(profiles.len()))
                .clone()
        };
        {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
        let ai_drain = tokio_util::sync::CancellationToken::new();
        Ok(Some(Self {
            stores,
            #[cfg(feature = "scripts")]
            scripts,
            #[cfg(feature = "cron")]
            cron,
            #[cfg(feature = "cron")]
            cron_allow_process,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            ai,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            doctors,
            {% if ai %}#[cfg(feature = "ai")]{% else %}#[cfg(any())]{% endif %}
            ai_drain,
            _instance: instance,
        }))
    }
}
