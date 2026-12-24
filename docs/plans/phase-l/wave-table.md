## Wave table (plan-hardening STEP1-R1)

| Wave | Bead | closure_type | target_boundary | must_follow (artifact) |
|---|---|---|---|---|
| 1 | mi | boundary | monty-invoke | — |
| 1 | cm | boundary | sc-command | — |
| 1 | sx | boundary | sc-runtime-db-sqlx | — |
| 2 | sh | contract | sc-script | mi (re-exports), cm (AccessMode), sx (SqlReader/SqlWriter) |
| 2 | se | boundary | sc-script | sh (ScriptHost, GuardedHost) |
| 3 | ph | boundary | sc-script python pkg | sh (METHODS, cases.json) |
| 3 | pe | boundary | sc-script | se (ScriptEngine), ph (sc_runtime.serve) |
| 3 | pr | integration | release | pe, ph (published crates) |
| 4 | ta | contract | template | pr (prerelease versions, R18) |
| 4 | tg | integration | template | ta (script_endpoints key) |
| 5 | wh | integration | template | tg (scripts/ scaffold) |

Owned paths are disjoint within each wave (bead metadata `owned_paths`).
Critical path: mi → sh → se → pe → pr → ta → tg → wh = 8 sprints. Width 3 (wave 1). Sprint count 11.
Reasons the path exceeds three: sc-script is a new crate that consumes three lower crates'
new items (wave 1); the template must build from crates.io prereleases (R18), so it cannot
start before pr publishes; the wheel variant replaces the scripts/ scaffold tg writes.
Hexide lands each wave on integrate/phase-l as one stack layer; per-sprint branches do not apply.
