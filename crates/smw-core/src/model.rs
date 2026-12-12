use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

fn null_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

/// Build flavour a mod is compiled for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum TargetName {
    Windows,
    WindowsServer,
    LinuxServer,
}

impl TargetName {
    pub fn as_str(self) -> &'static str {
        match self {
            TargetName::Windows => "Windows",
            TargetName::WindowsServer => "WindowsServer",
            TargetName::LinuxServer => "LinuxServer",
        }
    }
    pub fn is_server(self) -> bool {
        self != TargetName::Windows
    }
}

impl std::fmt::Display for TargetName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---- lockfile (same shape SMM writes, plus optional extras) -------------------------------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LockedTarget {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub link: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LockedMod {
    pub version: String,
    #[serde(default, deserialize_with = "null_default")]
    pub dependencies: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "null_default")]
    pub targets: BTreeMap<String, LockedTarget>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockFile {
    #[serde(default, deserialize_with = "null_default")]
    pub mods: BTreeMap<String, LockedMod>,
    #[serde(default = "lock_version")]
    pub version: u32,
}

fn lock_version() -> u32 {
    1
}

impl Default for LockFile {
    fn default() -> Self {
        Self { mods: BTreeMap::new(), version: 1 }
    }
}

// ---- profiles -----------------------------------------------------------------------------

fn any_version() -> String {
    ">=0.0.0".into()
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileMod {
    /// Semver constraint; `>=0.0.0` means "latest that works", an exact version means pinned.
    #[serde(default = "any_version", alias = "constraint")]
    pub version: String,
    #[serde(default = "yes")]
    pub enabled: bool,
}

impl Default for ProfileMod {
    fn default() -> Self {
        Self { version: any_version(), enabled: true }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// Mods the user asked for. Dependencies only appear in `lock`.
    #[serde(default, deserialize_with = "null_default")]
    pub mods: BTreeMap<String, ProfileMod>,
    #[serde(default)]
    pub lock: LockFile,
    /// Game changelist the lock was resolved against (0 = no install was assigned).
    #[serde(default)]
    pub resolved_for: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Profiles {
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

// ---- installs -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkMode {
    #[default]
    Auto,
    Symlink,
    Hardlink,
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Auth {
    /// Password kept in the OS keyring under the install id.
    Password,
    /// Private key file; an optional passphrase is kept in the keyring.
    Key { path: String },
    /// Keys offered by the running ssh-agent.
    Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Location {
    Local {
        path: String,
    },
    Sftp {
        host: String,
        port: u16,
        user: String,
        auth: Auth,
        /// Game root as seen through SFTP.
        root: String,
        /// `SHA256:…` fingerprint accepted by the user; connections refuse anything else.
        #[serde(default)]
        host_key: Option<String>,
    },
}

/// How Steam (or nothing) is reached for a local install.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Launcher {
    Steam,
    SteamFlatpak,
    SteamSnap,
    Manual,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameInfo {
    pub target: TargetName,
    /// Game version (Unreal changelist).
    pub changelist: u32,
    /// `stable` / `experimental` when known.
    #[serde(default)]
    pub branch: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellOpts {
    /// Use an SSH shell (when the server offers one) to unpack archives remotely.
    #[serde(default)]
    pub enabled: bool,
    /// Command run on the server after a successful deploy, e.g. a service restart.
    #[serde(default)]
    pub post_apply: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Install {
    pub id: String,
    pub name: String,
    pub location: Location,
    pub profile: String,
    /// Mods switched off for this install without touching the profile.
    #[serde(default)]
    pub vanilla: bool,
    #[serde(default)]
    pub link_mode: LinkMode,
    #[serde(default)]
    pub launcher: Option<Launcher>,
    /// Overrides the default launch command (run through the shell).
    #[serde(default)]
    pub launch_command: Option<String>,
    #[serde(default)]
    pub shell: ShellOpts,
    /// Last detected platform/version, refreshed whenever the install is inspected.
    #[serde(default)]
    pub info: Option<GameInfo>,
    /// Fingerprint of the lock last applied; differs from the profile's when out of sync.
    #[serde(default)]
    pub applied: Option<String>,
}

impl Install {
    pub fn is_local(&self) -> bool {
        matches!(self.location, Location::Local { .. })
    }
    pub fn local_path(&self) -> Option<&str> {
        match &self.location {
            Location::Local { path } => Some(path),
            _ => None,
        }
    }
    /// Human-readable location without credentials.
    pub fn describe(&self) -> String {
        self.location.describe()
    }
}

impl Location {
    pub fn describe(&self) -> String {
        match self {
            Location::Local { path } => path.clone(),
            Location::Sftp { host, port, user, root, .. } => format!("sftp://{user}@{host}:{port}{root}"),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Installs {
    #[serde(default)]
    pub installs: Vec<Install>,
}

// ---- settings -----------------------------------------------------------------------------

fn default_concurrency() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub selected_install: Option<String>,
    #[serde(default)]
    pub favourites: Vec<String>,
    /// mod reference → version the user chose to skip in "update all".
    #[serde(default)]
    pub ignored_updates: BTreeMap<String, String>,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    /// Set once the SMM import prompt was answered.
    #[serde(default)]
    pub smm_import_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            selected_install: None,
            favourites: vec![],
            ignored_updates: BTreeMap::new(),
            concurrency: default_concurrency(),
            smm_import_done: false,
        }
    }
}
