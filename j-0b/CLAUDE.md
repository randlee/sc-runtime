
# widget-app

Generated application notes for agents. Store: sqlite. MCP enabled: true.
Licence: MIT.

Report-only commands do not start the daemon. `widget-app daemon start`
execs the daemon binary. That command is not auto-start. When that exec fails,
stderr is a coded `DAEMON.EXEC_FAILED` line. `--json` prints one envelope
`{version, ok, data, error}` on stdout. A failure has `ok` false, `data`
null, and a stable `error.code`.