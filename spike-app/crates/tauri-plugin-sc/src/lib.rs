use sc_transport::Client;
use serde_json::Value;
use tauri::{
    Runtime, State,
    plugin::{Builder, TauriPlugin},
};

#[tauri::command]
async fn call(client: State<'_, Client>, op: String, input: Value) -> Result<Value, String> {
    const OP_SEGMENT: percent_encoding::AsciiSet = percent_encoding::NON_ALPHANUMERIC.remove(b'.');
    let op = percent_encoding::utf8_percent_encode(&op, &OP_SEGMENT);
    client
        .post(&format!("/ops/{op}"), &input)
        .await
        .map_err(|error| error.to_string())
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("sc")
        .invoke_handler(tauri::generate_handler![call])
        .build()
}
