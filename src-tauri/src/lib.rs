mod commands;
mod logging;
mod webkit;

use smw_core::paths::AppPaths;
use smw_core::progress::Progress;
use smw_core::state::Core;
use std::sync::Arc;
use tauri::{Emitter, Manager};

pub fn run() {
    webkit::apply_workarounds();
    let paths = AppPaths::from_env();
    let _log_guard = logging::init(&paths);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), data = %paths.data.display(), "starting");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let progress = Arc::new(move |p: Progress| {
                let _ = handle.emit("progress", p);
            });
            let rt = tauri::async_runtime::handle().inner().clone();
            let core = Core::new(paths.clone(), rt, progress).map_err(|e| {
                tracing::error!(error = %format!("{e:#}"), "could not load saved data");
                format!("{e:#}")
            })?;
            app.manage(Arc::new(core));
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("error while running the app");
}
