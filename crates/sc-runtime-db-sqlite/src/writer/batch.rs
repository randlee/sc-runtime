use super::*;

#[sc_lint_attributes::sc_lint(allow(SCB-RUNTIME-006), reason = "The SQLite writer owns a current-thread Tokio runtime on its dedicated OS thread to receive and batch work. See https://github.com/randlee/atm-core/issues/2509.")]
#[allow(clippy::too_many_arguments)]
pub(crate) fn writer_loop(
    target: Arc<SharedDbTarget>,
    serial_queue: Arc<SerialWriterQueue>,
    mut receiver: tokio::sync::mpsc::Receiver<WriterMessage>,
    observability: Arc<dyn SqliteObservability>,
    runtime: tokio::runtime::Runtime,
    batch_time_budget: Duration,
) {
    let mut shutting_down = false;
    loop {
        let Some(work) = runtime /* allow: dedicated writer OS thread drives its own current-thread runtime, not a Tokio worker; ADR-RUN-0011 point 6 local exception; ADR-RUN-0023 owns the copied atm-core 08db61f4 SQLite thread boundary */ .block_on(receive_next_work(
            &mut receiver,
            shutting_down,
        )) else {
            break;
        };
        let mut batch = vec![work];
        runtime /* allow: dedicated writer OS thread drives its own current-thread runtime, not a Tokio worker; ADR-RUN-0011 point 6 local exception; ADR-RUN-0023 owns the copied atm-core 08db61f4 SQLite thread boundary */ .block_on(collect_batch(
                    &mut receiver,
                    &mut batch,
                    &mut shutting_down,
                    batch_time_budget,
                ));
        for item in &batch {
            item.timing.start();
        }
        serial_queue.with_connection(|connection| {
            process_batch(&target, connection, batch);
        });
    }
    serial_queue.with_connection(|connection| {
        checkpoint_writer_connection(target.as_ref(), connection, observability.as_ref());
    });
}

pub(crate) async fn receive_next_work(
    receiver: &mut tokio::sync::mpsc::Receiver<WriterMessage>,
    shutting_down: bool,
) -> Option<QueuedWrite> {
    if shutting_down {
        match receiver.try_recv() {
            Ok(WriterMessage::Submit(queued)) => Some(queued),
            Ok(WriterMessage::Shutdown) => {
                drain_submit_replies(receiver);
                None
            }
            Err(
                tokio::sync::mpsc::error::TryRecvError::Empty
                | tokio::sync::mpsc::error::TryRecvError::Disconnected,
            ) => None,
        }
    } else {
        match receiver.try_recv() {
            Ok(WriterMessage::Submit(queued)) => Some(queued),
            Ok(WriterMessage::Shutdown) => {
                drain_submit_replies(receiver);
                None
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => None,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => match receiver.recv().await {
                Some(WriterMessage::Submit(queued)) => Some(queued),
                Some(WriterMessage::Shutdown) => {
                    drain_submit_replies(receiver);
                    None
                }
                None => None,
            },
        }
    }
}

pub(crate) async fn collect_batch(
    receiver: &mut tokio::sync::mpsc::Receiver<WriterMessage>,
    batch: &mut Vec<QueuedWrite>,
    shutting_down: &mut bool,
    budget: Duration,
) {
    let deadline = tokio::time::Instant::now() + budget;
    // Drain an already-queued bounded burst without delay. Between arrivals,
    // yield cooperatively until the fixed deadline instead of parking on an OS
    // timer: the batching contract stays platform-neutral and a one-millisecond
    // window is not expanded by host scheduler granularity.
    loop {
        match receiver.try_recv() {
            Ok(WriterMessage::Submit(queued)) => {
                batch.push(queued);
                continue;
            }
            Ok(WriterMessage::Shutdown) => {
                *shutting_down = true;
                continue;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                *shutting_down = true;
                return;
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                if *shutting_down {
                    return;
                }
                if tokio::time::Instant::now() >= deadline {
                    return;
                }
                tokio::task::yield_now().await;
            }
        }
    }
}

pub(crate) fn process_batch(
    target: &SharedDbTarget,
    connection: &mut SqliteConnection,
    batch: Vec<QueuedWrite>,
) {
    let batch_len = batch.len();
    let mut transaction = match connection.transaction_with_behavior(TransactionBehavior::Immediate)
    {
        Ok(transaction) => transaction,
        Err(error) => {
            send_batch_transaction_open_error(target, batch, error);
            return;
        }
    };

    let mut replies: Vec<(ReplyTx, Result<WriteOpResult, StorageError>)> =
        Vec::with_capacity(batch_len);
    let mut pending = batch.into_iter();
    while let Some(queued) = pending.next() {
        let (reply, result) = process_queued_write(target, &mut transaction, queued);
        let rollback = transaction.is_autocommit().then(|| {
            result.as_ref().err().cloned().unwrap_or_else(|| {
                crate::error::failure(
                    sc_storage::StorageErrorKind::Other,
                    crate::constants::CODE_SQLITE,
                    "SQLite ended the outer writer transaction before commit",
                )
            })
        });
        replies.push((reply, result));
        if let Some(cause) = rollback {
            // SQLite already ended this transaction. Never create another
            // savepoint on its stale wrapper: RELEASE could commit new work.
            transaction.set_drop_behavior(rusqlite::DropBehavior::Ignore);
            drop(transaction);
            send_rolled_back_batch(replies, pending, cause);
            return;
        }
    }

    let commit_error = transaction.commit().err().map(|error| {
        sqlite_error(
            target,
            "failed to commit sqlite writer batch transaction",
            error,
        )
    });
    for (reply, result) in replies {
        reply.send(finalize_committed_reply(result, commit_error.as_ref()));
    }
}

fn send_rolled_back_batch(
    replies: Vec<(ReplyTx, Result<WriteOpResult, StorageError>)>,
    pending: std::vec::IntoIter<QueuedWrite>,
    cause: StorageError,
) {
    for (reply, result) in replies {
        reply.send(finalize_committed_reply(result, Some(&cause)));
    }
    let unattempted = crate::error::failure(
        sc_storage::StorageErrorKind::Other,
        crate::constants::CODE_SQLITE,
        "SQLite rolled back the writer batch; this operation was not attempted",
    )
    .with_source(cause);
    for queued in pending {
        queued.reply.send(Err(unattempted.clone()));
    }
}

fn finalize_committed_reply(
    result: Result<WriteOpResult, StorageError>,
    commit_error: Option<&StorageError>,
) -> Result<WriteOpResult, StorageError> {
    let Some(error) = commit_error else {
        return result;
    };
    match result {
        Ok(_) => Err(error.clone()),
        Err(existing) => Err(existing),
    }
}

fn send_batch_transaction_open_error(
    target: &SharedDbTarget,
    batch: Vec<QueuedWrite>,
    error: rusqlite::Error,
) {
    let error = sqlite_error(
        target,
        "failed to open sqlite writer batch transaction",
        error,
    );
    for queued in batch {
        queued.reply.send(Err(error.clone()));
    }
}

pub(crate) fn process_queued_write(
    target: &SharedDbTarget,
    transaction: &mut rusqlite::Transaction<'_>,
    queued: QueuedWrite,
) -> (ReplyTx, Result<WriteOpResult, StorageError>) {
    let savepoint = match transaction.savepoint() {
        Ok(savepoint) => savepoint,
        Err(error) => {
            return (
                queued.reply,
                Err(sqlite_error(
                    target,
                    "failed to open sqlite writer savepoint",
                    error,
                )),
            );
        }
    };

    let result = catch_unwind(AssertUnwindSafe(|| ops::execute(&queued.op, &savepoint)));
    let reply = queued.reply;
    let result = finalize_queued_write(target, savepoint, result);
    (reply, result)
}

fn finalize_queued_write(
    target: &SharedDbTarget,
    savepoint: rusqlite::Savepoint<'_>,
    result: std::thread::Result<Result<WriteOpResult, StorageError>>,
) -> Result<WriteOpResult, StorageError> {
    match result {
        Ok(Ok(op_result)) => commit_savepoint(target, savepoint, op_result),
        Ok(Err(error)) => {
            drop(savepoint);
            Err(error)
        }
        Err(_) => {
            drop(savepoint);
            Err(crate::error::unavailable(
                "sqlite writer operation panicked",
            ))
        }
    }
}

fn commit_savepoint(
    target: &SharedDbTarget,
    savepoint: rusqlite::Savepoint<'_>,
    op_result: WriteOpResult,
) -> Result<WriteOpResult, StorageError> {
    savepoint
        .commit()
        .map_err(|error| sqlite_error(target, "failed to commit sqlite writer savepoint", error))?;
    Ok(op_result)
}
