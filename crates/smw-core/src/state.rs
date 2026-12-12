//! Application state and the operations the UI calls.

use crate::deploy::{self, Ctx, Plan};
use crate::discovery::{self, Discovered};
use crate::ficsit::{self, ModDetails, ModIndex};
use crate::import;
use crate::model::*;
use crate::paths::AppPaths;
use crate::persist::{load_json, save_json};
use crate::progress::{Progress, ProgressFn};
use crate::resolver::{self, constraint::parse_version, HttpSource, Request};
use crate::secrets::{self, Secret};
use crate::target::sftp::{self, ConnectParams};
use crate::target::{detect, TargetFs};
use crate::{cache, launch, modstore};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

pub const DEFAULT_PROFILE: &str = "Default";

#[derive(Debug, Default)]
pub struct AppState {
    pub profiles: Profiles,
    pub installs: Installs,
    pub settings: Settings,
}

impl AppState {
    pub fn load(paths: &AppPaths) -> Result<Self> {
        let mut s = Self {
            profiles: load_json(&paths.profiles_file())?,
            installs: load_json(&paths.installs_file())?,
            settings: load_json(&paths.settings_file())?,
        };
        s.profiles
            .profiles
            .entry(DEFAULT_PROFILE.to_string())
            .or_insert_with(|| Profile { name: DEFAULT_PROFILE.to_string(), ..Default::default() });
        Ok(s)
    }
    fn save_profiles(&self, paths: &AppPaths) -> Result<()> {
        save_json(&paths.profiles_file(), &self.profiles)
    }
    fn save_installs(&self, paths: &AppPaths) -> Result<()> {
        save_json(&paths.installs_file(), &self.installs)
    }
    fn save_settings(&self, paths: &AppPaths) -> Result<()> {
        save_json(&paths.settings_file(), &self.settings)
    }
    fn install(&self, id: &str) -> Result<&Install> {
        self.installs.installs.iter().find(|i| i.id == id).ok_or_else(|| anyhow!("that install no longer exists"))
    }
    fn install_mut(&mut self, id: &str) -> Result<&mut Install> {
        self.installs.installs.iter_mut().find(|i| i.id == id).ok_or_else(|| anyhow!("that install no longer exists"))
    }
    fn profile(&self, name: &str) -> Result<&Profile> {
        self.profiles.profiles.get(name).ok_or_else(|| anyhow!("profile {name} does not exist"))
    }
    /// Game version and platforms a profile has to work for, from the installs that use it.
    fn context(&self, profile: &str) -> (Option<u32>, Vec<TargetName>) {
        let using: Vec<&Install> =
            self.installs.installs.iter().filter(|i| i.profile == profile && i.info.is_some()).collect();
        let targets: BTreeSet<TargetName> = using.iter().map(|i| i.info.as_ref().unwrap().target).collect();
        let selected = self.settings.selected_install.as_deref();
        let primary = using.iter().find(|i| Some(i.id.as_str()) == selected).or(using.first());
        (primary.map(|i| i.info.as_ref().unwrap().changelist), targets.into_iter().collect())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallView {
    #[serde(flatten)]
    pub install: Install,
    pub label: String,
    /// The install holds exactly what its profile asks for.
    pub in_sync: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub installs: Vec<InstallView>,
    pub settings: Settings,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateItem {
    pub reference: String,
    pub from: Option<String>,
    pub to: Option<String>,
    /// Chosen by the user (as opposed to pulled in as a dependency).
    pub direct: bool,
    /// The user asked to skip exactly this version.
    pub ignored: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: Option<String>,
    pub changelog: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscoveredView {
    #[serde(flatten)]
    pub found: Discovered,
    pub added: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerParams {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: Auth,
    /// Password or key passphrase; empty = none / keep the stored one.
    #[serde(default)]
    pub secret: Option<String>,
    pub host_key: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteDir {
    pub path: String,
    pub dirs: Vec<String>,
    /// This folder contains a dedicated server.
    pub is_server: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncReport {
    /// Installs that were brought up to date.
    pub applied: Vec<String>,
    /// Installs that could not be updated, with the reason.
    pub failed: Vec<(String, String)>,
}

pub struct Core {
    pub paths: AppPaths,
    pub client: ficsit::Client,
    source: Arc<HttpSource>,
    state: Mutex<AppState>,
    index: RwLock<ModIndex>,
    /// Serialises operations that change profiles or installs.
    op: Mutex<()>,
    progress: ProgressFn,
}

fn new_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{n:x}")
}

fn preferred_of(lock: &LockFile) -> BTreeMap<String, String> {
    lock.mods.iter().map(|(r, m)| (r.clone(), m.version.clone())).collect()
}

impl Core {
    pub fn new(paths: AppPaths, handle: tokio::runtime::Handle, progress: ProgressFn) -> Result<Self> {
        let state = AppState::load(&paths)?;
        let client = ficsit::Client::new();
        let index = ModIndex::load(&paths);
        Ok(Self {
            source: HttpSource::new(client.clone(), handle),
            client,
            paths,
            state: Mutex::new(state),
            index: RwLock::new(index),
            op: Mutex::new(()),
            progress,
        })
    }

    fn emit(&self, phase: &str, item: Option<&str>, current: u64, total: u64) {
        (self.progress)(Progress {
            install: None,
            phase: phase.into(),
            item: item.map(str::to_string),
            current,
            total,
        });
    }

    // ---- reading ----------------------------------------------------------------------

    pub async fn snapshot(&self) -> Snapshot {
        let s = self.state.lock().await;
        let installs = s
            .installs
            .installs
            .iter()
            .map(|i| {
                let in_sync = match (&i.info, s.profiles.profiles.get(&i.profile)) {
                    (Some(info), Some(p)) => {
                        i.applied.as_deref() == Some(&deploy::fingerprint(&p.lock, info.target, i.vanilla))
                    }
                    _ => false,
                };
                InstallView { label: i.describe(), install: i.clone(), in_sync }
            })
            .collect();
        Snapshot {
            profiles: s.profiles.profiles.values().cloned().collect(),
            installs,
            settings: s.settings.clone(),
        }
    }

    pub async fn index(&self) -> ModIndex {
        self.index.read().await.clone()
    }

    /// Reloads the mod catalogue when it is older than ten minutes, or always with `force`.
    pub async fn refresh_index(&self, force: bool) -> Result<ModIndex> {
        {
            let idx = self.index.read().await;
            if !force && !idx.mods.is_empty() && idx.age_secs() < 600 {
                return Ok(idx.clone());
            }
        }
        tracing::info!("fetching the mod catalogue");
        let mods = self.client.all_mods().await?;
        let idx = ModIndex { fetched_at: ficsit::now(), mods };
        if let Err(e) = idx.save(&self.paths) {
            tracing::warn!(error = %format!("{e:#}"), "could not cache the mod catalogue");
        }
        *self.index.write().await = idx.clone();
        self.source.invalidate();
        tracing::info!(mods = idx.mods.len(), "mod catalogue updated");
        Ok(idx)
    }

    pub async fn mod_details(&self, reference: &str) -> Result<ModDetails> {
        self.client.mod_details(reference).await
    }

    /// Changelogs of every version after `from` up to and including `to`, newest first.
    pub async fn changelogs(&self, reference: &str, from: Option<&str>, to: &str) -> Result<Vec<ChangelogEntry>> {
        let details = self.client.mod_details(reference).await?;
        let lo = from.and_then(|f| parse_version(f).ok());
        let hi = parse_version(to)?;
        let mut out: Vec<(semver::Version, ChangelogEntry)> = details
            .versions
            .into_iter()
            .filter_map(|v| {
                let sv = parse_version(&v.version).ok()?;
                let after = lo.as_ref().map(|lo| &sv > lo).unwrap_or(sv == hi);
                (after && sv <= hi).then(|| {
                    (sv, ChangelogEntry { version: v.version, date: v.created_at, changelog: v.changelog.unwrap_or_default() })
                })
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        Ok(out.into_iter().map(|(_, e)| e).collect())
    }

    // ---- resolving --------------------------------------------------------------------

    async fn resolve(
        &self,
        profile: &Profile,
        preferred: BTreeMap<String, String>,
        ctx: (Option<u32>, Vec<TargetName>),
    ) -> Result<LockFile> {
        let req = Request {
            mods: profile.mods.iter().filter(|(_, m)| m.enabled).map(|(r, m)| (r.clone(), m.version.clone())).collect(),
            preferred,
            changelist: ctx.0,
            targets: ctx.1,
            link_base: ficsit::API_BASE.to_string(),
        };
        self.emit("resolve", Some(&profile.name), 0, 1);
        tracing::info!(profile = %profile.name, mods = req.mods.len(), game = ?req.changelist, targets = ?req.targets, "resolving");
        let res = resolver::resolve_async(self.source.clone(), req).await;
        self.emit("resolve", Some(&profile.name), 1, 1);
        if let Err(e) = &res {
            tracing::warn!(profile = %profile.name, error = %format!("{e:#}"), "resolve failed");
        }
        res
    }

    /// Re-resolves a profile in place, keeping current versions where they still work.
    async fn reresolve(&self, name: &str) -> Result<()> {
        let (mut profile, ctx) = {
            let s = self.state.lock().await;
            (s.profile(name)?.clone(), s.context(name))
        };
        profile.lock = self.resolve(&profile, preferred_of(&profile.lock), ctx.clone()).await?;
        profile.resolved_for = ctx.0.unwrap_or(0);
        let mut s = self.state.lock().await;
        s.profiles.profiles.insert(name.to_string(), profile);
        s.save_profiles(&self.paths)
    }

    /// Applies `edit` to a profile and resolves the result. Nothing is saved when the mods
    /// cannot be installed together.
    pub async fn edit_profile(&self, name: &str, edit: Box<dyn FnOnce(&mut Profile) -> Result<()> + Send>) -> Result<()> {
        let _op = self.op.lock().await;
        let (mut profile, ctx) = {
            let s = self.state.lock().await;
            (s.profile(name)?.clone(), s.context(name))
        };
        edit(&mut profile)?;
        profile.lock = self.resolve(&profile, preferred_of(&profile.lock), ctx.clone()).await?;
        profile.resolved_for = ctx.0.unwrap_or(0);
        let mut s = self.state.lock().await;
        s.profiles.profiles.insert(name.to_string(), profile);
        s.save_profiles(&self.paths)
    }

    // ---- profiles ---------------------------------------------------------------------

    pub async fn create_profile(&self, name: &str, copy_from: Option<&str>) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            bail!("give the profile a name");
        }
        let mut s = self.state.lock().await;
        if s.profiles.profiles.contains_key(name) {
            bail!("a profile named {name} already exists");
        }
        let mut p = match copy_from {
            Some(src) => s.profile(src)?.clone(),
            None => Profile::default(),
        };
        p.name = name.to_string();
        s.profiles.profiles.insert(name.to_string(), p);
        s.save_profiles(&self.paths)
    }

    pub async fn rename_profile(&self, old: &str, new: &str) -> Result<()> {
        let new = new.trim();
        if new.is_empty() {
            bail!("give the profile a name");
        }
        let mut s = self.state.lock().await;
        if s.profiles.profiles.contains_key(new) {
            bail!("a profile named {new} already exists");
        }
        let mut p = s.profiles.profiles.remove(old).ok_or_else(|| anyhow!("profile {old} does not exist"))?;
        p.name = new.to_string();
        s.profiles.profiles.insert(new.to_string(), p);
        for i in s.installs.installs.iter_mut().filter(|i| i.profile == old) {
            i.profile = new.to_string();
        }
        s.save_profiles(&self.paths)?;
        s.save_installs(&self.paths)
    }

    pub async fn delete_profile(&self, name: &str) -> Result<()> {
        let mut s = self.state.lock().await;
        if let Some(i) = s.installs.installs.iter().find(|i| i.profile == name) {
            bail!("{} still uses this profile; give it another profile first", i.name);
        }
        if s.profiles.profiles.len() <= 1 {
            bail!("the last profile cannot be deleted");
        }
        s.profiles.profiles.remove(name);
        s.save_profiles(&self.paths)
    }

    pub async fn export_profile(&self, name: &str, path: &std::path::Path) -> Result<()> {
        let bytes = {
            let s = self.state.lock().await;
            import::export_smmprofile(s.profile(name)?)?
        };
        std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))?;
        tracing::info!(profile = name, path = %path.display(), "profile exported");
        Ok(())
    }

    fn unique_name(s: &AppState, wanted: &str) -> String {
        if !s.profiles.profiles.contains_key(wanted) {
            return wanted.to_string();
        }
        (2..).map(|n| format!("{wanted} ({n})")).find(|n| !s.profiles.profiles.contains_key(n)).unwrap()
    }

    /// Imports a `.smmprofile`; returns the name the new profile got.
    pub async fn import_profile(&self, path: &std::path::Path) -> Result<String> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let mut profile = import::import_smmprofile(&bytes)?;
        let mut s = self.state.lock().await;
        profile.name = Self::unique_name(&s, &profile.name);
        // Not assigned to an install yet: the exported lock is kept as is until it is.
        profile.resolved_for = 0;
        let name = profile.name.clone();
        s.profiles.profiles.insert(name.clone(), profile);
        s.save_profiles(&self.paths)?;
        tracing::info!(profile = %name, "profile imported");
        Ok(name)
    }

    // ---- installs ---------------------------------------------------------------------

    pub async fn discover(&self) -> Vec<DiscoveredView> {
        let found = discovery::discover().await;
        let s = self.state.lock().await;
        found
            .into_iter()
            .map(|f| {
                let added = s.installs.installs.iter().any(|i| i.local_path() == Some(f.path.as_str()));
                DiscoveredView { found: f, added }
            })
            .collect()
    }

    pub async fn add_local(&self, path: &str, launcher: Option<Launcher>) -> Result<String> {
        let path = std::fs::canonicalize(path)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| path.to_string());
        let mut info = detect(&crate::target::local::LocalFs::new(&path)).await?;
        let known = discovery::discover().await.into_iter().find(|d| d.path == path);
        let launcher = launcher.or(known.as_ref().map(|d| d.launcher)).unwrap_or(Launcher::Manual);
        if let Some(d) = &known {
            info.branch = d.info.branch.clone();
        }
        let _op = self.op.lock().await;
        let id = new_id();
        let profile = {
            let mut s = self.state.lock().await;
            if s.installs.installs.iter().any(|i| i.local_path() == Some(path.as_str())) {
                bail!("this install was already added");
            }
            let profile = DEFAULT_PROFILE.to_string();
            let kind = if info.target.is_server() { "Server" } else { "Game" };
            let branch = info.branch.as_deref().filter(|b| *b != "stable").map(|b| format!(" {b}")).unwrap_or_default();
            s.installs.installs.push(Install {
                id: id.clone(),
                name: format!("{kind}{branch}"),
                location: Location::Local { path: path.clone() },
                profile: profile.clone(),
                vanilla: false,
                link_mode: LinkMode::Auto,
                launcher: Some(launcher),
                launch_command: None,
                shell: ShellOpts::default(),
                info: Some(info),
                applied: None,
            });
            if s.settings.selected_install.is_none() {
                s.settings.selected_install = Some(id.clone());
                s.save_settings(&self.paths)?;
            }
            s.save_installs(&self.paths)?;
            profile
        };
        tracing::info!(%path, "local install added");
        if let Err(e) = self.reresolve(&profile).await {
            tracing::warn!(error = %format!("{e:#}"), "profile does not resolve for the new install");
        }
        Ok(id)
    }

    pub async fn probe_host_key(&self, host: &str, port: u16) -> Result<String> {
        sftp::probe_host_key(host, port).await
    }

    fn secret_for(p: &ServerParams, stored: Option<Secret>) -> Option<Secret> {
        match p.secret.as_deref() {
            Some(s) if !s.is_empty() => Some(Secret::new(s)),
            _ => stored,
        }
    }

    /// Lists a folder on a server that may not be saved yet (used by the folder picker).
    pub async fn remote_list(&self, p: &ServerParams, install_id: Option<&str>, path: &str) -> Result<RemoteDir> {
        let stored = match install_id {
            Some(id) if !matches!(p.auth, Auth::Agent) => secrets::get(id)?,
            _ => None,
        };
        let remote = sftp::connect(
            ConnectParams {
                host: &p.host,
                port: p.port,
                user: &p.user,
                auth: &p.auth,
                secret: Self::secret_for(p, stored),
                host_key: p.host_key.as_deref(),
            },
            "",
        )
        .await?;
        let res = async {
            let path = if path.is_empty() {
                remote.sftp.canonicalize(".").await.map(|s| s.to_string()).unwrap_or_else(|_| "/".into())
            } else {
                path.to_string()
            };
            let entries = remote.list(&path).await?;
            let is_server = entries.iter().any(|e| e.name == "FactoryServer.sh" || e.name == "FactoryServer.exe");
            let mut dirs: Vec<String> =
                entries.into_iter().filter(|e| e.is_dir && !e.name.starts_with('.')).map(|e| e.name).collect();
            dirs.sort_by_key(|d| d.to_lowercase());
            Ok(RemoteDir { path, dirs, is_server })
        }
        .await;
        remote.close().await;
        res
    }

    /// Adds a server, or updates one when `id` is given. The server is contacted to verify it.
    pub async fn save_server(&self, id: Option<&str>, name: &str, p: &ServerParams, root: &str, shell: ShellOpts) -> Result<String> {
        let _op = self.op.lock().await;
        let existing = match id {
            Some(id) => Some(self.state.lock().await.install(id)?.clone()),
            None => None,
        };
        let id = existing.as_ref().map(|e| e.id.clone()).unwrap_or_else(new_id);
        let root = if root.trim().is_empty() { "/" } else { root.trim() };
        let mut install = Install {
            id: id.clone(),
            name: if name.trim().is_empty() { p.host.clone() } else { name.trim().to_string() },
            location: Location::Sftp {
                host: p.host.trim().to_string(),
                port: p.port,
                user: p.user.trim().to_string(),
                auth: p.auth.clone(),
                root: root.to_string(),
                host_key: p.host_key.clone(),
            },
            profile: existing.as_ref().map(|e| e.profile.clone()).unwrap_or_else(|| DEFAULT_PROFILE.to_string()),
            vanilla: existing.as_ref().map(|e| e.vanilla).unwrap_or(false),
            link_mode: LinkMode::Auto,
            launcher: None,
            launch_command: None,
            shell,
            info: None,
            applied: existing.as_ref().and_then(|e| e.applied.clone()),
        };
        match (&p.auth, p.secret.as_deref()) {
            (Auth::Agent, _) => secrets::delete(&id)?,
            (_, Some(s)) if !s.is_empty() => secrets::set(&id, &Secret::new(s))?,
            _ => {}
        }
        match deploy::inspect(&install).await {
            Ok(info) => install.info = Some(info),
            Err(e) => {
                if existing.is_none() {
                    let _ = secrets::delete(&id);
                }
                return Err(e);
            }
        }
        let profile = install.profile.clone();
        {
            let mut s = self.state.lock().await;
            match s.installs.installs.iter_mut().find(|i| i.id == id) {
                Some(slot) => *slot = install,
                None => s.installs.installs.push(install),
            }
            s.save_installs(&self.paths)?;
        }
        tracing::info!(server = %p.host, "server saved");
        if let Err(e) = self.reresolve(&profile).await {
            tracing::warn!(error = %format!("{e:#}"), "profile does not resolve with this server");
        }
        Ok(id)
    }

    pub async fn update_install(&self, id: &str, edit: Box<dyn FnOnce(&mut Install) + Send>) -> Result<()> {
        let mut s = self.state.lock().await;
        edit(s.install_mut(id)?);
        s.save_installs(&self.paths)
    }

    pub async fn remove_install(&self, id: &str) -> Result<()> {
        let mut s = self.state.lock().await;
        let was_remote = !s.install(id)?.is_local();
        s.installs.installs.retain(|i| i.id != id);
        if s.settings.selected_install.as_deref() == Some(id) {
            s.settings.selected_install = s.installs.installs.first().map(|i| i.id.clone());
            s.save_settings(&self.paths)?;
        }
        s.save_installs(&self.paths)?;
        if was_remote {
            let _ = secrets::delete(id);
        }
        Ok(())
    }

    pub async fn select_install(&self, id: &str) -> Result<()> {
        let mut s = self.state.lock().await;
        s.install(id)?;
        s.settings.selected_install = Some(id.to_string());
        s.save_settings(&self.paths)
    }

    pub async fn set_install_profile(&self, id: &str, profile: &str) -> Result<()> {
        let _op = self.op.lock().await;
        let old = {
            let mut s = self.state.lock().await;
            s.profile(profile)?;
            let i = s.install_mut(id)?;
            let old = std::mem::replace(&mut i.profile, profile.to_string());
            s.save_installs(&self.paths)?;
            old
        };
        if let Err(e) = self.reresolve(profile).await {
            // Roll back: the profile cannot be installed on this install.
            let mut s = self.state.lock().await;
            s.install_mut(id)?.profile = old;
            s.save_installs(&self.paths)?;
            return Err(e);
        }
        Ok(())
    }

    /// Re-reads platform and game version of an install.
    pub async fn refresh_install(&self, id: &str) -> Result<GameInfo> {
        let install = self.state.lock().await.install(id)?.clone();
        let mut info = deploy::inspect(&install).await?;
        info.branch = install.info.as_ref().and_then(|i| i.branch.clone());
        if install.is_local() {
            if let Some(d) = discovery::discover().await.into_iter().find(|d| Some(d.path.as_str()) == install.local_path()) {
                info.branch = d.info.branch;
            }
        }
        let mut s = self.state.lock().await;
        s.install_mut(id)?.info = Some(info.clone());
        s.save_installs(&self.paths)?;
        Ok(info)
    }

    // ---- applying ---------------------------------------------------------------------

    fn ctx(&self, concurrency: usize) -> Ctx {
        Ctx {
            paths: self.paths.clone(),
            http: self.client.http().clone(),
            concurrency,
            progress: self.progress.clone(),
        }
    }

    /// Install, its lock, and game info, re-resolving first when the game version moved on.
    async fn prepared(&self, id: &str) -> Result<(Install, GameInfo, LockFile, usize)> {
        let install = self.state.lock().await.install(id)?.clone();
        let info = if install.is_local() || install.info.is_none() {
            self.refresh_install(id).await?
        } else {
            install.info.clone().unwrap()
        };
        let (stale, name) = {
            let s = self.state.lock().await;
            let p = s.profile(&install.profile)?;
            let (changelist, _) = s.context(&install.profile);
            let unresolved = p.lock.mods.is_empty() && p.mods.values().any(|m| m.enabled);
            (p.resolved_for != changelist.unwrap_or(0) || unresolved, p.name.clone())
        };
        if stale {
            self.reresolve(&name).await?;
        }
        let s = self.state.lock().await;
        let install = s.install(id)?.clone();
        Ok((install, info, s.profile(&name)?.lock.clone(), s.settings.concurrency))
    }

    pub async fn plan(&self, id: &str) -> Result<Plan> {
        let _op = self.op.lock().await;
        let (install, info, lock, _) = self.prepared(id).await?;
        deploy::plan(&install, &info, &lock).await
    }

    pub async fn apply(&self, id: &str, force: bool) -> Result<Plan> {
        let _op = self.op.lock().await;
        self.apply_locked(id, force).await
    }

    async fn apply_locked(&self, id: &str, force: bool) -> Result<Plan> {
        let (install, info, lock, concurrency) = self.prepared(id).await?;
        let plan = deploy::apply(&self.ctx(concurrency), &install, &info, &lock, force).await?;
        let mut s = self.state.lock().await;
        s.install_mut(id)?.applied = Some(deploy::fingerprint(&lock, info.target, install.vanilla));
        s.save_installs(&self.paths)?;
        Ok(plan)
    }

    /// Brings every local install that uses `profile` up to date. Servers are left for an
    /// explicit deploy.
    pub async fn sync_local(&self, profile: &str) -> SyncReport {
        let _op = self.op.lock().await;
        let ids: Vec<(String, String)> = {
            let s = self.state.lock().await;
            s.installs
                .installs
                .iter()
                .filter(|i| i.profile == profile && i.is_local())
                .map(|i| (i.id.clone(), i.name.clone()))
                .collect()
        };
        let mut report = SyncReport { applied: vec![], failed: vec![] };
        for (id, name) in ids {
            match self.apply_locked(&id, false).await {
                Ok(_) => report.applied.push(name),
                Err(e) => report.failed.push((name, format!("{e:#}"))),
            }
        }
        report
    }

    pub async fn set_vanilla(&self, id: &str, vanilla: bool) -> Result<()> {
        let _op = self.op.lock().await;
        let is_local = {
            let mut s = self.state.lock().await;
            let i = s.install_mut(id)?;
            i.vanilla = vanilla;
            let local = i.is_local();
            s.save_installs(&self.paths)?;
            local
        };
        if is_local {
            self.apply_locked(id, false).await?;
        }
        Ok(())
    }

    pub async fn launch(&self, id: &str) -> Result<()> {
        let _op = self.op.lock().await;
        let install = self.state.lock().await.install(id)?.clone();
        if install.is_local() {
            self.apply_locked(id, false).await?;
        }
        launch::launch(&install)
    }

    // ---- updates ----------------------------------------------------------------------

    pub async fn check_updates(&self, profile: &str) -> Result<Vec<UpdateItem>> {
        let (p, ctx, ignored) = {
            let s = self.state.lock().await;
            (s.profile(profile)?.clone(), s.context(profile), s.settings.ignored_updates.clone())
        };
        self.source.invalidate();
        let newest = self.resolve(&p, BTreeMap::new(), ctx).await?;
        let mut out = vec![];
        let refs: BTreeSet<&String> = p.lock.mods.keys().chain(newest.mods.keys()).collect();
        for r in refs {
            let from = p.lock.mods.get(r).map(|m| m.version.clone());
            let to = newest.mods.get(r).map(|m| m.version.clone());
            if from != to {
                out.push(UpdateItem {
                    ignored: to.is_some() && ignored.get(r) == to.as_ref(),
                    direct: p.mods.contains_key(r),
                    reference: r.clone(),
                    from,
                    to,
                });
            }
        }
        Ok(out)
    }

    /// Updates the chosen mods to their newest fitting versions; everything else stays where
    /// it is unless one of the updates requires it to move.
    pub async fn apply_updates(&self, profile: &str, selected: &[String]) -> Result<()> {
        let _op = self.op.lock().await;
        let (mut p, ctx) = {
            let s = self.state.lock().await;
            (s.profile(profile)?.clone(), s.context(profile))
        };
        let mut preferred = preferred_of(&p.lock);
        for r in selected {
            preferred.remove(r);
        }
        p.lock = self.resolve(&p, preferred, ctx.clone()).await?;
        p.resolved_for = ctx.0.unwrap_or(0);
        let mut s = self.state.lock().await;
        s.profiles.profiles.insert(profile.to_string(), p);
        s.save_profiles(&self.paths)
    }

    // ---- settings / maintenance -------------------------------------------------------

    pub async fn update_settings(&self, edit: Box<dyn FnOnce(&mut Settings) + Send>) -> Result<()> {
        let mut s = self.state.lock().await;
        edit(&mut s.settings);
        s.save_settings(&self.paths)
    }

    pub async fn storage(&self) -> (u64, u64) {
        let paths = self.paths.clone();
        tokio::task::spawn_blocking(move || (cache::size(&paths), cache::dir_size(&paths.store())))
            .await
            .unwrap_or((0, 0))
    }

    /// Deletes downloaded archives and store entries nothing refers to. Returns bytes freed.
    pub async fn clean_storage(&self) -> Result<u64> {
        let _op = self.op.lock().await;
        let profiles = self.state.lock().await.profiles.clone();
        let paths = self.paths.clone();
        tokio::task::spawn_blocking(move || {
            let before = cache::size(&paths);
            cache::clear(&paths)?;
            Ok(before + modstore::gc(&paths, &profiles)?)
        })
        .await?
    }

    // ---- SMM import -------------------------------------------------------------------

    pub fn smm_available(&self) -> bool {
        import::smm_dir().is_some()
    }

    /// Copies profiles and installs over from Satisfactory Mod Manager. Returns notes for the user.
    pub async fn import_smm(&self) -> Result<Vec<String>> {
        let dir = import::smm_dir().ok_or_else(|| anyhow!("no Satisfactory Mod Manager data was found"))?;
        let data = import::read_smm(&dir)?;
        let mut notes = data.notes;
        let discovered = discovery::discover().await;
        let _op = self.op.lock().await;
        let mut touched = BTreeSet::new();
        {
            let mut s = self.state.lock().await;
            let mut renamed: BTreeMap<String, String> = BTreeMap::new();
            for mut p in data.profiles {
                let original = p.name.clone();
                match s.profiles.profiles.get(&original) {
                    // An untouched profile of the same name (e.g. the empty Default) is replaced.
                    Some(existing) if existing.mods.is_empty() => {}
                    Some(_) => {
                        p.name = format!("{original} (SMM)");
                        p.name = Self::unique_name(&s, &p.name);
                    }
                    None => {}
                }
                renamed.insert(original, p.name.clone());
                touched.insert(p.name.clone());
                s.profiles.profiles.insert(p.name.clone(), p);
            }
            for i in data.installs {
                let profile = renamed.get(&i.profile).cloned().unwrap_or_else(|| DEFAULT_PROFILE.to_string());
                let id = new_id();
                match &i.location {
                    Location::Local { path } => {
                        if s.installs.installs.iter().any(|e| e.local_path() == Some(path.as_str())) {
                            continue;
                        }
                        let Ok(mut info) = detect(&crate::target::local::LocalFs::new(path)).await else {
                            notes.push(format!("{path} is no longer a Satisfactory install and was skipped."));
                            continue;
                        };
                        let known = discovered.iter().find(|d| &d.path == path);
                        if let Some(d) = known {
                            info.branch = d.info.branch.clone();
                        }
                        let kind = if info.target.is_server() { "Server" } else { "Game" };
                        s.installs.installs.push(Install {
                            id: id.clone(),
                            name: kind.to_string(),
                            location: i.location.clone(),
                            profile,
                            vanilla: i.vanilla,
                            link_mode: LinkMode::Auto,
                            launcher: Some(known.map(|d| d.launcher).unwrap_or(Launcher::Manual)),
                            launch_command: None,
                            shell: ShellOpts::default(),
                            info: Some(info),
                            applied: None,
                        });
                        if s.settings.selected_install.is_none() {
                            s.settings.selected_install = Some(id);
                        }
                    }
                    Location::Sftp { host, .. } => {
                        if s.installs.installs.iter().any(|e| e.describe() == i.location.describe()) {
                            continue;
                        }
                        if let Some(pw) = &i.password {
                            if let Err(e) = secrets::set(&id, pw) {
                                notes.push(format!("The password for {host} could not be saved: {e:#}"));
                            }
                        }
                        notes.push(format!(
                            "Server {host} was imported. Open it under Installs and verify its host key before deploying."
                        ));
                        s.installs.installs.push(Install {
                            id,
                            name: host.clone(),
                            location: i.location.clone(),
                            profile,
                            vanilla: i.vanilla,
                            link_mode: LinkMode::Auto,
                            launcher: None,
                            launch_command: None,
                            shell: ShellOpts::default(),
                            info: None,
                            applied: None,
                        });
                    }
                }
            }
            s.settings.smm_import_done = true;
            s.save_profiles(&self.paths)?;
            s.save_installs(&self.paths)?;
            s.save_settings(&self.paths)?;
        }
        for name in touched {
            if let Err(e) = self.reresolve(&name).await {
                notes.push(format!("Profile {name} was imported but its mods do not resolve right now: {e:#}"));
            }
        }
        tracing::info!(notes = notes.len(), "SMM data imported");
        Ok(notes)
    }

    pub async fn debug_info(&self) -> String {
        let s = self.state.lock().await;
        let mut out = format!(
            "Satisfactory Mod Workshop {}\nOS: {} {}\nData: {}\nCache: {}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.paths.data.display(),
            self.paths.cache.display()
        );
        for i in &s.installs.installs {
            out.push_str(&format!(
                "Install {}: {} | profile {} | {:?} | link {:?} | launcher {:?} | vanilla {}\n",
                i.name, i.describe(), i.profile, i.info, i.link_mode, i.launcher, i.vanilla
            ));
        }
        for p in s.profiles.profiles.values() {
            out.push_str(&format!(
                "Profile {}: {} chosen, {} locked, game {}\n",
                p.name, p.mods.len(), p.lock.mods.len(), p.resolved_for
            ));
        }
        out
    }
}
