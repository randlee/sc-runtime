// Parent-approved C1 declaration prerequisite; C3 owns later generator changes.
if variable::get("cron") && variable::get("db") != "sqlite" && variable::get("db") != "sqlite-postgres" && variable::get("db") != "sqlite-mysql" {
    throw "cron is stored in the application's SQLite database";
}
// The template Cargo.toml excludes crates whose manifests are not valid
// Cargo until this expansion finishes. Replace it with the expanded member
// glob, prefix package names with the project name, then drop this hook so
// it is not part of the generated project.
file::delete("Cargo.toml");
file::rename("workspace.template.toml", "Cargo.toml");
let project = variable::get("project-name");
let db = variable::get("db");
// Success with empty stdout returns (), and a non-zero exit throws.
system::command("python3", ["hooks/prefix_packages.py", project, ".", db]);
// C2 initial policy handoff; C3 owns subsequent generator evolution.
system::command("python3", ["boundaries/render.py", "."]);
file::delete("boundaries/render.py");
file::delete("hooks/prefix_packages.py");
// The parity integration test exercises the generated UI presentation.
if variable::get("ui") == "none" {
    file::delete("crates/daemon/tests/parity.rs");
}
file::delete("hooks/drop-template-exclude.rhai");
file::delete("hooks");

if variable::get("mcp_app") && (!variable::get("mcp") || variable::get("ui") == "none") {
    throw "mcp_app requires MCP and a UI presentation";
}
