include!("layouts/{{ db | replace: "postgres", "remote" | replace: "mysql", "remote" }}/{{db}}.rs");
