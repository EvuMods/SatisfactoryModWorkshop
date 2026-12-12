//! Passwords and key passphrases, kept in the OS keyring and nowhere else.

use anyhow::{anyhow, Result};
use std::fmt;

const SERVICE: &str = "smw";

/// A secret that never shows up in logs or debug output.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

fn entry(install_id: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, install_id).map_err(explain)
}

fn explain(e: keyring::Error) -> anyhow::Error {
    match e {
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => anyhow!(
            "the system keyring is not available ({e}). Start a Secret Service provider such as \
             GNOME Keyring or KWallet, or use an SSH key or ssh-agent instead of a password"
        ),
        other => anyhow!("keyring: {other}"),
    }
}

/// In-memory replacement for the keyring, for tests and headless runs that must not touch the
/// user's real keyring. Enabled by [`use_memory`] or `SMW_SECRETS=memory`.
static MEMORY: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::OnceLock::new();

pub fn use_memory() {
    MEMORY.get_or_init(Default::default);
}

fn memory() -> Option<&'static std::sync::Mutex<std::collections::HashMap<String, String>>> {
    if MEMORY.get().is_none() && std::env::var("SMW_SECRETS").as_deref() == Ok("memory") {
        use_memory();
    }
    MEMORY.get()
}

pub fn set(install_id: &str, secret: &Secret) -> Result<()> {
    if let Some(m) = memory() {
        m.lock().unwrap().insert(install_id.to_string(), secret.expose().to_string());
        return Ok(());
    }
    entry(install_id)?.set_password(secret.expose()).map_err(explain)
}

pub fn get(install_id: &str) -> Result<Option<Secret>> {
    if let Some(m) = memory() {
        return Ok(m.lock().unwrap().get(install_id).map(Secret::new));
    }
    match entry(install_id)?.get_password() {
        Ok(s) => Ok(Some(Secret::new(s))),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(explain(e)),
    }
}

pub fn delete(install_id: &str) -> Result<()> {
    if let Some(m) = memory() {
        m.lock().unwrap().remove(install_id);
        return Ok(());
    }
    match entry(install_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(explain(e)),
    }
}
