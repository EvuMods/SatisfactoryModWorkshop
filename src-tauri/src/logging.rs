use smw_core::paths::AppPaths;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

/// Logs to `<data>/logs/smw.<date>.log` (one file per day, a week is kept) and to stderr.
/// `SMW_LOG` sets the filter, e.g. `SMW_LOG=debug` or `SMW_LOG=smw_core=trace`.
pub fn init(paths: &AppPaths) -> Option<WorkerGuard> {
    let filter = std::env::var("SMW_LOG").unwrap_or_else(|_| "info,russh=warn,pubgrub=warn".to_string());
    let filter = EnvFilter::try_new(&filter).unwrap_or_else(|_| EnvFilter::new("info,russh=warn,pubgrub=warn"));
    let stderr = fmt::layer().with_writer(std::io::stderr).with_target(false);

    let file = std::fs::create_dir_all(paths.logs()).ok().and_then(|_| {
        RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("smw")
            .filename_suffix("log")
            .max_log_files(7)
            .build(paths.logs())
            .ok()
    });
    let (guard, file_layer) = match file {
        Some(appender) => {
            let (writer, guard) = tracing_appender::non_blocking(appender);
            (Some(guard), Some(fmt::layer().with_writer(writer).with_ansi(false)))
        }
        None => (None, None),
    };
    tracing_subscriber::registry().with(filter).with(stderr).with(file_layer).init();

    std::panic::set_hook(Box::new(|info| {
        tracing::error!(panic = %info, "the app crashed");
    }));
    guard
}
