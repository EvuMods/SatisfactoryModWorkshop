//! SFTP (and optional shell) access to a dedicated server.

use super::{DirEntry, TargetFs};
use crate::model::Auth;
use crate::secrets::Secret;
use anyhow::{anyhow, bail, Context, Result};
use async_trait::async_trait;
use russh::client::{self, Handle};
use russh::keys::{load_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::ChannelMsg;
use russh_sftp::client::SftpSession;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct KeyCheck {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for KeyCheck {
    type Error = russh::Error;

    async fn check_server_key(&mut self, key: &PublicKeyOrCertificate) -> Result<bool, Self::Error> {
        let fp = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key.fingerprint(HashAlg::Sha256).to_string(),
            PublicKeyOrCertificate::Certificate(_) => return Ok(false),
        };
        *self.seen.lock().unwrap() = Some(fp.clone());
        // Anything but the fingerprint the user accepted ends the connection here,
        // before any credential is offered.
        Ok(self.expected.as_deref() == Some(fp.as_str()))
    }
}

pub struct ConnectParams<'a> {
    pub host: &'a str,
    pub port: u16,
    pub user: &'a str,
    pub auth: &'a Auth,
    /// Password, or key passphrase, depending on `auth`.
    pub secret: Option<Secret>,
    pub host_key: Option<&'a str>,
}

fn config() -> Arc<client::Config> {
    Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(120)),
        keepalive_interval: Some(Duration::from_secs(20)),
        ..Default::default()
    })
}

/// Connects just far enough to learn the server's host key fingerprint. No login is attempted.
pub async fn probe_host_key(host: &str, port: u16) -> Result<String> {
    let seen = Arc::new(Mutex::new(None));
    let handler = KeyCheck { expected: None, seen: seen.clone() };
    let res = tokio::time::timeout(Duration::from_secs(20), client::connect(config(), (host, port), handler)).await;
    if let Some(fp) = seen.lock().unwrap().clone() {
        return Ok(fp);
    }
    match res {
        Err(_) => bail!("{host}:{port} did not answer in time"),
        Ok(Err(e)) => Err(anyhow!("could not reach {host}:{port}: {e}")),
        Ok(Ok(_)) => bail!("{host}:{port} did not present a host key"),
    }
}

pub struct Remote {
    handle: Handle<KeyCheck>,
    pub sftp: SftpSession,
    /// Game root as seen through SFTP, without a trailing slash.
    pub root: String,
}

async fn open_sftp(handle: &Handle<KeyCheck>) -> Result<SftpSession> {
    let channel = handle.channel_open_session().await.context("opening an SFTP channel")?;
    channel.request_subsystem(true, "sftp").await.context("the server does not offer SFTP")?;
    let sftp = SftpSession::new(channel.into_stream()).await.context("starting SFTP")?;
    sftp.set_timeout(120);
    Ok(sftp)
}

pub async fn connect(p: ConnectParams<'_>, root: &str) -> Result<Remote> {
    let Some(expected) = p.host_key else {
        bail!("the host key of {} has not been accepted yet; edit the server and verify it", p.host);
    };
    let seen = Arc::new(Mutex::new(None));
    let handler = KeyCheck { expected: Some(expected.to_string()), seen: seen.clone() };
    let connecting = client::connect(config(), (p.host, p.port), handler);
    let mut handle = match tokio::time::timeout(Duration::from_secs(20), connecting).await {
        Err(_) => bail!("{}:{} did not answer in time", p.host, p.port),
        Ok(Err(e)) => {
            if let Some(fp) = seen.lock().unwrap().clone() {
                if fp != expected {
                    bail!(
                        "the host key of {} has changed (now {fp}, expected {expected}). Nothing was sent. \
                         If the server was reinstalled, edit it and accept the new key",
                        p.host
                    );
                }
            }
            return Err(anyhow!("could not connect to {}:{}: {e}", p.host, p.port));
        }
        Ok(Ok(h)) => h,
    };

    let ok = match p.auth {
        Auth::Password => {
            let secret = p.secret.ok_or_else(|| anyhow!("no password is stored for this server"))?;
            handle.authenticate_password(p.user, secret.expose()).await?.success()
        }
        Auth::Key { path } => {
            let key = load_secret_key(Path::new(path), p.secret.as_ref().map(|s| s.expose()))
                .map_err(|e| anyhow!("could not load the key {path}: {e}"))?;
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            handle
                .authenticate_publickey(p.user, PrivateKeyWithHashAlg::new(Arc::new(key), hash))
                .await?
                .success()
        }
        Auth::Agent => agent_auth(&mut handle, p.user).await?,
    };
    if !ok {
        bail!("{} rejected the login for user {}", p.host, p.user);
    }
    let sftp = open_sftp(&handle).await?;
    let root = root.trim_end_matches('/').to_string();
    Ok(Remote { handle, sftp, root })
}

async fn agent_auth(handle: &mut Handle<KeyCheck>, user: &str) -> Result<bool> {
    use russh::keys::agent::client::AgentClient;
    #[cfg(unix)]
    let mut agent = AgentClient::connect_env()
        .await
        .map_err(|e| anyhow!("no ssh-agent is reachable ({e})"))?
        .dynamic();
    #[cfg(windows)]
    let mut agent = match AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
        Ok(a) => a.dynamic(),
        Err(_) => AgentClient::connect_pageant()
            .await
            .map_err(|e| anyhow!("neither the OpenSSH agent nor Pageant is running ({e})"))?
            .dynamic(),
    };
    let identities = agent.request_identities().await.map_err(|e| anyhow!("ssh-agent: {e}"))?;
    if identities.is_empty() {
        bail!("the ssh-agent holds no keys");
    }
    let hash = handle.best_supported_rsa_hash().await?.flatten();
    for id in identities {
        let key = id.public_key().into_owned();
        match handle.authenticate_publickey_with(user, key, hash, &mut agent).await {
            Ok(r) if r.success() => return Ok(true),
            Ok(_) => {}
            Err(e) => tracing::debug!(error = %e, "agent key was not usable"),
        }
    }
    Ok(false)
}

fn not_found(e: &russh_sftp::client::error::Error) -> bool {
    use russh_sftp::protocol::StatusCode;
    matches!(e, russh_sftp::client::error::Error::Status(s) if s.status_code == StatusCode::NoSuchFile)
}

impl Remote {
    pub fn abs(&self, rel: &str) -> String {
        format!("{}/{}", self.root, rel.trim_start_matches('/'))
    }

    /// Extra SFTP sessions on the same connection, for parallel uploads.
    pub async fn extra_session(&self) -> Result<SftpSession> {
        open_sftp(&self.handle).await
    }

    /// Runs a command through the server's shell. Fails when the server offers no shell.
    pub async fn exec(&self, command: &str) -> Result<(u32, String)> {
        let mut channel = self.handle.channel_open_session().await?;
        channel.exec(true, command).await?;
        let mut out = Vec::new();
        let mut code = None;
        let work = async {
            while let Some(msg) = channel.wait().await {
                match msg {
                    ChannelMsg::Data { ref data } => out.extend_from_slice(data),
                    ChannelMsg::ExtendedData { ref data, .. } => out.extend_from_slice(data),
                    ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                    ChannelMsg::Failure => bail!("the server refused to run commands"),
                    _ => {}
                }
            }
            Ok(())
        };
        tokio::time::timeout(Duration::from_secs(600), work)
            .await
            .map_err(|_| anyhow!("the remote command did not finish in time"))??;
        let code = code.ok_or_else(|| anyhow!("the server closed the command without a result"))?;
        Ok((code, String::from_utf8_lossy(&out).trim().to_string()))
    }

    pub async fn mkdir_all(&self, abs: &str) -> Result<()> {
        let mut cur = String::new();
        for part in abs.split('/').filter(|s| !s.is_empty()) {
            cur.push('/');
            cur.push_str(part);
            if cur.len() <= self.root.len() && self.root.starts_with(&cur) {
                continue; // the game root and everything above it already exist
            }
            if !self.sftp.try_exists(cur.clone()).await.unwrap_or(false) {
                self.sftp.create_dir(cur.clone()).await.with_context(|| format!("creating {cur}"))?;
            }
        }
        Ok(())
    }

    /// Deletes a file or directory tree; missing paths are fine.
    pub async fn remove_all(&self, abs: &str) -> Result<()> {
        let meta = match self.sftp.symlink_metadata(abs.to_string()).await {
            Ok(m) => m,
            Err(e) if not_found(&e) => return Ok(()),
            Err(e) => return Err(anyhow!("inspecting {abs}: {e}")),
        };
        if !meta.is_dir() {
            return self.sftp.remove_file(abs.to_string()).await.map_err(|e| anyhow!("deleting {abs}: {e}"));
        }
        // Iterative walk: directories are removed after their contents.
        let mut stack = vec![abs.to_string()];
        let mut dirs = vec![];
        while let Some(dir) = stack.pop() {
            for e in self.sftp.read_dir(dir.clone()).await.map_err(|e| anyhow!("listing {dir}: {e}"))? {
                let path = format!("{dir}/{}", e.file_name());
                if e.file_type().is_dir() {
                    stack.push(path);
                } else {
                    self.sftp.remove_file(path.clone()).await.map_err(|e| anyhow!("deleting {path}: {e}"))?;
                }
            }
            dirs.push(dir);
        }
        for dir in dirs.into_iter().rev() {
            self.sftp.remove_dir(dir.clone()).await.map_err(|e| anyhow!("deleting {dir}: {e}"))?;
        }
        Ok(())
    }

    pub async fn write(&self, abs: &str, data: &[u8]) -> Result<()> {
        use tokio::io::AsyncWriteExt;
        let mut f = self.sftp.create(abs.to_string()).await.map_err(|e| anyhow!("creating {abs}: {e}"))?;
        f.write_all(data).await?;
        f.shutdown().await?;
        Ok(())
    }

    pub async fn close(&self) {
        let _ = self.sftp.close().await;
        let _ = self.handle.disconnect(russh::Disconnect::ByApplication, "", "en").await;
    }
}

/// Streams a local file to the server through `sftp`.
pub async fn upload(sftp: &SftpSession, local: &Path, abs: &str) -> Result<u64> {
    use tokio::io::AsyncWriteExt;
    let mut src = tokio::fs::File::open(local).await?;
    let mut dst = sftp.create(abs.to_string()).await.map_err(|e| anyhow!("creating {abs}: {e}"))?;
    let n = tokio::io::copy(&mut src, &mut dst).await.with_context(|| format!("uploading {abs}"))?;
    dst.shutdown().await?;
    Ok(n)
}

#[async_trait]
impl TargetFs for Remote {
    async fn exists(&self, rel: &str) -> Result<bool> {
        self.sftp.try_exists(self.abs(rel)).await.map_err(|e| anyhow!("checking {rel}: {e}"))
    }
    async fn read(&self, rel: &str) -> Result<Vec<u8>> {
        self.sftp.read(self.abs(rel)).await.map_err(|e| anyhow!("reading {rel}: {e}"))
    }
    async fn list(&self, rel: &str) -> Result<Vec<DirEntry>> {
        match self.sftp.read_dir(self.abs(rel)).await {
            Ok(rd) => Ok(rd
                .map(|e| DirEntry { name: e.file_name().to_string(), is_dir: e.file_type().is_dir() })
                .collect()),
            Err(e) if not_found(&e) => Ok(vec![]),
            Err(e) => Err(anyhow!("listing {rel}: {e}")),
        }
    }
}

/// Quotes a string for a POSIX shell.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}
