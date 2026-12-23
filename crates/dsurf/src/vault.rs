//! Password vault for agent logins (PLAN.md §6.5 "password-blind vault
//! fill"). The agent's model never sees a password: the `fill_login` tool
//! takes element refs only, the browser asks the user, then types the saved
//! username and password itself.
//!
//! Storage: an index of (site, username) in `<profile>/vault.json` (no
//! secrets); passwords in Windows Credential Manager, elsewhere in an
//! owner-only file (Secret Service support is future work).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static DIR: OnceLock<PathBuf> = OnceLock::new();
static LOCK: Mutex<()> = Mutex::new(());

/// Set the profile directory (once, at startup).
pub fn init(profile_dir: &Path) {
    let _ = DIR.set(profile_dir.to_path_buf());
}

fn site_key(host: &str) -> String {
    host.trim_start_matches("www.").to_ascii_lowercase()
}

fn index_path() -> Option<PathBuf> {
    DIR.get().map(|d| d.join("vault.json"))
}

fn load_index() -> BTreeMap<String, String> {
    index_path()
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_index(idx: &BTreeMap<String, String>) -> std::io::Result<()> {
    let p = index_path().ok_or_else(|| std::io::Error::other("vault not initialised"))?;
    write_private(
        &p,
        &serde_json::to_vec_pretty(idx).map_err(std::io::Error::other)?,
    )
}

fn write_private(p: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(tmp, p)
}

/// OS keychain: Windows Credential Manager, Linux Secret Service, macOS Keychain.
mod keychain {
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    const SERVICE: &str = "dsurf vault";

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub fn set(site: &str, pass: &str) -> bool {
        keyring::Entry::new(SERVICE, site)
            .and_then(|e| e.set_password(pass))
            .is_ok()
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub fn get(site: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, site).ok()?.get_password().ok()
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    pub fn delete(site: &str) {
        if let Ok(e) = keyring::Entry::new(SERVICE, site) {
            let _ = e.delete_credential();
        }
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    pub fn set(_: &str, _: &str) -> bool {
        false
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    pub fn get(_: &str) -> Option<String> {
        None
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    pub fn delete(_: &str) {}
}

const SYNC: &str = "sync passphrase";
const BACKUP: &str = "backup password";

/// The keychain entry of a dsurf password: a name no site can have, one per
/// profile folder (a test profile never touches the real one).
fn own_key(what: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    DIR.get().hash(&mut h);
    format!("{what} {:016x}", h.finish())
}

pub fn sync_passphrase() -> Option<String> {
    own_secret(SYNC)
}

/// The password of the weekly backup.
pub fn backup_password() -> Option<String> {
    own_secret(BACKUP)
}

pub fn set_backup_password(pass: Option<&str>) -> bool {
    set_own_secret(BACKUP, pass)
}

fn own_secret(what: &str) -> Option<String> {
    secret::get(&own_key(what)).filter(|p| !p.is_empty())
}

pub fn set_sync_passphrase(pass: Option<&str>) -> bool {
    set_own_secret(SYNC, pass)
}

fn set_own_secret(what: &str, pass: Option<&str>) -> bool {
    let _g = LOCK.lock().expect("vault lock");
    let key = own_key(what);
    match pass.filter(|p| !p.is_empty()) {
        Some(p) => secret::set(&key, p),
        None => {
            secret::delete(&key);
            true
        }
    }
}

/// Keychain first; an owner-only file when no keychain is available
/// (e.g. Linux without a Secret Service provider).
mod secret {
    pub fn set(site: &str, pass: &str) -> bool {
        if super::keychain::set(site, pass) {
            super::file::delete(site);
            return true;
        }
        super::file::set(site, pass)
    }

    pub fn get(site: &str) -> Option<String> {
        super::keychain::get(site).or_else(|| super::file::get(site))
    }

    pub fn delete(site: &str) {
        super::keychain::delete(site);
        super::file::delete(site);
    }
}

mod file {
    use super::*;

    fn path() -> Option<PathBuf> {
        DIR.get().map(|d| d.join("vault-secrets.json"))
    }

    fn load() -> BTreeMap<String, String> {
        path()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn set(site: &str, pass: &str) -> bool {
        let mut m = load();
        m.insert(site.to_owned(), pass.to_owned());
        path()
            .is_some_and(|p| write_private(&p, &serde_json::to_vec(&m).unwrap_or_default()).is_ok())
    }

    pub fn get(site: &str) -> Option<String> {
        load().get(site).cloned()
    }

    pub fn delete(site: &str) {
        let mut m = load();
        if m.remove(site).is_some()
            && let Some(p) = path()
        {
            let _ = write_private(&p, &serde_json::to_vec(&m).unwrap_or_default());
        }
    }
}

/// Save (or replace) the login for `host`.
pub fn save(host: &str, username: &str, password: &str) -> Result<(), String> {
    let _g = LOCK.lock().map_err(|_| "vault lock")?;
    let site = site_key(host);
    if site.is_empty() || password.is_empty() {
        return Err("site and password are required".into());
    }
    if !secret::set(&site, password) {
        return Err("could not store the password".into());
    }
    let mut idx = load_index();
    idx.insert(site, username.to_owned());
    save_index(&idx).map_err(|e| e.to_string())
}

/// (username, password) for exactly this site, if saved.
pub fn get(host: &str) -> Option<(String, String)> {
    let _g = LOCK.lock().ok()?;
    let site = site_key(host);
    let user = load_index().get(&site).cloned()?;
    Some((user, secret::get(&site)?))
}

/// Saved username for the site (no secret), for prompts.
pub fn username(host: &str) -> Option<String> {
    load_index().get(&site_key(host)).cloned()
}

/// Saved (site, username) pairs, no secrets.
pub fn list() -> Vec<(String, String)> {
    load_index().into_iter().collect()
}

pub fn forget(host: &str) {
    let Ok(_g) = LOCK.lock() else { return };
    let site = site_key(host);
    secret::delete(&site);
    let mut idx = load_index();
    if idx.remove(&site).is_some() {
        let _ = save_index(&idx);
    }
}
