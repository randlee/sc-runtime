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
    let mut cache = stmt_cache::WriterStatementCache;
    let mut shutting_down = false;
    loop {
        let Some(work) = runtime /* allow: dedicated writer OS thread drives its own current-thread runtime, not a Tokio worker; copied from atm-core 08db61f4 (owner 3 Dec) */ .block_on(receive_next_work(
            &mut receiver,
            shutting_down,
        )) else {
            break;
        };
        match work {
            WriterWork::Primary(first) => {
                let mut batch = vec![first];
                runtime /* allow: dedicated writer OS thread drives its own current-thread runtime, not a Tokio worker; copied from atm-core 08db61f4 (owner 3 Dec) */ .block_on(collect_batch(
                    &mut receiver,
                    &mut batch,
                    &mut shutting_down,
                    batch_time_budget,
                ));
                for item in &batch {
                    item.timing.start();
                }
                serial_queue.with_connection(|connection| {
                    process_batch(&target, connection, &mut cache, batch);
                });
            }
        }
    }
    serial_queue.with_connection(|connection| {
        checkpoint_writer_connection(target.as_ref(), connection, observability.as_ref());
    });
}

pub(crate) enum WriterWork {
    Primary(QueuedWrite),
}

pub(crate) async fn receive_next_work(
    receiver: &mut tokio::sync::mpsc::Receiver<WriterMessage>,
    shutting_down: bool,
) -> Option<WriterWork> {
    if shutting_down {
        match receiver.try_recv() {
            Ok(WriterMessage::Submit { op, reply, timing }) => {
                Some(WriterWork::Primary(QueuedWrite { op, reply, timing }))
            }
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
            Ok(WriterMessage::Submit { op, reply, timing }) => {
                Some(WriterWork::Primary(QueuedWrite { op, reply, timing }))
            }
            Ok(WriterMessage::Shutdown) => {
                drain_submit_replies(receiver);
                None
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => None,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => match receiver.recv().await {
                Some(WriterMessage::Submit { op, reply, timing }) => {
                    Some(WriterWork::Primary(QueuedWrite { op, reply, timing }))
                }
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
            Ok(WriterMessage::Submit { op, reply, timing }) => {
                batch.push(QueuedWrite { op, reply, timing });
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
    cache: &mut stmt_cache::WriterStatementCache,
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

    let mut replies: Vec<(ReplyTx, Result<WriteOpResult, AtmError>)> =
        Vec::with_capacity(batch_len);
    let mut batch = batch.into_iter();
    while let Some(queued) = batch.next() {
        let (reply, result) = process_queued_write(target, &mut transaction, cache, queued);
        if let Err(error) = &result
            && transaction.is_autocommit()
        {
            for (reply, _) in replies {
                reply.send(Err(copy_error(target, error)));
            }
            reply.send(Err(copy_error(target, error)));
            for queued in batch {
                queued.reply.send(Err(copy_error(target, error)));
            }
            return;
        }
        replies.push((reply, result));
    }

    let commit_error = transaction.commit().err().map(|error| {
        sqlite_error(
            target,
            "failed to commit sqlite writer batch transaction",
            error,
        )
    });
    for (reply, result) in replies {
        reply.send(finalize_committed_reply(
            target,
            result,
            commit_error.as_ref(),
        ));
    }
}

fn finalize_committed_reply(
    target: &SharedDbTarget,
    result: Result<WriteOpResult, AtmError>,
    commit_error: Option<&AtmError>,
) -> Result<WriteOpResult, AtmError> {
    let Some(error) = commit_error else {
        return result;
    };
    match result {
        Ok(_) => Err(copy_error(target, error)),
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
        queued.reply.send(Err(copy_error(target, &error)));
    }
}

pub(crate) fn process_queued_write(
    target: &SharedDbTarget,
    transaction: &mut rusqlite::Transaction<'_>,
    cache: &mut stmt_cache::WriterStatementCache,
    queued: QueuedWrite,
) -> (ReplyTx, Result<WriteOpResult, AtmError>) {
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

    let result = catch_unwind(AssertUnwindSafe(|| {
        ops::execute(&queued.op, &savepoint, cache, target)
    }));
    let reply = queued.reply;
    let result = finalize_queued_write(target, savepoint, result);
    (reply, result)
}

fn finalize_queued_write(
    target: &SharedDbTarget,
    savepoint: rusqlite::Savepoint<'_>,
    result: std::thread::Result<Result<WriteOpResult, AtmError>>,
) -> Result<WriteOpResult, AtmError> {
    match result {
        Ok(Ok(op_result)) => commit_savepoint(target, savepoint, op_result),
        Ok(Err(error)) => {
            drop(savepoint);
            Err(error)
        }
        Err(_) => {
            drop(savepoint);
            Err(AtmError::daemon_unavailable(
                "sqlite writer operation panicked",
            ))
        }
    }
}

fn commit_savepoint(
    target: &SharedDbTarget,
    savepoint: rusqlite::Savepoint<'_>,
    op_result: WriteOpResult,
) -> Result<WriteOpResult, AtmError> {
    savepoint.commit().map_err(|error| {
        let mut error = sqlite_error(target, "failed to commit sqlite writer savepoint", error);
        error.phase = Some(crate::constants::CODE_COMMIT);
        error
    })?;
    Ok(op_result)
}

fn copy_error(target: &SharedDbTarget, error: &AtmError) -> AtmError {
    let _ = target;
    error.clone()
}
