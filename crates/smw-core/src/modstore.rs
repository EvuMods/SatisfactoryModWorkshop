//! Extracted mods, one directory per `(mod, version, target)`, shared by every profile.

use crate::model::{LockFile, Profiles};
use crate::paths::AppPaths;
use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Marker file SMM also uses: its content is the archive hash of what is installed there.
pub const MARKER: &str = ".smm";

pub fn entry_path(paths: &AppPaths, reference: &str, version: &str, target: &str) -> PathBuf {
    paths.store().join(reference).join(version).join(target)
}

/// Extracts `archive` into the store unless that exact archive is already there.
pub fn ensure_extracted(
    paths: &AppPaths,
    reference: &str,
    version: &str,
    target: &str,
    archive: &Path,
    hash: &str,
) -> Result<PathBuf> {
    let dest = entry_path(paths, reference, version, target);
    if let Ok(existing) = std::fs::read_to_string(dest.join(MARKER)) {
        if existing.trim() == hash {
            return Ok(dest);
        }
    }
    let parent = dest.parent().unwrap();
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".{target}.tmp"));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    extract_zip(archive, &tmp).with_context(|| format!("extracting {reference} {version}"))?;
    std::fs::write(tmp.join(MARKER), hash)?;
    if dest.exists() {
        std::fs::remove_dir_all(&dest)?;
    }
    std::fs::rename(&tmp, &dest)?;
    Ok(dest)
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        // `enclosed_name` rejects absolute paths and `..`, so an archive cannot write outside `dest`.
        let Some(rel) = entry.enclosed_name() else {
            bail!("archive contains an unsafe path (entry {i})");
        };
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut f = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut f)?;
        }
    }
    Ok(())
}

/// What the `.uplugin` at the root of an extracted mod says.
#[derive(Debug, Default, Clone)]
pub struct PluginInfo {
    pub game_feature: bool,
    pub sem_version: Option<String>,
}

pub fn parse_uplugin(bytes: &[u8]) -> PluginInfo {
    // .uplugin files sometimes start with a UTF-8 BOM.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let v: serde_json::Value = serde_json::from_slice(bytes).unwrap_or_default();
    PluginInfo {
        game_feature: v.get("GameFeature").and_then(|b| b.as_bool()).unwrap_or(false),
        sem_version: v.get("SemVersion").and_then(|s| s.as_str()).map(str::to_string),
    }
}

pub fn plugin_info(dir: &Path) -> PluginInfo {
    let Ok(rd) = std::fs::read_dir(dir) else { return PluginInfo::default() };
    for e in rd.flatten() {
        if e.path().extension().is_some_and(|x| x == "uplugin") {
            if let Ok(bytes) = std::fs::read(e.path()) {
                return parse_uplugin(&bytes);
            }
        }
    }
    PluginInfo::default()
}

/// All regular files below `dir`, relative, with `/` separators.
pub fn list_files(dir: &Path) -> Result<Vec<String>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let p = e.path();
            if e.file_type()?.is_dir() {
                walk(base, &p, out)?;
            } else {
                let rel = p.strip_prefix(base).unwrap();
                out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
            }
        }
        Ok(())
    }
    let mut out = vec![];
    walk(dir, dir, &mut out)?;
    out.sort();
    Ok(out)
}

/// Removes store entries no profile's lock refers to. Returns bytes freed.
pub fn gc(paths: &AppPaths, profiles: &Profiles) -> Result<u64> {
    let mut keep: HashSet<(String, String)> = HashSet::new();
    for p in profiles.profiles.values() {
        collect(&p.lock, &mut keep);
    }
    let mut freed = 0;
    let Ok(mods) = std::fs::read_dir(paths.store()) else { return Ok(0) };
    for m in mods.flatten() {
        let reference = m.file_name().to_string_lossy().to_string();
        let Ok(versions) = std::fs::read_dir(m.path()) else { continue };
        let mut left = 0;
        for v in versions.flatten() {
            let version = v.file_name().to_string_lossy().to_string();
            if keep.contains(&(reference.clone(), version)) {
                left += 1;
            } else {
                freed += crate::cache::dir_size(&v.path());
                std::fs::remove_dir_all(v.path())?;
            }
        }
        if left == 0 {
            let _ = std::fs::remove_dir(m.path());
        }
    }
    Ok(freed)
}

fn collect(lock: &LockFile, keep: &mut HashSet<(String, String)>) {
    for (r, m) in &lock.mods {
        keep.insert((r.clone(), m.version.clone()));
    }
}
