//! The UI talks to the core through one command; `smw_core::rpc` knows the operations.

use serde_json::Value;
use smw_core::state::Core;
use std::sync::Arc;
use tauri::State;

#[tauri::command]
async fn rpc(core: State<'_, Arc<Core>>, cmd: String, args: Value) -> Result<Value, String> {
    smw_core::rpc::dispatch(&core, &cmd, args).await.map_err(|e| {
        let msg = format!("{e:#}");
        tracing::error!(command = %cmd, error = %msg, "command failed");
        msg
    })
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![rpc]
}
