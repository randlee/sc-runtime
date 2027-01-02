#!/usr/bin/env python3
"""Replay real Claude captures or synthesize deterministic edge-case frames."""

import json
import signal
import sys
from pathlib import Path


mode = sys.argv[1]
args = sys.argv[2:]
recording = args.pop(0) if mode == "replay" else None
invocation_log = (
    Path(args.pop(0)) if mode in ("record_signed_out", "api_retry_wait") else None
)

if invocation_log is not None:
    with invocation_log.open("a", encoding="utf-8") as handle:
        json.dump(args, handle)
        handle.write("\n")


def emit(value):
    print(json.dumps(value, separators=(",", ":")), flush=True)


def read():
    line = sys.stdin.readline()
    if not line:
        return None
    return json.loads(line)


if args[:2] == ["auth", "status"]:
    if mode in ("auth_signed_out", "record_signed_out"):
        print('{"loggedIn":false,"authMethod":"none"}', flush=True)
        sys.exit(1)
    if mode == "auth_unreadable":
        print("not-json", flush=True)
        sys.exit(2)
    if mode == "auth_exit_two":
        print('{"loggedIn":false}', flush=True)
        sys.exit(2)
    method = "api_key" if mode == "auth_api_key" else "claude.ai"
    print(json.dumps({"loggedIn": True, "authMethod": method}), flush=True)
    sys.exit(0)

if mode in ("auth_signed_out", "record_signed_out"):
    sys.exit(77)

assert args[:7] == [
    "-p",
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--include-partial-messages",
], args
if "--permission-mode" in args:
    mode_index = args.index("--permission-mode")
    permission = args[mode_index + 1]
else:
    raise AssertionError(args)
if permission == "default":
    assert "--permission-prompt-tool" in args
    assert args[args.index("--permission-prompt-tool") + 1] == "stdio"
    expected_mode = "default"
else:
    assert permission == "bypassPermissions"
    expected_mode = "bypassPermissions"
if "--session-id" in args:
    session_id = args[args.index("--session-id") + 1]
elif "--resume" in args:
    session_id = args[args.index("--resume") + 1]
else:
    raise AssertionError(args)

if mode == "ignore_term":
    signal.signal(signal.SIGTERM, signal.SIG_IGN)

message = read()
assert message["type"] == "user", message
if mode == "api_retry_wait":
    emit(
        {
            "type": "system",
            "subtype": "init",
            "session_id": session_id,
            "permissionMode": expected_mode,
            "claude_code_version": "2.1.358",
        }
    )
    stream_calls = sum(
        1
        for line in invocation_log.read_text(encoding="utf-8").splitlines()
        if json.loads(line) and json.loads(line)[0] == "-p"
    )
    if stream_calls == 1:
        emit(
            {
                "type": "system",
                "subtype": "api_retry",
                "error": "authentication_failed",
            }
        )
        next_message = read()
        if next_message is not None:
            emit(
                {
                    "type": "stream_event",
                    "event": {
                        "type": "content_block_delta",
                        "delta": {"type": "text_delta", "text": "stale child"},
                    },
                }
            )
            emit({"type": "result", "is_error": False})
        sys.exit(0)
    emit(
        {
            "type": "stream_event",
            "event": {
                "type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "fresh child"},
            },
        }
    )
    emit({"type": "result", "is_error": False})
    sys.exit(0)
if mode == "malformed_stdout":
    print("not-json", flush=True)
if mode == "oversized_stdout":
    print("x" * (8 * 1024 * 1024 + 1), flush=True)
    sys.stdin.readline()
    sys.exit(0)
if recording is not None:
    lines = Path(recording).read_text().splitlines()
    for index, line in enumerate(lines):
        frame = json.loads(line)
        emit(frame)
        if frame.get("type") == "control_request":
            reply = read()
            assert reply["type"] == "control_response", reply
            assert reply["response"]["request_id"] == frame["request_id"]
        if frame.get("type") == "result" and index + 1 < len(lines):
            next_message = read()
            assert next_message["type"] == "user", next_message
    sys.exit(0)

version = (
    "2.1.357"
    if mode == "version_below"
    else "2.1.359"
    if mode == "version_above"
    else "not-a-version"
    if mode == "version_malformed"
    else "2.1.358"
)
emit(
    {
        "type": "system",
        "subtype": "init",
        "session_id": session_id,
        "permissionMode": expected_mode,
        **({} if mode == "version_missing" else {"claude_code_version": version}),
    }
)

if mode == "resume_missing" and "--resume" in args:
    emit(
        {
            "type": "result",
            "is_error": True,
            "startup_failure_reason": "resume_target_not_found",
        }
    )
    sys.exit(0)
if mode == "resume_missing":
    emit(
        {
            "type": "stream_event",
            "event": {
                "type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "done"},
            },
        }
    )
    emit({"type": "result", "is_error": False})
    sys.exit(0)

if mode == "result_then_wait":
    emit({"type": "result", "is_error": False})
    sys.stdin.readline()
    sys.exit(0)

if mode in ("version_below", "version_missing", "version_malformed"):
    emit({"type": "result", "is_error": False})
    sys.exit(0)

if mode in (
    "auth_api_key",
    "auth_login",
    "ask_allow",
    "ask_deny",
    "auto",
    "version_above",
):
    tool_input = (
        {"command": "echo hello"} if mode != "ask_deny" else {"file_path": "/tmp/note"}
    )
    tool_name = "Bash" if mode != "ask_deny" else "Write"
    tool_id = "tool-1"
    emit(
        {
            "type": "assistant",
            "message": {
                "content": [
                    {
                        "type": "tool_use",
                        "id": tool_id,
                        "name": tool_name,
                        "input": tool_input,
                    }
                ]
            },
        }
    )
    if mode in ("ask_allow", "ask_deny", "version_above"):
        emit(
            {
                "type": "control_request",
                "request_id": "approval-1",
                "request": {
                    "subtype": "can_use_tool",
                    "tool_name": tool_name,
                    "input": tool_input,
                },
            }
        )
        reply = read()
        assert reply["type"] == "control_response", reply
        assert reply["response"]["request_id"] == "approval-1"
        expected = "deny" if mode == "ask_deny" else "allow"
        assert reply["response"]["response"]["behavior"] == expected
    elif mode == "auto":
        emit(
            {
                "type": "control_request",
                "request_id": "approval-auto",
                "request": {
                    "subtype": "can_use_tool",
                    "tool_name": tool_name,
                    "input": tool_input,
                },
            }
        )
        reply = read()
        assert reply["response"]["response"]["behavior"] == "allow"
    emit(
        {
            "type": "user",
            "message": {
                "content": [
                    {
                        "type": "tool_result",
                        "tool_use_id": tool_id,
                        "content": "ok",
                        "is_error": mode == "ask_deny",
                    }
                ]
            },
        }
    )
    emit(
        {
            "type": "stream_event",
            "event": {
                "type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "done"},
            },
        }
    )
    emit({"type": "result", "is_error": False})
    sys.exit(0)

if mode == "ignore_term":
    emit(
        {
            "type": "stream_event",
            "event": {
                "type": "content_block_delta",
                "delta": {"type": "text_delta", "text": "partial"},
            },
        }
    )
    emit(
        {
            "type": "control_request",
            "request_id": "approval-stop",
            "request": {
                "subtype": "can_use_tool",
                "tool_name": "Bash",
                "input": {"command": "echo stop"},
            },
        }
    )
    reply = read()
    assert reply["type"] == "control_response", reply
    assert reply["response"]["response"]["behavior"] == "deny", reply
    sys.stdin.readline()
    sys.exit(0)

emit({"type": "result", "is_error": False})
sys.exit(0)
