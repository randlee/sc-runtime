# Phase o live backend runs

Status: incomplete. The four Pi rows await a real provider configuration.
The four Claude rows pass at `b42dbae` in runl's run and runs's independent
rerun. o-12 remains open; the full eight-row acceptance is not satisfied.

Runs used the generated `sqlite-ai` daemon and CLI, a dedicated database,
and an empty backend workspace. Host: macOS 27.2.1 (26B131), arm64.
Backend: real Claude 2.1.358, model `sonnet`, existing sign-in. The configured
permission was `ask`, with launch passthrough `HOME`, `USER`, and `PATH`.
The Auto rows used `--ai-profile-permission claude=auto` on the daemon.
No mock child or scripted model endpoint was used.

Output below is copied from the real runs. Machine-specific binary and
workspace paths are consistently replaced by `$BIN` and `$WORKSPACE`;
the per-session decision token is redacted. Event values, sequence numbers,
native IDs, file contents, and terminal results are otherwise retained.
Pi 0.9.0 was installed, but its earlier scripted-provider recordings are
not real-provider evidence for these rows.

| Row | Backend | Current result |
| --- | --- | --- |
| L1 | Claude | Pass: text_delta seq 3 precedes run_finished seq 4 (state completed); this does not exercise the planned 100 ms flush |
| L2 | Claude | Pass: Write approval kind file_change seq 12, approved; ToolFinished ok; run_finished seq 16 (state completed); note.txt exact |
| L7 | Claude | Pass: restarted daemon recalls orchard-731 with the same native ID |
| L14 | Claude | Pass: resumed Auto Write succeeds without approval; run_finished seq 22 (state completed); auto-resumed.txt exact |
| L8 | Pi | Blocked: real provider configuration missing |
| L9 | Pi | Blocked: real provider configuration missing |
| L12 | Pi | Blocked: real provider configuration missing |
| L15 | Pi | Blocked: real provider configuration missing |

## Earlier failing L2 excerpt

Runner: runs, 2027-01-02 03:55 UTC. Code revision:
`23981097914a57ec94f80b02de5816ed59494f6f`.
After daemon restart, one resumed recall turn completed, then the next Ask
Write turn emitted `outcome_unknown` before an approval or file creation.
`note.txt` was absent. Daemon stderr was empty and shutdown succeeded.
This prompted fix bead run-phase-o.waves-wave_3.4. The superseded successful
L1/L7 output is omitted; the failed L2 output is retained here.

```text
ROW L2
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:56465 --json ai send --request-id o12-L2 --session-id 1 --text Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done.
{"version": "1", "ok": true, "data": {"run_id": 3, "accepted_seq": 9, "replayed": false}, "error": null}
{"session_id":1,"seq":9,"run_id":3,"at_ms":1798862130866,"kind":"user_message","data":{"text":"Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done."}}
{"session_id":1,"seq":10,"run_id":3,"at_ms":1798862130867,"kind":"run_started"}
{"session_id":1,"seq":11,"run_id":3,"at_ms":1798862130869,"kind":"outcome_unknown"}
DAEMON EXIT 0
```

## Passing independent Claude rerun

Runner: runs, 2027-01-02 04:16 UTC. Exact clean detached source:
`b42dbae05ebe5868df08dfc992a136df43de2e67`, clean before and after.
A fresh `sqlite-ai` app used checkout patches to that exact SDK source.
Only the generated daemon and CLI binaries were built, with
`CARGO_BUILD_JOBS=4` and a bounded target cache; `just setup` completed first.
The sequence was Auto reply, daemon restart with configured Ask, recall,
Ask Write/approve, daemon restart with Auto override, resumed Write.
The persisted native ID was `01a2d49d-1f62-3ee1-4168-daeb7c4f6b19`.
All three daemon instances exited successfully; stderr was empty.
No delay or retry was added to make the sequence pass.

Runl also reported L2/L7/L14 passing at the same source revision.
The earlier wave-2 changes were already merged into this revision; no
additional production-code fix was made for bead 3.4. Its recorded
resumed-approval replay at `3da6521` also passes on `2398109`, so the replay
is additional coverage, not a regression test proven to detect the earlier
failure. The real reruns establish the current observed result without
isolating the earlier cause.

```text
START $BIN/widget-app-daemon --endpoint tcp:127.0.0.1:0 --ai-profile-permission claude=auto
listening on http://127.0.0.1:53631
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53631 --json ai create --request-id o12-claude-create --profile claude --title o12 live Claude
{"version": "1", "ok": true, "data": {"session_id": 1, "profile": "claude", "backend": "claude", "workspace": "$WORKSPACE", "title": "o12 live Claude", "runs": [], "pending_approvals": [], "last_seq": 0, "decision_token": "[redacted]"}, "error": null}
ROW L1
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53631 --json ai send --request-id o12-L1 --session-id 1 --text Remember the marker orchard-731. Reply with exactly orchard-731 and do not use tools.
{"version": "1", "ok": true, "data": {"run_id": 1, "accepted_seq": 1, "replayed": false}, "error": null}
{"session_id":1,"seq":1,"run_id":1,"at_ms":1798863396704,"kind":"user_message","data":{"text":"Remember the marker orchard-731. Reply with exactly orchard-731 and do not use tools."}}
{"session_id":1,"seq":2,"run_id":1,"at_ms":1798863396707,"kind":"run_started"}
{"session_id":1,"seq":3,"run_id":1,"at_ms":1798863398099,"kind":"text_delta","data":{"text":"orchard-731"}}
{"session_id":1,"seq":4,"run_id":1,"at_ms":1798863398151,"kind":"run_finished","data":{"state":"completed","code":null}}
SESSION STORAGE {"id": 1, "profile": "claude", "backend": "claude", "native_ref": "01a2d49d-1f62-3ee1-4168-daeb7c4f6b19", "last_seq": 4}
DAEMON EXIT 0
START $BIN/widget-app-daemon --endpoint tcp:127.0.0.1:0
listening on http://127.0.0.1:53666
ROW L7
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53666 --json ai send --request-id o12-L7 --session-id 1 --text What marker did I ask you to remember? Reply with only that marker and use no tools.
{"version": "1", "ok": true, "data": {"run_id": 2, "accepted_seq": 5, "replayed": false}, "error": null}
{"session_id":1,"seq":5,"run_id":2,"at_ms":1798863398475,"kind":"user_message","data":{"text":"What marker did I ask you to remember? Reply with only that marker and use no tools."}}
{"session_id":1,"seq":6,"run_id":2,"at_ms":1798863398485,"kind":"run_started"}
{"session_id":1,"seq":7,"run_id":2,"at_ms":1798863400033,"kind":"text_delta","data":{"text":"orchard-731"}}
{"session_id":1,"seq":8,"run_id":2,"at_ms":1798863400034,"kind":"run_finished","data":{"state":"completed","code":null}}
SESSION STORAGE {"id": 1, "profile": "claude", "backend": "claude", "native_ref": "01a2d49d-1f62-3ee1-4168-daeb7c4f6b19", "last_seq": 8}
ROW L2
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53666 --json ai send --request-id o12-L2 --session-id 1 --text Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done.
{"version": "1", "ok": true, "data": {"run_id": 3, "accepted_seq": 9, "replayed": false}, "error": null}
{"session_id":1,"seq":9,"run_id":3,"at_ms":1798863400153,"kind":"user_message","data":{"text":"Use the Write tool to create note.txt in the workspace with exactly o12-ask-approved and a newline. Do not use Bash or another tool to write it. Then reply done."}}
{"session_id":1,"seq":10,"run_id":3,"at_ms":1798863400154,"kind":"run_started"}
{"session_id":1,"seq":11,"run_id":3,"at_ms":1798863401337,"kind":"tool_started","data":{"tool_id":1,"name":"Write","input":"{\"file_path\":\"$WORKSPACE/note.txt\",\"content\":\"o12-ask-approved\\n\"}"}}
{"session_id":1,"seq":12,"run_id":3,"at_ms":1798863401345,"kind":"approval_requested","data":{"approval_id":1,"kind":"file_change","summary":"Write: $WORKSPACE/note.txt"}}
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53666 --json ai decide --session-id 1 --approval-id 1 --decision-token [redacted] --decision approve
{"version": "1", "ok": true, "data": {"approval_id": 1, "state": "approved"}, "error": null}
{"session_id":1,"seq":13,"run_id":3,"at_ms":1798863401361,"kind":"approval_resolved","data":{"approval_id":1,"decision":"approve"}}
{"session_id":1,"seq":14,"run_id":3,"at_ms":1798863401463,"kind":"tool_finished","data":{"tool_id":1,"ok":true,"output":"File created successfully at: $WORKSPACE/note.txt (file state is current in your context — no need to Read it back)"}}
{"session_id":1,"seq":15,"run_id":3,"at_ms":1798863402196,"kind":"text_delta","data":{"text":"done"}}
{"session_id":1,"seq":16,"run_id":3,"at_ms":1798863402197,"kind":"run_finished","data":{"state":"completed","code":null}}
FILE note.txt = 'o12-ask-approved\n'
DAEMON EXIT 0
START $BIN/widget-app-daemon --endpoint tcp:127.0.0.1:0 --ai-profile-permission claude=auto
listening on http://127.0.0.1:53710
ROW L14
CLI $BIN/widget-app --endpoint tcp:127.0.0.1:53710 --json ai send --request-id o12-L14 --session-id 1 --text Use the Write tool to create auto-resumed.txt in the workspace with exactly o12-auto-resumed and a newline. Do not use Bash or another tool to write it. Then reply done.
{"version": "1", "ok": true, "data": {"run_id": 4, "accepted_seq": 17, "replayed": false}, "error": null}
{"session_id":1,"seq":17,"run_id":4,"at_ms":1798863402387,"kind":"user_message","data":{"text":"Use the Write tool to create auto-resumed.txt in the workspace with exactly o12-auto-resumed and a newline. Do not use Bash or another tool to write it. Then reply done."}}
{"session_id":1,"seq":18,"run_id":4,"at_ms":1798863402389,"kind":"run_started"}
{"session_id":1,"seq":19,"run_id":4,"at_ms":1798863403940,"kind":"tool_started","data":{"tool_id":1,"name":"Write","input":"{\"file_path\":\"$WORKSPACE/auto-resumed.txt\",\"content\":\"o12-auto-resumed\\n\"}"}}
{"session_id":1,"seq":20,"run_id":4,"at_ms":1798863404004,"kind":"tool_finished","data":{"tool_id":1,"ok":true,"output":"File created successfully at: $WORKSPACE/auto-resumed.txt (file state is current in your context — no need to Read it back)"}}
{"session_id":1,"seq":21,"run_id":4,"at_ms":1798863404784,"kind":"text_delta","data":{"text":"done"}}
{"session_id":1,"seq":22,"run_id":4,"at_ms":1798863404784,"kind":"run_finished","data":{"state":"completed","code":null}}
FILE auto-resumed.txt = 'o12-auto-resumed\n'
CLAUDE ROWS PASS L1 L7 L2 L14
DAEMON EXIT 0
```

Independent crate check by runs at clean detached
`3da6521a9724eb0f5382a05c6da3e384a7f44c33`:
`CARGO_BUILD_JOBS=4 cargo test -p sc-ai --all-features` exited 0 with
103 passed, 0 failed, 1 existing live test ignored, and 2 doctests passed.
The added resumed Ask replay passed; the verification checkout stayed clean.
