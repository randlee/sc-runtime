// Widget operations shared by every database layout.
//
// Each layout file includes this one, then defines `Stores`.

use api_types::{CreateWidget, DeleteWidget, DeletedRow, GetWidget, Widget, WidgetId, WidgetName};

pub mod codes {
    sc_error::error_codes! {
        classes {
            NOT_FOUND = "The named item does not exist.",
            CONFLICT = "The operation conflicts with the current state; it may succeed if retried later.",
            UNAVAILABLE = "A dependency or resource is unavailable or timed out; retrying later may succeed.",
            INTERNAL = "An unexpected internal failure, including a panic caught at an adapter boundary.",
        }
        pub enum ServiceError;
        WIDGET_NOT_FOUND(cause) wire "WIDGET.NOT_FOUND"
            => NOT_FOUND, Error, "{cause}", "create the widget, then get the returned id";
        ROW_NOT_FOUND(cause) wire "ROW.NOT_FOUND"
            => NOT_FOUND, Error, "{cause}", "create the row, then delete the returned id";
        ROW_UNKNOWN_TABLE(cause) wire "ROW.UNKNOWN_TABLE"
            => NOT_FOUND, Error, "{cause}", "delete a row from widgets";
    }
}

sc_error::error_codes! {
    classes {
        UNAVAILABLE = "A store needed by this application could not be opened.",
    }
    pub enum StoreOpenError;

    OPEN_FAILED wire "STORE.OPEN"
        => UNAVAILABLE, Error, "a store could not be opened", "Check the database path or URL and restart the daemon.";
}

const WIDGETS: &str = "widgets";

/// One widget row after the layout has parsed it.
///
/// The id and name are parsed once at the store boundary. Callers do not
/// parse them again.
struct RowText {
    id: WidgetId,
    name: WidgetName,
}

/// What a layout did with one widget row.
enum Remove {
    /// The id is not stored.
    Missing,
    /// The layout removed the row.
    Gone,
}

/// Checks that this process can reach its stores.
///
/// The no-database layout has no engine to contact and returns [`Ok`].
/// Every other layout runs a probe statement on each store it opened.
///
/// # Errors
///
/// Returns the store's mapped [`sc_error::Error`] when a probe fails.
pub async fn ready(stores: &Stores) -> Result<(), sc_error::Error> {
    stores.check_connectivity().await
}

/// Creates a widget. A duplicate name is allowed.
///
/// # Errors
///
/// Returns `INPUT.INVALID` when `name` is empty or only whitespace, and an
/// internal error when the insert fails.
pub async fn create_widget(
    stores: &Stores,
    input: CreateWidget,
) -> Result<Widget, sc_error::Error> {
    let name = WidgetName::parse(input.name.as_str())?;
    let row = stores.insert_widget_row(name.as_str()).await?;
    Ok(stored_widget(row))
}

/// Gets a widget by id.
///
/// # Errors
///
/// Returns `WIDGET.NOT_FOUND` when the id is absent, and an internal error
/// when the query fails.
pub async fn get_widget(stores: &Stores, input: GetWidget) -> Result<Widget, sc_error::Error> {
    let row = stores.fetch_widget_row(input.id.as_str()).await?;
    match row {
        Some(row) => Ok(stored_widget(row)),
        None => Err(widget_error(
            codes::widget_not_found,
            "the id is not in the store",
        )),
    }
}

/// Deletes one row. `delete row <table> <id>` and `widget delete` both call this.
///
/// # Errors
///
/// Returns `ROW.UNKNOWN_TABLE` when `table` is not `widgets`, and `ROW.NOT_FOUND`
/// when the id is absent or not a widget id.
pub async fn delete_row(
    stores: &Stores,
    table: &str,
    id: &str,
) -> Result<DeletedRow, sc_error::Error> {
    if table != WIDGETS {
        return Err(widget_error(
            codes::row_unknown_table,
            "the table is not stored by this layout",
        ));
    }
    let id = WidgetId::parse(id).map_err(|_| missing_row())?;
    delete_widget_id(stores, id).await
}

/// Application command for the same delete as [`delete_row`] on `widgets`.
///
/// # Errors
///
/// Returns the same errors as [`delete_row`] for table `widgets`.
pub async fn delete_widget(
    stores: &Stores,
    input: DeleteWidget,
) -> Result<DeletedRow, sc_error::Error> {
    delete_widget_id(stores, input.id).await
}

async fn delete_widget_id(stores: &Stores, id: WidgetId) -> Result<DeletedRow, sc_error::Error> {
    match stores.remove_widget_row(id.as_str()).await? {
        Remove::Missing => Err(missing_row()),
        Remove::Gone => Ok(DeletedRow {
            table: WIDGETS.to_owned(),
            id: id.into(),
        }),
    }
}

fn missing_row() -> sc_error::Error {
    widget_error(codes::row_not_found, "the id is not in the table")
}

fn stored_widget(row: RowText) -> Widget {
    Widget {
        id: row.id,
        name: row.name,
    }
}

fn widget_error(
    make: impl FnOnce(&'static str) -> sc_error::Error,
    cause: &'static str,
) -> sc_error::Error {
    make(cause).with_field("cause", cause)
}
