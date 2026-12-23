//! Sync through a folder: bookmarks and settings go to
//! `<folder>/dsurf-sync.json`, which a cloud drive (OneDrive, Dropbox,
//! Google Drive) or a git checkout carries to other computers.
//!
//! Each side is hashed at every sync. Only the other computer changed:
//! take its copy (so deletions travel too). Both changed: bookmarks are
//! merged (nothing removed) and this computer's settings win.
//!
//! With a passphrase (kept in the OS keychain) the file is end-to-end
//! encrypted: XChaCha20-Poly1305 with a key from PBKDF2-HMAC-SHA256. The
//! cloud drive only ever sees ciphertext. A computer without the passphrase
//! (or with a wrong one) leaves an encrypted file alone.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;

use dsurf_tabs::bookmarks::Bookmarks;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Browser, now_secs};
use crate::prefs;

const FILE: &str = "dsurf-sync.json";
/// Settings that travel (not window sizes, folders or this machine's paths).
const KEYS: &[&str] = &[
    "theme_mode",
    "dark_style",
    "accent",
    "search_engine",
    "custom_search",
    "mods",
    "boosts",
    "shortcuts",
    "agent_sites",
    "passwords_never",
    "domain_only",
    "new_tab_button",
    "start_page",
    "search_suggestions",
    "meeting_notice",
];

/// PBKDF2 rounds for the sync key (derived once per salt and cached).
const ROUNDS: u32 = 210_000;

/// The encrypted form of the sync file.
#[derive(Serialize, Deserialize)]
struct Sealed {
    format: u32,
    enc: String,
    salt: String,
    nonce: String,
    data: String,
}

mod seal {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as B64;
    use chacha20poly1305::aead::{Aead, KeyInit};
    use chacha20poly1305::{XChaCha20Poly1305, XNonce};

    pub(super) const ALG: &str = "xchacha20poly1305-pbkdf2sha256";

    pub(super) fn key(pass: &str, salt: &[u8]) -> [u8; 32] {
        let mut k = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pass.as_bytes(), salt, super::ROUNDS, &mut k);
        k
    }

    pub(super) fn random<const N: usize>() -> [u8; N] {
        let mut b = [0u8; N];
        // A guessable salt or nonce would break the encryption: stop.
        getrandom::fill(&mut b).expect("random numbers from the system");
        b
    }

    pub(super) fn encrypt(
        key: &[u8; 32],
        salt: &[u8],
        plain: &[u8],
    ) -> Result<super::Sealed, String> {
        let nonce = random::<24>();
        let data = XChaCha20Poly1305::new(key.into())
            .encrypt(XNonce::from_slice(&nonce), plain)
            .map_err(|_| "encryption failed".to_owned())?;
        Ok(super::Sealed {
            format: 2,
            enc: ALG.to_owned(),
            salt: B64.encode(salt),
            nonce: B64.encode(nonce),
            data: B64.encode(data),
        })
    }

    pub(super) fn salt_of(s: &super::Sealed) -> Option<Vec<u8>> {
        B64.decode(&s.salt).ok()
    }

    pub(super) fn decrypt(key: &[u8; 32], s: &super::Sealed) -> Option<Vec<u8>> {
        let nonce = B64.decode(&s.nonce).ok().filter(|n| n.len() == 24)?;
        let data = B64.decode(&s.data).ok()?;
        XChaCha20Poly1305::new(key.into())
            .decrypt(XNonce::from_slice(&nonce), data.as_slice())
            .ok()
    }
}

/// `text` encrypted with `pass` (a backup file), as JSON.
pub(crate) fn seal_text(pass: &str, text: &str) -> Result<Value, String> {
    let salt = seal::random::<16>();
    let sealed = seal::encrypt(&seal::key(pass, &salt), &salt, text.as_bytes())?;
    serde_json::to_value(sealed).map_err(|e| e.to_string())
}

/// What [`seal_text`] encrypted; `None` with another password, or when the
/// file was changed.
pub(crate) fn open_text(pass: &str, sealed: &Value) -> Option<String> {
    let s: Sealed = serde_json::from_value(sealed.clone()).ok()?;
    if s.enc != seal::ALG {
        return None;
    }
    let key = seal::key(pass, &seal::salt_of(&s)?);
    String::from_utf8(seal::decrypt(&key, &s)?).ok()
}

/// Derived sync key, cached by (passphrase hash, salt).
type CachedKey = (u64, Vec<u8>, [u8; 32]);
static KEY_CACHE: std::sync::Mutex<Option<CachedKey>> = std::sync::Mutex::new(None);

fn cached_key(pass: &str, salt: &[u8]) -> [u8; 32] {
    let ph = hash_of(&pass);
    let mut c = KEY_CACHE.lock().expect("sync key cache");
    if let Some((h, s, k)) = c.as_ref()
        && *h == ph
        && s == salt
    {
        return *k;
    }
    let k = seal::key(pass, salt);
    *c = Some((ph, salt.to_vec(), k));
    k
}

/// What the sync file holds, read with the passphrase if it is sealed.
enum Read {
    None,
    Plain(Box<Remote>),
    Sealed {
        remote: Box<Remote>,
        salt: Vec<u8>,
    },
    /// Encrypted and no (or a wrong) passphrase here: hands off.
    Locked(&'static str),
}

fn read_remote(bytes: Option<Vec<u8>>, pass: Option<&str>) -> Read {
    let Some(bytes) = bytes else {
        return Read::None;
    };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        return Read::None;
    };
    if v.get("enc").is_some() {
        let Ok(sealed) = serde_json::from_value::<Sealed>(v) else {
            return Read::Locked("the sync file is damaged");
        };
        if sealed.enc != seal::ALG {
            return Read::Locked("the sync file uses an unknown encryption");
        }
        let Some(pass) = pass else {
            return Read::Locked("the sync folder is encrypted: enter its passphrase");
        };
        let Some(salt) = seal::salt_of(&sealed) else {
            return Read::Locked("the sync file is damaged");
        };
        let key = cached_key(pass, &salt);
        return match seal::decrypt(&key, &sealed)
            .and_then(|p| serde_json::from_slice::<Remote>(&p).ok())
        {
            Some(r) if r.format == 1 => Read::Sealed {
                remote: Box::new(r),
                salt,
            },
            _ => Read::Locked("wrong passphrase for this sync folder"),
        };
    }
    match serde_json::from_value::<Remote>(v) {
        Ok(r) if r.format == 1 => Read::Plain(Box::new(r)),
        _ => Read::None,
    }
}

#[derive(Serialize, Deserialize)]
struct Remote {
    format: u32,
    device: String,
    updated: u64,
    bookmarks: Bookmarks,
    settings: Value,
}

#[derive(Serialize, Deserialize, Default)]
struct Local {
    device: String,
    /// `updated` of the remote file we last saw.
    remote_updated: u64,
    bookmarks_hash: u64,
    settings_hash: u64,
}

#[derive(Default)]
pub(super) struct SyncStatus {
    pub last: u64,
    pub message: String,
    /// Encryption was just removed: the old passphrase, to read the sealed
    /// file one last time before writing it plain.
    pub unseal: Option<String>,
}

fn hash_of<T: Serialize>(v: &T) -> u64 {
    let mut h = DefaultHasher::new();
    serde_json::to_string(v).unwrap_or_default().hash(&mut h);
    h.finish()
}

fn settings_now() -> Value {
    let all = prefs::with(|p| serde_json::to_value(p).unwrap_or(Value::Null));
    let mut out = serde_json::Map::new();
    for k in KEYS {
        if let Some(v) = all.get(*k) {
            out.insert((*k).to_owned(), v.clone());
        }
    }
    Value::Object(out)
}

fn apply_settings(remote: &Value) -> Result<(), String> {
    prefs::update(|p| {
        let mut whole = serde_json::to_value(&*p).map_err(|e| e.to_string())?;
        for k in KEYS {
            if let (Some(v), Some(slot)) = (remote.get(*k), whole.get_mut(*k))
                && std::mem::discriminant(slot) == std::mem::discriminant(v)
            {
                *slot = v.clone();
            }
        }
        let mut next: prefs::Prefs = serde_json::from_value(whole).map_err(|e| e.to_string())?;
        next.normalize();
        *p = next;
        Ok(())
    })
}

impl Browser {
    fn sync_state_path(&self) -> Option<PathBuf> {
        (!self.routes_path.as_os_str().is_empty())
            .then(|| self.routes_path.with_file_name("sync-state.json"))
    }

    /// Sync now if a folder is set (`force`: even if synced a minute ago).
    pub(super) fn sync_tick(&mut self, engine: &mut dsurf_engine_tauri::WebEngine, force: bool) {
        let dir = prefs::with(|p| p.sync_dir.trim().to_owned());
        if dir.is_empty() || (!force && now_secs() < self.sync_status.last + 120) {
            return;
        }
        self.sync_status.last = now_secs();
        let (message, settings_changed) = match self.sync_once(&PathBuf::from(&dir)) {
            Ok(r) => r,
            Err(e) => (format!("Sync failed: {e}"), false),
        };
        self.sync_status.message = message;
        if settings_changed {
            self.apply_prefs(engine, &["*".to_owned()]);
        }
        self.refresh_settings(engine);
    }

    /// One round. Returns (status line, whether settings were taken).
    fn sync_once(&mut self, dir: &std::path::Path) -> Result<(String, bool), String> {
        if !dir.is_dir() {
            return Err(format!("{} is not a folder", dir.display()));
        }
        let state_path = self.sync_state_path();
        let mut local: Local = state_path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if local.device.is_empty() {
            let mut b = [0u8; 6];
            let _ = getrandom::fill(&mut b);
            local.device = b.iter().map(|x| format!("{x:02x}")).collect();
        }
        let file = dir.join(FILE);
        let pass = crate::vault::sync_passphrase();
        let unseal = self.sync_status.unseal.take();
        let read_pass = pass.as_deref().or(unseal.as_deref());
        let (remote, was_sealed, salt) = match read_remote(std::fs::read(&file).ok(), read_pass) {
            Read::None => (None, false, None),
            Read::Plain(r) => (Some(*r), false, None),
            Read::Sealed { remote, salt } => (Some(*remote), true, Some(salt)),
            Read::Locked(why) => return Err(why.to_owned()),
        };
        let store = self.stores.get("");
        let mine_bm = hash_of(&store.bookmarks);
        let mine_set = hash_of(&settings_now());
        // Never synced here: take the other computer's settings.
        let first = local.bookmarks_hash == 0 && local.settings_hash == 0;
        let bm_changed = mine_bm != local.bookmarks_hash;
        let set_changed = mine_set != local.settings_hash;
        let mut took_settings = false;
        let mut notes = Vec::new();
        if let Some(r) = &remote
            && r.device != local.device
            && r.updated > local.remote_updated
        {
            // The other computer changed something since we last looked.
            let store = self.stores.get("");
            if bm_changed {
                let n = store.bookmarks.merge_from(&r.bookmarks, now_secs());
                if n > 0 {
                    notes.push(format!(
                        "{n} bookmark{} added",
                        if n == 1 { "" } else { "s" }
                    ));
                }
            } else if hash_of(&r.bookmarks) != mine_bm {
                store.bookmarks = r.bookmarks.clone();
                notes.push("bookmarks updated".into());
            }
            store.bookmarks_dirty += 1;
            store.save();
            if (first || !set_changed) && hash_of(&r.settings) != mine_set {
                apply_settings(&r.settings)?;
                took_settings = true;
                notes.push("settings updated".into());
            }
            local.remote_updated = r.updated;
        }
        // Write ours when anything differs from the file.
        let store = self.stores.get("");
        let out = Remote {
            format: 1,
            device: local.device.clone(),
            updated: now_secs().max(local.remote_updated + 1),
            bookmarks: store.bookmarks.clone(),
            settings: settings_now(),
        };
        // Encryption turned on or off also rewrites the file.
        let differs = was_sealed != pass.is_some()
            || remote.as_ref().is_none_or(|r| {
                hash_of(&r.bookmarks) != hash_of(&out.bookmarks)
                    || hash_of(&r.settings) != hash_of(&out.settings)
            });
        if differs {
            let plain = serde_json::to_vec_pretty(&out).map_err(|e| e.to_string())?;
            let bytes = match &pass {
                Some(p) => {
                    // Keep the file's salt so other computers' cached keys fit.
                    let salt = salt.unwrap_or_else(|| seal::random::<16>().to_vec());
                    let key = cached_key(p, &salt);
                    serde_json::to_vec_pretty(&seal::encrypt(&key, &salt, &plain)?)
                        .map_err(|e| e.to_string())?
                }
                None => plain,
            };
            let tmp = file.with_extension("json.tmp");
            std::fs::write(&tmp, bytes)
                .and_then(|()| std::fs::rename(&tmp, &file))
                .map_err(|e| e.to_string())?;
            local.remote_updated = out.updated;
        }
        local.bookmarks_hash = hash_of(&out.bookmarks);
        local.settings_hash = hash_of(&out.settings);
        if let Some(p) = state_path {
            crate::bgwrite::save(&p, &serde_json::to_vec_pretty(&local).unwrap_or_default());
        }
        let when = "Synced just now";
        Ok((
            if notes.is_empty() {
                when.to_owned()
            } else {
                format!("{when}: {}", notes.join(", "))
            },
            took_settings,
        ))
    }

    pub(super) fn sync_json(&self) -> Value {
        json!({
            "last": self.sync_status.last,
            "message": self.sync_status.message,
            "encrypted": crate::vault::sync_passphrase().is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote() -> Remote {
        Remote {
            format: 1,
            device: "d1".into(),
            updated: 7,
            bookmarks: Bookmarks::default(),
            settings: json!({"theme_mode": "dark"}),
        }
    }

    #[test]
    fn sealed_file_needs_the_passphrase() {
        let salt = seal::random::<16>();
        let key = seal::key("correct horse", &salt);
        let plain = serde_json::to_vec(&remote()).unwrap();
        let sealed = seal::encrypt(&key, &salt, &plain).unwrap();
        let bytes = serde_json::to_vec(&sealed).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes).contains("dark"),
            "no plaintext"
        );
        match read_remote(Some(bytes.clone()), Some("correct horse")) {
            Read::Sealed { remote, .. } => assert_eq!(remote.settings["theme_mode"], "dark"),
            _ => panic!("should open"),
        }
        assert!(matches!(
            read_remote(Some(bytes.clone()), Some("wrong")),
            Read::Locked(_)
        ));
        assert!(matches!(read_remote(Some(bytes), None), Read::Locked(_)));
        // A plain file reads without a passphrase.
        let plain_file = serde_json::to_vec(&remote()).unwrap();
        assert!(matches!(
            read_remote(Some(plain_file), None),
            Read::Plain(_)
        ));
    }
}
