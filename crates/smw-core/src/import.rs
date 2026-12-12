//! Reading Satisfactory Mod Manager data: its profile/install files and `.smmprofile` exports.

use crate::model::{Auth, Location, LockFile, Profile, ProfileMod};
use crate::secrets::Secret;
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// ---- .smmprofile --------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct SmmProfile {
    #[serde(default)]
    name: String,
    #[serde(default)]
    mods: Option<BTreeMap<String, ProfileMod>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    required_targets: Option<Vec<String>>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Metadata {
    #[serde(rename = "gameVersion", default)]
    game_version: u32,
}

#[derive(Debug, Serialize, Deserialize)]
struct Exported {
    profile: SmmProfile,
    #[serde(default)]
    lockfile: Option<LockFile>,
    #[serde(default)]
    metadata: Option<Metadata>,
}

/// Writes a profile in the format SMM's "Export profile" produces.
pub fn export_smmprofile(profile: &Profile) -> Result<Vec<u8>> {
    let out = Exported {
        profile: SmmProfile { name: profile.name.clone(), mods: Some(profile.mods.clone()), required_targets: None },
        lockfile: Some(profile.lock.clone()),
        metadata: Some(Metadata { game_version: profile.resolved_for }),
    };
    Ok(serde_json::to_vec_pretty(&out)?)
}

/// Reads a `.smmprofile`. The returned profile keeps the exported lock, so the exact
/// versions are preserved as long as they are still installable.
pub fn import_smmprofile(bytes: &[u8]) -> Result<Profile> {
    if bytes.starts_with(b"PK") {
        bail!("this is a profile from Satisfactory Mod Manager 2, which cannot be imported");
    }
    let e: Exported = serde_json::from_slice(bytes).context("this file is not a .smmprofile")?;
    Ok(Profile {
        name: if e.profile.name.is_empty() { "Imported".into() } else { e.profile.name },
        mods: e.profile.mods.unwrap_or_default(),
        lock: e.lockfile.unwrap_or_default(),
        resolved_for: e.metadata.map(|m| m.game_version).unwrap_or(0),
    })
}

// ---- SMM / ficsit-cli data ----------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SmmProfilesFile {
    #[serde(default)]
    profiles: BTreeMap<String, SmmProfile>,
}

#[derive(Debug, Deserialize)]
struct SmmInstall {
    path: String,
    #[serde(default)]
    profile: String,
    #[serde(default)]
    vanilla: bool,
}

#[derive(Debug, Deserialize)]
struct SmmInstallsFile {
    #[serde(default)]
    installations: Vec<SmmInstall>,
}

#[derive(Debug)]
pub struct ImportedInstall {
    pub location: Location,
    pub profile: String,
    pub vanilla: bool,
    /// Password that was embedded in SMM's server URL; goes to the keyring, never to disk or logs.
    pub password: Option<Secret>,
}

#[derive(Debug, Default)]
pub struct SmmData {
    pub profiles: Vec<Profile>,
    pub installs: Vec<ImportedInstall>,
    /// Things that could not be carried over, in plain words.
    pub notes: Vec<String>,
}

/// Where ficsit-cli (the library behind SMM) keeps its files.
pub fn smm_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let dir = dirs::config_dir()?.join("ficsit");
    #[cfg(not(windows))]
    let dir = dirs::home_dir()?.join(".local/share/ficsit");
    dir.join("profiles.json").exists().then_some(dir)
}

fn parse_install(i: SmmInstall, notes: &mut Vec<String>) -> Option<ImportedInstall> {
    let profile = if i.profile.is_empty() { "Default".to_string() } else { i.profile };
    if !i.path.contains("://") {
        return Some(ImportedInstall {
            location: Location::Local { path: i.path },
            profile,
            vanilla: i.vanilla,
            password: None,
        });
    }
    let url = match url::Url::parse(&i.path) {
        Ok(u) => u,
        Err(_) => {
            notes.push("One server entry could not be read and was skipped.".into());
            return None;
        }
    };
    let host = url.host_str().unwrap_or_default().to_string();
    if url.scheme() != "sftp" {
        notes.push(format!("The {} server at {host} was skipped: only SFTP servers are supported.", url.scheme()));
        return None;
    }
    let decode = |s: &str| percent_decode(s);
    let password = url.password().map(|p| Secret::new(decode(p)));
    let root = decode(url.path()).trim_end_matches('/').to_string();
    Some(ImportedInstall {
        location: Location::Sftp {
            host,
            port: url.port().unwrap_or(22),
            user: decode(url.username()),
            auth: Auth::Password,
            root: if root.is_empty() { "/".into() } else { root },
            host_key: None,
        },
        profile,
        vanilla: i.vanilla,
        password,
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Reads SMM's profiles and installs from `dir`. Nothing in `dir` is modified.
pub fn read_smm(dir: &Path) -> Result<SmmData> {
    let mut data = SmmData::default();
    let profiles: SmmProfilesFile = serde_json::from_slice(
        &std::fs::read(dir.join("profiles.json")).map_err(|e| anyhow!("reading SMM's profiles: {e}"))?,
    )
    .context("SMM's profiles.json is not readable")?;
    for (key, p) in profiles.profiles {
        data.profiles.push(Profile {
            name: if p.name.is_empty() { key } else { p.name },
            mods: p.mods.unwrap_or_default(),
            lock: LockFile::default(),
            resolved_for: 0,
        });
    }
    if let Ok(bytes) = std::fs::read(dir.join("installations.json")) {
        let installs: SmmInstallsFile =
            serde_json::from_slice(&bytes).context("SMM's installations.json is not readable")?;
        for i in installs.installations {
            if let Some(parsed) = parse_install(i, &mut data.notes) {
                data.installs.push(parsed);
            }
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smmprofile_round_trip() {
        let mut p = Profile { name: "MP1".into(), resolved_for: 520140, ..Default::default() };
        p.mods.insert("SML".into(), ProfileMod::default());
        p.mods.insert("Off".into(), ProfileMod { version: "1.2.3".into(), enabled: false });
        p.lock.mods.insert("SML".into(), crate::model::LockedMod { version: "3.12.1".into(), ..Default::default() });
        let bytes = export_smmprofile(&p).unwrap();
        let back = import_smmprofile(&bytes).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn reads_what_smm_writes() {
        let smm = br#"{"profile":{"mods":{"A":{"version":">=0.0.0","enabled":true}},"name":"X","required_targets":["Windows"]},
            "lockfile":{"mods":{"A":{"version":"1.0.0","dependencies":null,"targets":{"Windows":{"hash":"h","link":"l"}}}},"version":1},
            "metadata":{"gameVersion":365306}}"#;
        let p = import_smmprofile(smm).unwrap();
        assert_eq!(p.name, "X");
        assert_eq!(p.lock.mods["A"].targets["Windows"].hash, "h");
        assert_eq!(p.resolved_for, 365306);
        assert!(import_smmprofile(b"PK\x03\x04").is_err());
    }

    #[test]
    fn smm_files_and_server_urls() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("profiles.json"),
            r#"{"profiles":{"Default":{"mods":null,"name":"Default","required_targets":null},
                "MP1":{"mods":{"SML":{"version":">=0.0.0","enabled":true}},"name":"MP1"}},"selected_profile":"MP1","version":0}"#,
        )
        .unwrap();
        std::fs::write(
            dir.path().join("installations.json"),
            r#"{"installations":[{"path":"/games/Satisfactory","profile":"MP1","vanilla":false},
                {"path":"sftp://admin:p%40ss%21word@example.lan:2022/","profile":"MP1","vanilla":false},
                {"path":"ftp://u:p@old.lan:21/srv","profile":"Default","vanilla":false}],"version":0}"#,
        )
        .unwrap();
        let data = read_smm(dir.path()).unwrap();
        assert_eq!(data.profiles.len(), 2);
        assert_eq!(data.installs.len(), 2);
        assert_eq!(data.notes.len(), 1);
        let server = &data.installs[1];
        assert_eq!(server.password.as_ref().unwrap().expose(), "p@ss!word");
        assert_eq!(format!("{:?}", server.password), "Some(Secret(***))");
        match &server.location {
            Location::Sftp { host, port, user, root, .. } => {
                assert_eq!((host.as_str(), *port, user.as_str(), root.as_str()), ("example.lan", 2022, "admin", "/"));
            }
            _ => panic!("expected sftp"),
        }
    }
}
