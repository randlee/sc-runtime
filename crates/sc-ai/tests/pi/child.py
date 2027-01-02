import json
import pathlib
import sys

mode, fixture = sys.argv[1:3]
if "--version" in sys.argv:
    print(
        {"below": "pi 0.8.9", "malformed": "not pi", "above": "pi 1.0.0"}.get(
            mode, "pi 0.9.0"
        ),
        flush=True,
    )
    sys.exit(0)

with open(fixture, encoding="utf-8") as file:
    lines = file.read().splitlines()[1:]
frames = [(line, json.loads(line)) for line in lines]


def emit(line):
    print(line, flush=True)


def command():
    line = sys.stdin.readline()
    return json.loads(line) if line else None


first = command()
if first and first["type"] == "get_state":
    emit(next(line for line, frame in frames if frame.get("command") == "get_state"))
    sys.stdin.read()
    sys.exit(0)
session = pathlib.Path(sys.argv[sys.argv.index("--session") + 1])
assert (
    session.parent.resolve() == (pathlib.Path.cwd() / ".sc" / "pi-sessions").resolve()
)
assert sys.argv[sys.argv.index("--approval-mode") + 1] == (
    "yolo" if mode == "large" else "always-ask"
)
(pathlib.Path.cwd() / "observed-session").write_text(str(session), encoding="utf-8")
assert first and first["type"] == "prompt"
for line, frame in frames:
    if frame.get("command") == "get_state":
        continue
    emit(line)
    if frame.get("type") == "ask_request":
        answer = command()
        assert answer is not None
        if mode in ("abort", "ignore"):
            assert answer["type"] == "abort"
            if mode == "ignore":
                sys.stdin.read()
                sys.exit(0)
        else:
            assert answer["type"] == "ask_response"
            assert answer["requestId"] == frame["id"]
            assert answer["answers"][0]["questionId"] == frame["questions"][0]["id"]
            assert answer["answers"][0]["selected"] == [
                "Deny" if mode == "deny" else "Allow"
            ]
sys.stdin.read()
