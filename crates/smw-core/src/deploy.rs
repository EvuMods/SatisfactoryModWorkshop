//! Makes an install match a lockfile: works out what differs, then downloads, links or uploads.

use crate::model::{Install, Launcher, LinkMode, Location, LockFile, TargetName};
use crate::modstore::{self, MARKER};
use crate::paths::AppPaths;
use crate::progress::{Progress, ProgressFn};
use crate::secrets;
use crate::target::local::{self, LocalFs};
use crate::target::sftp::{self, sh_quote, ConnectParams, Remote};
use crate::target::{self, installed_mods, installed_version, mod_rel, Installed, TargetFs, MODS_DIR};
use crate::{cache, model::GameInfo};
use anyhow::{anyhow, bail, Context, Result};
use futures::{stream, StreamExt, TryStreamExt};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Update,
    Remove,
    Keep,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanItem {
    pub reference: String,
    pub action: Action,
    /// Version currently installed, when it could be read.
    pub from: Option<String>,
    pub to: Option<String>,
    /// Download size of the new version in bytes.
    pub size: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Plan {
    pub items: Vec<PlanItem>,
    /// Mod folders in the game that no mod manager installed; they are never touched.
    pub unmanaged: Vec<String>,
    /// Mods in the profile that have no build for this install's platform and are skipped.
    pub skipped: Vec<String>,
}

impl Plan {
    pub fn changes(&self) -> usize {
        self.items.iter().filter(|i| i.action != Action::Keep).count()
    }
}

#[derive(Debug, Clone)]
struct Wanted {
    version: String,
    hash: String,
    link: String,
    size: Option<u64>,
}

fn wanted(lock: &LockFile, target: TargetName, vanilla: bool) -> (BTreeMap<String, Wanted>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut skipped = vec![];
    if vanilla {
        return (out, skipped);
    }
    for (reference, m) in &lock.mods {
        match m.targets.get(target.as_str()) {
            Some(t) => {
                out.insert(
                    reference.clone(),
                    Wanted { version: m.version.clone(), hash: t.hash.clone(), link: t.link.clone(), size: t.size },
                );
            }
            None => skipped.push(reference.clone()),
        }
    }
    (out, skipped)
}

/// Identifies "this lock, on this platform, mods on/off", to tell whether an install is in sync.
pub fn fingerprint(lock: &LockFile, target: TargetName, vanilla: bool) -> String {
    let (w, _) = wanted(lock, target, vanilla);
    let mut h = Sha256::new();
    for (r, m) in &w {
        h.update(r.as_bytes());
        h.update(b"\0");
        h.update(m.hash.as_bytes());
        h.update(b"\n");
    }
    hex::encode(h.finalize())
}

struct Diff {
    plan: Plan,
    wanted: BTreeMap<String, Wanted>,
    installed: Vec<Installed>,
}

async fn diff(fs: &dyn TargetFs, lock: &LockFile, target: TargetName, vanilla: bool, force: bool) -> Result<Diff> {
    let (wanted, skipped) = wanted(lock, target, vanilla);
    let installed = installed_mods(fs).await?;
    let mut plan = Plan { skipped, ..Default::default() };

    for inst in &installed {
        let Some(marker) = &inst.marker else {
            plan.unmanaged.push(inst.reference.clone());
            continue;
        };
        match wanted.get(&inst.reference) {
            None => plan.items.push(PlanItem {
                reference: inst.reference.clone(),
                action: Action::Remove,
                from: installed_version(fs, inst).await,
                to: None,
                size: None,
            }),
            Some(w) if &w.hash == marker && !force => plan.items.push(PlanItem {
                reference: inst.reference.clone(),
                action: Action::Keep,
                from: Some(w.version.clone()),
                to: Some(w.version.clone()),
                size: w.size,
            }),
            Some(w) => plan.items.push(PlanItem {
                reference: inst.reference.clone(),
                action: Action::Update,
                from: installed_version(fs, inst).await,
                to: Some(w.version.clone()),
                size: w.size,
            }),
        }
    }
    for (reference, w) in &wanted {
        if plan.unmanaged.contains(reference) {
            bail!(
                "{reference} is already in the game's Mods folder but was installed by hand. \
                 Remove that folder first so it can be managed"
            );
        }
        if !plan.items.iter().any(|i| &i.reference == reference) {
            plan.items.push(PlanItem {
                reference: reference.clone(),
                action: Action::Add,
                from: None,
                to: Some(w.version.clone()),
                size: w.size,
            });
        }
    }
    plan.items.sort_by(|a, b| a.reference.to_lowercase().cmp(&b.reference.to_lowercase()));
    Ok(Diff { plan, wanted, installed })
}

pub struct Ctx {
    pub paths: AppPaths,
    pub http: reqwest::Client,
    pub concurrency: usize,
    pub progress: ProgressFn,
}

impl Ctx {
    fn emit(&self, install: &Install, phase: &str, item: Option<&str>, current: u64, total: u64) {
        (self.progress)(Progress {
            install: Some(install.id.clone()),
            phase: phase.to_string(),
            item: item.map(str::to_string),
            current,
            total,
        });
    }
}

/// Downloads (or takes from cache) every archive the plan needs. Returns reference → archive path.
async fn fetch_all(
    ctx: &Ctx,
    install: &Install,
    target: TargetName,
    d: &Diff,
) -> Result<BTreeMap<String, PathBuf>> {
    let todo: Vec<(String, Wanted)> = d
        .plan
        .items
        .iter()
        .filter(|i| matches!(i.action, Action::Add | Action::Update))
        .map(|i| (i.reference.clone(), d.wanted[&i.reference].clone()))
        .collect();
    let total: u64 = todo.iter().map(|(_, w)| w.size.unwrap_or(0)).sum();
    let done = Arc::new(AtomicU64::new(0));
    let results: Vec<(String, PathBuf)> = stream::iter(todo)
        .map(|(reference, w): (String, Wanted)| {
            let done = done.clone();
            async move {
                let reference = &reference;
                if w.link.is_empty() {
                    bail!("{reference} {} has no download for {target}", w.version);
                }
                let last = AtomicU64::new(0);
                let on_bytes = |cur: u64, _file_total: u64| {
                    let prev = last.swap(cur, Ordering::Relaxed);
                    let all = done.fetch_add(cur.saturating_sub(prev), Ordering::Relaxed) + cur.saturating_sub(prev);
                    ctx.emit(install, "download", Some(reference), all, total);
                };
                let path = cache::fetch(
                    &ctx.http, &ctx.paths, reference, &w.version, target.as_str(), &w.link, &w.hash, &on_bytes,
                )
                .await?;
                // Cache hits report nothing through on_bytes; count them as done.
                if last.load(Ordering::Relaxed) == 0 {
                    let all = done.fetch_add(w.size.unwrap_or(0), Ordering::Relaxed) + w.size.unwrap_or(0);
                    ctx.emit(install, "download", Some(reference), all, total);
                }
                Ok((reference.clone(), path))
            }
        })
        .buffer_unordered(ctx.concurrency.max(1))
        .try_collect()
        .await?;
    Ok(results.into_iter().collect())
}

// ---- local --------------------------------------------------------------------------------

/// The link mode `Auto` stands for on this install.
pub fn effective_link_mode(paths: &AppPaths, install: &Install) -> LinkMode {
    if install.link_mode != LinkMode::Auto {
        return install.link_mode;
    }
    let sandboxed = matches!(install.launcher, Some(Launcher::SteamFlatpak) | Some(Launcher::SteamSnap));
    if !sandboxed {
        return LinkMode::Symlink;
    }
    // A sandboxed Steam cannot follow links that leave its filesystem view.
    match install.local_path() {
        Some(p) if local::same_device(&paths.store(), std::path::Path::new(p)) => LinkMode::Hardlink,
        _ => LinkMode::Copy,
    }
}

async fn apply_local(ctx: &Ctx, install: &Install, info: &GameInfo, lock: &LockFile, force: bool) -> Result<Plan> {
    let root = install.local_path().unwrap();
    let fs = LocalFs::new(root);
    let d = diff(&fs, lock, info.target, install.vanilla, force).await?;
    let archives = fetch_all(ctx, install, info.target, &d).await?;
    let mode = effective_link_mode(&ctx.paths, install);
    let total = d.plan.changes() as u64;
    let mut n = 0;

    for item in &d.plan.items {
        if item.action == Action::Keep {
            continue;
        }
        n += 1;
        // Clear every place this mod may currently live (plain or GameFeatures).
        let old: Vec<PathBuf> = d
            .installed
            .iter()
            .filter(|i| i.reference == item.reference && i.marker.is_some())
            .map(|i| fs.abs(&i.rel))
            .collect();
        for p in old {
            tokio::task::spawn_blocking(move || local::remove_entry(&p)).await??;
        }
        if item.action == Action::Remove {
            ctx.emit(install, "remove", Some(&item.reference), n, total);
            tracing::info!(install = %install.name, r#mod = %item.reference, "removed");
            continue;
        }
        let w = d.wanted[&item.reference].clone();
        let archive = archives[&item.reference].clone();
        let paths = ctx.paths.clone();
        let reference = item.reference.clone();
        let target = info.target;
        ctx.emit(install, "extract", Some(&item.reference), n, total);
        let fs_root = fs.root.clone();
        let used = tokio::task::spawn_blocking(move || -> Result<LinkMode> {
            let entry = modstore::ensure_extracted(&paths, &reference, &w.version, target.as_str(), &archive, &w.hash)?;
            let rel = mod_rel(&reference, modstore::plugin_info(&entry).game_feature);
            let dest = LocalFs::new(fs_root).abs(&rel);
            local::place(&entry, &dest, mode)
        })
        .await??;
        ctx.emit(install, "link", Some(&item.reference), n, total);
        tracing::info!(install = %install.name, r#mod = %item.reference, version = ?item.to, mode = ?used, "installed");
    }
    Ok(d.plan)
}

// ---- remote -------------------------------------------------------------------------------

pub async fn connect(install: &Install) -> Result<Remote> {
    let Location::Sftp { host, port, user, auth, root, host_key } = &install.location else {
        bail!("{} is not a remote server", install.name);
    };
    let secret = match auth {
        crate::model::Auth::Agent => None,
        _ => secrets::get(&install.id)?,
    };
    sftp::connect(
        ConnectParams { host, port: *port, user, auth, secret, host_key: host_key.as_deref() },
        root,
    )
    .await
}

/// Which unpack tool the server's shell offers, if it has a usable shell at the same paths.
async fn shell_unpacker(remote: &Remote) -> Option<&'static str> {
    let probe = format!(
        "test -d {}/FactoryGame && (command -v unzip >/dev/null && echo unzip || \
         (command -v bsdtar >/dev/null && echo bsdtar) || (command -v python3 >/dev/null && echo python3))",
        sh_quote(&remote.root)
    );
    match remote.exec(&probe).await {
        Ok((0, out)) => match out.lines().last().unwrap_or("").trim() {
            "unzip" => Some("unzip"),
            "bsdtar" => Some("bsdtar"),
            "python3" => Some("python3"),
            _ => None,
        },
        _ => None,
    }
}

async fn upload_tree(ctx: &Ctx, install: &Install, remote: &Remote, pool: &[russh_sftp::client::SftpSession],
    reference: &str, entry: &std::path::Path, dest: &str, hash: &str) -> Result<()> {
    let files = {
        let e = entry.to_path_buf();
        tokio::task::spawn_blocking(move || modstore::list_files(&e)).await??
    };
    remote.remove_all(dest).await?;
    remote.mkdir_all(dest).await?;
    // Mark the folder as managed-but-incomplete first, so an interrupted upload is redone
    // next time instead of being mistaken for a hand-installed mod.
    remote.write(&format!("{dest}/{MARKER}"), b"incomplete").await?;
    let mut dirs: Vec<String> = files
        .iter()
        .filter_map(|f| f.rsplit_once('/').map(|(d, _)| d.to_string()))
        .collect();
    dirs.sort();
    dirs.dedup();
    for d in dirs {
        remote.mkdir_all(&format!("{dest}/{d}")).await?;
    }
    let total = files.len() as u64;
    let done = AtomicU64::new(0);
    let files: Vec<String> = files.into_iter().filter(|f| f.as_str() != MARKER).collect();
    stream::iter(files.into_iter().enumerate())
        .map(|(i, f): (usize, String)| {
            let done = &done;
            async move {
                let session = &pool[i % pool.len()];
                let mut local = entry.to_path_buf();
                for part in f.split('/') {
                    local.push(part);
                }
                sftp::upload(session, &local, &format!("{dest}/{f}")).await?;
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                ctx.emit(install, "upload", Some(reference), n, total);
                Ok::<_, anyhow::Error>(())
            }
        })
        .buffer_unordered(pool.len())
        .try_collect::<Vec<()>>()
        .await?;
    remote.write(&format!("{dest}/{MARKER}"), hash.as_bytes()).await?;
    Ok(())
}

async fn apply_remote(ctx: &Ctx, install: &Install, info: &GameInfo, lock: &LockFile, force: bool) -> Result<Plan> {
    let remote = connect(install).await?;
    let result = apply_remote_inner(ctx, install, info, lock, force, &remote).await;
    remote.close().await;
    result
}

async fn apply_remote_inner(
    ctx: &Ctx,
    install: &Install,
    info: &GameInfo,
    lock: &LockFile,
    force: bool,
    remote: &Remote,
) -> Result<Plan> {
    let d = diff(remote, lock, info.target, install.vanilla, force).await?;
    let archives = fetch_all(ctx, install, info.target, &d).await?;
    let unpacker = if install.shell.enabled { shell_unpacker(remote).await } else { None };
    if install.shell.enabled && unpacker.is_none() {
        tracing::info!(install = %install.name, "no usable shell on the server, uploading file by file");
    }
    let mut pool = vec![];
    if unpacker.is_none() && d.plan.items.iter().any(|i| matches!(i.action, Action::Add | Action::Update)) {
        for _ in 0..ctx.concurrency.clamp(1, 6) {
            pool.push(remote.extra_session().await?);
        }
    }
    let total = d.plan.changes() as u64;
    let mut n = 0;
    remote.mkdir_all(&remote.abs(MODS_DIR)).await?;

    for item in &d.plan.items {
        if item.action == Action::Keep {
            continue;
        }
        n += 1;
        let old: Vec<String> = d
            .installed
            .iter()
            .filter(|i| i.reference == item.reference && i.marker.is_some())
            .map(|i| remote.abs(&i.rel))
            .collect();
        for p in old {
            ctx.emit(install, "remove", Some(&item.reference), n, total);
            remote.remove_all(&p).await?;
        }
        if item.action == Action::Remove {
            tracing::info!(install = %install.name, r#mod = %item.reference, "removed");
            continue;
        }
        let w = &d.wanted[&item.reference];
        let archive = &archives[&item.reference];
        // The store copy tells us where the mod belongs and is what gets uploaded file by file.
        let entry = {
            let (paths, r, v, a, h) = (ctx.paths.clone(), item.reference.clone(), w.version.clone(), archive.clone(), w.hash.clone());
            let t = info.target;
            tokio::task::spawn_blocking(move || modstore::ensure_extracted(&paths, &r, &v, t.as_str(), &a, &h)).await??
        };
        let dest = remote.abs(&mod_rel(&item.reference, modstore::plugin_info(&entry).game_feature));

        if let Some(tool) = unpacker {
            ctx.emit(install, "upload", Some(&item.reference), n, total);
            let tmp = remote.abs(&format!("{MODS_DIR}/.smw-{}.zip", item.reference));
            sftp::upload(&remote.sftp, archive, &tmp).await?;
            let (qd, qt) = (sh_quote(&dest), sh_quote(&tmp));
            let unpack = match tool {
                "unzip" => format!("unzip -q -o {qt} -d {qd}"),
                "bsdtar" => format!("bsdtar -xf {qt} -C {qd}"),
                _ => format!("python3 -c 'import sys,zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' {qt} {qd}"),
            };
            let cmd = format!(
                "rm -rf {qd} && mkdir -p {qd} && {unpack} && printf %s {} > {qd}/{MARKER}; s=$?; rm -f {qt}; exit $s",
                sh_quote(&w.hash)
            );
            let (code, out) = remote.exec(&cmd).await?;
            if code != 0 {
                bail!("unpacking {} on the server failed: {out}", item.reference);
            }
        } else {
            upload_tree(ctx, install, remote, &pool, &item.reference, &entry, &dest, &w.hash).await?;
        }
        tracing::info!(install = %install.name, r#mod = %item.reference, version = ?item.to, shell = unpacker.is_some(), "deployed");
    }

    if d.plan.changes() > 0 {
        if let Some(cmd) = install.shell.post_apply.as_deref().filter(|c| install.shell.enabled && !c.trim().is_empty()) {
            ctx.emit(install, "command", None, total, total);
            let (code, out) = remote.exec(cmd).await.context("running the post-deploy command")?;
            tracing::info!(install = %install.name, code, output = %out, "post-deploy command finished");
            if code != 0 {
                bail!("mods were deployed, but the post-deploy command failed (exit {code}): {out}");
            }
        }
    }
    Ok(d.plan)
}

// ---- entry points -------------------------------------------------------------------------

/// Reads platform and game version from the install.
pub async fn inspect(install: &Install) -> Result<GameInfo> {
    match &install.location {
        Location::Local { path } => target::detect(&LocalFs::new(path)).await,
        Location::Sftp { .. } => {
            let remote = connect(install).await?;
            let info = target::detect(&remote).await;
            remote.close().await;
            let info = info?;
            if !info.target.is_server() {
                bail!("the remote folder is a game client, not a dedicated server");
            }
            Ok(info)
        }
    }
}

/// What applying `lock` would change, without changing anything.
pub async fn plan(install: &Install, info: &GameInfo, lock: &LockFile) -> Result<Plan> {
    match &install.location {
        Location::Local { path } => Ok(diff(&LocalFs::new(path), lock, info.target, install.vanilla, false).await?.plan),
        Location::Sftp { .. } => {
            let remote = connect(install).await?;
            let d = diff(&remote, lock, info.target, install.vanilla, false).await;
            remote.close().await;
            Ok(d?.plan)
        }
    }
}

/// Makes the install match `lock`. Returns what was done.
pub async fn apply(ctx: &Ctx, install: &Install, info: &GameInfo, lock: &LockFile, force: bool) -> Result<Plan> {
    tracing::info!(install = %install.name, location = %install.describe(), mods = lock.mods.len(), vanilla = install.vanilla, "applying");
    let res = if install.is_local() {
        apply_local(ctx, install, info, lock, force).await
    } else {
        apply_remote(ctx, install, info, lock, force).await
    };
    match &res {
        Ok(p) => {
            ctx.emit(install, "done", None, 1, 1);
            tracing::info!(install = %install.name, changes = p.changes(), "apply finished");
        }
        Err(e) => tracing::error!(install = %install.name, error = %format!("{e:#}"), "apply failed"),
    }
    res.map_err(|e| anyhow!("{}: {e:#}", install.name))
}
