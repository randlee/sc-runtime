//! Fixture-backed AI extension for generated-project integration tests.

use std::sync::{Arc, atomic::{AtomicI64, AtomicU64, Ordering}};

use crate::project::Project;

struct FixtureHost {
    clock: AtomicI64,
    tokens: AtomicU64,
}

impl sc_ai::AiHost for FixtureHost {
    fn now_ms(&self) -> i64 {
        self.clock.fetch_add(1, Ordering::SeqCst)
    }

    fn new_token(&self) -> sc_ai::DecisionToken {
        sc_ai::DecisionToken::new(format!(
            "fixture-token-{}",
            self.tokens.fetch_add(1, Ordering::SeqCst)
        ))
    }
}

pub(super) async fn install_fixture_ai(
    project: &mut Project,
    adapter: sc_ai::FixtureAdapter,
) -> Result<{{project-name | replace: "-", "_"}}_daemon::ai::Service, Box<dyn std::error::Error>> {
    let backend = sc_ai::BackendName::new("fixture");
    let profiles = std::collections::BTreeMap::from([(
        "local".into(),
        sc_ai::Profile {
            backend: backend.clone(),
            model: None,
            launch: sc_invoke::LaunchSpec::default(),
            workspace: None,
        },
    )]);
    let ai = sc_ai::Ai::new(
        {% if db == "sqlite" %}
        project.stores.selected_database().database(),
        {% else %}
        project.stores.selected_database().storage().clone(),
        {% endif %}
        profiles,
        sc_ai::AdapterRegistry::new().with(backend, Arc::new(adapter)),
        sc_invoke::EnvSources::new(),
        Arc::new(FixtureHost {
            clock: AtomicI64::new(1),
            tokens: AtomicU64::new(1),
        }),
    )
    .await?;

    project.extensions = {{project-name | replace: "-", "_"}}_daemon::extensions();
    let extension = project
        .extensions
        .last_mut()
        .ok_or("AI extension was not registered")?;
    let ai_for_composition = ai.clone();
    extension.compose = Arc::new(move |ops, doctors, _stores, _config_dir, _matches, drain| {
        let ai = ai_for_composition.clone();
        Box::pin(async move {
            doctors.register(ai.clone());
            sc_ai::register(
                ops,
                if {{project-name | replace: "-", "_"}}_daemon::MCP_ENABLED {
                    sc_command::Surfaces::ALL
                } else {
                    sc_command::Surfaces::ALL.without_mcp()
                },
                ai.clone(),
            )?;
            Ok({{project-name | replace: "-", "_"}}_daemon::ai::routes(ai, drain))
        })
    });
    Ok(ai)
}
