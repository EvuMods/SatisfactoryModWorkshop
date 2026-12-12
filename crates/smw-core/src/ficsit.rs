//! ficsit.app client: GraphQL for browsing, REST for the version lists the resolver needs.

use crate::paths::AppPaths;
use anyhow::{anyhow, bail, Context, Result};
use futures::{stream, StreamExt, TryStreamExt};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const API_BASE: &str = "https://api.ficsit.app";
const PAGE: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Author {
    pub role: String,
    pub user: User,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompatInfo {
    /// `Works`, `Damaged` or `Broken`.
    pub state: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Compatibility {
    /// Stable branch.
    #[serde(rename = "EA", default)]
    pub ea: Option<CompatInfo>,
    /// Experimental branch.
    #[serde(rename = "EXP", default)]
    pub exp: Option<CompatInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Dependency {
    pub mod_reference: String,
    pub condition: String,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VersionTarget {
    #[serde(rename = "targetName", alias = "target_name")]
    pub target_name: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub hash: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub game_version: String,
    #[serde(default)]
    pub required_on_remote: bool,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub changelog: Option<String>,
    #[serde(default)]
    pub stability: Option<String>,
    #[serde(default)]
    pub downloads: Option<u64>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    pub targets: Vec<VersionTarget>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModSummary {
    pub id: String,
    pub mod_reference: String,
    pub name: String,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub short_description: String,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub popularity: i64,
    #[serde(default)]
    pub hotness: i64,
    #[serde(default)]
    pub views: i64,
    #[serde(default)]
    pub downloads: i64,
    #[serde(default)]
    pub last_version_date: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub tags: Vec<Tag>,
    #[serde(default)]
    pub authors: Vec<Author>,
    #[serde(default)]
    pub compatibility: Option<Compatibility>,
    /// Most recent versions (newest first), enough to judge compatibility.
    #[serde(default)]
    pub versions: Vec<Version>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModDetails {
    pub id: String,
    pub mod_reference: String,
    pub name: String,
    #[serde(default)]
    pub logo: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub full_description: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub versions: Vec<Version>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Announcement {
    pub id: String,
    pub message: String,
    pub importance: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GameVersion {
    /// Changelist.
    pub version: u32,
    pub engine_version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModIndex {
    /// Unix seconds of the last successful fetch.
    pub fetched_at: u64,
    pub mods: Vec<ModSummary>,
}

impl ModIndex {
    pub fn load(paths: &AppPaths) -> Self {
        crate::persist::load_json(&paths.index_file()).unwrap_or_default()
    }
    pub fn save(&self, paths: &AppPaths) -> Result<()> {
        crate::persist::save_json(&paths.index_file(), self)
    }
    pub fn age_secs(&self) -> u64 {
        now().saturating_sub(self.fetched_at)
    }
    pub fn get(&self, reference: &str) -> Option<&ModSummary> {
        self.mods.iter().find(|m| m.mod_reference == reference)
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

const MOD_FIELDS: &str = "id mod_reference name logo short_description hidden popularity hotness views \
downloads last_version_date created_at tags{id name} authors{role user{id username}} \
compatibility{EA{state note} EXP{state note}} \
versions{id version game_version required_on_remote created_at \
dependencies{mod_reference condition optional} targets{targetName}}";

#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: String,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        Self::with_base(API_BASE)
    }

    pub fn with_base(base: &str) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!("smw/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("http client");
        Self { http, base: base.trim_end_matches('/').to_string() }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Turns the relative links the API returns into absolute URLs.
    pub fn absolute(&self, link: &str) -> String {
        if link.starts_with("http://") || link.starts_with("https://") {
            link.to_string()
        } else {
            format!("{}{}", self.base, link)
        }
    }

    async fn gql<T: DeserializeOwned>(&self, query: &str, variables: Value) -> Result<T> {
        let resp = self
            .http
            .post(format!("{}/v2/query", self.base))
            .json(&json!({ "query": query, "variables": variables }))
            .send()
            .await
            .context("ficsit.app is unreachable")?
            .error_for_status()
            .context("ficsit.app returned an error")?;
        let body: Value = resp.json().await.context("ficsit.app sent an unreadable response")?;
        if let Some(errors) = body.get("errors").and_then(|e| e.as_array()) {
            if !errors.is_empty() {
                let msg: Vec<_> = errors
                    .iter()
                    .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
                    .collect();
                bail!("ficsit.app: {}", msg.join("; "));
            }
        }
        let data = body.get("data").cloned().ok_or_else(|| anyhow!("ficsit.app sent no data"))?;
        Ok(serde_json::from_value(data)?)
    }

    pub async fn mods_page(&self, offset: usize) -> Result<(usize, Vec<ModSummary>)> {
        #[derive(Deserialize)]
        struct Page {
            count: usize,
            mods: Vec<ModSummary>,
        }
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "getMods")]
            get_mods: Page,
        }
        let q = format!(
            "query($o:Int!,$l:Int!){{getMods(filter:{{limit:$l,offset:$o,order_by:created_at,order:asc}}){{count mods{{{MOD_FIELDS}}}}}}}"
        );
        let d: Data = self.gql(&q, json!({ "o": offset, "l": PAGE })).await?;
        Ok((d.get_mods.count, d.get_mods.mods))
    }

    /// Fetches the whole catalogue (about twenty pages), a few pages at a time.
    pub async fn all_mods(&self) -> Result<Vec<ModSummary>> {
        let (count, first) = self.mods_page(0).await?;
        let offsets: Vec<usize> = (PAGE..count).step_by(PAGE).collect();
        let rest: Vec<Vec<ModSummary>> = stream::iter(offsets)
            .map(|o| async move { self.mods_page(o).await.map(|(_, m)| m) })
            .buffered(4)
            .try_collect()
            .await?;
        let mut mods = first;
        mods.extend(rest.into_iter().flatten());
        // Pages are fetched while the list may shift; drop any duplicates that causes.
        let mut seen = std::collections::HashSet::new();
        mods.retain(|m| seen.insert(m.mod_reference.clone()));
        Ok(mods)
    }

    pub async fn mod_details(&self, reference: &str) -> Result<ModDetails> {
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "getModByReference")]
            m: Option<ModDetails>,
        }
        let q = "query($r:ModReference!){getModByReference(modReference:$r){id mod_reference name logo \
source_url full_description created_at versions(filter:{limit:100}){id version size changelog game_version \
created_at required_on_remote stability downloads targets{targetName size} \
dependencies{mod_reference condition optional}}}}";
        let d: Data = self.gql(q, json!({ "r": reference })).await?;
        d.m.ok_or_else(|| anyhow!("mod {reference} does not exist on ficsit.app"))
    }

    pub async fn announcements(&self) -> Result<Vec<Announcement>> {
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "getAnnouncements")]
            a: Vec<Announcement>,
        }
        let d: Data = self.gql("{getAnnouncements{id message importance}}", json!({})).await?;
        Ok(d.a)
    }

    pub async fn game_versions(&self) -> Result<Vec<GameVersion>> {
        #[derive(Deserialize)]
        struct Data {
            #[serde(rename = "getSatisfactoryVersions")]
            v: Vec<GameVersion>,
        }
        let d: Data = self.gql("{getSatisfactoryVersions{version engine_version}}", json!({})).await?;
        Ok(d.v)
    }

    /// Every version of a mod with hashes and download links, as the resolver needs them.
    pub async fn versions_all(&self, reference: &str) -> Result<Vec<Version>> {
        #[derive(Deserialize)]
        struct Resp {
            success: bool,
            #[serde(default)]
            data: Option<Vec<Version>>,
            #[serde(default)]
            error: Option<Value>,
        }
        let url = format!("{}/v1/mod/{}/versions/all", self.base, reference);
        let resp: Resp = self
            .http
            .get(&url)
            .send()
            .await
            .context("ficsit.app is unreachable")?
            .json()
            .await
            .with_context(|| format!("reading versions of {reference}"))?;
        if !resp.success {
            bail!(
                "mod {reference} was not found on ficsit.app{}",
                resp.error.map(|e| format!(" ({e})")).unwrap_or_default()
            );
        }
        Ok(resp.data.unwrap_or_default())
    }
}
