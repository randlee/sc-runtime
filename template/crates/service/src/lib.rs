#[cfg(feature = "scripts")]
pub mod scripts {
    include!("scripts.rs");
}

include!("layouts/{{ db | replace: "postgres", "remote" | replace: "mysql", "remote" }}/{{db}}.rs");
