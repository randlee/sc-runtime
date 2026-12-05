include!("layouts/{{ db | replace: "postgres", "remote" | replace: "mysql", "remote" }}/{{db}}.rs");

{% if db != "none" %}
pub use schema::redact_url_credentials;
{% endif %}

#[cfg(feature = "cron-commands")]
pub mod cron_commands;
