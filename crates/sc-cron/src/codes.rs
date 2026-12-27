//! Cron's declared error codes. [REQ-CRON-0005]

sc_error::error_codes! {
    classes {
        INVALID_INPUT = "The request or input is invalid; correct it before retrying.",
        SCHEDULE_MISSING = "The requested schedule does not exist.",
        CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
    }
    pub enum CronError;

    INVALID_CRON(expression) wire "CRON.INVALID_CRON"
        => INVALID_INPUT, Error, "invalid cron expression `{expression}`",
           "Correct the cron expression.";
    NOT_FOUND(id: i64) wire "CRON.NOT_FOUND"
        => SCHEDULE_MISSING, Error, "schedule {id} not found", "Use an existing schedule id.";
    LIMIT_REACHED(limit: u64) wire "CRON.LIMIT_REACHED"
        => CONFLICT, Error, "schedule limit {limit} reached", "Remove a schedule before adding another.";
}

#[cfg(test)]
#[path = "../../../docs/errors/catalog.rs"]
mod catalog_docs;
