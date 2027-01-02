# Optional AI sessions for sc-runtime applications

**Phase N preview · Unreleased**

You can add chat to a database-backed application by selecting `ai` in the
project wizard. Choose a local Ollama model or a Codex profile, then run
`--json doctor` to check your setup. The option defaults to off. Projects that leave
it off skip the AI tables, operations and panel dependencies.

A conversation belongs to the application. Its database records messages,
tool activity and approvals. If the browser disconnects, the panel can
request the events it missed. The CLI can follow the same conversation
with `ai events-after --follow`.

The panel distinguishes an expired request from a decision whose outcome is
unknown. If the backend disappears, check the result before retrying a
command that may already have run.

## Job configuration without chat

Scheduled jobs can choose which environment values to receive. For example,
you can pass the daemon's `PATH` to one job and set another job's log level
in its saved configuration. Reading a project's `.env` requires an explicit
source selection or a configured default.
