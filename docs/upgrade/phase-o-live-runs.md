# Phase o live backend runs

Status: incomplete. o-12 remains open. These are author observations by
`runs@run`; run-qa has not independently rerun them.

Run date: 2027-01-02 UTC. Code revision:
`23981097914a57ec94f80b02de5816ed59494f6f`.
Candidate parent: `58b822b73758f651186783941d6793147bfc30d6`.
Containing wave merge: `b42dbae05ebe5868df08dfc992a136df43de2e67`.
The local `origin/integrate/phase-o` ref at the run was
`2aef765e4d08bb58c049ae66cc313fdb572b570a`.
Host: macOS 27.2.1 (26B131), arm64. Fixture: `sqlite-ai`, rendered from
this checkout, with checkout patches for the SDK crates.

Claude: `/opt/homebrew/bin/claude`, 2.1.358, existing Claude sign-in.
The actual native session transcript records version 2.1.358 at
`~/.claude/projects/-private-tmp-runs-o12-live-workspace/01a2d489-c568-bafb-ece0-d3b5169859db.jsonl`.
Pi: `/private/tmp/runt-pi-090/bin/pi`; observed version output:
`pi 0.9.0 (unknown 2027-01-02T02:40:29.816777000Z)`.
Pi has no real provider configured for these runs. The o-9 scripted provider
recordings are not live model evidence.

| Row | Backend | Author result | Independent rerun |
| --- | --- | --- | --- |
| L1 | Claude | Pass: committed text_delta seq 3 precedes Completed seq 4 | Pending |
| L2 | Claude | Fail: outcome_unknown seq 11 before approval or file creation | Pending lower-layer fix |
| L7 | Claude | Pass: restarted daemon recalls orchard-731; native ID unchanged | Pending |
| L14 | Claude | Not run after L2 failed | Pending lower-layer fix |
| L8 | Pi | Blocked: real provider configuration missing | Pending |
| L9 | Pi | Blocked: real provider configuration missing | Pending |
| L12 | Pi | Blocked: real provider configuration missing | Pending |
| L15 | Pi | Blocked: real provider configuration missing | Pending |

The run used the generated daemon executable and generated CLI. A temporary
external runner read the daemon readiness line, submitted CLI requests, and
read the CLI event follower until a committed terminal event. It used no
mock child or scripted model endpoint. The CLI's existing follower fetches
committed event pages. The daemon had a dedicated instance root and database
under `/private/tmp/runs-o12-live/instance`; the backend workspace was
`/private/tmp/runs-o12-live/workspace`.

The local profile selected backend `claude`, model `sonnet`, permission `ask`,
launch program `/opt/homebrew/bin/claude`, and passthrough `HOME`, `USER`, `PATH`.
L1 used the real host override `--ai-profile-permission claude=auto`.
The daemon then exited successfully and restarted without that override for
L7 and L2. The native ID before and after L7 was
`01a2d489-c568-bafb-ece0-d3b5169859db`.
`note.txt` was absent after L2. Both daemon stderr logs were empty.

The L2 failure was reported to pyr and run-lead for a lower-layer fix, as
required by the wave plan. The sequence stopped at that failure. This file
does not claim the eight-row acceptance is satisfied.

Actual CLI and daemon output follows. The per-session decision token is
explicitly redacted; all event output is preserved.

```text
START /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app-daemon --endpoint tcp:127.0.0.1:0 --ai-profile-permission claude=auto
listening on http://127.0.0.1:56429
CLI /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app --endpoint tcp:127.0.0.1:56429 --json ai create --request-id o12-claude-create --profile claude --title o12 live Claude
{"version": "1", "ok": true, "data": {"session_id": 1, "profile": "claude", "backend": "claude", "workspace": "/private/tmp/runs-o12-live/workspace", "title": "o12 live Claude", "runs": [], "pending_approvals": [], "last_seq": 0, "decision_token": "[redacted]"}, "error": null}
ROW L1
CLI /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app --endpoint tcp:127.0.0.1:56429 --json ai send --request-id o12-L1 --session-id 1 --text Remember the marker orchard-731. Reply with exactly orchard-731 and do not use tools.
{"version": "1", "ok": true, "data": {"run_id": 1, "accepted_seq": 1, "replayed": false}, "error": null}
{"session_id":1,"seq":1,"run_id":1,"at_ms":1798862128485,"kind":"user_message","data":{"text":"Remember the marker orchard-731. Reply with exactly orchard-731 and do not use tools."}}
{"session_id":1,"seq":2,"run_id":1,"at_ms":1798862128489,"kind":"run_started"}
{"session_id":1,"seq":3,"run_id":1,"at_ms":1798862129478,"kind":"text_delta","data":{"text":"orchard-731"}}
{"session_id":1,"seq":4,"run_id":1,"at_ms":1798862129479,"kind":"run_finished","data":{"state":"completed","code":null}}
SESSION STORAGE {"id": 1, "profile": "claude", "backend": "claude", "native_ref": "01a2d489-c568-bafb-ece0-d3b5169859db", "last_seq": 4}
DAEMON EXIT 0
START /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app-daemon --endpoint tcp:127.0.0.1:0
listening on http://127.0.0.1:56465
ROW L7
CLI /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app --endpoint tcp:127.0.0.1:56465 --json ai send --request-id o12-L7 --session-id 1 --text What marker did I ask you to remember? Reply with only that marker and use no tools.
{"version": "1", "ok": true, "data": {"run_id": 2, "accepted_seq": 5, "replayed": false}, "error": null}
{"session_id":1,"seq":5,"run_id":2,"at_ms":1798862129604,"kind":"user_message","data":{"text":"What marker did I ask you to remember? Reply with only that marker and use no tools."}}
{"session_id":1,"seq":6,"run_id":2,"at_ms":1798862129607,"kind":"run_started"}
{"session_id":1,"seq":7,"run_id":2,"at_ms":1798862130640,"kind":"text_delta","data":{"text":"orchard-731"}}
{"session_id":1,"seq":8,"run_id":2,"at_ms":1798862130641,"kind":"run_finished","data":{"state":"completed","code":null}}
SESSION STORAGE {"id": 1, "profile": "claude", "backend": "claude", "native_ref": "01a2d489-c568-bafb-ece0-d3b5169859db", "last_seq": 8}
ROW L2
CLI /Users/randlee/github/sc-runtime-worktrees/runs-phase-o-gen-path/target/generated/debug/widget-app --endpoint tcp:127.0.0.1:56465 --json ai send --request-id o12-L2 --session-id 1 --text Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done.
{"version": "1", "ok": true, "data": {"run_id": 3, "accepted_seq": 9, "replayed": false}, "error": null}
{"session_id":1,"seq":9,"run_id":3,"at_ms":1798862130866,"kind":"user_message","data":{"text":"Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done."}}
{"session_id":1,"seq":10,"run_id":3,"at_ms":1798862130867,"kind":"run_started"}
{"session_id":1,"seq":11,"run_id":3,"at_ms":1798862130869,"kind":"outcome_unknown"}
DAEMON EXIT 0
```

Independent implementation verification by `apyr@run` passed at clean detached
`b42dbae05ebe5868df08dfc992a136df43de2e67`, which contains the implementation
commit `2398109`: daemon AI units 14/14, SQLite integration 3/3, AI-on/off
renders 2/2, UI units 17/17, and Tool-label browser test 1/1 (37/37 total).
The README block matched the plan verbatim. This verification included no
live provider runs; the live-row statuses above remain unchanged.
