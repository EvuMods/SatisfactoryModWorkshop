use serde::Serialize;
use std::sync::Arc;

/// One progress update for a long-running operation, forwarded to the UI.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    /// Install the work is for, when there is one.
    pub install: Option<String>,
    /// `resolve`, `download`, `extract`, `link`, `upload`, `remove`, `done`.
    pub phase: String,
    /// Mod reference the step is about, when there is one.
    pub item: Option<String>,
    pub current: u64,
    pub total: u64,
}

pub type ProgressFn = Arc<dyn Fn(Progress) + Send + Sync>;

pub fn noop() -> ProgressFn {
    Arc::new(|_| {})
}
