//! Development aid: serves the core's commands over HTTP on localhost so the UI can be run
//! and tested in an ordinary browser (`pnpm dev`, which proxies `/__bridge` here).
//! Not part of the shipped app.
//!
//!   SMW_DATA_DIR=/tmp/x/data SMW_CACHE_DIR=/tmp/x/cache cargo run -p smw-core --example devbridge

use smw_core::paths::AppPaths;
use smw_core::progress::Progress;
use smw_core::state::Core;
use std::sync::{Arc, Mutex};

fn main() -> smw_core::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let events: Arc<Mutex<Vec<Progress>>> = Arc::new(Mutex::new(vec![]));
    let sink = events.clone();
    let core = Arc::new(Core::new(
        AppPaths::from_env(),
        rt.handle().clone(),
        Arc::new(move |p| sink.lock().unwrap().push(p)),
    )?);
    let server = tiny_http::Server::http("127.0.0.1:1421").map_err(|e| smw_core::err!("{e}"))?;
    eprintln!("dev bridge on http://127.0.0.1:1421, data in {}", core.paths.data.display());

    for mut req in server.incoming_requests() {
        let core = core.clone();
        let events = events.clone();
        let handle = rt.handle().clone();
        std::thread::spawn(move || {
            let body = match req.url() {
                "/events" => serde_json::to_string(&std::mem::take(&mut *events.lock().unwrap())).unwrap(),
                "/rpc" => {
                    let mut text = String::new();
                    let _ = req.as_reader().read_to_string(&mut text);
                    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
                    let cmd = v["cmd"].as_str().unwrap_or("").to_string();
                    match handle.block_on(smw_core::rpc::dispatch(&core, &cmd, v["args"].clone())) {
                        Ok(ok) => serde_json::json!({ "ok": ok }).to_string(),
                        Err(e) => {
                            tracing::error!(command = %cmd, error = %format!("{e:#}"), "command failed");
                            serde_json::json!({ "error": format!("{e:#}") }).to_string()
                        }
                    }
                }
                _ => "{}".to_string(),
            };
            let header = tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
            let _ = req.respond(tiny_http::Response::from_string(body).with_header(header));
        });
    }
    Ok(())
}
