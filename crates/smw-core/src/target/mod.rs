//! A place mods get installed into: a local game directory or a server reached over SFTP.

pub mod local;
pub mod sftp;

use crate::model::{GameInfo, TargetName};
use crate::modstore::{parse_uplugin, MARKER};
use anyhow::{anyhow, bail, Result};
use async_trait::async_trait;

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
}

/// Read access to a game directory. Paths are relative to the game root, `/`-separated.
#[async_trait]
pub trait TargetFs: Send + Sync {
    async fn exists(&self, rel: &str) -> Result<bool>;
    async fn read(&self, rel: &str) -> Result<Vec<u8>>;
    /// Entries of a directory; empty when it does not exist.
    async fn list(&self, rel: &str) -> Result<Vec<DirEntry>>;
}

pub const MODS_DIR: &str = "FactoryGame/Mods";
pub const GAME_FEATURES: &str = "GameFeatures";

/// Version files in the order they are tried, newest layouts last as in the game's history.
const VERSION_FILES: &[(&str, TargetName)] = &[
    ("Engine/Binaries/Linux/FactoryServer-Linux-Shipping.version", TargetName::LinuxServer),
    ("Engine/Binaries/Win64/FactoryServer-Win64-Shipping.version", TargetName::WindowsServer),
    ("Engine/Binaries/Win64/FactoryGameSteam-Win64-Shipping.version", TargetName::Windows),
    ("Engine/Binaries/Win64/FactoryGameEGS-Win64-Shipping.version", TargetName::Windows),
    ("Engine/Binaries/Linux/UnrealServer-Linux-Shipping.version", TargetName::LinuxServer),
    ("Engine/Binaries/Win64/UnrealServer-Win64-Shipping.version", TargetName::WindowsServer),
    ("Engine/Binaries/Win64/FactoryGame-Win64-Shipping.version", TargetName::Windows),
];

const EXECUTABLES: &[&str] = &[
    "FactoryServer.sh",
    "FactoryServer.exe",
    "FactoryGameSteam.exe",
    "FactoryGameEGS.exe",
    "FactoryGame.exe",
];

/// Checks that `fs` is a Satisfactory install and reads its platform and version.
pub async fn detect(fs: &dyn TargetFs) -> Result<GameInfo> {
    let mut found_exe = false;
    for exe in EXECUTABLES {
        if fs.exists(exe).await? {
            found_exe = true;
            break;
        }
    }
    if !found_exe {
        bail!("this folder is not a Satisfactory install (no FactoryGame or FactoryServer executable in it)");
    }
    for (file, target) in VERSION_FILES {
        if fs.exists(file).await? {
            let bytes = fs.read(file).await?;
            let v: serde_json::Value = serde_json::from_slice(&bytes)
                .map_err(|e| anyhow!("{file} is not readable: {e}"))?;
            let changelist = v
                .get("Changelist")
                .and_then(|c| c.as_u64())
                .ok_or_else(|| anyhow!("{file} has no Changelist"))? as u32;
            return Ok(GameInfo { target: *target, changelist, branch: None });
        }
    }
    bail!("could not find the game's version file; is the install complete?")
}

/// A mod directory found in the game.
#[derive(Debug, Clone)]
pub struct Installed {
    pub reference: String,
    /// Path relative to the game root.
    pub rel: String,
    /// Hash from the `.smm` marker; `None` means the directory was not put there by a mod manager.
    pub marker: Option<String>,
}

pub fn mod_rel(reference: &str, game_feature: bool) -> String {
    if game_feature {
        format!("{MODS_DIR}/{GAME_FEATURES}/{reference}")
    } else {
        format!("{MODS_DIR}/{reference}")
    }
}

/// Every mod directory currently in the game, managed or not.
pub async fn installed_mods(fs: &dyn TargetFs) -> Result<Vec<Installed>> {
    let mut out = vec![];
    for (dir, skip) in [
        (MODS_DIR.to_string(), Some(GAME_FEATURES)),
        (format!("{MODS_DIR}/{GAME_FEATURES}"), None),
    ] {
        for e in fs.list(&dir).await? {
            if !e.is_dir || Some(e.name.as_str()) == skip || e.name.starts_with('.') {
                continue;
            }
            let rel = format!("{dir}/{}", e.name);
            let marker_rel = format!("{rel}/{MARKER}");
            let marker = if fs.exists(&marker_rel).await? {
                Some(String::from_utf8_lossy(&fs.read(&marker_rel).await?).trim().to_string())
            } else {
                None
            };
            out.push(Installed { reference: e.name, rel, marker });
        }
    }
    Ok(out)
}

/// Version the installed copy of a mod reports in its `.uplugin`, if it can be read.
pub async fn installed_version(fs: &dyn TargetFs, installed: &Installed) -> Option<String> {
    let rel = format!("{}/{}.uplugin", installed.rel, installed.reference);
    let bytes = fs.read(&rel).await.ok()?;
    parse_uplugin(&bytes).sem_version
}
