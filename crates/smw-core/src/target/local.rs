use super::{DirEntry, TargetFs};
use crate::model::LinkMode;
use anyhow::{Context, Result};
use async_trait::async_trait;
use std::path::{Path, PathBuf};

pub struct LocalFs {
    pub root: PathBuf,
}

impl LocalFs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
    pub fn abs(&self, rel: &str) -> PathBuf {
        let mut p = self.root.clone();
        for part in rel.split('/').filter(|s| !s.is_empty()) {
            p.push(part);
        }
        p
    }
}

#[async_trait]
impl TargetFs for LocalFs {
    async fn exists(&self, rel: &str) -> Result<bool> {
        Ok(self.abs(rel).exists())
    }
    async fn read(&self, rel: &str) -> Result<Vec<u8>> {
        let p = self.abs(rel);
        std::fs::read(&p).with_context(|| format!("reading {}", p.display()))
    }
    async fn list(&self, rel: &str) -> Result<Vec<DirEntry>> {
        let p = self.abs(rel);
        let rd = match std::fs::read_dir(&p) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e).with_context(|| format!("listing {}", p.display())),
        };
        let mut out = vec![];
        for e in rd.flatten() {
            // Follow links: a linked mod directory counts as a directory.
            let is_dir = e.path().is_dir() || is_link(&e.path());
            out.push(DirEntry { name: e.file_name().to_string_lossy().to_string(), is_dir });
        }
        Ok(out)
    }
}

pub fn is_link(p: &Path) -> bool {
    #[cfg(windows)]
    {
        if junction::exists(p).unwrap_or(false) {
            return true;
        }
    }
    std::fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(false)
}

/// Removes a mod directory: a link is unlinked (its target is left alone), a real directory is deleted.
pub fn remove_entry(p: &Path) -> Result<()> {
    if is_link(p) {
        #[cfg(windows)]
        {
            std::fs::remove_dir(p).or_else(|_| std::fs::remove_file(p))?;
        }
        #[cfg(not(windows))]
        {
            std::fs::remove_file(p)?;
        }
    } else if p.exists() {
        std::fs::remove_dir_all(p)?;
    }
    Ok(())
}

fn link_dir(src: &Path, dest: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        junction::create(src, dest)
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(src, dest)
    }
}

fn copy_tree(src: &Path, dest: &Path, hardlink: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let from = e.path();
        let to = dest.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&from, &to, hardlink)?;
        } else if hardlink {
            std::fs::hard_link(&from, &to)?;
        } else {
            reflink_copy::reflink_or_copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Puts the store entry `src` at `dest` using `mode`, falling back to a plain copy when the
/// filesystem refuses links. Returns the mode that was actually used.
pub fn place(src: &Path, dest: &Path, mode: LinkMode) -> Result<LinkMode> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    remove_entry(dest)?;
    let attempt = |m: LinkMode| -> std::io::Result<()> {
        match m {
            LinkMode::Symlink | LinkMode::Auto => link_dir(src, dest),
            LinkMode::Hardlink => copy_tree(src, dest, true),
            LinkMode::Copy => copy_tree(src, dest, false),
        }
    };
    match attempt(mode) {
        Ok(()) => Ok(mode),
        Err(e) if mode != LinkMode::Copy => {
            tracing::warn!(dest = %dest.display(), ?mode, error = %e, "linking failed, copying instead");
            let _ = remove_entry(dest);
            attempt(LinkMode::Copy).with_context(|| format!("copying into {}", dest.display()))?;
            Ok(LinkMode::Copy)
        }
        Err(e) => Err(e).with_context(|| format!("copying into {}", dest.display())),
    }
}

/// True when both paths are on the same filesystem, so hard links between them work.
pub fn same_device(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        fn dev(p: &Path) -> Option<u64> {
            let mut p = p.to_path_buf();
            loop {
                if let Ok(m) = std::fs::metadata(&p) {
                    return Some(m.dev());
                }
                if !p.pop() {
                    return None;
                }
            }
        }
        matches!((dev(a), dev(b)), (Some(x), Some(y)) if x == y)
    }
    #[cfg(not(unix))]
    {
        let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_ascii_lowercase());
        root(a) == root(b)
    }
}
