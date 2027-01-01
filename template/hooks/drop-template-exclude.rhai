// Parent-approved C1 declaration prerequisite; C3 owns later generator changes.
if variable::get("cron") && variable::get("db") != "sqlite" && variable::get("db") != "sqlite-postgres" && variable::get("db") != "sqlite-mysql" {
    throw "cron is stored in the application's SQLite database";
}
if variable::get("mcp_app") && (!variable::get("mcp") || variable::get("ui") == "none") {
    throw "mcp_app requires mcp and a UI";
}
if variable::get("ai") && variable::get("db") == "none" {
    throw "ai=true requires a database; db=none is unsupported";
}
// The template Cargo.toml excludes crates whose manifests are not valid
// Cargo until this expansion finishes. Replace it with the expanded member
// glob, prefix package names with the project name, then drop this hook so
// it is not part of the generated project.
file::delete("Cargo.toml");
file::rename("workspace.template.toml", "Cargo.toml");
let project = variable::get("project-name");
let db = variable::get("db");
// Select the snapshot produced by the same migrations as the generated app.
if variable::get("ai") {
    if db == "sqlite" || db == "sqlite-postgres" || db == "sqlite-mysql" {
        file::delete("schema/widgets/sqlite.tbls.json");
        file::rename("schema/widgets/sqlite-ai.tbls.json", "schema/widgets/sqlite.tbls.json");
    }
    if db == "postgres" || db == "sqlite-postgres" {
        file::delete("schema/widgets/postgres.tbls.json");
        file::rename("schema/widgets/postgres-ai.tbls.json", "schema/widgets/postgres.tbls.json");
    }
    if db == "mysql" || db == "sqlite-mysql" {
        file::delete("schema/widgets/mysql.tbls.json");
        file::rename("schema/widgets/mysql-ai.tbls.json", "schema/widgets/mysql.tbls.json");
    }
}
// Success with empty stdout returns (), and a non-zero exit throws.
system::command("python3", ["hooks/prefix_packages.py", project, ".", db]);
// C2 initial policy handoff; C3 owns subsequent generator evolution.
system::command("python3", ["boundaries/render.py", "."]);
file::delete("boundaries/render.py");
file::delete("hooks/prefix_packages.py");
file::delete("hooks/drop-template-exclude.rhai");
file::delete("hooks");
