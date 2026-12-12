//! Turns "the mods I want" into a lockfile: exact versions of those mods and everything they
//! depend on, valid for one game version and a set of build targets.

pub mod constraint;

use crate::ficsit;
use crate::model::{LockFile, LockedMod, LockedTarget, TargetName};
use anyhow::{anyhow, Result};
use constraint::{parse_constraint, parse_version, VRange};
use pubgrub::{
    DefaultStringReporter, Dependencies, DependencyProvider, Map, PackageResolutionStatistics,
    PubGrubError, Reporter,
};
use semver::Version;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Where version lists come from. Called from a blocking context.
pub trait VersionSource: Send + Sync {
    fn versions(&self, reference: &str) -> Result<Vec<ficsit::Version>>;
}

#[derive(Debug, Clone, Default)]
pub struct Request {
    /// mod reference → constraint, enabled mods only.
    pub mods: BTreeMap<String, String>,
    /// mod reference → version to keep when it still satisfies everything.
    pub preferred: BTreeMap<String, String>,
    /// Game version to resolve against; `None` skips the game check.
    pub changelist: Option<u32>,
    /// Every target the result must be installable on.
    pub targets: Vec<TargetName>,
    /// Prefix for the relative download links the API returns.
    pub link_base: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Pkg {
    Root,
    Game,
    Mod(String),
}

impl fmt::Display for Pkg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Pkg::Root => f.write_str("your profile"),
            Pkg::Game => f.write_str("Satisfactory"),
            Pkg::Mod(r) => f.write_str(r),
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct ProviderError(String);

struct Candidate {
    version: Version,
    raw: ficsit::Version,
}

struct Provider<'a> {
    source: &'a dyn VersionSource,
    req: &'a Request,
    /// Constraints added on top of the request (optional dependencies that turned out to matter).
    extra: BTreeMap<String, VRange>,
    cache: RefCell<HashMap<String, Rc<Vec<Candidate>>>>,
    notes: RefCell<Vec<String>>,
}

impl<'a> Provider<'a> {
    fn candidates(&self, reference: &str) -> Result<Rc<Vec<Candidate>>, ProviderError> {
        if let Some(c) = self.cache.borrow().get(reference) {
            return Ok(c.clone());
        }
        let raw = self.source.versions(reference).map_err(|e| ProviderError(format!("{e:#}")))?;
        let mut list: Vec<Candidate> = raw
            .into_iter()
            .filter_map(|v| parse_version(&v.version).ok().map(|version| Candidate { version, raw: v }))
            .collect();
        list.sort_by(|a, b| b.version.cmp(&a.version));
        let list = Rc::new(list);
        self.cache.borrow_mut().insert(reference.to_string(), list.clone());
        Ok(list)
    }

    /// A version is usable when it ships every required target, or is not needed on both sides
    /// (client-only / server-only mods are simply skipped where they have no build).
    fn fits_targets(&self, v: &ficsit::Version) -> bool {
        !v.required_on_remote
            || self
                .req
                .targets
                .iter()
                .all(|t| v.targets.iter().any(|vt| vt.target_name == t.as_str()))
    }

    fn note(&self, msg: String) {
        let mut notes = self.notes.borrow_mut();
        if !notes.contains(&msg) {
            notes.push(msg);
        }
    }
}

impl<'a> DependencyProvider for Provider<'a> {
    type P = Pkg;
    type V = Version;
    type VS = VRange;
    type Priority = (u32, Reverse<usize>);
    type M = String;
    type Err = ProviderError;

    fn prioritize(&self, package: &Pkg, range: &VRange, stats: &PackageResolutionStatistics) -> Self::Priority {
        let count = match package {
            Pkg::Mod(r) => self
                .candidates(r)
                .map(|c| c.iter().filter(|c| range.contains(&c.version)).count())
                .unwrap_or(0),
            _ => 0,
        };
        // Decide conflict-prone packages first, then those with the fewest choices.
        (stats.conflict_count(), Reverse(count))
    }

    fn choose_version(&self, package: &Pkg, range: &VRange) -> Result<Option<Version>, ProviderError> {
        match package {
            Pkg::Root => Ok(Some(Version::new(1, 0, 0)).filter(|v| range.contains(v))),
            Pkg::Game => Ok(self
                .req
                .changelist
                .map(|c| Version::new(c as u64, 0, 0))
                .filter(|v| range.contains(v))),
            Pkg::Mod(reference) => {
                let all = self.candidates(reference)?;
                let in_range: Vec<&Candidate> = all.iter().filter(|c| range.contains(&c.version)).collect();
                let usable: Vec<&Candidate> =
                    in_range.iter().copied().filter(|c| self.fits_targets(&c.raw)).collect();
                if usable.is_empty() && !in_range.is_empty() {
                    let wanted: Vec<_> = self.req.targets.iter().map(|t| t.as_str()).collect();
                    self.note(format!(
                        "{reference} has no version built for every target in use ({})",
                        wanted.join(", ")
                    ));
                }
                if let Some(pref) = self.req.preferred.get(reference).and_then(|p| parse_version(p).ok()) {
                    if usable.iter().any(|c| c.version == pref) {
                        return Ok(Some(pref));
                    }
                }
                // Newest stable build; prereleases only when nothing else fits.
                let pick = usable
                    .iter()
                    .find(|c| c.version.pre.is_empty())
                    .or_else(|| usable.first());
                Ok(pick.map(|c| c.version.clone()))
            }
        }
    }

    fn get_dependencies(
        &self,
        package: &Pkg,
        version: &Version,
    ) -> Result<Dependencies<Pkg, VRange, String>, ProviderError> {
        let mut deps: Map<Pkg, VRange> = Map::default();
        match package {
            Pkg::Root => {
                for (reference, c) in &self.req.mods {
                    let mut range = match parse_constraint(c) {
                        Ok(r) => r,
                        Err(e) => return Ok(Dependencies::Unavailable(format!("{e:#}"))),
                    };
                    if let Some(extra) = self.extra.get(reference) {
                        range = range.intersection(extra);
                    }
                    deps.insert(Pkg::Mod(reference.clone()), range);
                }
                for (reference, extra) in &self.extra {
                    deps.entry(Pkg::Mod(reference.clone())).or_insert_with(|| extra.clone());
                }
            }
            Pkg::Game => {}
            Pkg::Mod(reference) => {
                let all = self.candidates(reference)?;
                let Some(c) = all.iter().find(|c| &c.version == version) else {
                    return Ok(Dependencies::Unavailable(format!("{reference} {version} no longer exists")));
                };
                if self.req.changelist.is_some() && !c.raw.game_version.trim().is_empty() {
                    match parse_constraint(&c.raw.game_version) {
                        Ok(r) => {
                            deps.insert(Pkg::Game, r);
                        }
                        Err(e) => return Ok(Dependencies::Unavailable(format!("{e:#}"))),
                    }
                }
                for d in c.raw.dependencies.iter().filter(|d| !d.optional) {
                    match parse_constraint(&d.condition) {
                        Ok(r) => {
                            deps.insert(Pkg::Mod(d.mod_reference.clone()), r);
                        }
                        Err(e) => return Ok(Dependencies::Unavailable(format!("{e:#}"))),
                    }
                }
            }
        }
        Ok(Dependencies::Available(deps.into_iter().collect()))
    }
}

/// Resolves the request. On failure the error text explains which requirements clash.
pub fn resolve(source: &dyn VersionSource, req: &Request) -> Result<LockFile> {
    let mut extra: BTreeMap<String, VRange> = BTreeMap::new();
    // Optional dependencies only constrain a mod that ends up installed anyway, which the solver
    // cannot express directly: solve, check them, and re-solve with the violated ones enforced.
    for _ in 0..8 {
        let provider = Provider {
            source,
            req,
            extra: extra.clone(),
            cache: RefCell::new(HashMap::new()),
            notes: RefCell::new(vec![]),
        };
        let solution = match pubgrub::resolve(&provider, Pkg::Root, Version::new(1, 0, 0)) {
            Ok(s) => s,
            Err(PubGrubError::NoSolution(mut tree)) => {
                tree.collapse_no_versions();
                let mut msg = DefaultStringReporter::report(&tree);
                for n in provider.notes.borrow().iter() {
                    msg.push_str("\n\nNote: ");
                    msg.push_str(n);
                }
                return Err(anyhow!("These mods cannot be installed together:\n\n{msg}"));
            }
            Err(PubGrubError::ErrorChoosingVersion { source, .. })
            | Err(PubGrubError::ErrorRetrievingDependencies { source, .. })
            | Err(PubGrubError::ErrorInShouldCancel(source)) => return Err(anyhow!("{source}")),
        };
        let solution: HashMap<Pkg, Version> = solution.into_iter().collect();

        let mut violated = false;
        let mut lock = LockFile::default();
        for (pkg, version) in &solution {
            let Pkg::Mod(reference) = pkg else { continue };
            let all = provider.candidates(reference).map_err(|e| anyhow!("{e}"))?;
            let c = all.iter().find(|c| &c.version == version).expect("selected version exists");
            for d in c.raw.dependencies.iter().filter(|d| d.optional) {
                let Some(selected) = solution.get(&Pkg::Mod(d.mod_reference.clone())) else { continue };
                let Ok(range) = parse_constraint(&d.condition) else { continue };
                if !range.contains(selected) {
                    let merged = extra.get(&d.mod_reference).map(|e| e.intersection(&range)).unwrap_or(range);
                    extra.insert(d.mod_reference.clone(), merged);
                    violated = true;
                }
            }
            lock.mods.insert(reference.clone(), locked(&c.raw, &req.link_base));
        }
        if !violated {
            return Ok(lock);
        }
    }
    Err(anyhow!("optional dependency requirements kept conflicting; no stable result was found"))
}

fn locked(v: &ficsit::Version, link_base: &str) -> LockedMod {
    LockedMod {
        version: v.version.clone(),
        dependencies: v.dependencies.iter().map(|d| (d.mod_reference.clone(), d.condition.clone())).collect(),
        targets: v
            .targets
            .iter()
            .map(|t| {
                let link = t.link.clone().unwrap_or_default();
                let link = if link.starts_with('/') { format!("{link_base}{link}") } else { link };
                (
                    t.target_name.clone(),
                    LockedTarget { hash: t.hash.clone().unwrap_or_default(), link, size: t.size },
                )
            })
            .collect(),
    }
}

/// Version lists fetched from ficsit.app, remembered for a few minutes.
pub struct HttpSource {
    client: ficsit::Client,
    handle: tokio::runtime::Handle,
    cache: Mutex<HashMap<String, (u64, Vec<ficsit::Version>)>>,
}

impl HttpSource {
    pub fn new(client: ficsit::Client, handle: tokio::runtime::Handle) -> Arc<Self> {
        Arc::new(Self { client, handle, cache: Mutex::new(HashMap::new()) })
    }
    pub fn invalidate(&self) {
        self.cache.lock().unwrap().clear();
    }
}

impl VersionSource for HttpSource {
    fn versions(&self, reference: &str) -> Result<Vec<ficsit::Version>> {
        let now = ficsit::now();
        if let Some((at, v)) = self.cache.lock().unwrap().get(reference) {
            if now.saturating_sub(*at) < 300 {
                return Ok(v.clone());
            }
        }
        let v = self.handle.block_on(self.client.versions_all(reference))?;
        self.cache.lock().unwrap().insert(reference.to_string(), (now, v.clone()));
        Ok(v)
    }
}

/// Runs [`resolve`] off the async runtime's worker threads.
pub async fn resolve_async(source: Arc<HttpSource>, req: Request) -> Result<LockFile> {
    tokio::task::spawn_blocking(move || resolve(source.as_ref(), &req)).await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ficsit::{Dependency, Version as V, VersionTarget};

    struct Fixture(HashMap<String, Vec<V>>);

    impl VersionSource for Fixture {
        fn versions(&self, reference: &str) -> Result<Vec<V>> {
            self.0.get(reference).cloned().ok_or_else(|| anyhow!("mod {reference} was not found"))
        }
    }

    fn ver(version: &str, game: &str, deps: &[(&str, &str, bool)], targets: &[&str], remote: bool) -> V {
        V {
            id: format!("id-{version}"),
            version: version.into(),
            game_version: game.into(),
            required_on_remote: remote,
            dependencies: deps
                .iter()
                .map(|(r, c, o)| Dependency { mod_reference: r.to_string(), condition: c.to_string(), optional: *o })
                .collect(),
            targets: targets
                .iter()
                .map(|t| VersionTarget {
                    target_name: t.to_string(),
                    hash: Some(format!("hash-{version}-{t}")),
                    link: Some(format!("/v1/version/id-{version}/{t}/download")),
                    size: Some(10),
                })
                .collect(),
            ..Default::default()
        }
    }

    const ALL: &[&str] = &["Windows", "WindowsServer", "LinuxServer"];

    fn fixture() -> Fixture {
        let mut m = HashMap::new();
        m.insert(
            "SML".to_string(),
            vec![
                ver("3.12.1", ">=520140", &[], ALL, true),
                ver("3.11.0", ">=416835", &[], ALL, true),
                ver("3.8.0", ">=365306", &[], ALL, true),
            ],
        );
        m.insert(
            "A".to_string(),
            vec![
                ver("2.0.0", ">=520140", &[("SML", "^3.12.0", false)], ALL, true),
                ver("1.0.0", ">=365306", &[("SML", "^3.8.0", false)], ALL, true),
            ],
        );
        m.insert(
            "B".to_string(),
            vec![ver("1.0.0", ">=365306", &[("SML", "~3.8.0", false), ("A", "^1.0.0", false)], ALL, true)],
        );
        m.insert(
            "ClientOnly".to_string(),
            vec![ver("1.0.0", ">=365306", &[("SML", "^3.8.0", false)], &["Windows"], false)],
        );
        m.insert(
            "NoServer".to_string(),
            vec![ver("1.0.0", ">=365306", &[("SML", "^3.8.0", false)], &["Windows"], true)],
        );
        m.insert(
            "Opt".to_string(),
            vec![ver("1.0.0", ">=365306", &[("SML", "^3.8.0", false), ("A", "^1.0.0", true)], ALL, true)],
        );
        Fixture(m)
    }

    fn req(mods: &[(&str, &str)], changelist: u32, targets: &[TargetName]) -> Request {
        Request {
            mods: mods.iter().map(|(r, c)| (r.to_string(), c.to_string())).collect(),
            changelist: Some(changelist),
            targets: targets.to_vec(),
            link_base: "https://api.example".into(),
            ..Default::default()
        }
    }

    #[test]
    fn picks_newest_that_fits_the_game() {
        let lock = resolve(&fixture(), &req(&[("A", ">=0.0.0")], 520140, &[TargetName::Windows])).unwrap();
        assert_eq!(lock.mods["A"].version, "2.0.0");
        assert_eq!(lock.mods["SML"].version, "3.12.1");
        assert_eq!(
            lock.mods["A"].targets["Windows"].link,
            "https://api.example/v1/version/id-2.0.0/Windows/download"
        );

        let old = resolve(&fixture(), &req(&[("A", ">=0.0.0")], 420000, &[TargetName::Windows])).unwrap();
        assert_eq!(old.mods["A"].version, "1.0.0");
        assert_eq!(old.mods["SML"].version, "3.11.0");
    }

    #[test]
    fn shared_dependency_narrows_versions() {
        // B needs SML ~3.8.0 and A ^1, which pulls A and SML back from their newest versions.
        let lock =
            resolve(&fixture(), &req(&[("A", ">=0.0.0"), ("B", ">=0.0.0")], 520140, &[TargetName::Windows])).unwrap();
        assert_eq!(lock.mods["SML"].version, "3.8.0");
        assert_eq!(lock.mods["A"].version, "1.0.0");
        // Nothing supports a game older than every SML build.
        assert!(resolve(&fixture(), &req(&[("A", ">=0.0.0")], 300000, &[TargetName::Windows])).is_err());
    }

    #[test]
    fn conflict_is_explained() {
        let err = resolve(&fixture(), &req(&[("A", "^2.0.0"), ("B", ">=0.0.0")], 520140, &[TargetName::Windows]))
            .unwrap_err()
            .to_string();
        assert!(err.contains("cannot be installed together"), "{err}");
        assert!(err.contains('B'), "{err}");
    }

    #[test]
    fn preferred_versions_are_kept() {
        let mut r = req(&[("A", ">=0.0.0")], 520140, &[TargetName::Windows]);
        r.preferred.insert("SML".into(), "3.12.1".into());
        r.preferred.insert("A".into(), "1.0.0".into());
        let lock = resolve(&fixture(), &r).unwrap();
        assert_eq!(lock.mods["A"].version, "1.0.0");
    }

    #[test]
    fn target_rules() {
        let both = [TargetName::Windows, TargetName::LinuxServer];
        let lock = resolve(&fixture(), &req(&[("ClientOnly", ">=0.0.0")], 420000, &both)).unwrap();
        assert!(lock.mods["ClientOnly"].targets.contains_key("Windows"));
        let err = resolve(&fixture(), &req(&[("NoServer", ">=0.0.0")], 420000, &both)).unwrap_err().to_string();
        assert!(err.contains("no version built for every target"), "{err}");
        assert!(resolve(&fixture(), &req(&[("NoServer", ">=0.0.0")], 420000, &[TargetName::Windows])).is_ok());
    }

    #[test]
    fn optional_dependency_only_applies_when_present() {
        let lock = resolve(&fixture(), &req(&[("Opt", ">=0.0.0")], 520140, &[TargetName::Windows])).unwrap();
        assert!(!lock.mods.contains_key("A"));
        let lock =
            resolve(&fixture(), &req(&[("Opt", ">=0.0.0"), ("A", ">=0.0.0")], 520140, &[TargetName::Windows])).unwrap();
        assert_eq!(lock.mods["A"].version, "1.0.0");
    }

    #[test]
    fn unknown_mod_is_reported() {
        let err = resolve(&fixture(), &req(&[("Nope", ">=0.0.0")], 520140, &[TargetName::Windows])).unwrap_err();
        assert!(err.to_string().contains("Nope"));
    }
}
