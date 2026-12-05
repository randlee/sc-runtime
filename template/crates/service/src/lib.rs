{% if db != "none" %}
pub use schema::redact_url_credentials;
{% endif %}

#[cfg(feature = "cron-commands")]
pub mod cron_commands;

include!("layouts/{{db}}.rs");
