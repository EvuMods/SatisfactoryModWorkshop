//! Download cache for `.smod` archives, verified by sha256.

use crate::paths::AppPaths;
use anyhow::{bail, Context, Result};
use futures::StreamExt;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn archive_path(paths: &AppPaths, reference: &str, version: &str, target: &str) -> PathBuf {
    paths.downloads().join(format!("{reference}_{version}_{target}.smod"))
}

/// Returns the cached archive, downloading it first when missing or corrupt.
/// `on_bytes(done, total)` is called as data arrives.
pub async fn fetch(
    http: &reqwest::Client,
    paths: &AppPaths,
    reference: &str,
    version: &str,
    target: &str,
    url: &str,
    hash: &str,
    on_bytes: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<PathBuf> {
    let dest = archive_path(paths, reference, version, target);
    if dest.exists() {
        let d = dest.clone();
        let actual = tokio::task::spawn_blocking(move || sha256_file(&d)).await??;
        if hash.is_empty() || actual.eq_ignore_ascii_case(hash) {
            return Ok(dest);
        }
        tracing::warn!(%reference, %version, "cached archive has the wrong hash, downloading again");
    }
    tokio::fs::create_dir_all(paths.downloads()).await?;

    let mut last_err = None;
    for attempt in 1..=3 {
        match download_once(http, url, &dest, hash, on_bytes).await {
            Ok(()) => return Ok(dest),
            Err(e) => {
                tracing::warn!(%reference, %version, attempt, error = %format!("{e:#}"), "download failed");
                last_err = Some(e);
                tokio::time::sleep(std::time::Duration::from_secs(attempt)).await;
            }
        }
    }
    Err(last_err.unwrap()).with_context(|| format!("downloading {reference} {version} ({target})"))
}

async fn download_once(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    hash: &str,
    on_bytes: &(dyn Fn(u64, u64) + Send + Sync),
) -> Result<()> {
    let resp = http.get(url).send().await?.error_for_status()?;
    let total = resp.content_length().unwrap_or(0);
    let tmp = dest.with_extension("part");
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut hasher = Sha256::new();
    let mut done = 0u64;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        done += chunk.len() as u64;
        on_bytes(done, total);
    }
    file.flush().await?;
    drop(file);
    let actual = hex::encode(hasher.finalize());
    if !hash.is_empty() && !actual.eq_ignore_ascii_case(hash) {
        let _ = tokio::fs::remove_file(&tmp).await;
        bail!("hash mismatch: expected {hash}, got {actual}");
    }
    tokio::fs::rename(&tmp, dest).await?;
    Ok(())
}

/// Total size of the download cache in bytes.
pub fn size(paths: &AppPaths) -> u64 {
    dir_size(&paths.downloads())
}

pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => total += dir_size(&e.path()),
                Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    total
}

pub fn clear(paths: &AppPaths) -> Result<()> {
    let dir = paths.downloads();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    Ok(())
}
