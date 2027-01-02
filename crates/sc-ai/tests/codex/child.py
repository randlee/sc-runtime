#!/usr/bin/env python3
"""Scripted app-server peer: assertions are wire-contract checks, never inference."""

import json
import os
import socket
import sys

mode = sys.argv[1] if len(sys.argv) > 1 else "normal"
thread = "native-thread"
turn = "native-turn"
last = 0


def send(value):
    print(json.dumps(value, separators=(",", ":")), flush=True)


def receive():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    value = json.loads(line)
    assert "jsonrpc" not in value
    return value


def request(method):
    global last
    value = receive()
    assert value["method"] == method, value
    assert value["id"] > last
    last = value["id"]
    return value


def result(value, body):
    send({"id": value["id"], "result": body})


def notice(method, **params):
    send({"method": method, "params": {"threadId": thread, **params}})


def completed(status="completed"):
    notice("turn/completed", turn={"id": turn, "status": status})


def item(method, output="safe output", identifier="native-tool"):
    notice(
        method,
        turnId=turn,
        item={
            "id": identifier,
            "type": "commandExecution",
            "command": "echo safe",
            "status": "completed",
            "exitCode": 0,
            "aggregatedOutput": output,
        },
    )


value = request("initialize")
assert value["params"]["clientInfo"]["name"] == "sc_ai"
if mode == "bad_initialize":
    print("{", flush=True)
    receive()
    sys.exit(0)
initialize_result = {}
if mode == "version_below":
    initialize_result["userAgent"] = "codex/0.179.9 (test)"
elif mode == "version_equal":
    initialize_result["userAgent"] = "codex/0.180.0 (test)"
elif mode == "version_equal_with_terminal":
    initialize_result["userAgent"] = "codex/0.180.0 (test) terminal/0.1.0"
elif mode == "version_below_with_terminal":
    initialize_result["userAgent"] = "codex/0.179.9 (test) terminal/99.0.0"
elif mode == "version_missing_with_terminal":
    initialize_result["userAgent"] = "codex (test) terminal/99.0.0"
elif mode == "version_above":
    initialize_result["userAgent"] = "codex/99.2.1 (test)"
elif mode == "version_malformed":
    initialize_result["userAgent"] = "codex/not-a-version (test)"
elif not mode == "version_missing":
    initialize_result["userAgent"] = "codex/0.180.0 (test)"
result(value, initialize_result)
assert receive()["method"] == "initialized"
value = request("account/read")
assert value["params"] == {"refreshToken": False}
result(value, {"requiresOpenaiAuth": mode == "unauth", "account": None})
if mode == "unauth":
    receive()
    sys.exit(0)
value = receive()
# Probes close after account/read. open continues with a fresh native thread or resume.
assert value["method"] in ("thread/start", "thread/resume")
assert value["id"] > last
last = value["id"]
if value["method"] == "thread/resume":
    assert value["params"]["threadId"] == thread
if mode in ("policy_ask", "policy_auto"):
    if mode == "policy_auto":
        assert value["params"]["approvalPolicy"] == "never"
        assert value["params"]["sandbox"] == "workspace-write"
    else:
        assert value["params"]["approvalPolicy"] == "on-request"
        assert "sandbox" not in value["params"]
if mode == "bad_open":
    print("{", flush=True)
    receive()
    sys.exit(0)
result(value, {"thread": {"id": thread}})
while True:
    value = request("turn/start")
    assert value["params"]["threadId"] == thread
    text = value["params"]["input"][0]["text"]
    if text == "reject":
        send(
            {"id": value["id"], "error": {"code": -32000, "message": "known rejection"}}
        )
        continue
    if mode == "early":
        notice("turn/started", turn={"id": turn})
        notice("item/agentMessage/delta", turnId=turn, itemId="text", delta="partial")
        item("item/started")
        interrupt = request("turn/interrupt")
        assert interrupt["params"] == {"threadId": thread, "turnId": turn}
        result(interrupt, {})
        result(value, {"turn": {"id": turn}})
        completed("interrupted")
        continue
    result(value, {"turn": {"id": turn}})
    notice("turn/started", turn={"id": turn})
    if mode == "malformed":
        print("{", flush=True)
        receive()
        sys.exit(0)
    if mode == "bad_delta":
        notice("item/agentMessage/delta", turnId=turn, itemId="text", delta=7)
        receive()
        sys.exit(0)
    if mode == "exit_turn":
        sys.exit(0)
    if mode == "env":
        assert os.environ["SOURCE_SECRET"] == "source-private-value"
        assert os.environ["JOB_SECRET"] == "fixture-value"
        assert os.environ["PATH"]
        assert os.getcwd() == sys.argv[2]
    if mode in ("approval", "exit_approval", "exit_decision", "clear", "auto_approval"):
        # Unsupported requests must receive an error and cannot create a card.
        send(
            {
                "id": "unsupported-id",
                "method": "item/tool/requestUserInput",
                "params": {"threadId": thread, "turnId": turn},
            }
        )
        rejected = receive()
        assert rejected["id"] == "unsupported-id"
        assert rejected["error"]["code"] == -32601
        item("item/started")
        send(
            {
                "id": "native-request",
                "method": "item/commandExecution/requestApproval",
                "params": {
                    "threadId": thread,
                    "turnId": turn,
                    "itemId": "native-tool",
                    "command": "echo safe",
                },
            }
        )
        if mode == "exit_approval":
            sys.exit(0)
        if mode == "clear":
            notice("serverRequest/resolved", requestId="native-request")
            # This round trip proves the adapter consumed the withdrawal.
            send({"id": "cleared-barrier", "method": "unsupported", "params": {}})
            barrier = receive()
            assert barrier["id"] == "cleared-barrier" and "error" in barrier
            notice(
                "item/agentMessage/delta", turnId=turn, itemId="text", delta="cleared"
            )
            notice(
                "item/started",
                turnId=turn,
                item={
                    "type": "commandExecution",
                    "id": "barrier-tool",
                    "command": "barrier",
                },
            )
            interrupt = request("turn/interrupt")
            result(interrupt, {})
            completed("interrupted")
            continue
        reply = receive()
        assert reply["id"] == "native-request"
        if mode == "auto_approval":
            assert reply["result"]["decision"] == "accept"
            notice("serverRequest/resolved", requestId="native-request")
            item("item/completed")
            completed()
            continue
        assert reply["result"]["decision"] in ("accept", "decline")
        notice("serverRequest/resolved", requestId="native-request")
        if mode == "exit_decision":
            sys.exit(0)
        # Separate IPC gate makes the missing acknowledgement observable without sleeps.
        control = socket.socket(socket.AF_UNIX)
        control.connect(sys.argv[2])
        control.sendall(b"resolved")
        assert control.recv(1) == b"!"
        control.close()
        item("item/completed")
        completed()
        continue
    if mode == "stop":
        notice("item/agentMessage/delta", turnId=turn, itemId="text", delta="partial")
        item("item/started")  # flushes the bounded text sink
        value = request("turn/interrupt")
        assert value["params"] == {"threadId": thread, "turnId": turn}
        result(value, {})
        completed("interrupted")
        continue
    # Wrong thread/turn and reasoning notifications must never reach the transcript.
    send(
        {
            "method": "item/agentMessage/delta",
            "params": {"threadId": "wrong-thread", "turnId": turn, "delta": "LEAK"},
        }
    )
    notice("item/reasoning/textDelta", turnId=turn, delta="PRIVATE")
    notice("item/agentMessage/delta", turnId=turn, itemId="text", delta=text)
    item("item/started")
    item("item/completed", "é" * 2000 if mode == "bounded" else "safe output")
    if mode == "bounded":
        item("item/started", identifier="second-tool")
        item("item/completed", "second output", "second-tool")
    completed()
