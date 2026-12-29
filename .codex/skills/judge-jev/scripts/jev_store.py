"""jev_store.py: judge-jev's own tables in sc-agent's session database (ADR-SAG-0023), and what is read back from them.

A live command writes one ``judge_jev_results`` row per verdict, one ``judge_jev_result_sessions`` row per request that
verdict used, and one ``judge_jev_runs`` row when it ends. Rows are only added. A run with no ``judge_jev_runs`` row
is incomplete. A dry run and a run on an answers file write nothing.

The request, the answers and the model are on sc-agent's session row, and the command is the ``mode`` of its run row;
they are read from there, never stored again. The repository and the project of a run are on its ``judge_jev_runs`` row:
a session row answered from the cache names the run that first asked.
"""

from __future__ import annotations

import json
import pathlib
import sys
from typing import Any, Callable, Iterable, Mapping, Optional, Sequence

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import decidr_client  # noqa: E402
from decidr_client import ClientError  # noqa: E402
from jev_errors import redact_sensitive  # noqa: E402
from result import ROUTING_KEY, Err, Ok, Result  # noqa: E402

SCHEMA_VERSION = "0.1.0"
CREATE = (
    """CREATE TABLE judge_jev_results (
  run_id TEXT NOT NULL,
  seq INTEGER NOT NULL,
  item_id TEXT NOT NULL,
  anchor_id TEXT,
  candidate_id TEXT,
  repeat INTEGER NOT NULL,
  questions_id TEXT,
  questions_sha256 TEXT NOT NULL,
  attempts INTEGER,
  path_json TEXT,
  threshold REAL,
  verdict TEXT,
  min_confidence REAL,
  leaning TEXT,
  error_json TEXT,
  detail_json TEXT NOT NULL,
  PRIMARY KEY (run_id, seq)
) STRICT""",
    """CREATE TABLE judge_jev_result_sessions (
  run_id TEXT NOT NULL,
  seq INTEGER NOT NULL,
  ordinal INTEGER NOT NULL,
  session_id TEXT NOT NULL,
  role TEXT NOT NULL,
  PRIMARY KEY (run_id, seq, ordinal)
) STRICT""",
    """CREATE TABLE judge_jev_runs (
  run_id TEXT NOT NULL PRIMARY KEY,
  repo TEXT NOT NULL,
  project TEXT NOT NULL,
  status TEXT NOT NULL CHECK (status IN ('complete', 'failed', 'canceled')),
  summary_json TEXT NOT NULL
) STRICT""",
)
COLUMNS = ("item_id", "anchor_id", "candidate_id", "repeat", "questions_id", "questions_sha256", "attempts", "path_json",
           "threshold", "verdict", "min_confidence", "leaning", "error_json", "detail_json")


def open_tables() -> Result[Any, ClientError]:
    """The session database with judge-jev's tables registered."""
    opened = decidr_client.open_store(SCHEMA_VERSION, CREATE)
    return Ok(opened["value"]) if opened["ok"] else Err(opened["error"])


def _value(record: Mapping[str, Any]) -> Result[Any, ClientError]:
    return Ok(record["value"]) if record["ok"] else Err(decidr_client.wheel_error(record["error"]))


def _json(value: Any) -> str:
    return json.dumps(redact_sensitive(decidr_client.json_answers(value)), ensure_ascii=False)


# --------------------------------------------------------------------------- #
# writing
# --------------------------------------------------------------------------- #
def insert_result(database: Any, run_id: str, seq: int, row: Mapping[str, Any],
                  sessions: Sequence[tuple[str, str]]) -> Result[Any, ClientError]:
    """One verdict and its requests, in one transaction. ``row`` names any of ``COLUMNS`` (``path``, ``error`` and
    ``detail`` as plain values); ``sessions`` is [(session id, role)] in the order the requests were asked."""
    values = {"repeat": 1, **row, "detail_json": _json(row.get("detail") or {})}
    for name in ("path", "error"):
        if row.get(name) is not None:
            values[name + "_json"] = _json(row[name])
    names = ("run_id", "seq", *COLUMNS)
    statements = [(f"INSERT INTO judge_jev_results ({', '.join(names)}) VALUES ({', '.join('?' * len(names))})",
                   [run_id, seq, *(values.get(name) for name in COLUMNS)])]
    statements += [("INSERT INTO judge_jev_result_sessions VALUES (?, ?, ?, ?, ?)", [run_id, seq, ordinal, session_id, role])
                   for ordinal, (session_id, role) in enumerate(sessions)]
    return _value(database.execute_batch(statements))


def insert_run(database: Any, run_id: str, identity: Mapping[str, str], status: str, summary: Mapping[str, Any]) -> Result[Any, ClientError]:
    """The end of a run: its ``Run.identity``, ``complete``, ``failed`` or ``canceled``, and the command's own totals or
    error."""
    return _value(database.execute("INSERT INTO judge_jev_runs VALUES (?, ?, ?, ?, ?)",
                                   [run_id, identity["repo"], identity["project"], status, _json(summary)]))


# --------------------------------------------------------------------------- #
# reading
# --------------------------------------------------------------------------- #
def _mismatch(run_id: str, exc: Exception) -> Result[Any, ClientError]:
    return Err(ClientError("INPUT.RUN_MISMATCH", f"the stored rows of run {run_id} do not match its sessions: {type(exc).__name__}: {exc}",
                           action="Rerun the command once, then pass its new run_id."))


def read_run(run_id: str) -> Result[dict, ClientError]:
    """``{command, status, summary, results}`` of a run. ``status`` is None for an incomplete run. Each result is its row,
    decoded, with ``sessions``: [{role, session_id, request, answers (typed), model}] in the order the requests were asked."""
    try:
        return _read_run(run_id)
    except (KeyError, TypeError, ValueError) as exc:
        return _mismatch(run_id, exc)


def _read_run(run_id: str) -> Result[dict, ClientError]:
    opened = open_tables()
    if isinstance(opened, Err):
        return opened

    def query(sql: str) -> Result[list, ClientError]:
        return _value(opened.value.query(sql, [run_id]))

    runs = query("SELECT mode, status, summary_json FROM runs LEFT JOIN judge_jev_runs USING (run_id) WHERE run_id = ?")
    rows = query(f"SELECT seq, {', '.join(COLUMNS)} FROM judge_jev_results WHERE run_id = ? ORDER BY seq")
    used = query("SELECT seq, role, session_id FROM judge_jev_result_sessions WHERE run_id = ? ORDER BY seq, ordinal")
    for got in (runs, rows, used):
        if isinstance(got, Err):
            return got
    if not runs.value:
        return Err(ClientError("INPUT.RUN_MISSING", f"no run {run_id} in the session database",
                               action="Pass the run_id a live judge-jev command printed, under the same SC_AGENT_HOME."))
    asked = decidr_client.sessions_for(session_id for _seq, _role, session_id in used.value)
    if not asked["ok"]:
        return Err(asked["error"])
    sessions: dict = {}
    for seq, role, session_id in used.value:
        session = asked["value"][session_id]
        sessions.setdefault(seq, []).append({"role": role, "session_id": session_id, "request": session["request"],
                                             "answers": session["answers"], "model": session["model_answered"]})
    results = []
    for seq, *values in rows.value:
        row = dict(zip(COLUMNS, values))
        for name in ("path", "error", "detail"):
            text = row.pop(name + "_json")
            row[name] = None if text is None else json.loads(text)
        results.append({**row, "sessions": sessions.get(seq, [])})
    (command, status, summary), = runs.value
    return Ok({"command": command, "status": status, "summary": None if summary is None else json.loads(summary), "results": results})


def complete_run(run_id: str, command: str) -> Result[dict, ClientError]:
    """``read_run`` of a run of ``command`` that ended complete; a failed, canceled or incomplete run is not a verdict."""
    read = read_run(run_id)
    if isinstance(read, Err):
        return read
    if read.value["command"] != command:
        return Err(ClientError("INPUT.RUN_COMMAND", f"run {run_id} is a {read.value['command']} run, not a {command} run",
                               action=f"Pass the run_id of a {command} run."))
    if read.value["status"] != "complete":
        cause = (read.value["summary"] or {}).get("error")
        why = f" ({cause['code']}: {cause['message']})" if cause else ""
        return Err(ClientError("INPUT.RUN_FAILED", f"run {run_id} is {read.value['status'] or 'incomplete'}{why}; a run that did not complete is not a verdict",
                               action="Rerun the command once, then pass its new run_id."))
    return read


# --------------------------------------------------------------------------- #
# what an answer says: used on a live answer and on one read back
# --------------------------------------------------------------------------- #
def answer_choice(ans: Any) -> tuple:
    """Interpret the wheel's typed choice or noul answer for the verdict rules."""
    if hasattr(ans, "noul"):
        p = ans.noul
        return ("yes" if p >= 0.5 else "no", abs(p - 0.5) * 2)
    return ans.choice, ans.confidence


def answer_reason(questions: Mapping[str, Any], answers: Mapping[str, Any], routing: Sequence[str] = ()) -> list:
    """The reason of one request: every question with its id, text, Jev's choice, the chosen option's criterion (which
    carries its fix hint) and confidence; then, for an answer with option probabilities, ``probabilities`` and the strongest
    option Jev did not choose (``runner_up``: its name, probability and criterion; None when no other option has any
    probability). A low confidence is Jev torn between its choice and the runner-up. A routing-only question
    (REQ-JEV-0226) is marked ``routing: true``."""
    out = []
    for qid, question in questions.items():
        choice, confidence = answer_choice(answers[qid])
        criteria = question["criteria"]
        entry = {"id": qid, "text": question["instructions"], "choice": choice, "criterion": criteria.get(choice, ""), "confidence": confidence}
        probabilities = getattr(answers[qid], "probabilities", None)
        if probabilities is not None:
            others = sorted(((p, option) for option, p in probabilities.items() if option != choice), key=lambda pair: (-pair[0], pair[1]))
            entry["probabilities"] = dict(probabilities)
            entry["runner_up"] = ({"choice": others[0][1], "probability": others[0][0], "criterion": criteria.get(others[0][1], "")}
                                  if others and others[0][0] > 0 else None)
        if qid in routing:
            entry[ROUTING_KEY] = True
        out.append(entry)
    return out


def crosscheck_entry(item: str, pair: Mapping[str, Any], answers: Mapping[str, Any]) -> dict:
    """One pair of a crosscheck: ``pair`` names B and the question prefix its two answers have in the packed request."""
    return {"item": item, "partner": pair["partner"], "statement_index": pair["statement_index"], "statement": pair["statement"],
            "overlap_p": answers[pair["question"] + "_restates"].probabilities["yes"],
            "relation": dict(answers[pair["question"] + "_relation"].probabilities)}


# --------------------------------------------------------------------------- #
# a command's own rows
# --------------------------------------------------------------------------- #
def walk_row(result: Mapping[str, Any], record_iri: str, rule_ranks: Sequence[int], attempts: int) -> dict:
    """The row of one judged record: ``result`` (an entry of the ``quality`` output) without what the session rows hold."""
    waves = [{**{k: v for k, v in wave.items() if k not in ("reason", "models")}, "rule_rank": rank,
              "routing": sorted({a["id"] for r in wave["reason"] for a in r.get("answers", [r]) if a.get(ROUTING_KEY)})}
             for wave, rank in zip(result["waves"], rule_ranks)]
    refs = {k: v for k, v in result.items() if k not in ("verdict", "path", "waves")}
    return {"item_id": result["record"]["id"], "questions_id": result["tree"]["id"], "questions_sha256": result["tree"]["sha256"],
            "attempts": attempts, "path": result["path"], "verdict": result["verdict"],
            "detail": {"refs": refs, "record_iri": record_iri, "waves": waves}}


def walk_result(row: Mapping[str, Any]) -> dict:
    """The ``quality`` output entry ``walk_row`` was made from; the reasons are rebuilt from the session rows, their
    questions in the order sc-agent stores them (by id). Raises when the row and its sessions disagree."""
    sessions, waves = iter(row["sessions"]), []
    for stored in row["detail"]["waves"]:
        wave = {k: v for k, v in stored.items() if k not in ("routing", "rule_rank")}
        used = [next(sessions) for _ in wave.get("request_ids") or [wave["request_id"]]]
        reasons = [answer_reason(s["request"]["questions"], s["answers"], stored["routing"]) for s in used]
        if wave.get("per") == "statement":
            wave["reason"] = [{"statement": json.loads(s["request"]["state"]["item"]["text"])["statement"], "answers": reason}
                              for s, reason in zip(used, reasons)]
        else:
            wave["reason"], = reasons
        waves.append({**wave, "models": sorted({s["model"] for s in used if s["model"]})})
    if next(sessions, None) is not None:
        raise ValueError(f"{row['item_id']} has a session of no request")
    return {**row["detail"]["refs"], "verdict": row["verdict"], "path": row["path"], "waves": waves}


def crosscheck_output(summary: Mapping[str, Any], run_id: Optional[str], entries: list, models: Iterable[str]) -> dict:
    """The output of ``crosscheck``, live or read back."""
    named = sorted(models)
    return {"success": True, "error": None, "data": {**summary, "run_id": run_id, "entries": entries,
                                                     "model": named[0] if len(named) == 1 else None, "models": named}}


def _read_back(run_id: str, command: str, output: Callable[[dict], Any]) -> Result[Any, ClientError]:
    """``output(run)`` of a complete run; stored rows that do not fit their sessions are a typed error, never a crash."""
    try:
        read = complete_run(run_id, command)
        if isinstance(read, Err):
            return read
        return Ok(output(read.value))
    except Exception as exc:
        return _mismatch(run_id, exc)


def quality_results(run_id: str) -> Result[tuple[dict, set], ClientError]:
    """``({record id: quality output entry}, the session ids its answers are from)`` of a complete ``quality`` run."""
    return _read_back(run_id, "quality", lambda run: (
        {row["item_id"]: walk_result(row) for row in run["results"]},
        {s["session_id"] for row in run["results"] for s in row["sessions"]}))


def crosscheck_result(run_id: str) -> Result[dict, ClientError]:
    """The output of a complete ``crosscheck`` run."""
    def output(run: dict) -> dict:
        entries, models = [], set()
        for row in run["results"]:
            session, = row["sessions"]
            entries.append(crosscheck_entry(row["item_id"], row["detail"], session["answers"]))
            models |= {session["model"]} if session["model"] else set()
        return crosscheck_output(run["summary"], run_id, entries, models)

    return _read_back(run_id, "crosscheck", output)
