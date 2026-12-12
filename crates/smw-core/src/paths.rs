use std::path::PathBuf;

/// Where the app keeps its files. `SMW_DATA_DIR` / `SMW_CACHE_DIR` override the defaults
/// (used by tests and for running a throwaway instance).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data: PathBuf,
    pub cache: PathBuf,
}

impl AppPaths {
    pub fn from_env() -> Self {
        let data = std::env::var_os("SMW_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("smw"));
        let cache = std::env::var_os("SMW_CACHE_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dirs::cache_dir().unwrap_or_else(|| PathBuf::from(".")).join("smw"));
        Self { data, cache }
    }

    pub fn at(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self { data: root.join("data"), cache: root.join("cache") }
    }

    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }
    pub fn store(&self) -> PathBuf {
        self.data.join("store")
    }
    pub fn downloads(&self) -> PathBuf {
        self.cache.join("downloads")
    }
    pub fn index_file(&self) -> PathBuf {
        self.cache.join("mod-index.json")
    }
    pub fn profiles_file(&self) -> PathBuf {
        self.data.join("profiles.json")
    }
    pub fn installs_file(&self) -> PathBuf {
        self.data.join("installs.json")
    }
    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }
}
