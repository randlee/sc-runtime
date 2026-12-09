# Storage port: operation inventory (atm-core and sc-agent)

Asked for by the owner in issue randlee/sc-runtime#240 ("a full list and a plan to extend"). Read by whoever writes the record for each wave of `extension-plan.md`. Delete this file when the last wave of that plan has its records.

"The proposed set" in the text below is the set that was proposed to the owner: `read`, `read_all`, `write`, `read_where`, `delete`, `count`, `transaction`. The committed records hold only `read`, `read_all`, `write` and the transaction handle; composite keys are decided and are in REQ-STO-0001 and REQ-STO-0002. A row marked CANNOT only for "composite key" is expressible once composite keys are built and a bounded read is recorded.

Parts 3 and 4 at the end of this file add `atm-query-python`, `atm-storage-sqlserver-proof`, `sc-cron` with `sc-runtime-db-sqlite`, and sc-agent's run-time SQL callers outside `sc-agent-sqlite`. Those two parts were judged with composite keys supported; parts 1 and 2 were judged with one key column. Each part ends with what it did not cover.

Correction to part 1: its option table says the 7-method set covers cron. Part 4 shows it does not cover today's `sc-cron` store: four operations filter on `ended_at IS NULL` or `IS NOT NULL`, and the insert reads an engine-assigned id.

Not verified: two read-only agents built the tables from the code. Four atm-core line references were spot-checked; no verdict was checked. Nothing was built or run.

Author: pyr. Two read-only agents built the tables below from the code; I spot-checked four atm-core line references (all four point at the cited SQL) and none of the verdicts. Nothing was built or run.

## Answer

No. The proposed set (`read`, `read_all`, `write`, `read_where`, `delete`, `count`, `transaction`) expresses 33 of 158 atm-core operations and 6 to 9 of 17 sc-agent operations.

| Source | Commit | Operations | Expressible | CANNOT |
|---|---|---|---|---|
| atm-core (`atm-storage`, `atm-storage-rusqlite`) | 08db61f4 | 158 | 33 | 125 |
| sc-agent (`sc-agent-sqlite` and callers) | 7994c8f8 | 17 | 6, or 9 with three compositions the agent judged acceptable | 8 |

What blocks them (one operation can count under several):

| Missing feature | atm-core | sc-agent | My reading |
|---|---|---|---|
| Composite primary key | 110 (the only blocker for 81) | 2 | The largest gap by far. The port assumes one key column. |
| `!=` | 15 (7 rewritable as `IN`) | 0 | Filter operator. |
| `OR` | 11 | 0 (projection only) | Filter shape. |
| `IS NULL` / `IS NOT NULL` | 10 | 0 (projection only) | Filter operator. |
| SQL functions and expressions | 10 | 3 | Needs SQL. |
| Join | 8 | 2 | Needs SQL. |
| Subquery, `EXISTS`, CTE | 8 | 1 | Needs SQL. |
| Several ORDER BY columns with LIMIT | 7 | 0 | `read_where` has one order column. |
| DELETE by non-key filter | 6 | 0 | No `delete_where`. |
| `LIKE` | 6 | 0 | Filter operator. |
| UPDATE by non-key filter | 5 | 0 | No `update_where`. |
| Engine-assigned id | 5 | 1 | No way to get the id back. |
| PRAGMA | 5 | 2 | Connection setup; the adapter owns it, not the port. |
| Caller-supplied SQL text | 1 | 4 | This is Q5 (raw execute). |
| FTS5 `MATCH` | 2 | 0 | SQLite-only. |
| Other, one or two each | multi-row arithmetic, rowid order, `NOT`, `SUM`, `GROUP BY`, `DISTINCT`, `OFFSET`, `RETURNING`, nested savepoint | `json_group_array`, unbounded read, affected-row count | |

## What this means for the item set (proposals, not decisions)

1. Composite keys. A row key as an ordered list of columns moves 81 atm-core operations from CANNOT to expressible with no other change. Without it atm-core cannot move onto the port at all.
2. A wider filter and write-by-filter: `!=`, `IS NULL`, `IS NOT NULL`, `LIKE`, `OR`, several order columns, `update_where`, `delete_where`, and a returned engine-assigned id. I have no count for how many operations these alone would move, because most of those operations also need a composite key.
3. Operations that need SQL (joins, subqueries, SQL functions, aggregates, FTS): between 10 and 26 atm-core operations name a join, a subquery or a SQL function (the three counts overlap), and sc-agent's reader takes caller SQL by design. The port cannot absorb these without becoming a query language. They need a typed escape on the adapter, which is the same decision as Q5.

Three sizes for Rand to choose from:

| Option | Set | Covers |
|---|---|---|
| A. As proposed | 7 methods, one key column | Cron. Not atm-core, not sc-agent. |
| B. A plus composite keys and the wider filter of point 2 | Still no SQL | Most single-table operations of atm-core. Not its joins, search or sc-agent's reader. |
| C. B plus a SQL escape on each adapter (per-engine SQL, typed parameters and rows) | Port for rows, escape for queries | Everything in both tables except PRAGMAs, which stay inside the adapter. |

Proposed: C, built in the order A-with-composite-keys, then the filter, then the escape. Rand's design target is that atm-core and sc-agent can move onto this crate; only C meets it.

## Not covered by the cross-check

- atm-core: only `atm-storage` and `atm-storage-rusqlite`; `atm-query-python` (has SQL) and `atm-storage-sqlserver-proof` were not read. Full bodies were read for the writer files, the task store, both cron stores and the tool-sender stores; other stores were mapped from extracted SQL. DDL, migrations and tests were skipped.
- sc-agent: SQL supplied at run time through the Python `Database`/`Reader` methods and `SessionLogReader::query` is counted as caller-supplied SQL, not enumerated. Crates other than the SQLite one were pattern-searched, not read. Skill scripts under `.claude/` and similar were not searched.
- Verdicts are the agents' reading of the SQL against the rules I gave them. Judgement calls that move totals are listed at the end of each table.

---

# Cross-check: can the proposed `Storage<T>` API express atm-core storage operations?

## 1. Commit

Repository `/Users/randlee/github/atm-core`, `git rev-parse HEAD` = `08db61f4f4e5057b1f6b77301a9a6766b2224a1d`. The working tree had uncommitted changes, none of them under `crates/atm-storage` or `crates/atm-storage-rusqlite` (see section 4).

## 2. Operations

All source paths are relative to `crates/atm-storage-rusqlite/src/` (so `writer/ops.rs:295` is `crates/atm-storage-rusqlite/src/writer/ops.rs:295`). The line is the first line of the SQL string. A statement shared by several trait methods is one row. `CANNOT` rows list every missing feature; where the only blocker is the composite key, the last column says what the shape would otherwise be.

Rules applied (beyond the ones given): `(? IS NULL OR col = ?)` on a bound parameter is an optional filter built by the caller, not a column `IS NULL` test. Guards on one row chosen by its key (`AND active = 1`, `AND deleted_at IS NULL`) are checked in memory in a `transaction: read + write`. `MAX(col)` under a filter is `read_where` ordered descending with limit 1. A SELECT with a filter and no LIMIT is `read_where` with the maximum limit, and a second ORDER BY column is then sorted in memory; with a LIMIT, a second ORDER BY column is a CANNOT. A filter DELETE that already has a LIMIT is `read_where` + keyed deletes; one without a LIMIT is a CANNOT.

| # | Store / trait method | Operation (SQL shape) | Source file:line | `Storage<T>` method or CANNOT | Why not |
|---|---|---|---|---|---|
| 1 | MessageStore / AsyncMessageStore: every writer op carrying a CronRun origin (admit, delete, read-display, acknowledge) and TaskStore.move_task_with_origin | cron fence: `SELECT generation, active FROM cron_schedule WHERE id = ?` | `writer/message_admission.rs:99` | `read(key)` inside the transaction |  |
| 2 | MessageStore.save_message, save_message_if_absent(+_async), admit_message_with_provenance(+_async), save_messages_atomically, acknowledge (reply + source), AsyncMessageStore.admit_template_message_async, task reassign notice | `INSERT INTO mail_messages (...) ON CONFLICT(team, agent, message_key) DO NOTHING` (rows-affected tells inserted or duplicate) | `writer/stmt_cache.rs:14` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, agent, message_key). Shape is otherwise `transaction: read + insert`. |
| 3 | same methods (only when the row was inserted); also TemplateCatalogStore.admit_decomposed_message and reindex | search projection upsert: `INSERT INTO mail_message_search_documents (...) ON CONFLICT(team, agent, message_key) DO UPDATE SET` 7 columns; key `search_rowid` is assigned by SQLite | `search_schema.rs:415` | CANNOT | Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid); Composite primary key (table has no single unique key column the operation uses). Key column is the rowid alias `search_rowid` (FTS5 content_rowid); the conflict target is a 3-column UNIQUE. |
| 4 | same methods (every admission, inserted or not) | `INSERT INTO mail_message_states (...) ON CONFLICT(team, agent, message_key) DO UPDATE SET` 6 columns + `nudge_pending_at = CASE ... ELSE existing END` (nudge_attempts untouched) | `writer/stmt_cache.rs:28` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write` (partial-column upsert that keeps two existing columns). |
| 5 | same methods (duplicate path: return the stored message) | `SELECT m.*, s.* FROM mail_messages m LEFT JOIN mail_message_states s ON (3-col key) WHERE m.team = ? AND m.agent = ? AND m.message_key = ?` | `writer/ops.rs:910` | CANNOT | Composite primary key (table has no single unique key column the operation uses). One row by key from each table; shape is otherwise two `read`s in one transaction (join not needed). |
| 6 | MessageStore.acknowledge_message_atomically (+_async, +_with_origin_async) | `SELECT ... FROM mail_messages JOIN mail_message_states ON (3-col key) WHERE team = ? AND agent = ? AND message_id = ? AND states.deleted_at IS NULL` | `writer/ops.rs:615` | CANNOT | Composite primary key (table has no single unique key column the operation uses). (team, agent, message_id) is a partial UNIQUE index, so at most one row; shape is otherwise `read_where` + `read`, deleted_at checked in memory. |
| 7 | MessageStore.acknowledge_message_atomically (+ variants) | `SELECT 1 FROM mail_messages WHERE team = ? AND agent = ? AND parent_message_id = ? LIMIT 1` | `writer/ops.rs:665` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where(limit 1)` or `count`. |
| 8 | MessageStore.delete_message, delete_message_with_origin | `DELETE FROM mail_message_search_documents WHERE message_key = ?` | `search_schema.rs:453` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all); Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid). Filter column is not the key (key is `search_rowid`) and not UNIQUE on its own. |
| 9 | MessageStore.delete_message, delete_message_with_origin | `DELETE FROM mail_message_states WHERE message_key = ?` | `writer/ops.rs:295` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all); Composite primary key (table has no single unique key column the operation uses). Deletes by one column of a 3-column key. |
| 10 | MessageStore.delete_message, delete_message_with_origin | `DELETE FROM mail_messages WHERE message_key = ?` | `writer/ops.rs:301` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all); Composite primary key (table has no single unique key column the operation uses). Deletes by one column of a 3-column key. |
| 11 | AsyncMessageStore.apply_read_display_state_async, _with_origin_async | per message: `UPDATE mail_message_states SET read = 1, updated_at = ?, nudge_pending_at = CASE ... END WHERE team = ? AND agent = ? AND message_key = ? AND deleted_at IS NULL` (must change exactly 1 row) | `writer/stmt_cache.rs:55` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`, guard checked in memory. |
| 12 | AsyncMessageStore.apply_read_display_state_async, _with_origin_async | `INSERT INTO mail_seen_watermarks (team, agent, watermark) ... ON CONFLICT(team, agent) DO UPDATE SET watermark = MAX(old, new)` | `writer/read_display_state.rs:48` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, agent). Shape is otherwise `transaction: read + write`. |
| 13 | MessageStore.load_message | `SELECT team, agent, envelope_json FROM mail_messages WHERE message_key = ?` | `message_store.rs:150` | CANNOT | Composite primary key (table has no single unique key column the operation uses). message_key is indexed but not UNIQUE. Shape is otherwise `read_where`. |
| 14 | MessageStore.load_message, list_messages (per row) | `SELECT read, pending_ack_at, acknowledged_at, expires_at FROM mail_message_states WHERE team = ? AND agent = ? AND message_key = ?` | `message_store.rs:57` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 15 | MessageStore.list_messages | `SELECT ... FROM mail_messages LEFT JOIN mail_message_states ... WHERE team = ? AND agent = ? AND (? IS NULL OR from_agent = ?) AND (? IS NULL OR json_extract(envelope_json, $.taskId) = ?) AND s.deleted_at IS NULL AND (s.expires_at IS NULL OR s.expires_at > strftime(now)) ORDER BY message_at DESC, message_key DESC LIMIT ?` | `message_store.rs:211` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Join; `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned). Filter spans the joined state table. |
| 16 | MessageStore.mailbox_bucket_counts | CTE visible/terminal/displayable over `mail_messages LEFT JOIN mail_message_states`, `NOT EXISTS (successor)`, then three `COALESCE(SUM(CASE ...), 0)` | `message_store.rs:284` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Join; Subquery / `EXISTS` / CTE; Aggregate other than count (`SUM`); `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `NOT`; `!=` / `<>`; SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr) |
| 17 | AsyncMailboxReader.list_messages, list_messages_for_tool | same shape as MessageStore.list_messages (join, state filters, json_extract, 2-column order, LIMIT), run in a read snapshot transaction | `mailbox_reader.rs:375` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Join; `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned) |
| 18 | AsyncMailboxReader.list_matching_messages | `SELECT ... FROM mail_messages m LEFT JOIN mail_message_states ms ... LEFT JOIN message_templates t ... WHERE 1 = 1 {dynamic filters} ORDER BY m.message_at DESC, m.message_key DESC LIMIT ?`; dynamic filters from sql_filters.rs: IS NULL/IS NOT NULL, `!= 0`, OR, NOT EXISTS successor subquery, EXISTS json_each, instr(lower()), LIKE on json_extract, `message_at >= / <=` | `mailbox_reader.rs:184` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Join; `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `!=` / `<>`; Subquery / `EXISTS` / CTE; SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `LIKE`; more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned). Filter builder: sql_filters.rs:75-136, 210, 296-370. |
| 19 | AsyncMailboxReader.count_messages | `SELECT CAST({group expr} AS TEXT), COUNT(*) FROM mail_messages m LEFT JOIN mail_message_states ms ... [JOIN json_each(tags)] LEFT JOIN message_templates t WHERE 1 = 1 {dynamic filters} GROUP BY {group expr}` | `mailbox_reader.rs:647` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Join; `GROUP BY`; SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `!=` / `<>`; Subquery / `EXISTS` / CTE; `LIKE`. Group expression may be a CASE (mailbox_reader.rs:643) or a json_each tag join (mailbox_reader.rs:676, 678). |
| 20 | AsyncMailboxReader.load_message | `SELECT team, agent, envelope_json FROM mail_messages WHERE message_key = ?` | `mailbox_reader.rs:493` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 21 | AsyncMailboxReader.load_message | `SELECT read, pending_ack_at, acknowledged_at, expires_at FROM mail_message_states WHERE team = ? AND agent = ? AND message_key = ?` | `mailbox_reader.rs:598` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 22 | AsyncMailboxReader.mailbox_member_exists | `SELECT EXISTS(SELECT 1 FROM team_roster WHERE team_name = ? AND agent_name = ?)` | `mailbox_reader.rs:552` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team_name, agent_name). Shape is otherwise `read`. |
| 23 | AsyncMailboxReader.load_seen_watermark | `SELECT watermark FROM mail_seen_watermarks WHERE team = ? AND agent = ?` | `mailbox_reader.rs:567` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 24 | (writer lane, all MessageStore / TaskStore.move_task / template / diagnostics writes) | one `BEGIN IMMEDIATE` per batch of queued ops, one SAVEPOINT per op (or one per run of message admissions); a failed op is rolled back alone and the rest of the batch commits | `writer/batch.rs:254` | CANNOT | nested SAVEPOINT (roll back one operation, keep the rest of the transaction). Savepoints at writer/batch.rs:360 and :447. One `transaction` per op gives the same data result but loses the shared commit. |
| 25 | TaskStore.load_task; AsyncTaskLedgerReader.load_task; writer task ops (assignment, start, close, move, report check) | `SELECT {task columns} FROM tasks WHERE team = ? AND task_id = ?` | `task_sql.rs:67` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, task_id). Shape is otherwise `read`. |
| 26 | MessageStore admission with taskId (assign / reassign) | `UPDATE tasks SET position = position + ? WHERE team = ? AND assignee = ? AND state <> complete` (release old queue) | `writer/task_ops.rs:421` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `UPDATE ... WHERE` non-key (several rows chosen by a filter); Arithmetic in SQL over several rows (`position = position + ?`); `!=` / `<>` |
| 27 | MessageStore admission with taskId (reassign / reopen) | `UPDATE tasks SET` 12 columns `WHERE team = ? AND task_id = ?` | `writer/task_ops.rs:452` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 28 | MessageStore admission with taskId (new assignment) | `INSERT INTO tasks (...) VALUES (...)` | `writer/task_ops.rs:472` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 29 | MessageStore admission with taskId; task start; task close; TaskStore.move_task | `SELECT task_id FROM tasks WHERE team = ? AND assignee = ? AND state <> complete ORDER BY position, task_id` | `writer/task_ops.rs:701` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>`. `<>` could be written as `state IN (assigned, active)` (closed CHECK domain); no LIMIT, so the second order column can be sorted in memory. |
| 30 | MessageStore admission with taskId (placement = head) | `SELECT state FROM tasks WHERE team = ? AND assignee = ? AND task_id <> ? AND state <> complete ORDER BY position, task_id` | `writer/task_ops.rs:736` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>` |
| 31 | writer renumber_queue (assign, start, close, move) | `SELECT COALESCE(MAX(position), 0) FROM tasks WHERE team = ? AND assignee = ? AND state <> complete` | `writer/task_ops.rs:787` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>`. MAX is `read_where` ordered descending, limit 1. |
| 32 | writer renumber_queue | `UPDATE tasks SET position = position + ? WHERE team = ? AND assignee = ? AND state <> complete` | `writer/task_ops.rs:799` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `UPDATE ... WHERE` non-key (several rows chosen by a filter); Arithmetic in SQL over several rows (`position = position + ?`); `!=` / `<>`. Needed so the partial UNIQUE (team, assignee, position) index is not violated mid-renumber. |
| 33 | writer renumber_queue | `SELECT COUNT(*), COALESCE(MAX(position), 0) FROM tasks WHERE ... state <> complete HAVING COUNT(*) <> MAX(position)` | `writer/task_ops.rs:806` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>`. Otherwise `count` + `read_where` top 1, compared in memory. |
| 34 | writer write_queue_positions (per task) | `UPDATE tasks SET position = ? WHERE team = ? AND task_id = ?` | `writer/task_ops.rs:833` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 35 | task close (acknowledge the assignment message) | `SELECT message_key FROM mail_messages WHERE team = ? AND agent = ? AND message_id = ?` | `writer/task_ops.rs:850` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 36 | writer append_task_event (every task transition and rejection) | `SELECT COALESCE(MAX(seq), 0) + 1 FROM task_events WHERE team = ? AND task_id = ?` | `writer/task_ops.rs:930` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, task_id, seq). MAX is `read_where` ordered descending, limit 1. |
| 37 | writer append_task_event | `INSERT INTO task_events (14 columns) VALUES (...)` | `writer/task_ops.rs:937` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 38 | MessageStore admission with taskId (same assignee refresh) | `UPDATE tasks SET assignment_message_id = ?, description = ?, updated_at = ? WHERE team = ? AND task_id = ?` | `writer/task_assignment_refresh.rs:22` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 39 | MessageStore admission with taskOp = start | `UPDATE tasks SET state = ?, lead_notified_count = 0, updated_at = ? WHERE team = ? AND task_id = ?` | `writer/task_start.rs:50` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 40 | MessageStore admission with taskOp = start | `SELECT COUNT(*) FROM tasks WHERE team = ? AND assignee = ? AND state = active AND task_id <> ?` | `writer/task_start.rs:121` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>` |
| 41 | MessageStore admission with taskOp = start | `SELECT metadata_json FROM team_roster WHERE team_name = ? AND agent_name = ?` | `writer/task_start.rs:160` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 42 | MessageStore admission with taskOp = close | `UPDATE tasks SET state = ?, close_outcome = ?, position = NULL, updated_at = ? WHERE team = ? AND task_id = ?` | `writer/task_close.rs:141` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 43 | MessageStore admission with taskOp = close (rejected or already closed report) | `UPDATE mail_messages SET envelope_json = ? WHERE team = ? AND agent = ? AND message_key = ?` | `writer/task_report.rs:22` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 44 | TaskStore.open_tasks | `SELECT {task columns} FROM tasks WHERE team = ? AND assignee = ? AND state <> complete ORDER BY position, assigned_at, task_id` | `task_sql.rs:80` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>`. `<>` could be `IN (assigned, active)`; no LIMIT. |
| 45 | AsyncTaskLedgerReader.open_tasks_for_team | `SELECT {task columns} FROM tasks WHERE team = ? AND state <> complete ORDER BY assignee, position, assigned_at, task_id` | `task_sql.rs:95` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `!=` / `<>`. Same remark. |
| 46 | AsyncTaskLedgerReader.refusal_run | `SELECT event, at FROM task_events WHERE team = ? AND assignee = ? AND event IN (6 literals) ORDER BY rowid DESC` | `task_sql.rs:108` | CANNOT | Composite primary key (table has no single unique key column the operation uses); ORDER BY implicit rowid (insertion order; table has no declared key) |
| 47 | TaskStore.list_tasks; AsyncTaskLedgerReader.list_tasks | `SELECT {task columns} FROM tasks WHERE team = ? AND (? IS NULL OR assignee = ?) ORDER BY assigned_at DESC, task_id DESC` | `task_sql.rs:21` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Optional filter is a bound-parameter test, not a column test. Shape is otherwise `read_where` (no LIMIT in the SQL). |
| 48 | TaskStore.list_task_history; AsyncTaskLedgerReader.list_task_history | same as list_tasks plus `LIMIT ?` | `task_sql.rs:29` | CANNOT | Composite primary key (table has no single unique key column the operation uses); more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned) |
| 49 | TaskStore.list_task_events; AsyncTaskLedgerReader.list_task_events | `SELECT {event columns} FROM task_events WHERE team = ? AND task_id = ? AND (? IS NULL OR assignee = ?) ORDER BY seq ASC` | `task_sql.rs:56` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 50 | AsyncTaskLedgerReader.list_task_events_for_tasks | `SELECT {event columns} FROM task_events WHERE team = ? AND task_id IN (?, ...) ORDER BY task_id ASC, seq ASC` | `task_sql.rs:42` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where` with IN (no LIMIT). |
| 51 | AsyncTaskLedgerReader.list_prompt_handoffs | `SELECT {8 columns} FROM prompt_handoffs WHERE team = ? AND task_id = ? ORDER BY at ASC, rowid ASC` | `task_ledger_reader.rs:282` | CANNOT | Composite primary key (table has no single unique key column the operation uses); ORDER BY implicit rowid (insertion order; table has no declared key). prompt_handoffs has no PRIMARY KEY, only UNIQUE (team, agent, message_key, kind, attempt). |
| 52 | TaskStore.record_prompt_handoff | `INSERT OR IGNORE INTO prompt_handoffs (8 columns) VALUES (...)` | `task_store.rs:376` | CANNOT | Composite primary key (table has no single unique key column the operation uses). No key column at all (5-column UNIQUE). Shape is otherwise `transaction: read + insert`. |
| 53 | TaskStore.record_prompt_handoff (duplicate path) | `SELECT {8 columns} FROM prompt_handoffs WHERE team = ? AND agent = ? AND message_key = ? AND kind = ? AND attempt = ?` | `task_store.rs:399` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where` with five `=`. |
| 54 | TaskStore.record_reminder | `UPDATE tasks SET reminder_count = reminder_count + 1, last_reminded_at = ?, updated_at = ? WHERE team = ? AND task_id = ? AND assignee = ?` | `task_store.rs:490` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write` (increment of one row). |
| 55 | TaskStore.reset_reminders | `UPDATE tasks SET reminder_count = 0, last_reminded_at = NULL, updated_at = ? WHERE team = ? AND task_id = ? AND assignee = ?` | `task_store.rs:530` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 56 | TaskStore.record_lead_notified | `UPDATE tasks SET lead_notified_count = lead_notified_count + 1, updated_at = ? WHERE team = ? AND task_id = ? AND assignee = ?` | `task_store.rs:572` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 57 | TaskStore.record_reminder, reset_reminders, record_lead_notified | `SELECT COALESCE(MAX(seq), 0) + 1 FROM task_events WHERE team = ? AND task_id = ?` | `task_store.rs:265` | CANNOT | Composite primary key (table has no single unique key column the operation uses). MAX is `read_where` ordered descending, limit 1. |
| 58 | TaskStore.record_reminder, reset_reminders, record_lead_notified | `INSERT INTO task_events (13 columns) VALUES (...)` | `task_store.rs:276` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 59 | TaskStore.list_escalation_recipients (and the default method effective_escalation_recipients) | `SELECT address FROM escalation_recipients WHERE scope_key = ? ORDER BY address ASC` | `task_store.rs:589` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (scope_key, address). Shape is otherwise `read_where`. |
| 60 | TaskStore.add_escalation_recipient | `SELECT EXISTS(SELECT 1 FROM escalation_recipients WHERE scope_key = ? AND address = ?)` | `task_store.rs:633` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 61 | TaskStore.add_escalation_recipient | `SELECT COUNT(*) FROM escalation_recipients WHERE scope_key = ?` | `task_store.rs:644` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `count`. |
| 62 | TaskStore.add_escalation_recipient | `INSERT OR IGNORE INTO escalation_recipients (scope_key, address, added_at) VALUES (...)` | `task_store.rs:656` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert` (existence was checked in the same transaction). |
| 63 | TaskStore.remove_escalation_recipient | `DELETE FROM escalation_recipients WHERE scope_key = ? AND address = ?` (returns whether a row was removed) | `task_store.rs:675` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `delete`. |
| 64 | RosterStore.load_roster (also RosterRuntimeMirror.reload_from_durable through it) | `SELECT 7 columns FROM team_roster WHERE team_name = ? ORDER BY agent_name ASC LIMIT ?` | `roster_store.rs:43` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team_name, agent_name). Shape is otherwise exactly `read_where`. |
| 65 | RosterStore.save_roster (uniqueness check inside the transaction); RosterStore.unique_names | `SELECT team_name, agent_name, COALESCE(NULLIF(TRIM(json_extract(metadata_json, $.alias)), ), agent_name) FROM team_roster ORDER BY team_name, agent_name` (whole table) | `roster_store.rs:215` | CANNOT | Composite primary key (table has no single unique key column the operation uses). The SQL reads the whole table, so `read_all` + computing the alias in memory would be the same. |
| 66 | RosterStore.save_roster | `DELETE FROM team_roster WHERE team_name = ?` | `roster_store.rs:124` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all) |
| 67 | RosterStore.save_roster (per member) | `INSERT INTO team_roster (10 columns) VALUES (...)` | `roster_store.rs:139` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 68 | RosterStore.list_teams (also reload_from_durable) | `SELECT DISTINCT team_name FROM team_roster ORDER BY team_name ASC` (whole table) | `roster_store.rs:173` | CANNOT | Composite primary key (table has no single unique key column the operation uses). No WHERE, so `read_all` + dedupe in memory would be the same. |
| 69 | NudgeTemplateOverrideStore.list_stale_template_override_kinds | `SELECT template_kind, updated_at FROM team_nudge_template_overrides WHERE team_name = ? ORDER BY template_kind` | `nudge_template_override_store.rs:34` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team_name, template_kind). Shape is otherwise `read_where`. |
| 70 | NudgeTemplateOverrideStore.load_template_override | `SELECT mode, template_body, updated_at FROM team_nudge_template_overrides WHERE team_name = ? AND template_kind = ?` | `nudge_template_override_store.rs:78` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 71 | NudgeTemplateOverrideStore.list_template_overrides | `SELECT 4 columns FROM team_nudge_template_overrides WHERE team_name = ? ORDER BY template_kind` | `nudge_template_override_store.rs:116` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 72 | NudgeTemplateOverrideStore.save_template_override | `INSERT ... ON CONFLICT(team_name, template_kind) DO UPDATE SET` all non-key columns (mode = override) | `nudge_template_override_store.rs:164` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `write`. |
| 73 | NudgeTemplateOverrideStore.disable_template_override | same upsert with mode = disabled, body empty | `nudge_template_override_store.rs:198` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `write`. |
| 74 | NudgeTemplateOverrideStore.clear_template_override | `DELETE FROM team_nudge_template_overrides WHERE team_name = ? AND template_kind = ?` (returns whether removed) | `nudge_template_override_store.rs:224` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `delete`. |
| 75 | PendingNudgeStore.mark_pending | `UPDATE mail_message_states SET nudge_pending_at = ?, nudge_attempts = 0, updated_at = ? WHERE team = ? AND agent = ? AND message_key = ? AND read = 0 AND deleted_at IS NULL` | `pending_nudge_store.rs:43` | CANNOT | Composite primary key (table has no single unique key column the operation uses). One row by key with guards; shape is otherwise `transaction: read + write`. |
| 76 | PendingNudgeStore.claim_next_pending | `UPDATE mail_message_states SET nudge_pending_at = ?, updated_at = ? WHERE rowid = (SELECT rowid ... WHERE team = ? AND agent = ? AND nudge_pending_at IS NOT NULL AND nudge_pending_at <= ? AND (read = 0 OR (pending_ack_at IS NOT NULL AND acknowledged_at IS NULL)) AND deleted_at IS NULL AND nudge_attempts < ? ORDER BY message_key LIMIT 1) RETURNING message_key, nudge_attempts` | `pending_nudge_store.rs:71` | CANNOT | Composite primary key (table has no single unique key column the operation uses); Subquery / `EXISTS` / CTE; `RETURNING`; `OR`; `IS NULL` / `IS NOT NULL` test in a row-selecting filter. The pick-one filter needs OR and IS NULL; RETURNING could be replaced by the read of a read + write. |
| 77 | PendingNudgeStore.requeue_pending | `UPDATE mail_message_states SET nudge_pending_at = CASE ..., nudge_attempts = CASE ..., updated_at = ? WHERE (3-col key) AND nudge_pending_at IS NOT NULL AND nudge_attempts = ? AND {open item}` | `pending_nudge_store.rs:109` | CANNOT | Composite primary key (table has no single unique key column the operation uses). One row by key with guards; shape is otherwise `transaction: read + write`. |
| 78 | PendingNudgeStore.release_pending | `UPDATE mail_message_states SET nudge_pending_at = ?, updated_at = ? WHERE (3-col key) AND guards` | `pending_nudge_store.rs:136` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Same. |
| 79 | PendingNudgeStore.rearm_pending_after_handoff | `UPDATE mail_message_states SET nudge_pending_at = ?, updated_at = ? WHERE (3-col key) AND {open item}` | `pending_nudge_store.rs:166` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Same. |
| 80 | PendingNudgeStore.complete_pending_before_terminal_handoff | `UPDATE mail_message_states SET nudge_pending_at = NULL, updated_at = ? WHERE (3-col key) AND guards` | `pending_nudge_store.rs:202` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Same. |
| 81 | PendingNudgeStore.restore_pending_after_failed_terminal_handoff | `UPDATE mail_message_states SET nudge_pending_at = ?, updated_at = ? WHERE (3-col key) AND nudge_pending_at IS NULL AND guards` | `pending_nudge_store.rs:235` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Same. |
| 82 | PendingNudgeStore.list_pending_members | `SELECT DISTINCT team, agent FROM mail_message_states WHERE nudge_pending_at IS NOT NULL AND (read = 0 OR (pending_ack_at IS NOT NULL AND acknowledged_at IS NULL)) AND deleted_at IS NULL` | `pending_nudge_store.rs:262` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `DISTINCT` under a filter; `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`. Served by a partial index on nudge_pending_at IS NOT NULL; a full read would not be the same cost. |
| 83 | PeerConfigStore.list_interfaces | `SELECT bind_addr, advertise_host, enabled FROM peer_https_interfaces ORDER BY bind_addr` (whole table) | `peer_config_store.rs:28` | `read_all` (sort by key in memory) |  |
| 84 | PeerConfigStore.save_interface | `INSERT ... ON CONFLICT(bind_addr) DO UPDATE SET` all non-key columns | `peer_config_store.rs:58` | `write` |  |
| 85 | PeerConfigStore.remove_interface | `DELETE FROM peer_https_interfaces WHERE bind_addr = ?` (returns whether removed) | `peer_config_store.rs:78` | `delete` (`transaction: read + delete` if delete does not report whether the row existed) |  |
| 86 | PeerConfigStore.local_certificate | `SELECT fingerprint, private_key_ref FROM peer_local_certificate WHERE singleton = 1` | `peer_config_store.rs:91` | `read(1)` |  |
| 87 | PeerConfigStore.save_local_certificate | `INSERT ... VALUES (1, ?, ?) ON CONFLICT(singleton) DO UPDATE SET` both columns | `peer_config_store.rs:118` | `write` |  |
| 88 | PeerConfigStore.list_trusted_peers | `SELECT host, fingerprint, enabled, https_port FROM peer_trusted_peers ORDER BY host` (whole table) | `peer_config_store.rs:135` | `read_all` (sort by key in memory) |  |
| 89 | PeerConfigStore.trusted_peer | `SELECT fingerprint, enabled, https_port FROM peer_trusted_peers WHERE host = ?` | `peer_config_store.rs:171` | `read` |  |
| 90 | PeerConfigStore.save_trusted_peer | `INSERT ... ON CONFLICT(host) DO UPDATE SET` all non-key columns | `peer_config_store.rs:196` | `write` |  |
| 91 | PeerConfigStore.remove_trusted_peer | `DELETE FROM peer_trusted_peers WHERE host = ?` (returns whether removed) | `peer_config_store.rs:217` | `delete` (`transaction: read + delete` if delete does not report whether the row existed) |  |
| 92 | GraftReceiverEndpointStore.register | `INSERT INTO graft_receiver_endpoints (8 columns) ... ON CONFLICT(team, agent) DO UPDATE SET` all non-key columns | `graft_receiver_endpoint_store.rs:100` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, agent). Shape is otherwise `write`. |
| 93 | GraftReceiverEndpointStore.refresh | `UPDATE graft_receiver_endpoints SET last_seen_at = ?, unreachable_at = NULL WHERE team = ? AND agent = ? AND owner_generation = ?` | `graft_receiver_endpoint_store.rs:141` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 94 | GraftReceiverEndpointStore.refresh (when nothing changed) | `SELECT EXISTS(SELECT 1 FROM graft_receiver_endpoints WHERE team = ? AND agent = ?)` | `graft_receiver_endpoint_store.rs:166` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 95 | GraftReceiverEndpointStore.unregister | `SELECT owner_generation FROM graft_receiver_endpoints WHERE team = ? AND agent = ?` | `graft_receiver_endpoint_store.rs:192` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 96 | GraftReceiverEndpointStore.unregister | `DELETE FROM graft_receiver_endpoints WHERE team = ? AND agent = ? AND owner_generation = ?` | `graft_receiver_endpoint_store.rs:209` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + delete`. |
| 97 | GraftReceiverEndpointStore.lookup | `SELECT 6 columns FROM graft_receiver_endpoints WHERE team = ? AND agent = ?` | `graft_receiver_endpoint_store.rs:240` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 98 | GraftReceiverEndpointStore.lookup_with_deadline; AsyncGraftReceiverEndpointStore.lookup_with_deadline_async | same SELECT, in the `lookup_lease!` macro (used at lines 299 and 352) | `graft_receiver_endpoint_store.rs:42` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 99 | GraftReceiverEndpointStore.mark_unreachable | `UPDATE graft_receiver_endpoints SET unreachable_at = COALESCE(unreachable_at, ?) WHERE team = ? AND agent = ? AND owner_generation = ?` | `graft_receiver_endpoint_store.rs:316` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `transaction: read + write`. |
| 100 | HookRegistrationStore.register | `INSERT INTO hook_registration (11 columns) ... ON CONFLICT(team, phase, hook) DO UPDATE SET ..., registered_at = CASE WHEN existing.active = 1 THEN existing.registered_at ELSE new END` | `hook_registration_store.rs:124` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (team, phase, hook). Shape is otherwise `transaction: read + write`. |
| 101 | HookRegistrationStore.register (read back) | `SELECT {columns} FROM hook_registration WHERE team = ? AND phase = ? AND hook = ?` | `hook_registration_store.rs:156` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read`. |
| 102 | HookRegistrationStore.disable | `SELECT {columns} FROM hook_registration WHERE team = ? AND phase = ? AND active = 1 AND (? IS NULL OR hook = ?) ORDER BY registered_at, hook` | `hook_registration_store.rs:189` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where` (no LIMIT). |
| 103 | HookRegistrationStore.disable | `UPDATE hook_registration SET active = 0, disabled_at = ? WHERE team = ? AND phase = ? AND active = 1 AND (? IS NULL OR hook = ?)` | `hook_registration_store.rs:198` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `UPDATE ... WHERE` non-key (several rows chosen by a filter). The same rows were just read in this transaction; N keyed writes would give the same result. |
| 104 | HookRegistrationStore.active | `SELECT {columns} FROM hook_registration WHERE team = ? AND hook = ? AND active = 1 ORDER BY registered_at, phase` | `hook_registration_store.rs:223` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 105 | HookRegistrationStore.list | `SELECT {columns} FROM hook_registration WHERE team = ? AND (? IS NULL OR phase = ?) ORDER BY active DESC, registered_at, phase` | `hook_registration_store.rs:247` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 106 | HookRegistrationStore.active_all | `SELECT {columns} FROM hook_registration WHERE active = 1 ORDER BY team, hook, registered_at, phase` | `hook_registration_store.rs:263` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 107 | CronScheduleStore.start | `SELECT id, active FROM cron_schedule WHERE team = ? AND phase = ? AND name = ?` | `cron_schedule_store.rs:320` | `read_where` (three `=`, limit 1) inside the transaction | (expressible) Key is `id`; (team, phase, name) is UNIQUE. |
| 108 | CronScheduleStore.start (new schedule) | `INSERT INTO cron_schedule (generation, ..., active) VALUES (1, ..., 1)` then `last_insert_rowid()` (cron_schedule_store.rs:280) | `cron_schedule_store.rs:273` | CANNOT | Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid). `id INTEGER PRIMARY KEY AUTOINCREMENT`; the id is the fence used by every cron run. |
| 109 | CronScheduleStore.start (restart an ended schedule) | `UPDATE cron_schedule SET generation = generation + 1, {all schedule columns}, active = 1, last_run_at = NULL, last_outcome = NULL, ended_at = NULL WHERE id = ?` | `cron_schedule_store.rs:298` | `transaction: read + write` |  |
| 110 | CronScheduleStore.start (read back) | `SELECT {columns} FROM cron_schedule WHERE id = ?` | `cron_schedule_store.rs:344` | `read` |  |
| 111 | CronScheduleStore.end | `SELECT {columns} FROM cron_schedule WHERE team = ? AND phase = ? AND active = 1 AND (? IS NULL OR name = ?) ORDER BY created_at, name` | `cron_schedule_store.rs:371` | `read_where` (no LIMIT in the SQL: pass the maximum, sort the second column in memory) |  |
| 112 | CronScheduleStore.end | `UPDATE cron_schedule SET active = 0, ended_at = ? WHERE team = ? AND phase = ? AND active = 1 AND (? IS NULL OR name = ?)` | `cron_schedule_store.rs:380` | CANNOT | `UPDATE ... WHERE` non-key (several rows chosen by a filter). The same rows were just read in this transaction; N keyed writes would give the same result. |
| 113 | CronScheduleStore.list, active_all | `SELECT {columns} FROM cron_schedule WHERE (? IS NULL OR team = ?) AND (? IS NULL OR phase = ?) AND (? = 0 OR active = 1) ORDER BY active DESC, created_at, phase, name` | `cron_schedule_store.rs:194` | `read_where` / `read_all` (optional filters are bound-parameter tests; no LIMIT, four-column order sorted in memory) |  |
| 114 | CronScheduleStore.record_run | `UPDATE cron_schedule SET last_run_at = ?, last_outcome = ? WHERE id = ? AND generation = ? AND active = 1` (returns whether changed) | `cron_schedule_store.rs:430` | `transaction: read + write` |  |
| 115 | CronScheduleStore.record_stop | `UPDATE cron_schedule SET active = 0, ended_at = ?, last_outcome = ? WHERE id = ? AND generation = ? AND active = 1` | `cron_schedule_store.rs:454` | `transaction: read + write` |  |
| 116 | CronTransitionStore.commit | `SELECT team, name, created_by FROM cron_schedule WHERE id = ? AND generation = ? AND active = 1` | `cron_transition_store.rs:279` | `read` inside the transaction (generation and active checked in memory) |  |
| 117 | CronTransitionStore.commit (failure transitions) | `SELECT failure_kind, failure_code, failure_detail FROM cron_transition_event WHERE schedule_id = ? AND generation = ? ORDER BY transition_seq DESC LIMIT 1` | `cron_transition_store.rs:283` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (schedule_id, generation, transition_seq). Shape is otherwise exactly `read_where`. |
| 118 | CronTransitionStore.commit | `SELECT COALESCE(MAX(transition_seq), 0) + 1 FROM cron_transition_event WHERE schedule_id = ? AND generation = ?` | `cron_transition_store.rs:285` | CANNOT | Composite primary key (table has no single unique key column the operation uses). MAX is `read_where` ordered descending, limit 1. |
| 119 | CronTransitionStore.commit | `INSERT INTO cron_transition_event (8 columns) VALUES (...)` | `cron_transition_store.rs:286` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 120 | CronTransitionStore.commit | `UPDATE cron_schedule SET last_run_at = ?, last_outcome = ?, ended_at = CASE ..., active = CASE ... WHERE id = ? AND generation = ? AND active = 1` | `cron_transition_store.rs:287` | `transaction: read + write` |  |
| 121 | CronTransitionStore.commit (per intent) | `INSERT INTO cron_delivery_intent (schedule_id, generation, transition_seq, output_index, kind, payload) VALUES (...)` | `cron_transition_store.rs:267` | CANNOT | Composite primary key (table has no single unique key column the operation uses). 4-column key whose last column (output_index) is NULL for lifecycle intents. |
| 122 | CronTransitionStore.pending | `SELECT 8 columns FROM cron_delivery_intent WHERE state IN (pending, unknown) ORDER BY schedule_id, generation, transition_seq, COALESCE(output_index, -1) LIMIT ?` | `cron_transition_store.rs:301` | CANNOT | Composite primary key (table has no single unique key column the operation uses); more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned); SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr) |
| 123 | CronTransitionStore.mark_delivered | `UPDATE cron_delivery_intent SET state = ?, receipt = ?, retry_cause = ? WHERE schedule_id = ? AND generation = ? AND transition_seq = ? AND ((output_index IS NULL AND ? IS NULL) OR output_index = ?) AND state = pending` | `cron_transition_store.rs:315` | CANNOT | Composite primary key (table has no single unique key column the operation uses). One row by a key with a nullable component; shape is otherwise `transaction: read + write`. |
| 124 | ToolSenderRegistry.apply_signed, admit_signed_message | `SELECT operation_digest, result_digest FROM tool_sender_nonce_ledger WHERE nonce = ?` | `tool_sender_registry.rs:577` | `read` inside the transaction |  |
| 125 | ToolSenderRegistry.apply_signed, admit_signed_message | `SELECT result_json FROM {tool_sender_install_receipt or tool_sender_runtime_binding} WHERE nonce = ?` | `tool_sender_registry.rs:590` | `read` inside the transaction (two row types) |  |
| 126 | ToolSenderRegistry.apply_signed, admit_signed_message | `SELECT 8 columns FROM tool_sender_registry WHERE sender = ?` | `tool_sender_registry.rs:534` | `read` inside the transaction |  |
| 127 | ToolSenderRegistry.apply_signed (register) | `INSERT INTO tool_sender_registry (...) ON CONFLICT(sender) DO UPDATE SET ... WHERE existing.installer_id = new.installer_id AND existing.active = 0` | `tool_sender_registry.rs:508` | `transaction: read + write` (the row was read at :534; the condition is checked in memory) |  |
| 128 | ToolSenderRegistry.apply_signed (rotate) | `UPDATE tool_sender_registry SET 6 columns WHERE sender = ? AND active = 1` | `tool_sender_registry.rs:514` | `transaction: read + write` |  |
| 129 | ToolSenderRegistry.apply_signed (unregister) | `UPDATE tool_sender_registry SET installer_key_id = ?, registration_generation = ?, active = 0, revoked_at = ? WHERE sender = ? AND active = 1` | `tool_sender_registry.rs:520` | `transaction: read + write` |  |
| 130 | ToolSenderRegistry.apply_signed, admit_signed_message | `INSERT INTO tool_sender_nonce_ledger (5 columns) VALUES (...)` | `tool_sender_registry.rs:558` | `insert` inside the transaction |  |
| 131 | ToolSenderRegistry.apply_signed, admit_signed_message | `INSERT INTO {tool_sender_install_receipt or tool_sender_runtime_binding} (nonce, result_json) VALUES (...)` | `tool_sender_registry.rs:562` | `insert` inside the transaction |  |
| 132 | ToolSenderRegistry.resolve | `SELECT active FROM tool_sender_registry WHERE sender = ?` | `tool_sender_registry.rs:290` | `read` |  |
| 133 | ToolSenderPeerAdmissionStore.admit_attestation | `SELECT 7 columns FROM tool_sender_peer_binding WHERE origin_host = ? AND sender = ? AND nonce = ?` | `tool_sender_peer_admission.rs:262` | CANNOT | Composite primary key (table has no single unique key column the operation uses). PK (origin_host, sender, nonce). Shape is otherwise `read`. |
| 134 | ToolSenderPeerAdmissionStore.admit_attestation | `INSERT INTO tool_sender_peer_binding (8 columns) VALUES (...)` | `tool_sender_peer_admission.rs:291` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `insert`. |
| 135 | TemplateCatalogStore.register, admit_decomposed_message; AsyncMessageStore.admit_template_message_async | `INSERT INTO message_templates (9 columns) ... ON CONFLICT(template_sha) DO NOTHING` (rows-affected tells inserted or already registered) | `writer/ops.rs:518` | `transaction: read + insert` |  |
| 136 | same methods; reindex | `INSERT INTO message_template_search_documents (template_sha, content_text) ... ON CONFLICT(template_sha) DO UPDATE SET content_text`; `search_rowid` is assigned by SQLite | `search_schema.rs:257` | CANNOT | Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid). template_sha is UNIQUE, but the row also has the rowid alias `search_rowid` that FTS5 uses as content_rowid; a whole-row `write` would have to supply it. |
| 137 | TemplateCatalogStore.admit_decomposed_message; admit_template_message_async | `SELECT template_sha FROM mail_messages WHERE message_key = ? LIMIT 1` | `writer/ops.rs:385` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where(limit 1)`. |
| 138 | TemplateCatalogStore.admit_decomposed_message; admit_template_message_async | `UPDATE mail_messages SET` 14 columns `WHERE message_key = ? AND template_sha IS NULL` | `writer/ops.rs:441` | CANNOT | Composite primary key (table has no single unique key column the operation uses); `UPDATE ... WHERE` non-key (several rows chosen by a filter). Row chosen by one column of a 3-column key. |
| 139 | TemplateCatalogStore.admit_decomposed_message; admit_template_message_async | `SELECT 10 columns FROM mail_messages WHERE message_key = ?` (re-read for the search projection) | `search_schema.rs:313` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_where`. |
| 140 | TemplateCatalogStore.load, load_for_tool | `SELECT 9 columns FROM message_templates WHERE template_sha = ?` | `template_catalog_store.rs:195` | `read` |  |
| 141 | TemplateCatalogStore.list, list_for_tool | `SELECT 5 columns FROM message_templates WHERE (? IS NULL OR template_type = ?) ORDER BY first_seen_at ASC, template_sha ASC` | `template_catalog_store.rs:229` | `read_where` / `read_all` (no LIMIT in the SQL; second order column sorted in memory) |  |
| 142 | TemplateCatalogStore.load_decomposed_message | `SELECT ... FROM mail_messages m JOIN message_templates t ON t.template_sha = m.template_sha WHERE m.message_key = ? AND m.template_sha IS NOT NULL` | `template_catalog_store.rs:303` | CANNOT | Composite primary key (table has no single unique key column the operation uses). One message row then one template row by key; shape is otherwise `read_where` + `read`. |
| 143 | MessageSearchStore.search; AsyncMessageSearchStore.search_async (text expression) | `SELECT ..., highlight(...), snippet(...) FROM mail_message_search_documents d JOIN mail_messages_fts ON rowid JOIN mail_messages m LEFT JOIN mail_message_states ms LEFT JOIN message_templates t WHERE mail_messages_fts MATCH ? {dynamic filters} ORDER BY d.message_at DESC, d.team, d.agent, d.message_key` | `search_store.rs:102` | CANNOT | FTS5 virtual table (`MATCH`, highlight(), snippet()); Join; Composite primary key (table has no single unique key column the operation uses); SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `!=` / `<>`; Subquery / `EXISTS` / CTE; `LIKE`. No LIMIT in the SQL; the page is cut in Rust. |
| 144 | MessageSearchStore.search; search_async (no text expression) | same joins without FTS: `... WHERE 1 = 1 {dynamic filters} ORDER BY 4 columns` | `search_store.rs:127` | CANNOT | Join; Composite primary key (table has no single unique key column the operation uses); SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `!=` / `<>`; Subquery / `EXISTS` / CTE; `LIKE` |
| 145 | MessageSearchStore.search; search_async (template content match) | `... FROM message_template_search_documents td JOIN message_templates_fts ON rowid JOIN mail_messages m ON template_sha JOIN mail_message_search_documents d ... WHERE message_templates_fts MATCH ? {dynamic filters} ORDER BY 4 columns` | `search_store.rs:152` | CANNOT | FTS5 virtual table (`MATCH`, highlight(), snippet()); Join; Composite primary key (table has no single unique key column the operation uses); SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `IS NULL` / `IS NOT NULL` test in a row-selecting filter; `OR`; `!=` / `<>`; Subquery / `EXISTS` / CTE; `LIKE` |
| 146 | DiagnosticTimelineStore.record_batch | per event: `INSERT INTO diagnostic_events (8 columns, no id) VALUES (...)` | `writer/ops.rs:333` | CANNOT | Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid). `id INTEGER PRIMARY KEY` is assigned by SQLite and is the pagination tie-break. |
| 147 | DiagnosticTimelineStore.query | `SELECT 9 columns FROM diagnostic_events WHERE (? IS NULL OR ts >= ?) AND (? IS NULL OR ts <= ?) AND (? IS NULL OR CASE lower(level) ... END >= ?) AND (? IS NULL OR component LIKE (prefix concatenated with %) ESCAPE) AND (? IS NULL OR ts < ? OR (ts = ? AND id < ?)) ORDER BY ts_unix_ms DESC, id DESC LIMIT ?` | `diagnostic_timeline.rs:129` | CANNOT | SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr); `LIKE`; `OR`; more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned). Keyset cursor needs OR; level filter ranks text with CASE. |
| 148 | DiagnosticTimelineStore.prune (age) | `DELETE FROM diagnostic_events WHERE id IN (SELECT id FROM diagnostic_events WHERE ts_unix_ms < ? ORDER BY id LIMIT ?)` | `writer/ops.rs:348` | `transaction: read_where(ts < cutoff, order id, limit batch) + delete` per returned key | (expressible) Bounded by the batch limit that is already in the SQL. |
| 149 | DiagnosticTimelineStore.prune (row cap) | `DELETE FROM diagnostic_events WHERE id IN (SELECT id FROM diagnostic_events ORDER BY ts_unix_ms DESC, id DESC LIMIT ? OFFSET ?)` | `writer/ops.rs:356` | CANNOT | `OFFSET`; more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned); Subquery / `EXISTS` / CTE |
| 150 | AnalystQueryStore.query | prepares and runs the SQL text supplied by the caller (one SELECT) on a connection set up with `PRAGMA query_only=ON; trusted_schema=OFF; defensive=ON` (analyst_query.rs:225) | `analyst_query.rs:255` | CANNOT | caller-supplied SQL text; PRAGMA. Target is the `decomposed_messages` view (a join with json_each subqueries, template_catalog_schema.rs:31). |
| 151 | (not a trait) SqliteBackend::reindex_search | `DELETE FROM mail_message_search_documents` (all rows) | `search_schema.rs:191` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all). Delete of every row. |
| 152 | (not a trait) SqliteBackend::reindex_search | `DELETE FROM message_template_search_documents` (all rows) | `search_schema.rs:196` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all). Delete of every row. |
| 153 | (not a trait) SqliteBackend::reindex_search | `SELECT template_sha, content_text FROM message_templates` (whole table) | `search_schema.rs:201` | `read_all` |  |
| 154 | (not a trait) SqliteBackend::reindex_search | `SELECT 10 columns FROM mail_messages` (whole table) | `search_schema.rs:218` | CANNOT | Composite primary key (table has no single unique key column the operation uses). Shape is otherwise `read_all`. |
| 155 | (not a trait) SqliteBackend::checkpoint_wal | `PRAGMA wal_checkpoint(PASSIVE)` | `shared_db_diagnostics.rs:22` | CANNOT | PRAGMA |
| 156 | (not a trait) writer shutdown | `PRAGMA wal_checkpoint(PASSIVE)` | `writer/shutdown_support.rs:62` | CANNOT | PRAGMA |
| 157 | (not a trait) reader lane connection open | `PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA defensive=ON` | `shared_db_reader_lanes.rs:156` | CANNOT | PRAGMA |
| 158 | (not a trait) database open | `PRAGMA journal_mode = WAL` | `shared_db.rs:657` | CANNOT | PRAGMA |

## 3. Summary

- Total operations: **158**
- Expressible: **33**
- CANNOT: **125**
  - of which the composite key is the only blocker: **81**
  - of which something other than (or in addition to) the composite key is missing: **44**
- CANNOT rows that do not involve a composite key at all: **15**

Distinct missing features. One operation can count under several features, so the counts add up to more than the CANNOT total. "NEW" marks a feature that was not on the given not-in-the-set list.

| Missing feature | Operations | Example 1 | Example 2 |
|---|---|---|---|
| Composite primary key (table has no single unique key column the operation uses) | 110 | `crates/atm-storage-rusqlite/src/writer/stmt_cache.rs:14` | `crates/atm-storage-rusqlite/src/search_schema.rs:415` |
| `!=` / `<>` | 15 | `crates/atm-storage-rusqlite/src/message_store.rs:284` | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:184` |
| `OR` | 11 | `crates/atm-storage-rusqlite/src/message_store.rs:211` | `crates/atm-storage-rusqlite/src/message_store.rs:284` |
| `IS NULL` / `IS NOT NULL` test in a row-selecting filter | 10 | `crates/atm-storage-rusqlite/src/message_store.rs:211` | `crates/atm-storage-rusqlite/src/message_store.rs:284` |
| SQL functions / expressions in filter, order or grouping (json_extract, json_each, strftime(now), COALESCE, CASE, lower, instr) | 10 | `crates/atm-storage-rusqlite/src/message_store.rs:211` | `crates/atm-storage-rusqlite/src/message_store.rs:284` |
| Join | 8 | `crates/atm-storage-rusqlite/src/message_store.rs:211` | `crates/atm-storage-rusqlite/src/message_store.rs:284` |
| Subquery / `EXISTS` / CTE | 8 | `crates/atm-storage-rusqlite/src/message_store.rs:284` | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:184` |
| NEW: more than one ORDER BY column together with LIMIT (tie-break decides which rows are returned) | 7 | `crates/atm-storage-rusqlite/src/message_store.rs:211` | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:375` |
| `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all) | 6 | `crates/atm-storage-rusqlite/src/search_schema.rs:453` | `crates/atm-storage-rusqlite/src/writer/ops.rs:295` |
| `LIKE` | 6 | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:184` | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:647` |
| `UPDATE ... WHERE` non-key (several rows chosen by a filter) | 5 | `crates/atm-storage-rusqlite/src/writer/task_ops.rs:421` | `crates/atm-storage-rusqlite/src/writer/task_ops.rs:799` |
| Engine-assigned id (AUTOINCREMENT / INTEGER PRIMARY KEY rowid / last_insert_rowid) | 5 | `crates/atm-storage-rusqlite/src/search_schema.rs:415` | `crates/atm-storage-rusqlite/src/search_schema.rs:453` |
| PRAGMA | 5 | `crates/atm-storage-rusqlite/src/analyst_query.rs:255` | `crates/atm-storage-rusqlite/src/shared_db_diagnostics.rs:22` |
| Arithmetic in SQL over several rows (`position = position + ?`) | 2 | `crates/atm-storage-rusqlite/src/writer/task_ops.rs:421` | `crates/atm-storage-rusqlite/src/writer/task_ops.rs:799` |
| NEW: ORDER BY implicit rowid (insertion order; table has no declared key) | 2 | `crates/atm-storage-rusqlite/src/task_sql.rs:108` | `crates/atm-storage-rusqlite/src/task_ledger_reader.rs:282` |
| NEW: FTS5 virtual table (`MATCH`, highlight(), snippet()) | 2 | `crates/atm-storage-rusqlite/src/search_store.rs:102` | `crates/atm-storage-rusqlite/src/search_store.rs:152` |
| `NOT` | 1 | `crates/atm-storage-rusqlite/src/message_store.rs:284` | (only one) |
| Aggregate other than count (`SUM`) | 1 | `crates/atm-storage-rusqlite/src/message_store.rs:284` | (only one) |
| `GROUP BY` | 1 | `crates/atm-storage-rusqlite/src/mailbox_reader.rs:647` | (only one) |
| `DISTINCT` under a filter | 1 | `crates/atm-storage-rusqlite/src/pending_nudge_store.rs:262` | (only one) |
| `OFFSET` | 1 | `crates/atm-storage-rusqlite/src/writer/ops.rs:356` | (only one) |
| `RETURNING` | 1 | `crates/atm-storage-rusqlite/src/pending_nudge_store.rs:71` | (only one) |
| NEW: nested SAVEPOINT (roll back one operation, keep the rest of the transaction) | 1 | `crates/atm-storage-rusqlite/src/writer/batch.rs:254` | (only one) |
| NEW: caller-supplied SQL text | 1 | `crates/atm-storage-rusqlite/src/analyst_query.rs:255` | (only one) |

Reading the totals:

- Of the 26 tables the stores touch, 14 have a composite primary key or no declared key (`mail_messages`, `mail_message_states`, `mail_seen_watermarks`, `team_roster`, `team_nudge_template_overrides`, `graft_receiver_endpoints`, `hook_registration`, `tasks`, `task_events`, `prompt_handoffs`, `escalation_recipients`, `cron_transition_event`, `cron_delivery_intent`, `tool_sender_peer_binding`). 4 have a single key that SQLite assigns (`cron_schedule`, `diagnostic_events`, `mail_message_search_documents`, `message_template_search_documents`). 8 have a single key the caller supplies (`peer_https_interfaces`, `peer_local_certificate`, `peer_trusted_peers`, `tool_sender_registry`, `tool_sender_nonce_ledger`, `tool_sender_install_receipt`, `tool_sender_runtime_binding`, `message_templates`). The two FTS5 virtual tables are not counted.
- The 33 expressible operations: PeerConfigStore 9 (all of it), ToolSenderRegistry 9 (all of it), CronScheduleStore 7 of 9, CronTransitionStore 2 (its two `cron_schedule` statements), the cron fence 1, TemplateCatalogStore 3 (register, load, list), DiagnosticTimelineStore 1 (prune by age), reindex 1 (read all templates).
- Of the 15 `!=` / `<>` rows, 7 use only `state <> 'complete'` on `tasks` (rows 26, 29, 31, 32, 33, 44, 45), which could be written `state IN ('assigned', 'active')`. The other 8 also need a `<>` that cannot be rewritten (`task_id <> ?`, `read != 0`).
- Rows 103, 112 (multi-row UPDATE) follow a SELECT of the same rows in the same transaction; they stop needing a filter UPDATE if N keyed writes after a `read_where` are accepted.

## 4. Not covered, skipped, ambiguous

Skipped on purpose (per the brief):

- Schema DDL and migrations: every `CREATE` / `ALTER` / `DROP`, and the data statements that only run while opening or migrating a database: `schema_version.rs:36` (conditional upsert of the schema version), `search_schema.rs:101`, `:157`, `:172`, all of `task_migration.rs` (window functions, `VACUUM INTO`), `template_override_migration.rs:17`, `:63`, `:138`, `schema_support.rs` (table rebuild copy, `PRAGMA table_info`, `pragma_foreign_key_check`), `shared_db.rs:912`, `shared_db_support.rs:83`, `mail_messages_schema.rs:133`, `task_store.rs:107`, `team_roster_schema.rs:45`, and `writer/task_assignment_migration.rs:13` (an open-time UPDATE with a tuple `IN` subquery and a join).
- Test code: every `mod tests`, `writer/committed_tests.rs`, `test_support.rs`, the `test-support` fixtures in `analyst_query.rs:45-182`, the test-only writer lock in `lib.rs:145-163`, `search_schema.rs:481` and `:511` (test-gated snapshots), and `mailbox_metadata.rs:177`, whose only caller (`lib.rs:761`) is `#[cfg(test)]`. That last query is a join with json_extract and `LIMIT COALESCE(?, -1)`.

Not read:

- No crate other than `crates/atm-storage` and `crates/atm-storage-rusqlite`. `crates/atm-query-python/src/lib.rs` (15 lines with SQL keywords) and `crates/atm-storage-sqlserver-proof` (a second backend) were not opened. A keyword count found no SQL in the other non-test files that mention rusqlite (`atm-core/src/service_runtime.rs`, `atm-core/src/request_budget.rs`, `atm-daemon-bootstrap/src/{lib,sqlite_observability,diagnostic_timeline,protected_trust_root}.rs`, `atm-observability/src/tracing_bridge.rs`, `atm-graft/src/runtime/mod.rs`); I did not read them.
- `crates/atm-storage/src/testing*` (in-memory fakes), and the bodies of `reader_pool.rs`, `roster_runtime.rs`, `observability.rs`, `writer/mod.rs`: the scan found no SQL in their non-test code.
- Function bodies were read in full for the writer files (the statement functions of `writer/ops.rs`, `ops_admission.rs`, `message_admission.rs`, `read_display_state.rs`, `stmt_cache.rs`, the `task_*.rs` files), `task_store.rs`, both cron stores, and the SQL-bearing parts of `tool_sender_registry.rs` and `tool_sender_peer_admission.rs`. For the other stores (message store reads, mailbox reader, hook, pending nudge, nudge override, peer config, graft, template catalog, search, diagnostics query) I worked from the extracted SQL text, the function it sits in and the transaction call sites, not a line-by-line read. Trait-method attribution for those rows comes from the enclosing function.

How the list was built, and its limit:

- SQL was found by extracting every string literal with an upper-case SQL keyword from non-test code (script `/private/tmp/claude-501/-Users-randlee-github-sc-runtime/b66c53c9-76b7-4ad1-bf48-0b3c8c878a0f/scratchpad/gh3i/sqlx.py`, output `/private/tmp/claude-501/-Users-randlee-github-sc-runtime/b66c53c9-76b7-4ad1-bf48-0b3c8c878a0f/scratchpad/gh3i/sql_dump.txt`). Every extracted non-DDL literal is either a table row, a fragment of one (`sql_filters.rs`, `pending_nudge_store.rs:12`, `task_sql.rs:18`, `mailbox_reader.rs:643-678`), or in the skipped list above. Every `execute` / `query_row` / `prepare` call site that takes its SQL from a variable was traced to one of those literals. SQL built in a way that defeats the scan (lower-case keywords, text assembled from non-literal pieces) would be missed; I found none.
- Every cited line was checked by script to hold the statement within the next three lines. The line is the first line of the SQL string, not of the call.
- The table and totals were generated by `/private/tmp/claude-501/-Users-randlee-github-sc-runtime/b66c53c9-76b7-4ad1-bf48-0b3c8c878a0f/scratchpad/gh3i/gen.py`; the verdict on each row is my judgement, not a test. Nothing was built or run against a database.

There is no telemetry store trait in `crates/atm-storage/src`; the nearest is `DiagnosticTimelineStore` (rows 146, 147, 148, 149). Traits with no SQL of their own: `RosterRuntimeMirror` (in-memory mirror; `reload_from_durable` and the write-through path reach SQL through RosterStore, rows 64, 65, 66, 67, 68), `StorageNotifier` (no SQLite implementation in this crate), `AcknowledgementReplyBuilder`, `CronCommittedNoticeRecord`, the tool-sender issuer traits, and `StorageFactory` (opens the database: DDL and migrations only).

Ambiguous, and how I decided:

- Search projection tables (rows 3, 136): `message_template_search_documents.template_sha` is UNIQUE, so a row type keyed on it is possible, but the declared key is the rowid alias `search_rowid` that the FTS5 index refers to. I counted both upserts as CANNOT (engine-assigned id). If a row type may leave out a rowid column, row 136 becomes `write`. FTS stays in step through triggers, which any writer to those tables would still fire.
- Dynamic filters (rows 18, 19, 143, 144, 145): the SQL depends on the query. The features listed are the union of what `sql_filters.rs` can emit, not what every call emits. The part that is always present (join to `mail_message_states`, `deleted_at IS NULL`, expiry against `strftime('now')`) is already a CANNOT.
- `mail_messages.message_key` is looked up alone in rows 13, 20, 137, 138, 139, 142, 10. It is indexed but not declared UNIQUE, so by the rule given these are composite-key CANNOTs. The table cannot be a one-key row type without a schema change.
- Rows that are not trait methods: row 24 (savepoints), rows 151, 152, 153, 154 (reindex) and rows 155, 156, 157, 158 (PRAGMAs). They are in the table and the totals because the stores do them at run time. Without those 9 rows the totals are 149 operations, 32 expressible, 117 CANNOT.
- A required `limit` against SQL that has none: counted as expressible with the maximum limit. If the API caps the limit, those reads need paging that the API cannot do exactly (no OFFSET, one order column).
- `delete(key)` reporting whether a row existed (rows 85, 91): counted as expressible; it needs `transaction: read + delete` if `delete` returns nothing.
- `ON CONFLICT DO NOTHING` and conditional `ON CONFLICT DO UPDATE ... WHERE` on a single-key table (rows 135, 127) are counted as expressible through `transaction: read + insert` / `read + write`, although the SQL forms themselves are on the not-in-the-set list.

---

# Cross-check: proposed generic storage API vs. sc-agent's SQLite operations

## 1. Commit

`/Users/randlee/github/sc-agent` at `7994c8f8e2101ba649177f638aa7234cc989ec3a` (branch `integrate/phase-n`). Read with `git show` / `git grep` only; nothing was checked out, built or run.

All paths below are relative to that repository at that commit. Line numbers were read from `git show <commit>:<path> | cat -n`.

## 2. Operations

Verdict column uses three classes:

- **A** – a listed method, or a composition the brief approved in advance (`transaction: read + write`, `transaction: read + insert`).
- **B** – no single listed method matches the SQL as written, but a composition of listed methods gives the same result at bounded cost. The brief did not approve these compositions in advance; they are my judgment and each one is spelled out so it can be rejected.
- **CANNOT** – no composition of the listed methods does it.

"Why not" names every out-of-set feature the SQL uses as written, also for class B rows.

| # | API / function | Operation in one line (the SQL shape) | Source file:line | Storage<T> method that expresses it, or CANNOT | Why not (missing feature) |
|---|---|---|---|---|---|
| 1 | `Db::open` | `PRAGMA foreign_keys = ON` on every writer connection | `crates/sc-agent-sqlite/src/lib.rs:288` | CANNOT | PRAGMA. Connection setup, not a row operation; a backend could own it. Foreign keys declared in the DDL are enforced only because of this. |
| 2 | `Db::open` | `PRAGMA journal_mode=WAL`, result row checked to be `wal` | `crates/sc-agent-sqlite/src/lib.rs:292` | CANNOT | PRAGMA (and it returns a row). Connection setup; a backend could own it. |
| 3 | `Db::atomic` (private; wraps every write) | `BEGIN IMMEDIATE` … `COMMIT`, `ROLLBACK` on error | `crates/sc-agent-sqlite/src/lib.rs:436`, `:447`, `:455` | **A** – `transaction(read-write, body)` | – |
| 4 | `Db::execute(Statement)`; Python `Database.execute(sql, params)` | One caller-supplied statement in an immediate transaction; returns the affected-row count | `crates/sc-agent-sqlite/src/lib.rs:314`; `crates/sc-agent-py/src/decidr.rs:607-624`; stub `crates/sc-agent-py/python/sc_agent/_native.pyi:87` | CANNOT | Caller-supplied SQL text. Also returns an affected-row count, which no listed method returns. The only non-test caller is the Python method; no fixed SQL is passed through it in the repo. |
| 5 | `Db::execute_batch([Statement])`; Python `Database.execute_batch(statements)` | Any list of caller-supplied statements, all-or-nothing | `crates/sc-agent-sqlite/src/lib.rs:344`; `crates/sc-agent-py/src/decidr.rs:625-642`; stub `_native.pyi:88` | CANNOT | Caller-supplied SQL text. (The fixed-SQL caller, `Log::write` at `crates/sc-agent-sqlite/src/log.rs:75-81`, is rows 7-13.) |
| 6 | `Db::query(Statement)` / `Db::query_rows`; Python `Database.query(sql, params)` | Any caller-supplied statement that SQLite reports as read-only; returns untyped rows | `crates/sc-agent-sqlite/src/lib.rs:324`, `:327-336`, read-only test at `:246`; `crates/sc-agent-py/src/decidr.rs:644-661`; stub `_native.pyi:89` | CANNOT | Caller-supplied SQL text. |
| 7 | `SessionLog::record_run` | `INSERT INTO runs(run_id, tool, mode) VALUES(?,?,?)`; fails if `run_id` exists | SQL `crates/sc-agent-schema/src/constants.rs:76`; call `crates/sc-agent-sqlite/src/log.rs:84-96`; caller `crates/sc-agent-types/src/lib.rs:888` | **A** – `transaction: insert` (not `write`: `write` would replace an existing row instead of failing) | – |
| 8 | `SessionLog::record_success` (the grouping) | Three inserts into three tables (`messages`, `responses`, `run_entries`) in one immediate transaction | `crates/sc-agent-sqlite/src/log.rs:97-113`; caller `crates/sc-agent-types/src/lib.rs:983` | **A** – `transaction(read-write)` over three row types | The grouping is expressible; two of its three statements are not (rows 10, 11). |
| 9 | `record_success`, statement 1 | `INSERT OR IGNORE INTO messages(request_sha256, request_json) VALUES(?,?)` | SQL `crates/sc-agent-schema/src/constants.rs:71-72`; call `crates/sc-agent-sqlite/src/log.rs:102-108` | **A** – `transaction: read + insert` (key `request_sha256` is a single column) | `INSERT OR IGNORE` (approved composition). |
| 10 | `record_success`, statement 2 | `INSERT INTO responses(12 columns) VALUES(...)`; the primary key `insert_seq INTEGER PRIMARY KEY` is not supplied, the engine assigns it | SQL `crates/sc-agent-schema/src/constants.rs:74`; DDL `:19-34`; call `crates/sc-agent-sqlite/src/log.rs:37-57`, `:109` | **B** – `transaction: read_where(responses, [], order insert_seq DESC, limit 1) + insert` with the caller setting `insert_seq = max + 1` | Engine-assigned id. The composition gives the same numbers only because the table has no AUTOINCREMENT and the write transaction is exclusive; it needs `read_where` to accept an empty filter. `session_id UNIQUE` and `UNIQUE(session_id, request_sha256)` are second and third uniqueness rules on a table whose single key would be `insert_seq`; the API as described has one key, so those stay in the DDL or need a `count([session_id = ?])` check. If the composition is rejected this row is CANNOT. |
| 11 | `record_success`, statement 3; `SessionLog::record_cached_entry` | `INSERT INTO run_entries(run_id, entry_seq, request_sha256, session_id, cached) VALUES(...)`; fails on a duplicate `(run_id, entry_seq)` | SQL `crates/sc-agent-schema/src/constants.rs:78`; DDL `:46-54`; calls `crates/sc-agent-sqlite/src/log.rs:58-69`, `:110`, `:114-116`; callers `crates/sc-decision-runner/src/lib.rs:217`, `crates/sc-llm/src/lib.rs:114` | CANNOT | Composite primary key `(run_id, entry_seq)`: the row type has no single key column, so `insert` cannot detect the duplicate. Would become `transaction: insert` only if the table gained a single key column (a schema change). |
| 12 | `SessionLog::lookup_cached` | `SELECT CASE WHEN json_valid(result_json) THEN json_object(...) END AS record FROM responses WHERE request_sha256 = ? AND model_requested = ? ORDER BY insert_seq DESC LIMIT 1` | SQL `crates/sc-agent-schema/src/constants.rs:82`; call `crates/sc-agent-sqlite/src/log.rs:117-135`; decode `crates/sc-agent-types/src/lib.rs:1342-1354`; callers `crates/sc-decision-runner/src/lib.rs:275`, `crates/sc-llm/src/lib.rs:105` | **B** – `read_where(responses, [request_sha256 = ?, model_requested = ?], order insert_seq DESC, limit 1)`; the JSON validity check and JSON shaping move to the caller | SQL functions (`json_valid`, `json_object`, `json`) and `CASE` in the projection. Row selection, order and limit match `read_where` exactly; only the projection is out of set. Today an invalid `result_json` yields a NULL `record` and a `log.sqlite_schema` error; the caller-side decode must keep that. |
| 13 | `SessionLog::record_run_end` | `INSERT INTO run_ends(run_id) VALUES(?)`; fails if `run_id` exists | SQL `crates/sc-agent-schema/src/constants.rs:80`; call `crates/sc-agent-sqlite/src/log.rs:136-144`; caller `crates/sc-agent-types/src/lib.rs:1014` | **A** – `transaction: insert` | – |
| 14 | `Reader::query` (private; wraps every read on the reader handle) | `BEGIN` (deferred) … `ROLLBACK` around the version check and the query | `crates/sc-agent-sqlite/src/log.rs:214`, `:229` | **A** – `transaction(read-only, body)` | – |
| 15 | `SessionLogReader::query(ReadQuery{sql, params, versions})`; Python `Reader.query(sql, params, versions)` | Any caller-supplied SQL on a read-only connection; an authorizer allows only select, column read, function call and recursive select | `crates/sc-agent-sqlite/src/log.rs:209-235` (run at `:225`, authorizer `:181-190`); type `crates/sc-agent-types/src/lib.rs:630-634`; `crates/sc-agent-py/src/decidr.rs:729-762`; stub `_native.pyi:92-94` | CANNOT | Caller-supplied SQL text. This is the documented read path for tool tables: the SQL is data supplied by the tool or the Python caller. |
| 16 | `ReadQuery::session(id)`; Python `Reader.session(session_id)` | `SELECT json(CASE WHEN json_valid(...) AND ... AND (r.usage_json IS NULL OR json_valid(r.usage_json)) THEN json_object(...) END) AS record FROM responses r JOIN messages m ON m.request_sha256 = r.request_sha256 WHERE r.session_id = ?` | SQL `crates/sc-agent-schema/src/lib.rs:9-15` + `crates/sc-agent-schema/src/session_record.sql:1-22`; built `crates/sc-agent-types/src/lib.rs:638-640`; callers `crates/sc-llm/src/lib.rs:157`, `crates/sc-agent-py/src/decidr.rs:763-772` | **B** – `transaction(read-only): read_where(responses, [session_id = ?], order insert_seq, limit 1) + read(messages, request_sha256)`; JSON checks and shaping in the caller | Join (inner, one column); SQL functions; `IS NULL` and `OR` (inside the projection's `CASE`, not in the row filter). The SQL has no `LIMIT`; at most one row matches because `session_id` is `UNIQUE`. `session_id` is not the key, so `read(key)` does not apply. |
| 17 | `ReadQuery::run(id)`; Python `Reader.run(run_id)` | One row from `runs` by key; `EXISTS(SELECT 1 FROM run_ends WHERE run_id = ...)`; a correlated subquery `SELECT json_group_array(json_object(...) ORDER BY e.entry_seq) FROM run_entries e LEFT JOIN responses r ON r.session_id = e.session_id AND r.request_sha256 = e.request_sha256 LEFT JOIN messages m ON m.request_sha256 = e.request_sha256 WHERE e.run_id = ...`; no limit on entries | SQL `crates/sc-agent-schema/src/lib.rs:18-39` + `session_record.sql:1-22`; built `crates/sc-agent-types/src/lib.rs:644-646`; caller `crates/sc-agent-py/src/decidr.rs:773-782` | CANNOT | Composite primary key: `run_entries` cannot be a row type, so its rows cannot be read through the API at all. Also uses: join (two `LEFT JOIN`s, one on two columns), subqueries (`EXISTS` and a correlated scalar subquery), an aggregate other than count (`json_group_array` with an in-aggregate `ORDER BY`), SQL functions, `IS NULL`/`OR` in the projection, and an unbounded result where `read_where` requires a limit. If `run_entries` had a single key column, the rest composes: `read(runs)` + `read(run_ends)` + `read_where(run_entries, [run_id = ?, entry_seq > last], order entry_seq, limit N)` paged by `entry_seq` + per entry `read_where(responses, [session_id = ?, request_sha256 = ?], …, limit 1)` + `read(messages)`, in one read-only transaction. |

Listed once, out of scope as instructed:

- **Schema registration** – `Db::register_schema` (`crates/sc-agent-sqlite/src/lib.rs:360-428`), its core caller `session_log` (`crates/sc-agent-sqlite/src/log.rs:153-174`), the Python `Database.register_schema` (`crates/sc-agent-py/src/decidr.rs:571-605`), the DDL constants (`crates/sc-agent-schema/src/constants.rs:9-59`, `:85-94`) and the `schema_versions` statements (`constants.rs:62`, `:65`, `:67-68`). Two facts worth knowing even though out of scope: upgrade steps and create lists are caller-supplied SQL text and may contain any statement; and the reader runs the `schema_versions` point read for each expected owner inside the same read transaction as every query (`crates/sc-agent-sqlite/src/log.rs:191-207`, `:219`).

## 3. Summary

Denominator: the 17 rows above. One row is one distinct SQL statement or one distinct generic entry point; a statement used from two functions is one row (row 11). Rows 3, 8 and 14 are transaction control. Rows 1 and 2 are connection setup.

| | Count | Rows |
|---|---|---|
| Total operations | 17 | |
| Expressible, class A (listed method or approved composition) | 6 | 3, 7, 8, 9, 13, 14 |
| Expressible, class B (my composition, not approved in advance) | 3 | 10, 12, 16 |
| CANNOT | 8 | 1, 2, 4, 5, 6, 11, 15, 17 |

If class B is rejected: 6 expressible, 11 CANNOT. If class B is accepted: 9 expressible, 8 CANNOT.

The 8 CANNOT rows are three things: connection PRAGMAs (2), caller-supplied SQL entry points (4), and the composite-key table `run_entries` (2).

Every one of the five `SessionLog` write/lookup methods and both typed reads depends on at least one out-of-set feature except `record_run` and `record_run_end`: `record_success` needs rows 10 and 11, `record_cached_entry` needs row 11, `lookup_cached` is row 12, the session read is row 16, the run read is row 17.

Distinct missing features, counted by rows whose SQL uses them (a row can use several, so this does not sum to 17):

| Missing feature | Rows | Count | Examples |
|---|---|---|---|
| Caller-supplied SQL text | 4, 5, 6, 15 | 4 | `crates/sc-agent-sqlite/src/lib.rs:314`, `:324`, `:344`; `crates/sc-agent-sqlite/src/log.rs:225`; Python surface `crates/sc-agent-py/src/decidr.rs:607`, `:625`, `:644`, `:729` |
| SQL functions (`json_valid`, `json_object`, `json`, `json_group_array`) and `CASE` in the projection | 12, 16, 17 | 3 | `crates/sc-agent-schema/src/constants.rs:82`; `crates/sc-agent-schema/src/session_record.sql:1-22`; `crates/sc-agent-schema/src/lib.rs:19-37` |
| PRAGMA | 1, 2 | 2 | `crates/sc-agent-sqlite/src/lib.rs:288`, `:292` |
| Composite primary key | 11, 17 | 2 | DDL `crates/sc-agent-schema/src/constants.rs:52`; insert `:78`; read `crates/sc-agent-schema/src/lib.rs:33-36` |
| Join | 16, 17 | 2 | `crates/sc-agent-schema/src/lib.rs:13`, `:34-35` |
| `IS NULL` and `OR` (in the projection, not in a row filter) | 16, 17 | 2 | `crates/sc-agent-schema/src/session_record.sql:4` |
| Engine-assigned id | 10 | 1 | DDL `crates/sc-agent-schema/src/constants.rs:20`; insert `:74` (column list omits `insert_seq`) |
| `INSERT OR IGNORE` | 9 | 1 | `crates/sc-agent-schema/src/constants.rs:72` (approved composition applies) |
| Subquery (`EXISTS`, correlated scalar) | 17 | 1 | `crates/sc-agent-schema/src/lib.rs:21`, `:23-37` |
| Aggregate other than count (`json_group_array`, with `ORDER BY` inside it) | 17 | 1 | `crates/sc-agent-schema/src/lib.rs:24`, `:32` |
| Unbounded result where `read_where` requires a limit | 17 | 1 | `crates/sc-agent-schema/src/lib.rs:33-36` (no `LIMIT`) |
| Affected-row count returned to the caller | 4 | 1 | `crates/sc-agent-sqlite/src/lib.rs:314-316` |

Out-of-set features with no use in the non-test, non-registration SQL I read: `!=`, `NOT`, LIKE/GLOB, MAX/MIN/SUM, GROUP BY, DISTINCT, OFFSET, update of some columns by filter, delete by filter (there is no `UPDATE` or `DELETE` at all outside `schema_versions`), arithmetic, `RETURNING`. `IN (list)`, `<`, `<=`, `>`, `>=`, `read_all`, `delete(key)` and `count` are not used by any fixed SQL either; the store is append-only.

Things the store does that the API description neither includes nor excludes (not counted above):

- More than one uniqueness rule per table (`responses`: `insert_seq` key, `session_id UNIQUE`, `UNIQUE(session_id, request_sha256)`), foreign keys (including a two-column one from `run_entries` to `responses`) and a `CHECK` on `cached` – `crates/sc-agent-schema/src/constants.rs:21-22`, `:33`, `:43`, `:47`, `:51`, `:53`. DDL, but writes rely on them to fail.
- Cancellation, a caller deadline and a five-second lock-wait cap on every operation – `crates/sc-agent-sqlite/src/lib.rs:22`, `:80-91`, `:103-132`.
- A separate read-only handle that refuses writes by authorizer and opens the file read-only – `crates/sc-agent-sqlite/src/log.rs:181-190`, `:246-266`.
- Value mapping: booleans bind as 0/1, unsigned integers above `i64::MAX` are refused, blob results are refused – `crates/sc-agent-sqlite/src/lib.rs:133-180`. The API's value set includes blob; this store never returns one.

## 4. Not covered

- **Test code**, as instructed: `crates/sc-agent-sqlite/src/lib.rs:465-1308` (the `tests` module; only `:465-620` was displayed), `crates/sc-agent-sqlite/src/log/tests.rs`, `crates/sc-agent-sqlite/src/upgrade_tests.rs`, `tests/contract/*.py`, `crates/sc-agent-py/tests/*.py`, and the `tests` modules of other crates. I saw by grep that the contract tests pass a two-table join through `Reader.query` (`tests/contract/test_contract.py:47`, `crates/sc-agent-py/tests/loopback.py:36`) but did not read those files.
- **SQL that arrives at run time.** Rows 4, 5, 6 and 15 take SQL as data from Python callers and tools outside this repository. No non-test code in the repository passes fixed SQL through them, so the actual statements consumers run are unknown and cannot be tabulated from this commit.
- **Schema registration and `schema_versions`**, as instructed, including what caller-supplied create and upgrade statements may contain.
- **Files searched by pattern, not read in full:** `crates/sc-agent-types/src/lib.rs` (read `:620-690`, `:880-890`, `:940-1020`, `:1315-1385`), `crates/sc-agent-py/src/decidr.rs` (read `:505-830`), `crates/sc-llm/src/lib.rs` (read `:150-160`), `crates/sc-decision-runner/src/lib.rs` (grep hits only), `crates/sc-agent-root/src/lib.rs` (grep hits only), `crates/sc-agent-py/python/sc_agent/templates/consumer.py.j2`, `sc_agent/decidr.py`, `sc_agent/sitr.py`, `crates/decidr`, `crates/sitr`, `crates/sc-agent`, `crates/sc-agent-config`, `crates/sc-agent-log`, `crates/sc-agent-http`, `crates/sc-openai`, `crates/sc-anthropic`, `crates/sc-decision-systemone`, `crates/sc-treesitter`, `scripts/`, `install.py`. The claim "no other crate runs SQL against the session database" rests on case-insensitive greps for `SELECT `, `INSERT `, `UPDATE `, `DELETE `, `PRAGMA`, `sqlite`, `rusqlite`, `query_row`, `prepare(` and for the Db / SessionLog / SessionLogReader / ReadQuery names, plus the `sc-lint.toml:52-56` rule that only `sc-agent-sqlite` may use rusqlite. SQL assembled from fragments that match none of those patterns would have been missed.
- **Not searched at all:** `docs/`, `site/`, `.claude/`, `.codex/`, `.cursor/`, `.sc/`, `.beads/`, `.github/`. The grep showed SQL in skill scripts there (for example `bd_cache.py`); I did not read them and assumed, without checking, that they use their own cache database and not the session database.
- **Nothing was executed.** The statement in row 10 that SQLite assigns `max(rowid) + 1` for an `INTEGER PRIMARY KEY` without AUTOINCREMENT, and the claims of "same result" for the class B compositions, are from reading the SQL and from knowledge of SQLite, not from a run.
- **Cost claims** ("bounded") assume the indexes in the DDL (`constants.rs:56-59`) and the implicit indexes of the primary keys and `UNIQUE` columns are available to `read_where`; how the proposed API maps filters to indexes was not given to me and not examined.
- **Other commits and branches** of sc-agent were not looked at.

# Part 3: atm-core, `atm-query-python` and `atm-storage-sqlserver-proof`

Covers `crates/atm-query-python` and `crates/atm-storage-sqlserver-proof`.

Not verified: read from source only. Nothing was built, no test was run, no wheel was built or imported. Every statement about Python-side behaviour is read from the Rust source; where it depends on pyo3 conversion rules that the source does not spell out, it is marked "not determined".

### 1. Commit

Repository `/Users/randlee/github/atm-core`, `git rev-parse --short HEAD` = `08db61f4f` (the requested commit). The working tree has uncommitted changes, none under the two crates (`git status --short` on both paths is empty). All files were read with `git show 08db61f4:<path>`.

Port judged against: `read(key)`, `read_all()`, `write(row)`, `read_where(filter, order, limit)` (AND of `=`,`<`,`<=`,`>`,`>=`,`IN`; one order column; required limit), `delete(key)`, `count(filter)`, `transaction`. Composite keys are supported. No SQL text on the port.

### 2. Totals

| Crate | Operations | Expressible | CANNOT | Schema (migration library) | No storage operation |
|---|---|---|---|---|---|
| `atm-query-python` | 24 (2 production, 22 test) | 6 (all test) | 16 (2 production, 14 test) | 2 (both test) | 0 |
| `atm-storage-sqlserver-proof` | 9 (trait method stubs) | 0 | 0 | 0 | 9 |

Reading the `atm-query-python` line: the crate has exactly one production storage call, `AnalystQueryStore::query`, which carries SQL text written by the Python caller. Both production rows are CANNOT. The 6 "expressible" rows are query shapes that the crate's tests send through that call; the shape fits `read_where` / `read_all` / `transaction`, but as written each one still travels as caller SQL.

Overlap with the existing inventory: production rows P1 and P2 are the Python entry to existing row 150 (`AnalystQueryStore.query`, `crates/atm-storage-rusqlite/src/analyst_query.rs:255`, which already carries both blockers). They are not two further SQL statements in atm-core. Adding this crate adds 0 new production SQL statements and 22 test shapes.

### 3. Operations: `crates/atm-query-python`

Paths without a crate prefix are relative to `crates/atm-query-python/`. `rusqlite/analyst_query.rs` is `crates/atm-storage-rusqlite/src/analyst_query.rs`. `queries/` is `docs/plans/phase-an/fixtures/queries/`.

Rules applied:

- The target `decomposed_messages` is a view (a join of three tables with `json_each` subqueries, `crates/atm-storage-rusqlite/src/template_catalog_schema.rs:31-57`). Verdicts on test shapes treat the view as one readable row type `T`. Building the view itself needs a join and subqueries; that is the existing inventory's row 150 remark, not counted again here.
- Following the existing inventory: a SELECT with a filter and no LIMIT is `read_where` with the maximum limit; a column subset is a full-row read projected in memory; a second ORDER BY column without a LIMIT is sorted in memory.
- "expects error" means the test asserts that the surface rejects the statement. The verdict is still on the SQL shape.

| # | Operation | Source file:line | SQL or call (shortened) | Verdict | Blockers |
|---|---|---|---|---|---|
| P1 | `ReadonlyDatabase.query`: run caller SQL | `src/lib.rs:38-41` calls `AnalystQueryStore::query`; prepared at `rusqlite/analyst_query.rs:255`, run at `:268` | `connection.prepare(sql)` with `sql` supplied by the Python caller; one read-only statement, positional parameters | CANNOT | caller-supplied SQL text. Same statement as existing row 150. |
| P2 | per-query connection setup | reached from `src/lib.rs:38-41`; `rusqlite/analyst_query.rs:225` (open at `:217-220`) | `PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA defensive=ON;` on a connection opened `SQLITE_OPEN_READ_ONLY \| SQLITE_OPEN_NO_MUTEX`, once per `query` call | CANNOT | PRAGMA. Already inside existing row 150. |
| T1 | test: delete all rows (expects error) | `src/lib.rs:292` | `DELETE FROM decomposed_messages` | CANNOT | `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all) |
| T2 | test: create table (expects error) | `src/lib.rs:293` | `CREATE TABLE pwned (value TEXT)` | schema (migration library) | |
| T3 | test: open transaction (expects error) | `src/lib.rs:294` | `BEGIN` | `transaction` | |
| T4 | test: attach second database (expects error) | `src/lib.rs:295` | `ATTACH DATABASE ':memory:' AS other` | CANNOT | NEW: ATTACH (second database on one connection) |
| T5 | test: two statements (expects error) | `src/lib.rs:296` | `SELECT 1; SELECT 2` | CANNOT | NEW: table-less SELECT of an expression; caller-supplied SQL text (two statements in one string) |
| T6 | test: read a base table (expects error, denied by authorizer) | `src/lib.rs:297` | `SELECT * FROM hidden_mail_messages` | `read_all()` | |
| T7 | test: pragma (expects error) | `src/lib.rs:298` | `PRAGMA database_list` | CANNOT | PRAGMA |
| T8 | test: constant select | `src/lib.rs:302`, `:305`, `:637` | `SELECT ';' AS literal;` / `SELECT 'it''s; still one statement'; -- note` / `SELECT 1` | CANNOT | NEW: table-less SELECT of an expression |
| T9 | test: filter by one column | `src/lib.rs:320`, `:340` | `SELECT team, value FROM decomposed_messages WHERE team = ?` | `read_where` (maximum limit) | |
| T10 | test: `=` and `IN`, one order column | `src/lib.rs:363` | `SELECT agent FROM decomposed_messages WHERE document_type = 'assignment' AND agent IN (?, ?) ORDER BY agent` | `read_where` (maximum limit) | |
| T11 | test: filter, order, limit 1 | `src/lib.rs:383-384` | `SELECT 4 tag columns FROM decomposed_messages WHERE team = ? ORDER BY agent LIMIT 1` | `read_where` | |
| T12 | test: two `=` filters, one order column | `src/lib.rs:420-424` | `SELECT 5 columns FROM decomposed_messages WHERE workflow_scope_kind = ? AND workflow_scope_id = ? ORDER BY message_at` | `read_where` (maximum limit) | |
| T13 | test: Q1 sprint span | `src/lib.rs:461`; SQL at `queries/q1-sprint-span.sql:2-10` | `SELECT json_extract(vars_json,'$.sprint') AS sprint, MIN(CASE ...), MAX(CASE ...) FROM decomposed_messages WHERE category IN (...) AND json_extract(...) IS NOT NULL GROUP BY sprint ORDER BY sprint` | CANNOT | SQL functions / expressions in filter, order or grouping (json_extract, CASE); `IS NULL` / `IS NOT NULL`; `GROUP BY`; Aggregate other than count (`MIN`, `MAX`) |
| T14 | test: Q2 QA iterations | `src/lib.rs:482`; `queries/q2-qa-iterations.sql:2-10` | `SELECT json_extract(...) AS sprint, COUNT(DISTINCT json_extract(vars_json,'$.round')) FROM decomposed_messages WHERE category = 'qa-finding' AND json_extract(...) IS NOT NULL AND json_extract(...) IS NOT NULL GROUP BY sprint ORDER BY sprint` | CANNOT | SQL functions / expressions (json_extract); `IS NULL` / `IS NOT NULL`; `GROUP BY`; `DISTINCT` under a filter (`COUNT(DISTINCT expr)`) |
| T15 | test: Q3 findings by severity | `src/lib.rs:502`; `queries/q3-findings-by-severity.sql:2-13` | `SELECT 3 json_extract columns, COUNT(*) FROM decomposed_messages WHERE category = 'qa-finding' AND 2 x json_extract IS NOT NULL AND json_extract(...) IN (3 values) GROUP BY sprint, qa_round, severity ORDER BY sprint, qa_round, severity` | CANNOT | SQL functions / expressions (json_extract); `IS NULL` / `IS NOT NULL`; `GROUP BY` |
| T16 | test: Q4 developer by sprint | `src/lib.rs:532`; `queries/q4-developer-by-sprint.sql:2-8` | `SELECT json_extract(vars_json,'$.sprint') AS sprint, agent AS developer FROM decomposed_messages WHERE category = 'assignment' AND json_extract(...) IS NOT NULL ORDER BY sprint, message_at` | CANNOT | SQL functions / expressions (json_extract in select, filter and order); `IS NULL` / `IS NOT NULL`. No LIMIT, so the second order column is not a blocker. |
| T17 | test: synthetic vocabulary | `src/lib.rs:562`; `queries/synthetic-vocabulary.sql:3-12` | `SELECT json_extract(...) AS cycle, MIN(CASE ...), MAX(CASE ...), MAX(CASE ... json_extract ...), SUM(CASE ... THEN 1 ELSE 0 END) FROM decomposed_messages WHERE team = 'fixture-synthetic' GROUP BY cycle` | CANNOT | SQL functions / expressions (json_extract, CASE); `GROUP BY`; Aggregate other than count (`MIN`, `MAX`, `SUM`) |
| T18 | test: distinct values under a filter | `src/lib.rs:589-590` | `SELECT DISTINCT template_type FROM decomposed_messages WHERE team = 'fixture-an8' ORDER BY template_type` | CANNOT | `DISTINCT` under a filter. Shape is otherwise `read_where` + dedupe in memory. |
| T19 | test: unbounded recursive CTE (expects error from the budget) | `src/lib.rs:625` | `WITH RECURSIVE counter(value) AS (VALUES(1) UNION ALL SELECT value + 1 FROM counter) SELECT value FROM counter` | CANNOT | Subquery / `EXISTS` / CTE (recursive); NEW: table-less SELECT of an expression |
| T20 | test: oversized value (expects error from the byte budget) | `src/lib.rs:632` | `SELECT printf('%0*d', 8388609, 0) AS oversized FROM decomposed_messages LIMIT 1` | CANNOT | SQL functions / expressions (printf in the select list) |
| T21 | test fixture: create tables and views (called at `src/lib.rs:202`, `:209`, `:216`) | `rusqlite/analyst_query.rs:45`, `:61`, `:148`, `:159` | `CREATE TABLE hidden_mail_messages (...)`, `CREATE VIEW decomposed_messages AS SELECT ...`, `CREATE TABLE hidden_workflow_messages (...)`, `CREATE VIEW decomposed_messages AS SELECT ...` | schema (migration library) | |
| T22 | test fixture: seed rows (same callers) | `rusqlite/analyst_query.rs:69`, `:89`, `:170` | `INSERT INTO hidden_mail_messages (5 columns) VALUES (...) x5`; `INSERT INTO hidden_mail_messages VALUES (...) x11`; `INSERT INTO hidden_workflow_messages VALUES (...) x3` | CANNOT | Engine-assigned id (both fixture tables declare no key, so the only key is the implicit rowid; `write(row)` replaces by key and has none to use). With a declared key the shape is `transaction` of N `write`. |

T21 and T22 live in `atm-storage-rusqlite` behind the `test-support` feature (`rusqlite/analyst_query.rs:40`, `:83`, `:143`); the existing inventory skipped them as test code. They are listed here because only this crate's tests call them (`Cargo.toml:27`).

### 4. Operations: `crates/atm-storage-sqlserver-proof`

What the crate is for: it is a compile-only proof that the `atm-storage` traits `MessageStore` and `RosterStore` can be implemented by a backend other than SQLite without depending on `atm-core` (`src/lib.rs:7-12`, `Cargo.toml:10`, sole dependency `atm-storage` at `Cargo.toml:17`). It contains no SQL, no SQL Server client and no I/O: every method returns `AtmError` with `InternalError` and the text "... is compile-only in atm-storage-sqlserver-proof" (`src/lib.rs:19-24`), and its one test only asserts that the two types implement the traits (`src/lib.rs:92-96`).

Paths are relative to `crates/atm-storage-sqlserver-proof/`. A keyword search of the crate for `select`, `insert`, `update`, `delete from`, `execute`, `tiberius`, `odbc` found nothing. The last column points at the existing inventory rows for the SQLite implementation of the same trait method, where the real statements are judged.

| # | Operation | Source file:line | SQL or call (shortened) | Verdict | Blockers / where the real operation is judged |
|---|---|---|---|---|---|
| S1 | `MessageStore::save_message` stub | `src/lib.rs:32-34` | none; `Err(compile_only_error(..))` | no storage operation | existing rows 2, 3, 4, 5 |
| S2 | `MessageStore::admit_message_with_provenance` stub | `src/lib.rs:36-44` | none; returns error | no storage operation | existing rows 1, 2, 3, 4, 5 |
| S3 | `MessageStore::save_messages_atomically` stub | `src/lib.rs:46-50` | none; returns error | no storage operation | existing rows 2, 3, 4, 5 |
| S4 | `MessageStore::load_message` stub | `src/lib.rs:52-54` | none; returns error | no storage operation | existing rows 13, 14 |
| S5 | `MessageStore::list_messages` stub | `src/lib.rs:56-58` | none; returns error | no storage operation | existing rows 14, 15 |
| S6 | `MessageStore::delete_message` stub | `src/lib.rs:60-62` | none; returns error | no storage operation | existing rows 8, 9, 10 |
| S7 | `RosterStore::load_roster` stub | `src/lib.rs:71-73` | none; returns error | no storage operation | existing row 64 |
| S8 | `RosterStore::save_roster` stub | `src/lib.rs:75-77` | none; returns error | no storage operation | existing rows 65, 66, 67 |
| S9 | `RosterStore::list_teams` stub | `src/lib.rs:79-81` | none; returns error | no storage operation | existing row 68 |

The proof covers 6 of the `MessageStore` methods and 3 `RosterStore` methods only. Whether those are all the required methods of each trait, or only the ones without default bodies, was not determined (the trait definitions in `crates/atm-storage` were not read). It implements no other store trait (no task, cron, template, search, hook, peer or analyst-query store).

### 5. Blocker counts

One operation can count under several blockers. `atm-storage-sqlserver-proof` contributes none. "NEW" marks a blocker name that is not in the existing inventory.

| Blocker | Operations | Rows |
|---|---|---|
| SQL functions / expressions in filter, order or grouping (json_extract, CASE, printf) | 6 | T13, T14, T15, T16, T17, T20 |
| `IS NULL` / `IS NOT NULL` test in a row-selecting filter | 4 | T13, T14, T15, T16 |
| `GROUP BY` | 4 | T13, T14, T15, T17 |
| NEW: table-less SELECT of an expression | 3 | T5, T8, T19 |
| caller-supplied SQL text | 2 | P1, T5 |
| PRAGMA | 2 | P2, T7 |
| Aggregate other than count (`MIN`, `MAX`, `SUM`) | 2 | T13, T17 |
| `DISTINCT` under a filter | 2 | T14, T18 |
| `DELETE ... WHERE` non-key, without a LIMIT (includes delete-all) | 1 | T1 |
| Subquery / `EXISTS` / CTE | 1 | T19 |
| Engine-assigned id (no declared key, implicit rowid) | 1 | T22 |
| NEW: ATTACH (second database on one connection) | 1 | T4 |

Production-only view: caller-supplied SQL text 1 (P1), PRAGMA 1 (P2). Every test row T1 to T20 also reaches SQLite as caller SQL through P1; that is counted once, at P1, not on each test row.

### 6. `atm-query-python`: the Python-facing interface

#### Module and names

- Python module `atm_query` (`Cargo.toml:15`, `pyproject.toml:20`, `src/lib.rs:140-141`). It exports exactly three names (`src/lib.rs:142-144`): the function `open_readonly`, the class `ReadonlyDatabase`, the exception `AtmQueryError`.
- `open_readonly(database_path=None) -> ReadonlyDatabase` (`src/lib.rs:46-55`). `database_path` is an optional `str` (`Option<String>`, `src/lib.rs:48`). Whether a `pathlib.Path` is accepted: not determined (pyo3 `String` extraction; not run).
- `ReadonlyDatabase` (`src/lib.rs:24-27`): a plain `#[pyclass]` with no `#[new]`, so it has no Python constructor; the only way to get one is `open_readonly`. It has one method, `query` (`src/lib.rs:29-44`). No `close`, no context-manager methods, no cursor, no `execute`, no iteration, no schema or table-listing helper.
- `ReadonlyDatabase.query(sql, parameters=None) -> list[dict]` (`src/lib.rs:31-36`; the `None` default comes from the `Option` type, there is no explicit signature attribute on it).

#### How the database is chosen

- By file path only. With no argument the path is `<home>/.atm/db/mail.db` (`src/lib.rs:57-65`); if the home directory is unknown it falls back to `./.atm/db/mail.db` (`src/lib.rs:59`). `ATM_HOME` is deliberately not consulted (`src/lib.rs:60-61`, `README.md:21`).
- No connection object, URL or DSN is accepted; there is no way to pass an existing connection.
- `open_readonly` opens nothing. `open_analyst_query_store` only stores the path and always returns `Ok` (`rusqlite/analyst_query.rs:30-34`, `:192-198`). A new SQLite connection is opened on every `query` call (`rusqlite/analyst_query.rs:210`), so a missing or unreadable database surfaces at the first `query`, not at `open_readonly`.

#### SQL text and parameters

- The caller passes SQL text: `sql: &str` goes unchanged to `connection.prepare(sql)` (`src/lib.rs:34`, `:40`; `rusqlite/analyst_query.rs:255`). This is the whole query surface; there is no typed query builder.
- One statement per call. A hand-written scanner rejects any non-whitespace, non-comment text after the first `;` outside quotes and comments (`rusqlite/analyst_query.rs:209`, `:382-430`), and rejects an unterminated block comment (`:391-396`). A trailing `;` and a trailing line comment are accepted (tests at `src/lib.rs:302-307`).
- Parameters: an optional Python `tuple` (`Option<Bound<PyTuple>>`, `src/lib.rs:35`), bound positionally with `params_from_iter` (`rusqlite/analyst_query.rs:266-268`). A `list` or `dict` is not accepted by the signature; the exact exception pyo3 raises for one: not determined (not run). Named parameters (`:name`) with a mapping are not supported by the signature; whether `:name` placeholders bind by position from the tuple: not determined.
- Accepted parameter value types, tried in this order: `None`, `int` (as i64), `float`, `str`, `bytes` (`src/lib.rs:74-89`). Anything else raises `ValueError("ATM analyst parameters must be null, int, float, str, or bytes")` (`src/lib.rs:90-92`). How `bool`, an `int` outside the i64 range, or a list of small ints convert: not determined (depends on pyo3 extraction; not run).

#### Row type returned

- A Python `list` of `dict`, one dict per row, keyed by column name as reported by SQLite (`src/lib.rs:95-108`; names from `rusqlite/analyst_query.rs:262-265`). All rows are materialised before returning; there is no streaming or cursor.
- Values are `None`, `int`, `float`, `str`, `bytes` (`src/lib.rs:110-118`), mapped from SQLite NULL, INTEGER, REAL, TEXT, BLOB (`rusqlite/analyst_query.rs:330-338`). No typed row class, no column metadata, no decltypes.
- Two result columns with the same name collapse into one dict entry, the later one winning: this follows from `mapping.set_item(name, ..)` at `src/lib.rs:103`; not run.

#### Read-only enforcement

Five layers, all in `atm-storage-rusqlite` (the Python crate imports no SQLite, `src/lib.rs:3-4`, `Cargo.toml:21-24`):

1. The connection is opened `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX` (`rusqlite/analyst_query.rs:217-220`).
2. `PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA defensive=ON;` (`rusqlite/analyst_query.rs:225`).
3. An authorizer (`rusqlite/analyst_query.rs:230`, `:348-369`) allows: column reads of `decomposed_messages`, `sqlite_master`, `sqlite_schema`, and any read made through the `decomposed_messages` view; `SELECT`; recursive CTEs; every SQL function except `load_extension`; `PRAGMA table_info` / `table_xinfo` with no value. Everything else is denied, including reads of base tables, writes, DDL, transactions and ATTACH.
4. After prepare, `statement.readonly()` must be true (`rusqlite/analyst_query.rs:256-261`).
5. The single-statement scanner above.

Consequences worth stating: a caller can read `sqlite_master` / `sqlite_schema` (so the schema text of every object is readable), can run table-less SELECTs, and can call any built-in SQL function. Which statement text reaches the `PRAGMA table_info` allowance with `pragma_value: None`: not determined.

#### Limits

All three are fixed constants in the Python crate; the caller cannot change them (`src/lib.rs:15-17`, passed at `src/lib.rs:40`).

| Limit | Value | How enforced |
|---|---|---|
| Rows | 10,000 (`src/lib.rs:15`) | An error, not truncation, when a row beyond the 10,000th arrives (`rusqlite/analyst_query.rs:282-287`). Exactly 10,000 rows succeed. |
| Result bytes | 8 MiB (`src/lib.rs:16`) | Sum of text and blob lengths only; integers, reals and NULLs count 0 (`rusqlite/analyst_query.rs:340-346`). Error when the running sum exceeds the limit (`:304-310`). |
| Time | 3 seconds (`src/lib.rs:17`) | A SQLite progress handler checked every 1,000 VM steps interrupts the statement when the elapsed time passes the budget (`rusqlite/analyst_query.rs:238-246`). Clock starts when the handler is installed, after the connection is open. |

No busy-timeout is set on the connection. The GIL is not released around the query: there is no `detach` / `allow_threads` call in `src/lib.rs:31-43`.

#### Errors

- Every storage error becomes `atm_query.AtmQueryError`, a direct subclass of `Exception` (`src/lib.rs:22`), with three attributes set on the instance: `code` (stable string), `message`, `cause` (string or `None`) (`src/lib.rs:120-138`). The error's recovery text is not copied to Python.
- Codes seen in source: SQLite failures, open failures and budget interrupts use `AtmError::mailbox_read` (`rusqlite/analyst_query.rs:222`, `:227`, `:231`, `:243`, `:317`), whose code string is `ATM_MAILBOX_READ_FAILED` (`crates/atm-error/src/error_codes.rs:298`; asserted at `src/lib.rs:178`). Row-budget, byte-budget, not-read-only and more-than-one-statement rejections use `AtmError::validation_with_recovery` (`rusqlite/analyst_query.rs:257`, `:283`, `:306`, `:392`, `:465`), which is `AtmErrorCode::MessageValidationFailed` (`crates/atm-storage/src/error.rs:395-400`); its string form: not determined (not looked up).
- A bad parameter value raises the built-in `ValueError` (`src/lib.rs:90`), not `AtmQueryError`.

#### How the wheel is built

- Rust side: package `atm-query-python`, lib name `atm_query`, `crate-type = ["cdylib", "rlib"]`, `publish = false` for crates.io (`Cargo.toml:2-4`, `:14-16`). Dependency `pyo3 = "0.29"` with no features of its own (`Cargo.toml:22`); the crate feature `extension-module = ["pyo3/extension-module"]` (`Cargo.toml:18-19`). No `abi3` feature is declared in this crate (the only `abi3` feature in the workspace is in `crates/atm-graft-python/Cargo.toml:23-27`).
- Python side: build backend `maturin`, `requires = ["maturin>=1.7,<2.0"]` (`pyproject.toml:1-3`); `[tool.maturin] module-name = "atm_query"`, `features = ["extension-module"]` (`pyproject.toml:19-21`). Distribution name `atm-query`, version `1.6.5`, `requires-python = ">=3.9"` (`pyproject.toml:6-10`). No Python source files; the module is the native extension only.
- CI: built with `PyO3/maturin-action`, `maturin-version: v1.14.1`, Rust `1.94.1`, `args: --release --locked --compatibility pypi -i <interpreter>` from `crates/atm-query-python` (`.github/workflows/ci.yml:610-620`); interpreter is `python3.11` on the Linux and macOS legs and `python` on Windows (`ci.yml:535-574`). The smoke test only imports the module (`ci.yml:641`, `:655`). The step "Verify abi3 artifact metadata" checks the `atm_graft` wheel only (`ci.yml:628-633`); whether the `atm-query` wheel ends up abi3 or CPython-version-specific: not determined (no wheel was built or inspected; the crate declares no abi3 feature).
- Release manifest: wheel artifact `atm-query-wheel`, package `atm-query`, `publish = "pypi"` (`release/publish-artifacts.toml:192-196`); distribution with sdist and wheels for ubuntu, macos, windows (`release/publish-artifacts.toml:212-217`). Whether it has actually been published to PyPI: not determined. `Cargo.toml:3` says the binding "is not part of the current public release surface", which disagrees with `publish = "pypi"` in the manifest; not resolved here.

### 7. Not covered

- Nothing was built or run: no `cargo test`, no `maturin build`, no Python import. All Python-side behaviour is read from Rust source.
- `docs/atm-query-surface.md` (80 lines, the documented query surface) was not read beyond three matched lines; documented claims were not compared with the code.
- `docs/plans/phase-an/fixtures/queries/expected-results.json` and the three non-SQL fixtures included by tests (`task-assignment.xml.j2`, `qa-report.xml.j2`, `claude_inbox_tmpfile_parser.py`, `src/lib.rs:578-604`) were not read; they are not SQL sent to the store.
- The `decomposed_messages` view definition was read only at `template_catalog_schema.rs:31-57`; its own operations (join, `json_each` subqueries) are not given rows here.
- The `AnalystQueryStore` implementation was read in full (`rusqlite/analyst_query.rs`), but its two in-crate tests (`:482-510`) are not listed; they send no SQL through the Python crate.
- `MessageStore` / `RosterStore` trait definitions in `crates/atm-storage` were not read, so the proof crate's coverage of each trait is not determined.
- The existing-row references in the section 4 table come from the existing inventory's own method attributions (rows 1-15 and 64-68), not from a fresh read of the SQLite stores.
- pyo3 conversion edge cases (`bool`, big ints, `Path`, list parameters, exception type for a non-tuple) are not determined.
- Other Python-facing crates in the workspace (`crates/atm-graft-python`, `crates/hermes-atm`) were not opened; whether they perform storage operations is not determined.
- T22's blocker name is a judgement: the existing inventory has no "table declares no key" name for a write; "Engine-assigned id" is the nearest.

# Part 4: `sc-cron`, `sc-runtime-db-sqlite` and sc-agent's run-time SQL callers

Companion to `docs/plans/phase-f/storage-design/operation-inventory.md`. Same table format, verdict words and blocker names.

Port set judged against: `read(key)`, `read_all()`, `write(row)`, `read_where(filter, order, limit)` (filter = AND of `=`,`<`,`<=`,`>`,`>=`,`IN`; one order column; limit required), `delete(key)`, `count(filter)`, `transaction`. Composite keys are supported. No SQL text on the port.

Method: read-only. Nothing was built, run or checked out. Verdicts are my reading of the SQL, not a test.

### Totals

| Area | Commit | Operations | Expressible | CANNOT | Schema | Other |
|---|---|---|---|---|---|---|
| 1. sc-runtime: `sc-cron`, `sc-cron-commands`, `sc-runtime-db-sqlite` | c223744 (worktree `design/storage-gh3i`) | 39 | 15 | 11 | 13 | 0 |
| 2. sc-agent: callers outside `sc-agent-sqlite` | 7994c8f8 | 12 | 0 by a listed method; 3 by a composition (class B of the existing inventory) | 5 | 3 | 1 (connection open, no SQL) |

Area 1 split: `sc-cron` run-time 19 (13 expressible, 6 CANNOT), `sc-cron` schema 13, `sc-runtime-db-sqlite` 7 (2 expressible, 5 CANNOT), `sc-cron-commands` 0. Test-only rows are listed separately and are in no total.

Area 2: if the class B compositions are rejected, 0 expressible and 8 CANNOT.

Finding that contradicts the existing inventory: its option table says option A "covers Cron". For sc-cron's own SQLite store that does not hold. "Active" is spelled `ended_at IS NULL` in 4 run-time statements (list, count, two page queries), and a new schedule gets its id from `AUTOINCREMENT`.

---

## Area 1: sc-cron (sc-runtime)

Worktree `/Users/randlee/github/sc-runtime-worktrees/design/storage-gh3i`, `git rev-parse --short HEAD` = `c223744`. Paths are relative to `crates/`. The line is the first line of the SQL string unless noted.

One table, `sc_cron_schedule`: key `id INTEGER PRIMARY KEY AUTOINCREMENT`, `name TEXT NOT NULL UNIQUE` (`sc-cron/src/sqlite.rs:51-76`). So `name = ?` selects at most one row but is not the key.

Rules applied, as in the existing inventory: guards on one row chosen by key (`generation = ?`, `ended_at IS NULL`, `enabled = 1`) are checked in memory in `transaction: read + write`; `(?2 IS NULL OR name = ?2)` on a bound parameter is an optional filter, not a column test; a column `IS NULL` test that selects rows is a CANNOT.

### 1.1 `ScheduleStore` trait

Trait at `sc-cron/src/store.rs:35`. Only non-test implementor: `SqliteScheduleStore` (`sc-cron/src/sqlite.rs:307`). Other implementors are test doubles with no SQL (`sc-cron/src/store.rs:238`, `sc-cron/tests/common/mod.rs:222`, `tests/worker.rs:266`, `tests/observability.rs:73`).

| Method | Trait line | SQLite impl line | SQL it runs (table rows below) |
|---|---|---|---|
| `operation_support` | `store.rs:37` | `sqlite.rs:308` | none |
| `with_operation_context` | `store.rs:45` | `sqlite.rs:312` | none; installs connection callbacks (section 1.6) |
| `query` | `store.rs:62` (default: unsupported, no storage call) | `sqlite.rs:341` | rows 2, 3, 4 |
| `limits` | `store.rs:77` | `sqlite.rs:395` | none |
| `create` | `store.rs:95` | `sqlite.rs:399` | rows 5, 6, 7, 8 or 9, 10 |
| `get` | `store.rs:102` | `sqlite.rs:419` | row 10 |
| `list_active` | `store.rs:114` | `sqlite.rs:426` | row 11 |
| `record_run` | `store.rs:124` | `sqlite.rs:477` | row 12 |
| `set_next` | `store.rs:142` | `sqlite.rs:493` | row 13 |
| `stop` | `store.rs:154` | `sqlite.rs:508` | row 14 |
| `set_enabled` | `store.rs:171` | `sqlite.rs:527` | row 15 |
| `disable` | `store.rs:180` | `sqlite.rs:543` | row 16 |
| `set_enabled_many` | `store.rs:197` | `sqlite.rs:562` | rows 17, 18 |
| `replace_and_set_enabled` | `store.rs:218` | `sqlite.rs:579` | rows 19, 6, 7, 8 or 9, 18, 10 |

### 1.2 sc-cron run-time operations (19)

| # | Operation | Source file:line | SQL or call (shortened) | `Storage<T>` method or CANNOT | Blockers / notes |
|---|---|---|---|---|---|
| 1 | open: connection setup | `sc-cron/src/sqlite.rs:154` (busy timeout `:151`, `:170`) | `PRAGMA journal_mode = WAL`; `busy_timeout(5 s)` is an API call, not SQL | CANNOT | PRAGMA. Connection setup; the adapter would own it. Not run for the in-memory store. |
| 2 | `query`, selection All | `sc-cron/src/sqlite.rs:360` | `SELECT {COLUMNS} FROM sc_cron_schedule WHERE id > ?1 AND (1) AND (?2 IS NULL OR name = ?2) ORDER BY id LIMIT ?3` | `read_where([id > ?] plus optional [name = ?], order id, limit)` | SQL text is built with `format!` from constants (`COLUMNS` at `constants.rs:149`, selection at `sqlite.rs:354-358`); no caller text. Limit is `query.limit + 1`, `query.limit` in 1..=1000 (`sqlite.rs:342`, `constants.rs:435`). |
| 3 | `query`, selection Active | `sc-cron/src/sqlite.rs:360` (fragment `:356`) | same with `(ended_at IS NULL)` | CANNOT | `IS NULL`. Otherwise exactly `read_where`. |
| 4 | `query`, selection Ended | `sc-cron/src/sqlite.rs:360` (fragment `:357`) | same with `(ended_at IS NOT NULL)` | CANNOT | `IS NOT NULL`. Otherwise exactly `read_where`. |
| 5 | `create`: the grouping | `sc-cron/src/sqlite.rs:403` | immediate transaction around rows 6, 7, 8 or 9, 10; commit `:413` | `transaction` | The grouping is expressible; rows 7 and 8 inside it are not. |
| 6 | find a schedule by name (`upsert_schedule`) | `sc-cron/src/sqlite.rs:635` | `SELECT id, generation, ended_at IS NULL FROM sc_cron_schedule WHERE name = ?1` | `read_where([name = ?], order id, limit 1)` inside the transaction | `ended_at IS NULL` is in the projection only; compute it from the row. |
| 7 | row-limit check (`reserve_new_row`) | `sc-cron/src/sqlite.rs:684` | `SELECT COUNT(*) FROM sc_cron_schedule WHERE ended_at IS NULL` | CANNOT | `IS NULL`. Otherwise `count`. Runs only when the embedder set a row ceiling (`:679`). |
| 8 | insert a new schedule | `sc-cron/src/sqlite.rs:782` (id read at `:802`) | `INSERT INTO sc_cron_schedule (generation, name, ... 13 columns, no id) VALUES (1, ?1..?12)`; then `last_insert_rowid()` | CANNOT | Engine-assigned id (`AUTOINCREMENT`, `sqlite.rs:52`). The returned id is the schedule's identity for every later call. |
| 9 | rewrite a row (restart ended, or replace active) | `sc-cron/src/sqlite.rs:828` | `UPDATE sc_cron_schedule SET generation = ?2, {12 more columns}, last_run_at = NULL, last_outcome = NULL, ended_at = NULL, stop_reason = NULL WHERE id = ?1` | `transaction: read + write` | Sets every column except `id` and `name`. Expressible only as read + write inside the transaction (row 6 read only 3 columns). |
| 10 | read one schedule (`select_one`; used by `get`, `create`, `replace_and_set_enabled`) | `sc-cron/src/sqlite.rs:894` | `SELECT {COLUMNS} FROM sc_cron_schedule WHERE id = ?1` | `read(key)` | |
| 11 | `list_active` | `sc-cron/src/sqlite.rs:433` | `SELECT {COLUMNS} FROM sc_cron_schedule WHERE ended_at IS NULL ORDER BY created_at, id` | CANNOT | `IS NULL`. Also no LIMIT in the SQL, and two order columns (sortable in memory because there is no LIMIT). The worker's reload uses this. |
| 12 | `record_run` | `sc-cron/src/sqlite.rs:485` | `UPDATE ... SET last_run_at = ?3, last_outcome = ?4 WHERE id = ?1 AND generation = ?2 AND ended_at IS NULL`; returns whether 1 row changed | `transaction: read + write` | Update of some columns of one row by key; guards checked in memory. Today it is one autocommit statement (`guarded_update`, `sqlite.rs:251`). |
| 13 | `set_next` | `sc-cron/src/sqlite.rs:500` | `UPDATE ... SET next_run_at = ?3 WHERE id = ?1 AND generation = ?2 AND ended_at IS NULL AND enabled = 1` | `transaction: read + write` | Same. |
| 14 | `stop` | `sc-cron/src/sqlite.rs:519` | `UPDATE ... SET ended_at = ?3, stop_reason = ?4, next_run_at = NULL WHERE id = ?1 AND generation = ?2 AND ended_at IS NULL` | `transaction: read + write` | Same. |
| 15 | `set_enabled` | `sc-cron/src/sqlite.rs:532` | `UPDATE ... SET enabled = ?2 WHERE name = ?1 AND ended_at IS NULL`; returns whether 1 row changed | `transaction: read_where([name = ?], limit 1) + write` | As written it is an UPDATE by a non-key filter; `name` is UNIQUE so it is one row, and `ended_at` is checked in memory. |
| 16 | `disable` | `sc-cron/src/sqlite.rs:551` | `UPDATE ... SET enabled = 0, last_run_at = ?3, last_outcome = ?4 WHERE id = ?1 AND generation = ?2 AND ended_at IS NULL` | `transaction: read + write` | Same as row 12. |
| 17 | `set_enabled_many`: the grouping | `sc-cron/src/sqlite.rs:565` | immediate transaction around row 18 per name; rolls back when a name is missing (`:569`) | `transaction` | |
| 18 | set one flag in a list (`set_flags`) | `sc-cron/src/sqlite.rs:723` | same UPDATE as row 15, once per name | `transaction: read_where([name = ?], limit 1) + write`, per name | Same remark as row 15. |
| 19 | `replace_and_set_enabled`: the grouping | `sc-cron/src/sqlite.rs:595` | immediate transaction around rows 6, 7, 8 or 9, 18, 10 | `transaction` | Rows 7 and 8 inside it are not expressible. |

Expressible 13 (rows 2, 5, 6, 9, 10, 12, 13, 14, 15, 16, 17, 18, 19). CANNOT 6 (rows 1, 3, 4, 7, 8, 11).

`guarded_update` (`sqlite.rs:235-256`) takes SQL as a parameter, but all four callers pass string constants in the same file (rows 12, 13, 14, 16). No sc-cron code accepts SQL text from outside the crate.

### 1.3 sc-cron schema statements (13): "schema (migration library)"

All run once at open, inside `init_schema` (`sc-cron/src/sqlite.rs:260-305`) or `schema_check::validate` (`sc-cron/src/sqlite_schema.rs:14-32`).

| # | Operation | Source file:line | SQL or call (shortened) | Verdict | Notes |
|---|---|---|---|---|---|
| S1 | schema transaction | `sc-cron/src/sqlite.rs:262` (commit `:303`) | immediate transaction around S2..S13 | schema (migration library) | |
| S2 | read schema version | `sc-cron/src/sqlite.rs:265` | `PRAGMA user_version` | schema (migration library) | |
| S3 | refuse a file with other tables | `sc-cron/src/sqlite.rs:271` | `SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'` | schema (migration library) | Uses `LIKE`, catalog table. |
| S4 | create the table | `sc-cron/src/sqlite.rs:51` (run at `:287`) | `CREATE TABLE sc_cron_schedule (...)`, text built with `format!` from size constants | schema (migration library) | |
| S5 | write schema version | `sc-cron/src/sqlite.rs:290` | `PRAGMA user_version = 1` | schema (migration library) | |
| S6 | probe savepoint | `sc-cron/src/sqlite_schema.rs:23`, `:27` | `SAVEPOINT sc_cron_schema_probe`; `ROLLBACK TO ...; RELEASE ...` | schema (migration library) | |
| S7 | column check | `sc-cron/src/sqlite_schema.rs:35` | `PRAGMA table_info(sc_cron_schedule)` | schema (migration library) | |
| S8 | default-value check | `sc-cron/src/sqlite_schema.rs:62` | `SELECT CAST(({expression}) AS TEXT)`; `{expression}` is the default text read back from the database | schema (migration library) | SQL built from database content, not from a caller. |
| S9 | unique index list | `sc-cron/src/sqlite_schema.rs:73` | `SELECT name FROM pragma_index_list('sc_cron_schedule') WHERE "unique" = 1 AND partial = 0` | schema (migration library) | |
| S10 | index columns | `sc-cron/src/sqlite_schema.rs:79` | `SELECT name FROM pragma_index_info(?1) ORDER BY seqno` | schema (migration library) | |
| S11 | probe name free | `sc-cron/src/sqlite_schema.rs:94` | `SELECT 1 FROM sc_cron_schedule WHERE name = ?1` | schema (migration library) | |
| S12 | probe insert | `sc-cron/src/sqlite_schema.rs:107` (id at `:108`) | `INSERT INTO sc_cron_schedule (8 columns) VALUES (...)`; `last_insert_rowid()` | schema (migration library) | Rolled back by S6. |
| S13 | probe CHECK constraints | `sc-cron/src/sqlite_schema.rs:137` | `UPDATE sc_cron_schedule SET {update} WHERE id = ?1`, 14 built variants (`:109-133`), each must fail | schema (migration library) | Uses `hex(zeroblob(n))`, `replace`. |

### 1.4 sc-runtime-db-sqlite (7)

A generic single-writer thread. It has no fixed row SQL of its own; its public surface takes SQL text. No crate in the workspace calls it outside its own tests (search for `SqliteWriter` and `sc-runtime-db-sqlite` found only `Cargo.toml:11` and a dependency-list test at `sc-transport/tests/dependencies.rs:13`).

| # | Operation | Source file:line | SQL or call (shortened) | `Storage<T>` method or CANNOT | Blockers / notes |
|---|---|---|---|---|---|
| W1 | connection setup | `sc-runtime-db-sqlite/src/batch.rs:202` (busy timeout `:201`) | `PRAGMA foreign_keys = ON` | CANNOT | PRAGMA. Adapter-owned. |
| W2 | connection setup | `sc-runtime-db-sqlite/src/batch.rs:205` | `PRAGMA journal_mode = WAL` | CANNOT | PRAGMA. Adapter-owned. |
| W3 | batch transaction | `sc-runtime-db-sqlite/src/batch.rs:213` (commit `:250`) | one `BEGIN IMMEDIATE` per batch of queued jobs from several callers, one commit | `transaction` | The shared commit across callers is an implementation choice, not a different result per caller. |
| W4 | savepoint per group, replay per job | `sc-runtime-db-sqlite/src/batch.rs:257`, `:287-305` | contiguous `execute` jobs share a savepoint; on a failure each job is replayed in its own savepoint, the failed one alone is rolled back | CANNOT | Nested SAVEPOINT (roll back one operation, keep the rest of the transaction). |
| W5 | `SqliteWriter::execute(sql, params) -> u64` | `sc-runtime-db-sqlite/src/writer.rs:145`; run at `batch.rs:308-316` | any caller statement that returns no rows | CANNOT | Caller-supplied SQL. Returns the affected-row count. |
| W6 | `SqliteWriter::transaction(body)` | `sc-runtime-db-sqlite/src/writer.rs:182`; savepoint at `batch.rs:45-48` | caller body run alone on the writer thread, atomically | `transaction` | The grouping is expressible; its statements (W7) are not. |
| W7 | `WriterConn::execute(sql, params) -> u64` | `sc-runtime-db-sqlite/src/conn.rs:31` | any caller statement inside a W6 body; rows are never returned (`conn.rs:9-12`) | CANNOT | Caller-supplied SQL. Returns the affected-row count. |

### 1.5 sc-cron-commands

No SQL and no rusqlite use. A search of `crates/sc-cron-commands/src` and `tests` for `rusqlite`, `SELECT`, `INSERT`, `execute(`, `prepare(`, `query_row` found only the `Executor::execute(request, deadline)` trait method (`src/contract.rs:60`, `src/executor.rs:89`), which is not a SQL call. 0 operations.

### 1.6 Blocker count, Area 1 (non-test, non-schema rows; a row can count twice)

| Missing feature | Count | Rows |
|---|---|---|
| `IS NULL` / `IS NOT NULL` test in a row-selecting filter | 4 | 3, 4, 7, 11 (all on `ended_at`) |
| PRAGMA | 3 | 1, W1, W2 |
| Caller-supplied SQL text | 2 | W5, W7 |
| Affected-row count returned to the caller | 2 | W5, W7 |
| Engine-assigned id | 1 | 8 |
| Nested SAVEPOINT | 1 | W4 |
| Unbounded read where `read_where` requires a limit | 1 | 11 (already a CANNOT for `IS NULL`) |

Not used by sc-cron run-time SQL: `!=`, `OR` on columns, `LIKE`, join, subquery, SQL function, several order columns with LIMIT, delete of any kind (no `DELETE` statement exists), update by a filter that selects several rows.

Things the store does that the port set neither includes nor excludes (not counted):

- Cooperative cancellation on the connection: interrupt handle, busy handler, progress handler every 64 VM steps, a commit hook that can veto the commit, a rollback hook (`sc-cron/src/sqlite_scope.rs:251-303`). Results are reported as a transaction outcome, and an indeterminate outcome quarantines the connection (`sc-cron/src/sqlite.rs:333-337`, `sqlite_scope.rs:200-206`).
- Updates that report "changed or not" (rows 12 to 16, 18).
- Corrupt-row handling: `list_active` skips a row it cannot decode and keeps the others (`sc-cron/src/sqlite.rs:465-472`). A `read_where` that fails the whole call on one bad row would change behaviour.
- A row ceiling enforced inside the insert transaction (row 7, `sqlite.rs:678-695`).

### 1.7 Test-only SQL with a distinct shape (not in totals)

| # | Operation | Source file:line | SQL (shortened) | Verdict | Blockers / notes |
|---|---|---|---|---|---|
| T1 | test: corrupt every row | `sc-cron/tests/sqlite_store.rs:607`, `:625`; `tests/hook_environment/model.rs:242` | `UPDATE sc_cron_schedule SET enabled = 2` (no WHERE) | CANNOT | Update by filter (all rows). |
| T2 | test: read one column | `sc-cron/tests/sqlite_store.rs:202`; `tests/hook_environment/model.rs:235` | `SELECT created_at FROM sc_cron_schedule` | `read_all` | |
| T3 | test: flag of an active name | `sc-cron/tests/sqlite_store.rs:733` | `SELECT enabled FROM sc_cron_schedule WHERE name = ?1 AND ended_at IS NULL` | CANNOT as written | `IS NULL`; one row by a UNIQUE column, so `read_where([name = ?], limit 1)` plus an in-memory check gives the same result. |
| T4 | test: two flags in one snapshot | `sc-cron/tests/sqlite_store.rs:756` | `SELECT (SELECT enabled ... WHERE name = ?1), (SELECT enabled ... WHERE name = ?2)` | CANNOT as written | Subquery. Two `read_where` in one read transaction give the same result. |
| T5 | test: long-running statement to interrupt | `sc-cron/src/sqlite_cooperative_tests.rs:588` | `WITH RECURSIVE numbers(n) AS (...) SELECT sum(n) FROM numbers` | CANNOT | Subquery / CTE; aggregate other than count; no table. |
| T6 | test: peer holds the write lock | `sc-cron/src/sqlite_cooperative_tests.rs:567`, `:612` | `BEGIN IMMEDIATE` ... `ROLLBACK` on a second connection | `transaction` | |
| T7 | test: planted trigger | `sc-cron/tests/sqlite_store.rs:943`, `:964` | `CREATE TRIGGER ... BEFORE UPDATE OF enabled ... RAISE(ABORT)` | schema (migration library) | |
| T8 | test: foreign table, version tamper, incompatible table | `sc-cron/tests/sqlite_store.rs:679`, `:692`, `:696`; `tests/hook_environment/model.rs:240`, `:249` | `CREATE TABLE other_table`; `PRAGMA user_version`; `pragma_table_info` | schema (migration library) | |
| T9 | test: rusqlite hook probe | `sc-cron/src/consumer_contract.rs:443`, `:450`, `:458` | `CREATE TABLE probe (id INTEGER)`; `INSERT INTO probe VALUES (1)`; `SELECT COUNT(*) FROM probe` | schema; CANNOT; `count` | The table has no key, so the insert has no `write` form. |
| T10 | test (writer crate): engine id | `sc-runtime-db-sqlite/src/batch.rs:412` | `INSERT INTO observed DEFAULT VALUES` | CANNOT | Engine-assigned id. |
| T11 | test (writer crate): keyed insert, ordered read, count, journal mode | `sc-runtime-db-sqlite/src/tests.rs:171`, `:79`, `:536`, `:420` | `INSERT INTO item (id, name) VALUES (?1, ?2)`; `SELECT name FROM item ORDER BY id`; `SELECT COUNT(*) FROM child`; `PRAGMA journal_mode` | insert in a `transaction`; `read_all`; `count`; CANNOT (PRAGMA) | All passed through W5 / W7 or a side connection. |

Test statements with the same shape as a run-time row were left out: by-key or by-name single-column UPDATE (`sc-cron/src/sqlite.rs:1115`, `tests/sqlite_store.rs:116`, `:658`, `tests/observability_components.rs:43`), an insert without an id (`tests/sqlite_store.rs:171`), and the DDL in `sc-runtime-db-sqlite/src/tests.rs`.

---

## Area 2: sc-agent run-time SQL callers outside `sc-agent-sqlite`

Repository `/Users/randlee/github/sc-agent` at `7994c8f8e2101ba649177f638aa7234cc989ec3a`, read with `git show` and `git grep` only. Paths are relative to that commit.

The four entry points that take caller SQL (existing inventory rows 4, 5, 6, 15): `Db::execute` (`crates/sc-agent-sqlite/src/lib.rs:314`), `Db::execute_batch` (`:344`), `Db::query` (`:324`), `SessionLogReader::query` (trait `crates/sc-agent-types/src/lib.rs:667-669`, implementation `crates/sc-agent-sqlite/src/log.rs:209`). A fifth, `Db::register_schema` (`lib.rs:360`), takes caller DDL.

Result of the search: every non-test caller of those entry points outside the SQLite crate is in one file, `crates/sc-agent-py/src/decidr.rs`, plus one fixed-SQL call in `crates/sc-llm/src/lib.rs`. No Python file in the product opens the database itself (section 2.4).

### 2.1 Operations (12)

"Where the SQL comes from": constant = a string constant in the repository; user = text supplied at run time by the Python caller.

| # | Operation | Source file:line | SQL or call (shortened) | SQL text from | `Storage<T>` method or CANNOT | Blockers / notes |
|---|---|---|---|---|---|---|
| 1 | Python `Database.execute(sql, params=None)` | `crates/sc-agent-py/src/decidr.rs:606-624` (call `:615`) | `Db::execute(Statement{sql, params})`: one statement in an immediate transaction; returns the affected-row count as a JSON number (`:622`) | user | CANNOT | Caller-supplied SQL. Affected-row count. No call with fixed SQL anywhere in the repository. |
| 2 | Python `Database.execute_batch(statements)` | `crates/sc-agent-py/src/decidr.rs:625-642` (call `:640`) | `Db::execute_batch([Statement])`: list of `(sql, params)` tuples, all-or-nothing | user | CANNOT | Caller-supplied SQL. |
| 3 | Python `Database.query(sql, params=None)` | `crates/sc-agent-py/src/decidr.rs:643-661` (call `:652`) | `Db::query(Statement)`: any statement SQLite reports read-only; returns rows | user | CANNOT | Caller-supplied SQL. |
| 4 | Python `Database.register_schema(owner, version, create, *, upgrades=None)` | `crates/sc-agent-py/src/decidr.rs:570-605` (call `:594`; statements built without parameters at `:528-535`) | `Db::register_schema`: create statements and `(from, to, [sql])` upgrade steps | user | schema (migration library) | The create and upgrade lists are caller SQL text and may hold any statement, not only DDL. |
| 5 | Python `Reader.query(sql, params=None, versions=None)` | `crates/sc-agent-py/src/decidr.rs:728-762` (query built `:746-753`, sent `:705-706`) | `SessionLogReader::query(ReadQuery{sql, params, versions})` | user | CANNOT | Caller-supplied SQL. This is the shipped raw-query interface (section 2.3). |
| 6 | Python `Reader.session(session_id)` | `crates/sc-agent-py/src/decidr.rs:763-772`; query built `crates/sc-agent-types/src/lib.rs:638-640`, `:648-657`; SQL `crates/sc-agent-schema/src/lib.rs:9-15` + `session_record.sql:1-22` | `SELECT json(CASE WHEN json_valid(...) ... THEN json_object(...) END) AS record FROM responses r JOIN messages m ON m.request_sha256 = r.request_sha256 WHERE r.session_id = ?1` | constant | class B composition: `transaction(read-only): read_where(responses, [session_id = ?], order insert_seq, limit 1) + read(messages, request_sha256)`, JSON checks and shaping in the caller | As written: join; SQL function. `IS NULL` and `OR` appear only in the projection. `session_id` is UNIQUE, not the key. Same SQL as existing inventory row 16. |
| 7 | Python `Reader.run(run_id)` | `crates/sc-agent-py/src/decidr.rs:773-782`; built `crates/sc-agent-types/src/lib.rs:644-646`; SQL `crates/sc-agent-schema/src/lib.rs:18-39` | one row of `runs` by key, `EXISTS(SELECT 1 FROM run_ends ...)`, correlated `SELECT json_group_array(json_object(...) ORDER BY e.entry_seq) FROM run_entries e LEFT JOIN responses r ON (2 columns) LEFT JOIN messages m ... WHERE e.run_id = u.run_id` | constant | class B composition, now that composite keys exist: `read(runs)` + `read(run_ends)` + `read_where(run_entries, [run_id = ?, entry_seq > last], order entry_seq, limit N)` paged + per entry `read_where(responses, [session_id = ?, request_sha256 = ?], limit 1)` + `read(messages)`, in one read-only transaction | As written: join; subquery; SQL function; aggregate other than count (`json_group_array`); unbounded read (no LIMIT on entries). The existing inventory (row 17) had this as CANNOT only because `run_entries` has the composite key `(run_id, entry_seq)`. |
| 8 | Rust `sc-llm` session continuation | `crates/sc-llm/src/lib.rs:157` | `reader.query(&ReadQuery::session(id), cancel)`: same SQL as row 6 | constant | class B composition, as row 6 | Join; SQL function. The only non-test Rust caller of `SessionLogReader::query` outside the SQLite and Python crates. |
| 9 | Python `database(root)`: create and register | `crates/sc-agent-py/src/decidr.rs:675` | `sc_agent_sqlite::session_log(&path)`: creates the directory and file, registers the core schema (`crates/sc-agent-sqlite/src/log.rs:153-174`), result dropped | constant | schema (migration library) | |
| 10 | Python `database(root)`: open the writer handle | `crates/sc-agent-py/src/decidr.rs:677-680` | `Db::open`: `PRAGMA foreign_keys = ON`, `PRAGMA journal_mode=WAL` (`crates/sc-agent-sqlite/src/lib.rs:288`, `:292`) | constant | CANNOT | PRAGMA. Adapter-owned. Same statements as existing inventory rows 1, 2. |
| 11 | Python `reader(root)`: open the read-only handle | `crates/sc-agent-py/src/decidr.rs:794` | `sc_agent_sqlite::session_reader(&path)`: open with read-only flags, zero busy timeout, authorizer (`crates/sc-agent-sqlite/src/log.rs:246-266`) | none | no storage operation (connection open, no SQL statement) | Counted under "Other". |
| 12 | Rust composition root opens the session log | `crates/sc-agent-root/src/lib.rs:108-109` | `sc_agent_sqlite::session_log(root.join(SESSION_DB_PATH))` | constant | schema (migration library) | Also opens the writer connection (PRAGMAs of row 10 run inside it). |

By verdict: class B composition 3 (rows 6, 7, 8); CANNOT 5 (rows 1, 2, 3, 5, 10); schema 3 (rows 4, 9, 12); no SQL 1 (row 11). No row is a single listed method.

Not rows, because they pass no SQL: the typed `SessionLog` calls (`record_run`, `record_success`, `record_cached_entry`, `lookup_cached`, `record_run_end`) from `crates/sc-agent-types/src/lib.rs:888`, `:983`, `:1014`, `crates/sc-decision-runner/src/lib.rs:217`, `:275` and `crates/sc-llm/src/lib.rs:105`, `:114`. Their SQL is rows 7 to 13 of the existing inventory.

### 2.2 Test-only callers with a distinct SQL shape (not in totals)

| # | Operation | Source file:line | SQL | SQL text from | Verdict | Blockers / notes |
|---|---|---|---|---|---|---|
| T1 | test: reader smoke | `crates/sc-agent-root/src/lib.rs:183-190` | `SELECT 1` through `SessionLogReader::query`, no versions | constant (test) | CANNOT | No table; a SQL expression. |
| T2 | test: all sessions, oldest first | `tests/contract/test_contract.py:46-49` (run `:88`); `crates/sc-agent-py/tests/loopback.py:35-38` (run `:49`) | `SELECT r.session_id, r.repo, r.project, r.agent_role, r.result_json, m.request_json FROM responses r JOIN messages m ON m.request_sha256 = r.request_sha256 ORDER BY r.insert_seq` through Python `Reader.query` | constant (test) | class B composition: `read_all(responses)` sorted by key in memory + `read(messages)` per row | Join; unbounded read. |
| T3 | test: no session rows after a failed request | `tests/contract/test_contract.py:756` | `SELECT session_id FROM responses` through Python `Reader.query` | constant (test) | `read_all` | |

No test or product Python calls `Database.execute`, `execute_batch`, `query` or `register_schema`: `git grep` for `.execute(`, `.execute_batch(`, `database(` over `*.py` and `*.j2` at the commit finds only the stub (`crates/sc-agent-py/python/sc_agent/_native.pyi:71-89`) and the name lists in `tests/contract/test_contract.py:524` and `crates/sc-agent-py/tests/test_wheel_imports.py:39-48`.

### 2.3 Blocker count, Area 2 (non-test rows; a row can count twice)

| Missing feature | Count | Rows |
|---|---|---|
| Caller-supplied SQL text | 4 | 1, 2, 3, 5 (plus row 4, counted as schema) |
| Join | 3 | 6, 7, 8 |
| SQL function (`json`, `json_valid`, `json_object`, `json_group_array`) and `CASE` in the projection | 3 | 6, 7, 8 |
| PRAGMA | 1 | 10 |
| Subquery (`EXISTS`, correlated scalar) | 1 | 7 |
| Aggregate other than count (`json_group_array`, with `ORDER BY` inside) | 1 | 7 |
| Unbounded read where `read_where` requires a limit | 1 | 7 |
| Affected-row count returned to the caller | 1 | 1 |

Composite key is no longer a blocker for row 7.

### 2.4 The Python-facing raw-query interface sc-agent ships

There is one, and it is native: Python never opens the file. `git grep -E "import sqlite3|sqlite3\.connect"` at the commit finds only skill scripts under `.claude/`, `.codex/`, `.cursor/` (`skills/atm-bd-orchestration/scripts/bd_cache.py`, `sanity_task_close_hook.py`), which do not contain the session database path; I did not read them. The contract tests state that they read "only through the product's read path" (`tests/contract/test_contract.py:77`) and touch the file only with `Path.is_file()` (`:82`, `loopback.py:43`).

**Where it lives.** `sc_agent.decidr` re-exports `database`, `reader`, `Database`, `Reader` from the native module `sc_agent._native` (`crates/sc-agent-py/python/sc_agent/decidr.py:3-31`). They are registered at `crates/sc-agent-py/src/decidr.rs:846-847`, `:850-851` and copied to the top of `_native` at `crates/sc-agent-py/src/lib.rs:11-19`. Type stub: `crates/sc-agent-py/python/sc_agent/_native.pyi:71-96`.

**Functions and signatures** (stub `_native.pyi`; Rust signatures in `decidr.rs`):

- `reader(root: str | None = None, *, general_log: Logger | None = None, tool: str = "decidr") -> Envelope` (`_native.pyi:74-76`; `decidr.rs:785-807`). `value` is a `Reader`.
- `Reader.query(sql: str, params: list[Any] = ..., versions: dict[str, str] = ...) -> Envelope` (`_native.pyi:92-94`; `decidr.rs:728-735`).
- `Reader.session(session_id: str) -> Envelope` with a `SessionRecord` value; `Reader.run(run_id: str) -> Envelope` with a `RunRecord` value (`_native.pyi:95-96`, `:152-170`; `decidr.rs:763-782`).
- `database(root: str | None = None, *, general_log: Logger | None = None, tool: str = "decidr") -> Envelope` (`_native.pyi:71-73`; `decidr.rs:664-695`). `value` is a `Database`.
- `Database.register_schema(owner: str, version: str, create: list[str], *, upgrades: list[tuple[str, str, list[str]]] = ...)`, `Database.execute(sql: str, params: list[Any] = ...)`, `Database.execute_batch(statements: list[tuple[str, list[Any]]])`, `Database.query(sql: str, params: list[Any] = ...)`, all `-> Envelope` (`_native.pyi:78-89`; `decidr.rs:570-661`).

**How the database is located.** `store_path` (`decidr.rs:518-524`): the `root` argument if given, otherwise the repository root, joined with `.sc/sc-agent/sessions.sqlite3` (`crates/sc-agent-schema/src/constants.rs:7`). The repository root is `git rev-parse --show-toplevel` run in the current directory, falling back to the current directory (`crates/sc-agent-log/src/lib.rs:58-77`). That lookup also runs `hostname` and returns `config.repo` if it fails (`:78`, `:85-98`). There is no parameter for a full file path and no environment variable.

`reader()` does not create anything: it opens the existing file read-only and fails if it is missing (`crates/sc-agent-sqlite/src/log.rs:247-253`; asserted at `crates/sc-agent-root/src/lib.rs:179-180`). It never registers or upgrades a schema (`log.rs:236-238`). `database()` creates the directory and file and registers the core schema first (`decidr.rs:675`; `log.rs:153-174`).

**Is SQL text accepted from the caller.** Yes, on `Reader.query` and on all four `Database` methods. The string goes unchanged into `ReadQuery.sql` or `Statement.sql` (`decidr.rs:748-752`, `:616-619`, `:633-636`, `:653-656`) and to `Connection::prepare` (`crates/sc-agent-sqlite/src/lib.rs:243-245`, `:228-230`). Whether text holding more than one statement is rejected or has its tail ignored: not determined (it depends on rusqlite 0.43 `prepare`, which I did not read).

**Parameter binding.** Positional only: a Python list, bound in order with `params_from_iter` (`lib.rs:254`, `:233`). Each element is converted by Python `json.dumps` and then parsed as JSON (`decidr.rs:48-56`, `:525-527`), then mapped: `None` to NULL, `bool` to 0/1, an integer in the signed 64-bit range to INTEGER, a float to REAL, `str` to TEXT; an unsigned integer above `i64::MAX`, a list or a dict is refused with `log.sqlite_value` (`lib.rs:133-157`). A value `json.dumps` cannot encode (for example `bytes`) fails with `sc_agent.invalid_option` (`decidr.rs:33-35`, `:54`). No named parameters and no blob parameters.

**Schema-version guard.** `versions` maps an owner name to the schema version the caller expects. Each is compared with `schema_versions` inside the same read transaction, before the query runs; a mismatch returns `log.sqlite_schema` (`decidr.rs:738-745`; `log.rs:191-207`, `:219`; `lib.rs:181-191`). Omitted means no check. `Reader.session` and `Reader.run` always check the core owner (`crates/sc-agent-types/src/lib.rs:648-657`).

**Returned row type.** The envelope `{"ok": True, "value": rows}` where `rows` is a list of lists, one inner list per row, cells in SELECT order (`decidr.rs:755-761`, `json!(rows.rows)` at `:759`). Column names are read (`lib.rs:249-252`) but not returned to Python: `ReadRows.columns` is dropped (`crates/sc-agent-types/src/lib.rs:662-665`). Cells are `None`, `int`, `float` or `str`; a blob cell or a non-finite real fails the whole query with `log.sqlite_value` (`lib.rs:165-180`). There are no typed rows on this path; typed objects come only from `Reader.session` and `Reader.run`, which decode a single JSON `record` column (`crates/sc-agent-types/src/lib.rs:1356-1380`) and return `sc_agent.not_found` when no row matches (`decidr.rs:809-816`).

**Read-only enforcement.**

- `Reader`: three layers. The file is opened with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_URI | SQLITE_OPEN_NO_MUTEX` (`log.rs:247-252`). An authorizer allows only select, column read, function call and recursive select, plus transaction control while the reader itself begins or ends its own transaction; everything else is denied (`log.rs:181-190`, `:258-261`). Every query runs between `BEGIN` and `ROLLBACK` (`log.rs:214`, `:229`). The class has no write method (`decidr.rs:697`, `:726-783`).
- `Database.query`: only the check that SQLite reports the prepared statement read-only (`lib.rs:246-248`, requested at `:334`). The same handle has `execute` and `execute_batch`, which write.

**Limits.** No row limit, no result-size limit, no paging and no cap on SQL length: all rows are collected into memory (`lib.rs:256-271`). The only bounds are time and cancellation. Each call gets a deadline of now + 5 s (`SQLITE_LOCK_WAIT_LIMIT`, `lib.rs:22`; set at `log.rs:211` and `decidr.rs:559`) that is checked before every row (`lib.rs:261`), so a read that is still fetching after 5 s fails with `log.sqlite_lock` "SQLite operation deadline reached" (`lib.rs:84-89`). Lock waits retry every 50 ms within the same cap (`lib.rs:23`, `:103-132`). Ctrl-C cancels a running call (`decidr.rs:98-124`) and returns `decision.cancelled` (`lib.rs:81-83`). One handle serves one call at a time (mutex at `log.rs:177`, `:210` and `decidr.rs:545`, `:556`).

**Error surface.** Per the stub, functions return an envelope and do not raise: `{"ok": False, "error": {"id", "message", "action", "category", ...}}` (`_native.pyi:3-5`). Ids seen on this path: `log.sqlite` (prepare or step failure, non-read-only statement; `lib.rs:92-102`, `:247`), `log.sqlite_lock`, `log.sqlite_open`, `log.sqlite_schema`, `log.sqlite_value`, `decision.cancelled`, `sc_agent.invalid_option`, `sc_agent.not_found`, `config.repo`; the `log.*` catalogue is at `crates/sc-agent-types/src/constants.rs:204-234`. The SQLite message text is included in `message`. Each failure is also written to the `general_log` logger when one was given (`decidr.rs:755-758`, `:562-565`). Whether an argument of the wrong Python type (for example a non-string `sql`) raises `TypeError` from PyO3 instead of returning an envelope: not determined.

**How the wheel is built.** Distribution `sc-agent` from its earlier release, build backend maturin (`>=1.8,<2`), native module `sc_agent._native`, pure-Python sources under `python/`, `requires-python >=3.11`, no Python dependencies (`crates/sc-agent-py/pyproject.toml:1-16`). The crate is a `cdylib` named `_native` using pyo3 `=0.29.2` with `abi3-py311` (`crates/sc-agent-py/Cargo.toml:12-14`, `:27`); `build.rs:6-9` adds the macOS `-undefined dynamic_lookup` link arguments. SQLite is compiled into the wheel: rusqlite `=0.43.0` with `bundled` and `hooks` (`crates/sc-agent-sqlite/Cargo.toml:16`), and a lint allows rusqlite only in that crate (`sc-lint.toml:52-56`). Release builds run `maturin build --release --manifest-path <cargo_manifest> --out dist`, with `--locked --target <triple>` and `--compatibility manylinux_2_28 --zig` for declared targets, and `maturin sdist` (`.github/workflows/release.yml:517`, `:531-538`, `:576`). The targets are six wheels (Linux x86_64 and arm64 manylinux_2_28, macOS arm64 and x86_64, Windows x86_64 and arm64) plus an sdist (`release/publish-artifacts.toml:227-233`). `sc-decidr` on PyPI is an empty setuptools distribution that depends on `sc-agent (current compatible release)` (`release/pypi/sc-decidr/pyproject.toml:1-18`). The separate `sitr` wheel (`release/publish-artifacts.toml:235-241`) has no SQL (case-insensitive search for `sql` in `crates/sitr` found nothing).

---

## Not covered

Area 1:

- Callers of `ScheduleStore` (the scheduler and worker: `sc-cron/src/scheduler.rs`, `scheduler/*.rs`, `worker.rs`, `worker/*.rs`) were searched for SQL and rusqlite use (none besides interrupt handles in `operation.rs:14`, `:351`, `:355`) but not read; which run-time path calls which store method is not recorded.
- `sqlite_scope.rs` was read at lines 50-65 and 196-304 only; the rest was searched by pattern.
- Test files were searched by pattern (`execute`, `execute_batch`, `query_row`, `prepare`, `pragma`), not read. Test SQL written another way would be missed. The DDL-only test statements of `sc-runtime-db-sqlite/src/tests.rs` are not listed one by one.
- Other crates of the sc-runtime workspace: a search for `rusqlite`, `sqlite3` and `sc_runtime_db_sqlite` over `crates/**/*.rs`, `*.py` and `Cargo.toml` found hits only in `sc-cron` and `sc-runtime-db-sqlite`. Directories outside `crates/` (skills, scripts, docs) were not searched.
- Any `ScheduleStore` implementation outside this repository (the port is public) is unknown.
- Only this worktree at `c223744`; `develop` and other branches were not compared.

Area 2:

- `crates/sc-agent-sqlite` itself, including its tests (`src/lib.rs` tests module, `src/log/tests.rs`, `src/upgrade_tests.rs`), which pass many SQL shapes through the entry points. It is the existing inventory's subject.
- SQL that arrives at run time through rows 1 to 5. The repository holds no product caller with fixed SQL, so what consumers actually send is unknown.
- `docs/`, `site/`, `.beads/`, `.sc/`, `.agents/`, `.github/` and the skill directories `.claude/`, `.codex/`, `.cursor/` were not read. The two skill scripts that import `sqlite3` were identified by search only; that they use their own database rests on the absence of the session path string in them.
- Files read in part: `crates/sc-agent-py/src/decidr.rs` (lines 28-150, 440-872 of 1549; its tests module was searched by pattern only), `crates/sc-agent-types/src/lib.rs` (600-670, 1336-1382), `crates/sc-agent-root/src/lib.rs` (100-112, 170-200), `crates/sc-agent-log/src/lib.rs` (50-100), `crates/sc-llm/src/lib.rs` (150-160), the two Python test files (the cited ranges only). Other crates (`decidr`, `sitr`, `sc-agent`, `sc-agent-config`, `sc-agent-http`, `sc-openai`, `sc-anthropic`, `sc-decision-runner`, `sc-decision-systemone`, `sc-treesitter`), `scripts/` and `install.py` were searched by pattern, not read. SQL assembled from fragments matching none of the patterns (`SELECT `, `INSERT `, `UPDATE `, `DELETE FROM`, `PRAGMA`, `CREATE TABLE`, `sqlite3`, `rusqlite`, `.execute(`, `.query(`, `ReadQuery`, `Statement`, `SessionLogReader`, `session_log(`, `session_reader(`, `Db::open`) would be missed.
- Not determined: multi-statement SQL text behaviour, and whether a wrong-typed Python argument raises instead of returning an envelope (both named in section 2.4). PyO3 and rusqlite sources were not read.
- The "same result" claims for class B compositions are from reading the SQL. Nothing was executed.
- Only commit 7994c8f8; the working checkout and other branches were not looked at.
