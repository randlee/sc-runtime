// Selected from atm-core 08db61f4f4e5057b1f6b77301a9a6766b2224a1d; do not edit copied items.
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
pub(crate) async fn collect_batch(
    receiver: &mut tokio::sync::mpsc::Receiver<WriterMessage>,
    batch: &mut Vec<QueuedWrite>,
    shutting_down: &mut bool,
    budget: Duration,
) {
    let deadline = tokio::time::Instant::now() + budget;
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

fn copy_error(target: &SharedDbTarget, error: &StorageError) -> StorageError {
    let _ = target;
    error.clone()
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
