# sc-runtime-db-sqlite Requirements

**Status:** Active as of 2026-10-25. The contract is [ADR-RUN-0023](../architecture.md) and [ADR-RUN-0024](../architecture.md), which supersede ADR-RUN-0012. [architecture.md](architecture.md) describes the blocking `SqliteWriter` that sprint `b-1` built. REQ-DBSQ-0001, REQ-DBSQ-0002, REQ-DBSQ-0003 and REQ-DBSQ-0005 were amended on 2026-12-02. REQ-DBSQ-0016 is Proposed (ADR-RUN-0023 decision 14).

## REQ-DBSQ-0001: Workspace member

`crates/sc-runtime-db-sqlite` is a workspace member. This item owns its third-party dependencies: `rusqlite` with the `bundled` feature, and `tokio` for the writer channel and its replies (ADR-RUN-0023 decision 2). Its one workspace edge is `sc-storage` (ADR-RUN-0023 decision 11). Amended 2026-12-02. [REQ-RUN-0005](../requirements.md) point 4 points here.

## REQ-DBSQ-0002: Public items

The public items are `SqliteWriter`, `WriterConn`, `SqlValue`, `SqliteWriterError`, `CHANNEL_CAPACITY`, `BATCH_TIME_BUDGET`, `WRITE_DEADLINE`, and `SHUTDOWN_JOIN`, with the signatures in the architecture file. Amended 2026-12-02 (ADR-RUN-0023 decisions 6 and 7): the four types are exported from the module `blocking` under the cargo feature `blocking` (REQ-DBSQ-0014); the channel capacity, the batch budget and the write deadline are open options with these values as defaults (REQ-DBSQ-0015); and the crate also exports the items that REQ-DBSQ-0006 to REQ-DBSQ-0015 name.

## REQ-DBSQ-0003: Reply after commit

The writer thread is the only caller of rusqlite on the write connection; reader threads call rusqlite on read-only connections (REQ-DBSQ-0013; amended 2026-12-02). `execute` replies with the number of rows affected only after the outer commit.

## REQ-DBSQ-0004: One commit order

A test of two concurrent `execute` calls observes one commit order: the second reply is not sent before the first statement has committed or failed.

## REQ-DBSQ-0005: No runtime or template edge

`sc-runtime` does not name this crate. Amended 2026-12-02: a generated application with SQLite depends on this crate (REQ-RUN-0333), so the sentence on template `store-sqlite` is removed.

## REQ-DBSQ-0006: Writes enter the writer through one bounded channel

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A blocking caller is a thread that calls a blocking item of REQ-DBSQ-0014.

**MUST statements:**

- Every write request to a database MUST reach the writer through one `tokio::sync::mpsc` channel.
- The capacity of that channel MUST default to 256 write requests.
- The writer MUST answer an async caller over a `tokio::sync::oneshot` channel.
- The writer MUST answer a blocking caller over a `std::sync::mpsc` channel.

### Rationale

PRD-STO-3 brings in atm-core's writer: async channel input in front of one writer. 256 is atm-core's measured capacity.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0006.toml` matches at least once.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0007: An async write waits without blocking and ends at a deadline

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. The write deadline is a length of time that the caller can set. The admission deadline of a write call is the write deadline counted from the start of the call. The reply deadline of a write call is the write deadline counted from the admission of its write request. `StorageError` is the error type of `sc-storage`. An async write is a write request made by a call that the caller awaits. The writer channel is the channel that carries write requests to the writer. A producer is the caller's function that returns the future of one transaction run. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write, or one schema creation or one upgrade step of REQ-DBSQ-0016. The schema part applies when REQ-DBSQ-0016 becomes Active.

**MUST statements:**

- An async write MUST await admission to the writer channel.
- An async write MUST await its reply.
- An async write that the writer channel has not admitted at its admission deadline MUST return the `StorageError` of the kind `Timeout` with code `DBSQ.QUEUE_FULL`.
- An admitted async write whose reply has not arrived at its reply deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- The write deadline MUST default to 10 seconds.
- A read-write transaction whose commit reply has not arrived at its reply deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- When a read-write transaction reaches its reply deadline, `sc-runtime-db-sqlite` MUST drop its producer future.
- The writer MUST discard a write request that it has not executed and whose caller has stopped waiting for the reply.
- The `StorageError` with code `DBSQ.DEADLINE_EXCEEDED` MUST state in `recovery()` that the write may have committed.
- `retryable()` MUST be true on the `DBSQ.DEADLINE_EXCEEDED` error of a single-row write.
- `retryable()` MUST be false on the `DBSQ.DEADLINE_EXCEEDED` error of a read-write transaction.

**MUST NOT statements:**

- A crate of this workspace MUST NOT call `tokio::task::spawn_blocking` to submit a write request.
- An async write MUST NOT call `std::sync::mpsc::Receiver::recv`.

### Rationale

A caller on a Tokio worker never blocks that worker (PRD-ENG-1, PRD-ENG-2). The architecture review ruled on 2026-12-02 that the deadlines match atm-core: one for admission and one for the reply, each as long as the write deadline (atm-core 08db61f4, `crates/atm-storage-rusqlite/src/writer/mod.rs:433-476`). A call therefore ends within twice the write deadline. The write request of a read-write transaction is its begin request, so the reply deadline of a transaction counts from the admission of its begin. A single-row write replaces the row with the same key, so repeating it is safe; the library cannot know that of a transaction body.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0007.toml` matches at least once.
- [ ] `rg spawn_blocking crates/sc-runtime-db-sqlite/src crates/sc-cron/src/storage` prints nothing.
- [ ] A unit test holds the writer, fills the writer channel, polls one more async write once and sees it pending, and with a write deadline option of zero asserts `DBSQ.QUEUE_FULL` on a further async write.
- [ ] A unit test holds the writer and asserts `DBSQ.DEADLINE_EXCEEDED` with a shortened deadline option, and asserts that `recovery()` of that error is the documented may-have-committed value and that `retryable()` is true.
- [ ] A unit test runs a transaction whose producer awaits a signal that is never sent, with a shortened deadline option; the transaction returns `DBSQ.DEADLINE_EXCEEDED` with `retryable()` false, and a write submitted afterwards succeeds.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0011

## REQ-DBSQ-0008: Write requests are typed row operations

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A row operation is a write, an insert or a delete of one row described by `StorageRow`. A transaction handle is the value that an adapter passes to the producer of a transaction. `Storage<T>` is the async trait of `sc-storage` whose methods read and write stored rows of the row type `T`. A row type is a Rust type that implements `StorageRow`. A producer is the caller's function that returns the future of one transaction run. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

**MUST statements:**

- A write request made through `Storage<T>` MUST carry its row operation as a typed value.
- A row operation that a transaction handle sends to the writer MUST be a typed value.
- The writer MUST build the SQL of a row operation from the row's `StorageRow` description.

**MUST NOT statements:**

- A single-row write request MUST NOT carry SQL text.
- A row operation that a transaction handle sends MUST NOT carry SQL text from the caller.

### Rationale

atm-core's writer accepts typed operations, not statements. The writer then builds every statement of a `Storage<T>` or `AtomicStorage` request. SQL text reaches the writer only in a raw request of `SqliteWriter`, which the owner keeps (REQ-DBSQ-0014), and in the schema statements of REQ-DBSQ-0016.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0008.toml` matches at least once.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0009: The writer drains the channel for one millisecond per batch

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. The drain budget is the time the writer keeps collecting write requests after it receives the first write request of a batch. `blocking_recv` is the method of a `tokio::sync` receiver that waits on the calling thread without a runtime. `try_recv` is the method of a `tokio::sync::mpsc` receiver that returns at once whether or not a value is waiting. A begin request is the write request that begins one read-write transaction. A single-row write request carries one row operation.

**MUST statements:**

- The writer MUST add to a batch every single-row write request that arrives within the drain budget before a begin request arrives.
- A begin request MUST end the batch that the writer is collecting.
- A batch that holds a begin request MUST hold no other write request.
- The drain budget MUST default to 1 millisecond.
- The writer MUST make a begin request that ended a batch the only write request of the next batch.
- The writer MUST wait with `blocking_recv` for the first write request of every other batch.
- The writer MUST collect the further write requests of a batch with `try_recv`.

**MUST NOT statements:**

- The writer MUST NOT sleep on a timer during the drain.

### Rationale

A timer sleep stretches the window to the operating system's timer resolution (ADR-RUN-0011). The 1 ms drain is atm-core's measured design; atm-core polls inside a runtime on its writer thread, and this writer has no runtime, so it polls with `try_recv`. The begin-request statements are a stated departure from atm-core, accepted by the architecture review on 2026-12-02 and needed only for a transaction that its caller drives; the batching of single-row writes is the same as atm-core's. atm-core has no begin request, its `collect_batch` adds every submitted operation (atm-core `crates/atm-storage-rusqlite/src/writer/batch.rs:209-245` at 08db61f4), and each operation runs to its end on the writer thread in a savepoint (`batch.rs:438-484`). A transaction here is driven by its caller and can stay open up to the write deadline, so it gets a batch of its own and no other caller's reply waits on it.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0009.toml` matches at least once.
- [ ] A unit test opens a transaction whose producer awaits a signal, submits a single-row write and then begins a second transaction whose producer awaits a second signal, awaits the admission of both write requests to the writer channel, sends the first signal, and receives the success reply of the single-row write before it sends the second signal.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0011

## REQ-DBSQ-0010: One immediate transaction per batch, with savepoints and replay

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A single-row write request carries one row operation. A begin request is the write request that begins one read-write transaction. The writer channel is the channel that carries write requests to the writer. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write, or one schema creation or one upgrade step of REQ-DBSQ-0016. The schema part applies when REQ-DBSQ-0016 becomes Active.

**MUST statements:**

- The writer MUST execute each batch inside one SQLite transaction opened with `BEGIN IMMEDIATE`.
- The writer MUST execute the single-row write requests of a batch inside one shared savepoint.
- The writer MUST execute each read-write transaction inside a savepoint of its own.
- The writer MUST run one read-write transaction at a time.
- While a transaction is open, a write request of another caller MUST wait in the writer channel.
- The writer MUST commit the batch of a read-write transaction only after that transaction has ended.
- When a member of a shared savepoint fails, the writer MUST roll that savepoint back.
- After rolling a shared savepoint back, the writer MUST execute each of its members again in a savepoint of its own.
- The writer MUST commit the other write requests of a batch when one write request fails.

### Rationale

One transaction per batch is where the throughput comes from (PRD-STO-3). Savepoints keep one caller's failure from another caller's write. A read-write transaction runs in a savepoint inside its batch, as the owner specified (2026-12-02 16:58). A begin request has a batch of its own (REQ-DBSQ-0009), so the savepoint of a transaction is the only work of its batch.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0010.toml` matches at least once.
- [ ] A unit test submits three writes in one batch, the second violating a constraint, and reads the first and third rows afterwards.
- [ ] A unit test opens a transaction whose producer writes one row and then awaits a signal; a second caller submits a write with a shortened deadline option and receives `DBSQ.DEADLINE_EXCEEDED`; the test then sends the signal, the transaction commits, and the test reads the transaction's row and not the second caller's row.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0011: The writer replies after the commit

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write, or one schema creation or one upgrade step of REQ-DBSQ-0016. The schema part applies when REQ-DBSQ-0016 becomes Active.

**MUST statements:**

- The writer MUST send the success reply of a single-row write request only after the SQLite transaction of its batch has committed.
- The writer MUST send the success reply of the commit of a read-write transaction only after the SQLite transaction of its batch has committed.
- The writer MUST send the reply of a row operation of an open transaction when that row operation has executed.
- When the commit of a batch fails, the writer MUST send the commit error to every single-row write request of that batch.
- When the commit of a batch fails, the writer MUST send the commit error to every `execute` request of that batch.
- The writer MUST send the success reply of a `transaction` request only after the SQLite transaction of its batch has committed.
- When the commit of the batch of a `transaction` request fails, the writer MUST send the commit error to that request.
- When the commit of a batch fails, the writer MUST send the commit error to every read-write transaction of that batch that awaits its commit reply.

### Rationale

A caller that holds a success reply can read its row back; that holds for a raw request as for a typed one (REQ-DBSQ-0014). That is the durability the benchmark counts.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0011.toml` matches at least once.
- [ ] A unit test reads each row from a second connection at the moment its reply arrives.
- [ ] A unit test makes the commit of a batch fail through a deferred foreign-key violation, once for an `execute` request and once for a `transaction` request, and asserts the commit error on each.
- [ ] A unit test runs a transaction that writes a row and then reads it through the handle before the commit, and the read returns the row.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0012: One thread owns the only write connection

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A begin request is the write request that begins one read-write transaction. The write connection is the one read-write connection of `sc-runtime-db-sqlite` to a database. The caller's task is the Tokio task that called `AtomicStorage::transaction` or the async `register_schema`. A transaction handle is the value that an adapter passes to the producer of a transaction. `StorageError` is the error type of `sc-storage`. A producer is the caller's function that returns the future of one transaction run. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write, or one schema creation or one upgrade step of REQ-DBSQ-0016. The schema part applies when REQ-DBSQ-0016 becomes Active. The writer thread is the thread on which the writer runs. A write-mode connection is a SQLite connection opened without the read-only flag. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine.

**MUST statements:**

- The writer MUST own the only write-mode connection that `sc-runtime-db-sqlite` opens to a database.
- The producer future of a transaction MUST run on the caller's task.
- The begin request of a read-write transaction that has a producer MUST carry that transaction's own channel.
- The transaction handle MUST send each row operation of a read-write transaction to the writer over that transaction's own channel.
- The writer MUST execute every read of a read-write transaction on the write connection.
- The writer MUST execute every row operation of a read-write transaction on the write connection.
- When a transaction handle is dropped before its commit, the writer MUST roll that transaction's savepoint back.
- When the writer thread panics, every caller that awaits a reply MUST receive the `StorageError` with code `DBSQ.CHANNEL_CLOSED`.
- After the writer thread has exited, every later write MUST return the `StorageError` with code `DBSQ.CHANNEL_CLOSED`.

**MUST NOT statements:**

- `sc-runtime-db-sqlite` MUST NOT call `block_on`.
- The writer thread MUST NOT create a Tokio runtime.

### Rationale

SQLite allows one writer at a time; one owner removes lock contention inside the process. A dead writer must not leave a caller waiting (PRD-ENG-8). The writer is a plain thread that receives with `blocking_recv` and replies over `oneshot`, so no future runs on it and ADR-RUN-0011 holds without an exception.

### Success Criteria

**Acceptance Criteria:**

- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0012.toml` matches at least once.
- [ ] A unit test stops the writer thread with a panic and asserts `DBSQ.CHANNEL_CLOSED` on the waiting caller and on the next write.
- [ ] A unit test drops a transaction handle after one write and reads no row afterwards.
- [ ] `rg block_on crates/sc-runtime-db-sqlite/src` prints nothing.
- [ ] The campaign of NFR-DBSQ-0001 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0013: Reads run on a pool of read-only connections

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: A reader is a thread of `sc-runtime-db-sqlite` that owns one read-only connection to a database. The reader pool is the set of readers of one database. A plain read is a call of `read`, `read_all`, `read_where` or `count` of `Storage<T>`, or a read-only transaction. The read deadline is the longest time from the start of a plain read to its reply. The write connection is the one read-write connection of `sc-runtime-db-sqlite` to a database. The caller's task is the Tokio task that called `AtomicStorage::transaction`. A transaction handle is the value that an adapter passes to the producer of a transaction. A read-only transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-only. `StorageError` is the error type of `sc-storage`. A producer is the caller's function that returns the future of one transaction run. An adapter is a type that implements `Storage<T>` and `AtomicStorage` for one database engine. A file database is a database opened from a path other than the SQLite name `:memory:`. A database that is not a file database is one opened from the SQLite name `:memory:`. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write. The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database.

**MUST statements:**

- Every plain read of a file database MUST run on a reader.
- Every plain read of a database that is not a file database MUST run on the write connection.
- Each reader MUST open its connection with the SQLite read-only flag.
- The size of the reader pool MUST default to 8 readers.
- An async plain read MUST await its reply.
- The producer future of a read-only transaction MUST run on the caller's task.
- One reader MUST execute every read of one read-only transaction of a file database.
- A reader MUST execute the reads of one read-only transaction of a file database inside one SQLite read transaction.
- The writer MUST run a read-only transaction of a database that is not a file database as it runs a read-write transaction.
- A plain read of a file database MUST wait for a free reader when every reader is busy.
- An async plain read whose reply has not arrived at the read deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- The read deadline MUST default to 10 seconds.
- When a read-only transaction reaches the read deadline, `sc-runtime-db-sqlite` MUST drop its producer future.
- When the transaction handle of a read-only transaction of a file database is dropped, its reader MUST end the SQLite read transaction.

**MUST NOT statements:**

- A crate of this workspace MUST NOT call `tokio::task::spawn_blocking` to run a plain read.
- A plain read of a file database MUST NOT run on the write connection.

### Rationale

Readers in WAL mode do not wait for the writer, so reads scale with the pool while writes stay on one thread. 8 is atm-core's default pool size. Each connection to `:memory:` is a database of its own, so a reader would see no row there; its reads run on the write connection, and it is meant for tests. A read-only transaction there runs as a read-write transaction does (REQ-DBSQ-0010): in a batch of its own on the writer, so no write runs between its reads.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test opens `:memory:` with `SqliteDatabase::open`, writes a row and reads it back through `Storage<T>`.
- [ ] The sitr query in `docs/plans/phase-f/storage-design/implements/REQ-DBSQ-0013.toml` matches at least once.
- [ ] A unit test opens a file database with a reader pool of one, parks a read-only transaction on a signal, and asserts `DBSQ.DEADLINE_EXCEEDED` on a second read with a shortened read deadline option.
- [ ] A unit test on `:memory:` parks a read-only transaction on a signal, submits a write, polls the write once and sees it pending, releases the transaction, and the write then succeeds.
- [ ] A unit test on a file database runs a read-only transaction that reads a key, signals, waits for a signal that the test sends after a committed write of that key, reads the key again, and gets the first value both times.
- [ ] The campaign of NFR-DBSQ-0002 passes on the controlled host.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0014: The blocking API is the blocking feature, in its own folder

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A blocking call is a call that returns its result without `.await`. The async folder of a crate is its directory `src/async_impl/`. The blocking folder of a crate is its directory `src/blocking/`. An async function is a function that is declared `async fn` or that returns `impl Future`. An async item is a trait that has an async function, an implementation of such a trait, or an async function. A blocking item is `BlockingStorage<T>`, an implementation of it, `SqliteWriter`, `WriterConn`, `SqlValue`, `SqliteWriterError`, the blocking `register_schema`, or the blocking schema driver trait. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. The writer thread is the thread on which the writer runs. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. The write deadline is a length of time that the caller can set. The admission deadline of a write call is the write deadline counted from the start of the call. The reply deadline of a write call is the write deadline counted from the admission of its write request. `StorageError` is the error type of `sc-storage`. The writer channel is the channel that carries write requests to the writer. A `SqliteDatabase` is the value that `SqliteDatabase::open` returns (REQ-DBSQ-0015).

**MUST statements:**

- `sc-runtime-db-sqlite` MUST implement `BlockingStorage<T>` when its cargo feature `blocking` is enabled.
- `sc-runtime-db-sqlite` MUST export the type `SqliteWriter` from its module `blocking` when its cargo feature `blocking` is enabled.
- The default features of `sc-runtime-db-sqlite` MUST be `async` alone.
- Every async item of `sc-runtime-db-sqlite` MUST be defined in the async folder of `sc-runtime-db-sqlite`.
- Every blocking item of `sc-runtime-db-sqlite` MUST be defined in the blocking folder of `sc-runtime-db-sqlite`.
- A blocking write MUST use the writer of its database.
- `SqliteWriter` MUST keep its method `execute`, which takes SQL text and parameters.
- `SqliteWriter` MUST keep its method `transaction`, which runs a closure over the write connection.
- The writer MUST add an `execute` request to a batch as it adds a single-row write request.
- The writer MUST execute an `execute` request inside the shared savepoint of its batch.
- The writer MUST send the success reply of an `execute` request only after the SQLite transaction of its batch has committed.
- A `transaction` request MUST end the batch that the writer is collecting.
- The writer MUST run the closure of a `transaction` request on the writer thread, in a batch that holds no other write request.
- The writer MUST run the closure of a `transaction` request inside a savepoint of its own.
- The writer MUST roll that savepoint back when the closure returns an error.
- A blocking write MUST submit its write request with `try_send`.
- A blocking write that finds the writer channel full MUST try again until its admission deadline.
- A blocking write MUST wait no longer than 5 milliseconds between two tries.
- A `SqliteDatabase` MUST offer a method that returns a `SqliteWriter` whose raw requests go to the writer of that database.
- A `SqliteWriter` opened with `SqliteWriter::open` MUST own a writer of its own.
- A call of `SqliteWriter` whose write request the writer channel has not admitted at its admission deadline MUST return `SqliteWriterError::QueueFull`.
- A `BlockingStorage<T>` write whose write request the writer channel has not admitted at its admission deadline MUST return the `StorageError` of the kind `Timeout` with code `DBSQ.QUEUE_FULL`.
- `retryable()` MUST be true on the `DBSQ.QUEUE_FULL` error.
- A call of `SqliteWriter` whose reply has not arrived at its reply deadline MUST return `SqliteWriterError::DeadlineExceeded`.
- A `BlockingStorage<T>` write whose reply has not arrived at its reply deadline MUST return the `StorageError` with code `DBSQ.DEADLINE_EXCEEDED`.
- A blocking call MUST return its result on a thread that has no Tokio runtime.
- `cargo check -p sc-runtime-db-sqlite --no-default-features --features blocking` MUST succeed.
- `cargo check -p sc-runtime-db-sqlite --features async,blocking` MUST succeed.

**MUST NOT statements:**

- A blocking call of `sc-runtime-db-sqlite` MUST NOT call `block_on`.
- A file of the blocking folder of `sc-runtime-db-sqlite` MUST NOT name the module `async_impl`.
- A file of the async folder of `sc-runtime-db-sqlite` MUST NOT name the path `crate::blocking`.
- A file of `sc-runtime-db-sqlite` outside its async folder MUST NOT contain `async fn`.

### Rationale

The owner ruled on 2026-12-02 that async and blocking code sit in separate folders and that the crate compiles with both features together, as reqwest does. The writer thread and the reader pool serve both and sit in neither folder. The existing blocking writer and atm-core's blocking submit stay available to callers that are not async. They share the one writer. An `execute` request is batched like a single-row write, as the existing `SqliteWriter` does (ADR-RUN-0012 decision 3). A `transaction` closure runs to its end on the writer thread in a savepoint of its own, as today; that it has a batch of its own is new, and follows the rule for a begin request (REQ-DBSQ-0009). A blocking write that finds the writer channel full tries again until its admission deadline and then returns a timeout, as atm-core's blocking submit does (atm-core 08db61f4, `crates/atm-storage-rusqlite/src/writer/mod.rs:393-407`; architecture review, 2026-12-02). Today's `SqliteWriter` fails at once. The architecture review ruled on 2026-12-02 that the deadlines match atm-core: after admission the caller waits a full write deadline for the reply (`writer/mod.rs:419`), so a call ends within twice the write deadline. 5 milliseconds is atm-core's retry interval. An application that uses raw and typed writes on one database takes its `SqliteWriter` from the `SqliteDatabase`, so the database has one writer; `SqliteWriter::open` stays for a caller that uses no typed path. A blocking caller waits with `recv_timeout`, so its reply deadline holds as the write deadline does today. Three things are kept as they are today and are not barred: a closure may send transaction-control SQL, and the reply it then gets is not specified; a closure that runs past the write deadline makes the callers behind it reach their deadlines; a closure that panics is a panic of the writer thread (REQ-DBSQ-0012). The owner decided on 2026-12-02 (issue randlee/sc-runtime#240) that raw query support stays: it is a known backdoor beside the typed path, kept for queries that were not planned. `Storage<T>` and `AtomicStorage` still take no SQL text.

### Success Criteria

**Acceptance Criteria:**

- [ ] `cargo check -p sc-runtime-db-sqlite` exits 0 with the default features, with `--no-default-features --features blocking`, and with `--features async,blocking`.
- [ ] `rg async_impl crates/sc-runtime-db-sqlite/src/blocking` prints nothing.
- [ ] `rg 'crate::blocking' crates/sc-runtime-db-sqlite/src/async_impl` prints nothing.
- [ ] `rg 'async fn|impl Future' crates/sc-runtime-db-sqlite/src --glob '!**/async_impl/**'` prints nothing.
- [ ] `rg 'BlockingStorage' crates/sc-runtime-db-sqlite/src --glob '!blocking/**' --glob '!lib.rs'` prints nothing.
- [ ] `rg '(struct|enum) (SqliteWriter|WriterConn|SqlValue|SqliteWriterError)\b' crates/sc-runtime-db-sqlite/src --glob '!blocking/**'` prints nothing.
- [ ] A unit test submits two `execute` requests, the second violating a constraint, and reads the row of the first afterwards.
- [ ] A unit test runs a `transaction` closure that inserts a row and returns an error, and reads no row afterwards.
- [ ] A unit test holds the writer inside a `transaction` closure that waits on a channel of the test, calls `execute` from a second thread, and asserts `SqliteWriterError::DeadlineExceeded` before it releases the closure.
- [ ] A unit test holds the writer inside a `transaction` closure that waits on a channel of the test, fills the writer channel, calls `execute` on a writer opened with a write deadline of zero, and asserts `SqliteWriterError::QueueFull`.
- [ ] A unit test calls the function that computes the reply wait of a blocking write with a start instant, a later admission instant and a write deadline, and asserts the whole write deadline.
- [ ] A unit test holds the writer the same way, fills the writer channel, starts an `execute` call on a second thread, waits for the signal of its first refused try, releases the closure, and asserts that the call succeeds.
- [ ] A unit test writes a row through a `SqliteWriter` taken from a `SqliteDatabase` and through `Storage<T>` of that database, and asserts that one writer thread executed both.
- [ ] A unit test calls a blocking write and a blocking read from a `std::thread` with no runtime.
- [ ] A unit test inserts a row with `SqliteWriter::execute` and reads it through `Storage<T>`.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## REQ-DBSQ-0015: Open options carry the limits; one crate sets the SQLite open policy

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The cargo tree of a crate is the output of `cargo tree -p <crate> -e normal --prefix none`. A file database is a database opened from a path other than the SQLite name `:memory:`. A database that is not a file database is one opened from the SQLite name `:memory:`. The busy timeout is the time a SQLite connection waits for a lock before it reports that the database is busy. `SqliteDatabase::open` is the function of `sc-runtime-db-sqlite` that opens a database from a path and a `SqliteOpenOptions`. The writer channel is the channel that carries write requests to the writer. The write deadline is a length of time that the caller can set. The admission deadline of a write call is the write deadline counted from the start of the call. The reply deadline of a write call is the write deadline counted from the admission of its write request. The drain budget is the time the writer keeps collecting write requests after it receives the first write request of a batch. The reader pool is the set of threads of `sc-runtime-db-sqlite` that each own one read-only connection to a database. `StorageError` is the error type of `sc-storage`.

**MUST statements:**

- `SqliteOpenOptions` MUST let the caller set the capacity of the writer channel.
- `SqliteOpenOptions` MUST let the caller set the drain budget.
- `SqliteOpenOptions` MUST let the caller set the write deadline.
- `SqliteOpenOptions` MUST let the caller set the size of the reader pool.
- `SqliteDatabase::open` MUST return a `StorageError` for a reader pool size of 0.
- `SqliteDatabase::open` MUST start no reader for a database that is not a file database.
- `SqliteDatabase::open` MUST set `journal_mode` to `WAL` on a file database.
- `SqliteDatabase::open` MUST set `foreign_keys` to `ON` on every connection.
- `SqliteOpenOptions` MUST let the caller set the busy timeout.
- The busy timeout MUST default to 5 seconds.
- `SqliteDatabase::open` MUST set `busy_timeout` to the busy timeout on every connection.
- `SqliteWriter::open` MUST apply to its connection the settings that `SqliteDatabase::open` applies.

**MUST NOT statements:**

- The cargo tree of a crate of this workspace other than `sc-runtime-db-sqlite` MUST NOT list `rusqlite`.

### Rationale

Limits are values, so a small application opens with fewer readers and no code change (ADR-RUN-0022 decision 3). The open policy is stated once (ADR-RUN-0022 decision 5); today `sc-cron` repeats it. WAL and foreign-key enforcement are fixed and are not options: the reader pool reads while the writer writes only in WAL mode, and both crates that open SQLite today already set both.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test opens a database with every option set and reads each option back from the handle.
- [ ] A unit test opens a database with a reader pool size of 0 and asserts a `StorageError`.
- [ ] A unit test reads `journal_mode`, `foreign_keys` and `busy_timeout` from an opened file database.
- [ ] A unit test reads the same three settings from a connection opened by `SqliteWriter::open`.
- [ ] The cargo tree of every other workspace crate contains no `rusqlite` line.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0022

## REQ-DBSQ-0016: Schema registration runs on the writer

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. A write request is a message that a caller sends to the writer over the writer channel: one single-row write, the begin of one read-write transaction, or one raw request. A raw request is one `execute` call or one `transaction` call of `SqliteWriter`. An open transaction is a read-write transaction that the writer has begun and that has not ended. A read-write transaction ends when the writer releases its savepoint or rolls its savepoint back. A savepoint is a SQLite `SAVEPOINT` inside the transaction of a batch. A batch is the set of write requests that the writer executes inside one SQLite transaction. A schema owner is a name that identifies one consumer's tables in a database. A schema spec is the value of the type `SchemaSpec` that one schema owner gives to register its schema. The target version is the schema version that a schema spec asks for. The stored version is the schema version that the database holds for a schema owner. An upgrade step is a value of the type `UpgradeStep`, which moves one schema owner from one schema version to the next. A schema statement is a create statement or a statement of an upgrade step. A begin request is the write request that begins one read-write transaction. The write connection is the one read-write connection of `sc-runtime-db-sqlite` to a database. A read-write transaction is an `AtomicStorage::transaction` call whose `TransactionSpec` has the mode read-write, or one schema creation or one upgrade step of REQ-DBSQ-0016. A cargo feature is a named entry of the `[features]` table of a crate's `Cargo.toml`. A producer is the caller's function that returns the future of one transaction run. A data step is a producer that an upgrade step runs with a transaction handle to change stored rows. A transaction handle is the value that an adapter passes to the producer of a transaction.

**MUST statements:**

- `sc-runtime-db-sqlite` MUST implement the async `register_schema` when its cargo feature `async` is enabled.
- `sc-runtime-db-sqlite` MUST implement the blocking `register_schema` when its cargo feature `blocking` is enabled.
- `sc-runtime-db-sqlite` MUST run the create statements and the storing of the target version of one schema owner as one read-write transaction.
- `sc-runtime-db-sqlite` MUST run the statements of one upgrade step as one read-write transaction.
- `sc-runtime-db-sqlite` MUST store the end version of an upgrade step inside the read-write transaction of that upgrade step.
- `sc-runtime-db-sqlite` MUST run the data step of an upgrade step inside the read-write transaction of that upgrade step.
- The begin request of such a read-write transaction MUST carry its schema statements.
- A schema creation MUST have no producer.
- An upgrade step that has no data step MUST have no producer.
- `sc-runtime-db-sqlite` MUST create the table `schema_versions` inside the read-write transaction of a schema creation.
- The writer MUST execute every schema statement on the write connection.

**MUST NOT statements:**

- A schema statement MUST NOT run on a reader.

### Rationale

All SQLite writes go through one connection, and schema changes are writes. SQLite schema statements are transactional, so a failed step leaves nothing behind. A creation or a step is a read-write transaction by definition, so the MUST statements of REQ-DBSQ-0007, REQ-DBSQ-0010, REQ-DBSQ-0011 and REQ-DBSQ-0012 apply to it, and the single writer is the registration lock. The data step is provisional until the items that ADR-RUN-0023 decision 14 lists as not yet recorded are recorded. The blocking form is what sc-agent would call; the async form is what atm-core would call.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test runs an upgrade step whose second statement fails, and reads the start version and no table from the first statement.
- [ ] A unit test calls the blocking `register_schema` from a `std::thread` with no runtime.
- [ ] `rg 'fn register_schema' crates/sc-runtime-db-sqlite/src --glob '!blocking/**' --glob '!async_impl/**'` prints nothing.
- [ ] The tests of REQ-STO-0008 and REQ-STO-0009 pass on SQLite with the async form and with the blocking form.
- [ ] The tests of REQ-STO-0010 pass on SQLite with the async form.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0024
- ADR-RUN-0023

## REQ-DBSQ-0017: A cancelled async open shuts down the threads it started

**Status:** Proposed  
**Version:** 0.1.0  
**Created:** 2026-12-03  
**Last Updated:** 2026-12-03  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The open future is the future that the async function `SqliteDatabase::open` of `sc-runtime-db-sqlite` returns. The factory thread is the thread that the open future starts to open a database. The writer is the one thread of `sc-runtime-db-sqlite` that owns the write connection of a database. The reader pool is the set of threads of `sc-runtime-db-sqlite` that each own one read-only connection to a database. A worker thread is the writer or a thread of the reader pool. A cancelled open is an open future that its caller drops after the factory thread has started and before the open future returns its result. The factory thread stops a worker thread when it makes the worker thread close its connection and exit.

**MUST statements:**

- The factory thread of a cancelled open MUST stop every worker thread that the factory thread started.
- The factory thread of a cancelled open MUST exit.

**MUST NOT statements:**

- The drop of an open future MUST NOT wait for the factory thread.

### Rationale

Async code cancels a call by dropping its future, and the thread that drops it is a runtime worker that serves other tasks. Closing a connection and joining a thread are blocking work, so they stay on the factory thread, which owns what it opened until the open future takes it. Without the shutdown, the writer and the reader pool of a database that no caller holds would stay alive.

### Success Criteria

**Acceptance Criteria:**

- [ ] A unit test holds the factory thread on a channel of the test, drops the open future, asserts that the writer has not exited, releases the factory thread, and asserts that the writer has exited when the factory thread signals its exit.
- [ ] A unit test lets the factory thread finish opening the database, drops the open future before the open future returns its result, and asserts that the database was shut down on a thread other than the thread of the test and that the factory thread signals its exit.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023

## NFR-DBSQ-0001: SQLite write throughput matches or beats atm-core

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The admission harness is atm-core's `scripts/smoke/run_admission_capacity.py` with its target `sqlite`. The controlled host is the benchmark host of ADR-RUN-0015. The sc-runtime probe is a benchmark binary that submits row writes through `Storage<T>` of `sc-runtime-db-sqlite` with the worker count and the admission count of the admission harness. A campaign is one run of the admission harness against atm-core and against the sc-runtime probe on the controlled host. A p50 value is the median of the per-run values that the harness reports.

**MUST statements:**

- In a campaign, the p50 admissions per second of the sc-runtime probe MUST be at least the p50 admissions per second of atm-core.
- In a campaign, every write that the sc-runtime probe reports as admitted MUST be present in the database after the run.
- The campaign report MUST be committed under `site/reports/benchmark-storage/`.

### Rationale

The design is taken from atm-core for its measured throughput (PRD-STO-3). Measuring both on one host in one campaign compares designs, not machines.

### Success Criteria

**Acceptance Criteria:**

- [ ] `just --justfile scripts/benchmark/justfile benchmark-gate storage` exits 0 on the controlled host.
- [ ] The committed campaign JSON records both p50 values, the git SHA and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0015

## NFR-DBSQ-0002: SQLite read throughput matches or beats atm-core

**Status:** Active  
**Version:** 0.1.0  
**Created:** 2026-12-02  
**Last Updated:** 2026-12-02  
**Owner:** sc-runtime maintainers  

### Requirement Statement

Definitions: The read harness is atm-core's `scripts/smoke/read_benchmark.py`. A read family is `read-fanout` or `read-under-write-load` of the read harness. The controlled host is the benchmark host of ADR-RUN-0015. The sc-runtime probe is a benchmark binary that runs a read family through `Storage<T>` of `sc-runtime-db-sqlite`. A campaign is one run of both read families against atm-core and against the sc-runtime probe on the controlled host. A p50 value is the median of the per-run values that the harness reports.

**MUST statements:**

- In a campaign, the p50 operations per second of the sc-runtime probe for `read-fanout` MUST be at least the p50 operations per second of atm-core for `read-fanout`.
- In a campaign, the p50 operations per second of the sc-runtime probe for `read-under-write-load` MUST be at least the p50 operations per second of atm-core for `read-under-write-load`.
- The campaign report MUST be committed under `site/reports/benchmark-storage/`.

### Rationale

The reader pool is taken from atm-core for its measured read throughput under a concurrent writer.

### Success Criteria

**Acceptance Criteria:**

- [ ] `just --justfile scripts/benchmark/justfile benchmark-gate storage` exits 0 on the controlled host.
- [ ] The committed campaign JSON records the four p50 values, the git SHA and the host label.

### Related Documents

**Architecture Decisions:**

- ADR-RUN-0023
- ADR-RUN-0015
