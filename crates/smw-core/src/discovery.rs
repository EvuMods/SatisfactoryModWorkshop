//! Finds Satisfactory installs in Steam libraries (native, Flatpak, Snap, Windows).

use crate::model::{GameInfo, Launcher};
use crate::target::{detect, local::LocalFs};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub const GAME_APP_ID: u32 = 526870;
pub const SERVER_APP_ID: u32 = 1690800;

#[derive(Debug, Clone, Serialize)]
pub struct Discovered {
    pub path: String,
    pub launcher: Launcher,
    pub info: GameInfo,
    pub is_server: bool,
}

fn steam_roots() -> Vec<(PathBuf, Launcher)> {
    let mut roots = vec![];
    #[cfg(unix)]
    {
        if let Some(home) = dirs::home_dir() {
            roots.push((home.join(".steam/steam"), Launcher::Steam));
            if let Some(data) = dirs::data_dir() {
                roots.push((data.join("Steam"), Launcher::Steam));
            }
            roots.push((home.join(".var/app/com.valvesoftware.Steam/.steam/steam"), Launcher::SteamFlatpak));
            roots.push((home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"), Launcher::SteamFlatpak));
            roots.push((home.join("snap/steam/common/.local/share/Steam"), Launcher::SteamSnap));
        }
    }
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        if let Ok(key) = winreg::RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(path) = key.get_value::<String, _>("SteamPath") {
                roots.push((PathBuf::from(path), Launcher::Steam));
            }
        }
        roots.push((PathBuf::from(r"C:\Program Files (x86)\Steam"), Launcher::Steam));
    }
    roots
}

/// Pulls `"key"  "value"` pairs out of Valve's text format; nesting is ignored.
pub fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let mut out = vec![];
    for line in text.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        // `\t"key"\t\t"value"` splits into ["\t", key, "\t\t", value, ""]
        if parts.len() >= 5 && parts[1].eq_ignore_ascii_case(key) {
            out.push(parts[3].replace("\\\\", "\\"));
        }
    }
    out
}

fn find_dir(base: &Path, names: &[&str]) -> Option<PathBuf> {
    names.iter().map(|n| base.join(n)).find(|p| p.is_dir())
}

/// Scans every known Steam location. Each install is reported once.
pub async fn discover() -> Vec<Discovered> {
    let mut found: Vec<Discovered> = vec![];
    let mut seen = std::collections::HashSet::new();
    for (root, launcher) in steam_roots() {
        let Some(apps) = find_dir(&root, &["steamapps", "SteamApps"]) else { continue };
        let Ok(vdf) = std::fs::read_to_string(apps.join("libraryfolders.vdf")) else { continue };
        let mut libraries: Vec<PathBuf> = vdf_values(&vdf, "path").into_iter().map(PathBuf::from).collect();
        libraries.push(root.clone());
        for lib in libraries {
            let Some(apps) = find_dir(&lib, &["steamapps", "SteamApps"]) else { continue };
            for (app, is_server) in [(GAME_APP_ID, false), (SERVER_APP_ID, true)] {
                let Ok(manifest) = std::fs::read_to_string(apps.join(format!("appmanifest_{app}.acf"))) else {
                    continue;
                };
                let Some(dir) = vdf_values(&manifest, "installdir").into_iter().next() else { continue };
                let path = apps.join("common").join(dir);
                let real = std::fs::canonicalize(&path).unwrap_or(path.clone());
                if !seen.insert(real.clone()) {
                    continue;
                }
                let Ok(mut info) = detect(&LocalFs::new(&real)).await else {
                    tracing::debug!(path = %real.display(), "Steam lists an install that is not usable");
                    continue;
                };
                let beta = vdf_values(&manifest, "BetaKey").into_iter().next().unwrap_or_default();
                info.branch = Some(
                    if beta.is_empty() || beta.eq_ignore_ascii_case("public") { "stable" } else { "experimental" }
                        .to_string(),
                );
                found.push(Discovered { path: real.to_string_lossy().to_string(), launcher, info, is_server });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vdf_pairs() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/home/u/.local/share/Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\\\\Steam\"\n\t}\n}";
        assert_eq!(vdf_values(text, "path"), vec!["/home/u/.local/share/Steam", "D:\\Games\\Steam"]);
        let acf = "\t\"installdir\"\t\t\"Satisfactory\"\n\t\"UserConfig\"\n\t{\n\t\t\"BetaKey\"\t\t\"experimental\"\n\t}";
        assert_eq!(vdf_values(acf, "installdir"), vec!["Satisfactory"]);
        assert_eq!(vdf_values(acf, "betakey"), vec!["experimental"]);
    }
}
