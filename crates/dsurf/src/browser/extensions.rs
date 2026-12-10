/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Chrome extensions (Windows, WebView2).
//!
//! An extension is installed from the Chrome Web Store (a link or its ID)
//! or from an unpacked folder. Store packages are CRX3 files: the package
//! is verified (every signature, and one made by the key the extension's
//! ID comes from) before it is unpacked. WebView2 itself runs the
//! extension; dsurf keeps the list (`dsurf-extensions.json` in the
//! profile folder) and shows popups.
//!
//! The CRX3 verifier is adapted from Zephium
//! (<https://github.com/zephium-browser/Zephium>, MPL-2.0,
//! `crates/zephium-webext/src/crx.rs`).

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// One installed extension, as dsurf lists it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Installed {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub description: String,
    /// Folder WebView2 loaded it from.
    pub dir: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// The toolbar popup, relative to the extension root (may be empty).
    #[serde(default)]
    pub popup: String,
    /// A toolbar-sized icon as a data URL (may be empty).
    #[serde(default)]
    pub icon: String,
    /// "store" or "folder".
    #[serde(default)]
    pub source: String,
}

fn yes() -> bool {
    true
}

pub(crate) fn list_path(profile_dir: &Path) -> PathBuf {
    profile_dir.join("dsurf-extensions.json")
}

pub(crate) fn load(profile_dir: &Path) -> Vec<Installed> {
    std::fs::read(list_path(profile_dir))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub(crate) fn save(profile_dir: &Path, list: &[Installed]) {
    if profile_dir.as_os_str().is_empty() {
        return;
    }
    if let Ok(b) = serde_json::to_vec_pretty(list) {
        let _ = std::fs::write(list_path(profile_dir), b);
    }
}

pub(crate) fn to_json(e: &Installed) -> Value {
    json!({
        "id": e.id, "name": e.name, "version": e.version, "description": e.description,
        "enabled": e.enabled, "popup": e.popup, "icon": e.icon, "source": e.source,
    })
}

// ---------------------------------------------------------------- store IDs

fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The extension ID in a Chrome Web Store link, or a bare ID.
pub(crate) fn store_id(input: &str) -> Option<String> {
    let t = input.trim();
    if is_id(t) {
        return Some(t.to_owned());
    }
    let u = url::Url::parse(t).ok()?;
    let host = u.host_str()?;
    if host != "chromewebstore.google.com" && host != "chrome.google.com" {
        return None;
    }
    u.path_segments()?.find(|s| is_id(s)).map(str::to_owned)
}

/// Where Chrome downloads a store package from.
pub(crate) fn crx_url(id: &str, chromium: &str) -> String {
    format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={chromium}&acceptformat=crx2,crx3&x=id%3D{id}%26installsource%3Dondemand%26uc"
    )
}

/// An extension ID from the first 16 bytes of a key hash (a-p per nibble).
fn id_from_hash(h: &[u8]) -> String {
    h.iter()
        .take(16)
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| char::from(b'a' + n))
        .collect()
}

// ---------------------------------------------------------------- CRX3

const MAX_CRX: usize = 128 * 1024 * 1024;
const MAX_HEADER: usize = 256 * 1024;
const SIGNATURE_CONTEXT: &[u8] = b"CRX3 SignedData\x00";
const OID_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const OID_EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];

#[derive(Clone, Copy, PartialEq)]
enum KeyKind {
    Rsa,
    Ecdsa,
}

struct Proof<'a> {
    kind: KeyKind,
    key: &'a [u8],
    sig: &'a [u8],
}

/// Verify a CRX3 package the way Chrome does: every proof must verify and
/// one must be made by the key the extension ID derives from. Returns the
/// ID and the ZIP payload.
/// A verified package: its ID, its public key (SPKI, DER) and the archive.
pub(crate) fn verify_crx<'a>(
    bytes: &'a [u8],
    expected: Option<&str>,
) -> Result<(String, &'a [u8], &'a [u8]), String> {
    if bytes.len() > MAX_CRX {
        return Err("The package is too large.".into());
    }
    let pre = bytes.get(..12).ok_or("The package is truncated.")?;
    if &pre[..4] != b"Cr24" {
        return Err("Not a Chrome extension package.".into());
    }
    let version = u32::from_le_bytes([pre[4], pre[5], pre[6], pre[7]]);
    if version != 3 {
        return Err(format!("Unsupported package version {version}."));
    }
    let hlen = u32::from_le_bytes([pre[8], pre[9], pre[10], pre[11]]) as usize;
    if hlen > MAX_HEADER {
        return Err("Malformed package header.".into());
    }
    let header = bytes
        .get(12..12 + hlen)
        .ok_or("The package is truncated.")?;
    let zip = &bytes[12 + hlen..];
    if !zip.starts_with(b"PK\x03\x04") {
        return Err("The package holds no archive.".into());
    }
    let bad = |_| "Malformed package header.".to_string();
    let (proofs, signed) = parse_header(header).map_err(bad)?;
    let crx_id = parse_signed_data(signed).map_err(bad)?;
    let Some(own_key) = proofs
        .iter()
        .find(|p| Sha256::digest(p.key)[..16] == crx_id)
        .map(|p| p.key)
    else {
        return Err("No signature from the extension's own key.".into());
    };
    let slen = u32::try_from(signed.len()).map_err(|_| "Malformed package header.")?;
    let mut msg = Vec::with_capacity(SIGNATURE_CONTEXT.len() + 4 + signed.len() + zip.len());
    msg.extend_from_slice(SIGNATURE_CONTEXT);
    msg.extend_from_slice(&slen.to_le_bytes());
    msg.extend_from_slice(signed);
    msg.extend_from_slice(zip);
    for p in &proofs {
        let key = spki_key(p.key, p.kind).map_err(|_| "Unsupported signing key.")?;
        let alg: &dyn ring::signature::VerificationAlgorithm = match p.kind {
            KeyKind::Rsa => &ring::signature::RSA_PKCS1_1024_8192_SHA256_FOR_LEGACY_USE_ONLY,
            KeyKind::Ecdsa => &ring::signature::ECDSA_P256_SHA256_ASN1,
        };
        ring::signature::UnparsedPublicKey::new(alg, key)
            .verify(&msg, p.sig)
            .map_err(|_| "The package signature does not verify.")?;
    }
    let id = id_from_hash(&crx_id);
    if let Some(want) = expected
        && want != id
    {
        return Err(format!("The package is extension {id}, not {want}."));
    }
    Ok((id, own_key, zip))
}

type Field<'a> = (u64, Option<&'a [u8]>);

/// A bounded protobuf reader: length-delimited payloads, scalars skipped.
struct Proto<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Proto<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn next(&mut self) -> Result<Option<Field<'a>>, ()> {
        if self.pos == self.buf.len() {
            return Ok(None);
        }
        let tag = self.varint()?;
        let field = tag >> 3;
        if field == 0 || field > u64::from(u32::MAX >> 3) {
            return Err(());
        }
        let v = match tag & 7 {
            0 => {
                self.varint()?;
                None
            }
            1 => {
                self.take(8)?;
                None
            }
            2 => {
                let n = usize::try_from(self.varint()?).map_err(|_| ())?;
                Some(self.take(n)?)
            }
            5 => {
                self.take(4)?;
                None
            }
            _ => return Err(()),
        };
        Ok(Some((field, v)))
    }
    fn varint(&mut self) -> Result<u64, ()> {
        let mut v = 0u64;
        for i in 0..10 {
            let b = *self.buf.get(self.pos).ok_or(())?;
            self.pos += 1;
            if i == 9 && b > 1 {
                return Err(());
            }
            v |= u64::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(())
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], ()> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.buf.len())
            .ok_or(())?;
        let b = &self.buf[self.pos..end];
        self.pos = end;
        Ok(b)
    }
}

fn parse_header(h: &[u8]) -> Result<(Vec<Proof<'_>>, &[u8]), ()> {
    let (mut proofs, mut signed) = (Vec::new(), None);
    let mut r = Proto::new(h);
    while let Some((f, v)) = r.next()? {
        match (f, v) {
            (2, Some(b)) => proofs.push(parse_proof(b, KeyKind::Rsa)?),
            (3, Some(b)) => proofs.push(parse_proof(b, KeyKind::Ecdsa)?),
            (10000, Some(b)) => signed = Some(b),
            (2 | 3 | 10000, None) => return Err(()),
            _ => {}
        }
    }
    Ok((proofs, signed.ok_or(())?))
}

fn parse_proof(b: &[u8], kind: KeyKind) -> Result<Proof<'_>, ()> {
    let (mut key, mut sig) = (None, None);
    let mut r = Proto::new(b);
    while let Some((f, v)) = r.next()? {
        match (f, v) {
            (1, Some(x)) => key = Some(x),
            (2, Some(x)) => sig = Some(x),
            (1 | 2, None) => return Err(()),
            _ => {}
        }
    }
    Ok(Proof {
        kind,
        key: key.ok_or(())?,
        sig: sig.ok_or(())?,
    })
}

fn parse_signed_data(b: &[u8]) -> Result<[u8; 16], ()> {
    let mut id = None;
    let mut r = Proto::new(b);
    while let Some((f, v)) = r.next()? {
        if f == 1 {
            id = Some(v.ok_or(())?);
        }
    }
    id.and_then(|x| x.try_into().ok()).ok_or(())
}

/// The key bytes ring expects from a SubjectPublicKeyInfo.
fn spki_key(spki: &[u8], kind: KeyKind) -> Result<&[u8], ()> {
    let mut outer = Der(spki);
    let mut info = Der(outer.expect(0x30)?);
    outer.finish()?;
    let mut alg = Der(info.expect(0x30)?);
    let bits = info.expect(0x03)?;
    info.finish()?;
    let oid = alg.expect(0x06)?;
    match kind {
        KeyKind::Rsa if oid == OID_RSA => {
            if !alg.0.is_empty() {
                alg.expect(0x05)?;
            }
        }
        KeyKind::Ecdsa if oid == OID_EC => {
            if alg.expect(0x06)? != OID_P256 {
                return Err(());
            }
        }
        _ => return Err(()),
    }
    alg.finish()?;
    match bits.split_first() {
        Some((0, key)) if !key.is_empty() => Ok(key),
        _ => Err(()),
    }
}

struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    fn expect(&mut self, tag: u8) -> Result<&'a [u8], ()> {
        let (&t, rest) = self.0.split_first().ok_or(())?;
        if t != tag {
            return Err(());
        }
        let (&first, rest) = rest.split_first().ok_or(())?;
        let (len, rest) = match first {
            0..=0x7f => (usize::from(first), rest),
            0x81 => match rest.split_first() {
                Some((&l, rest)) if l >= 0x80 => (usize::from(l), rest),
                _ => return Err(()),
            },
            0x82 => match rest {
                [hi, lo, rest @ ..] if *hi != 0 => {
                    ((usize::from(*hi) << 8) | usize::from(*lo), rest)
                }
                _ => return Err(()),
            },
            _ => return Err(()),
        };
        if rest.len() < len {
            return Err(());
        }
        let (c, rest) = rest.split_at(len);
        self.0 = rest;
        Ok(c)
    }
    fn finish(&self) -> Result<(), ()> {
        if self.0.is_empty() { Ok(()) } else { Err(()) }
    }
}

// ---------------------------------------------------------------- ZIP

const MAX_FILES: usize = 20_000;
const MAX_UNPACKED: u64 = 512 * 1024 * 1024;
/// WebView2 reads unpacked extensions without long-path support.
const MAX_PATH_LEN: usize = 259;

fn u16_at(b: &[u8], i: usize) -> Result<u16, String> {
    b.get(i..i + 2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .ok_or_else(|| "The archive is truncated.".to_string())
}
fn u32_at(b: &[u8], i: usize) -> Result<u32, String> {
    b.get(i..i + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
        .ok_or_else(|| "The archive is truncated.".to_string())
}

/// A safe relative path inside the archive, or None to skip the entry
/// (directories). Absolute paths, `..` and drive prefixes are refused.
fn entry_path(name: &str) -> Result<Option<PathBuf>, String> {
    let name = name.replace('\\', "/");
    if name.ends_with('/') {
        return Ok(None);
    }
    let p = Path::new(&name);
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return Err(format!("Unsafe path in the archive: {name}")),
        }
    }
    if out.as_os_str().is_empty() {
        return Ok(None);
    }
    Ok(Some(out))
}

/// Unpack a ZIP (stored or deflated entries) into `dest`, which must not
/// exist yet.
pub(crate) fn unzip(zip: &[u8], dest: &Path) -> Result<(), String> {
    // End of central directory: the last 22..65557 bytes.
    let floor = zip.len().saturating_sub(22 + 65_535);
    let eocd = (floor..zip.len().saturating_sub(21))
        .rev()
        .find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .ok_or("The archive has no directory.")?;
    let count = usize::from(u16_at(zip, eocd + 10)?);
    let mut at = u32_at(zip, eocd + 16)? as usize;
    if count > MAX_FILES {
        return Err("The archive has too many files.".into());
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let base_len = dest.as_os_str().len();
    let mut total = 0u64;
    for _ in 0..count {
        if u32_at(zip, at)? != 0x0201_4b50 {
            return Err("The archive directory is damaged.".into());
        }
        let method = u16_at(zip, at + 10)?;
        let csize = u32_at(zip, at + 20)? as usize;
        let usize_ = u64::from(u32_at(zip, at + 24)?);
        let nlen = usize::from(u16_at(zip, at + 28)?);
        let xlen = usize::from(u16_at(zip, at + 30)?);
        let clen = usize::from(u16_at(zip, at + 32)?);
        let local = u32_at(zip, at + 42)? as usize;
        let name = zip
            .get(at + 46..at + 46 + nlen)
            .ok_or("The archive is truncated.")?;
        at += 46 + nlen + xlen + clen;
        let name = String::from_utf8_lossy(name).into_owned();
        let Some(rel) = entry_path(&name)? else {
            continue;
        };
        if base_len + 1 + rel.as_os_str().len() > MAX_PATH_LEN {
            return Err("A file path in the extension is too long for Windows.".into());
        }
        total += usize_;
        if total > MAX_UNPACKED {
            return Err("The extension unpacks too large.".into());
        }
        if u32_at(zip, local)? != 0x0403_4b50 {
            return Err("The archive is damaged.".into());
        }
        let ln = usize::from(u16_at(zip, local + 26)?);
        let lx = usize::from(u16_at(zip, local + 28)?);
        let start = local + 30 + ln + lx;
        let data = zip
            .get(start..start + csize)
            .ok_or("The archive is truncated.")?;
        let bytes = match method {
            0 => data.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(usize_.min(64 << 20) as usize);
                flate2::read::DeflateDecoder::new(data)
                    .take(usize_ + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| format!("Cannot unpack {name}: {e}"))?;
                out
            }
            m => return Err(format!("Unsupported compression ({m}) for {name}.")),
        };
        if bytes.len() as u64 != usize_ {
            return Err(format!("{name} has the wrong size."));
        }
        let path = dest.join(&rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ---------------------------------------------------------------- manifest

/// What dsurf shows of an unpacked extension: name, version, popup, icon.
pub(crate) fn read_manifest(dir: &Path) -> Result<Value, String> {
    let raw = std::fs::read(dir.join("manifest.json"))
        .map_err(|_| "No manifest.json in that folder.".to_string())?;
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    let m: Value =
        serde_json::from_slice(raw).map_err(|e| format!("manifest.json is not valid: {e}"))?;
    let localize = |s: &str| -> String {
        let Some(key) = s.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else {
            return s.to_owned();
        };
        let locale = m["default_locale"].as_str().unwrap_or("en");
        for l in [locale, "en", "en_US"] {
            let Ok(b) = std::fs::read(dir.join("_locales").join(l).join("messages.json")) else {
                continue;
            };
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b).to_vec();
            if let Ok(msgs) = serde_json::from_slice::<Value>(&b)
                && let Some(obj) = msgs.as_object()
                && let Some((_, v)) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))
                && let Some(t) = v["message"].as_str()
            {
                return t.to_owned();
            }
        }
        key.to_owned()
    };
    let action = if m["action"].is_object() {
        &m["action"]
    } else {
        &m["browser_action"]
    };
    let popup = action["default_popup"].as_str().unwrap_or("").to_owned();
    let mut icons: Vec<(u32, String)> = m["icons"]
        .as_object()
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    // Toolbar size first (32-48px), then larger, then smaller: small
    // enough to travel with the sidebar's state.
    icons.sort_by_key(|(s, _)| match *s {
        32..=48 => (0, *s),
        49.. => (1, *s),
        _ => (2, u32::MAX - *s),
    });
    let icon = icons
        .iter()
        .find_map(|(_, p)| {
            let rel = entry_path(p).ok()??;
            let b = std::fs::read(dir.join(rel)).ok()?;
            (b.len() < 64 * 1024).then(|| {
                use base64::Engine as _;
                let mime = if p.ends_with(".svg") {
                    "image/svg+xml"
                } else {
                    "image/png"
                };
                format!(
                    "data:{mime};base64,{}",
                    base64::engine::general_purpose::STANDARD.encode(b)
                )
            })
        })
        .unwrap_or_default();
    Ok(json!({
        "name": localize(m["name"].as_str().unwrap_or("Extension")),
        "version": m["version"].as_str().unwrap_or(""),
        "description": localize(m["description"].as_str().unwrap_or("")),
        "manifest_version": m["manifest_version"].as_u64().unwrap_or(0),
        "popup": popup,
        "icon": icon,
    }))
}

/// Download and verify a store package, unpack it under `root`, and return
/// its ID and folder. Runs on a worker thread.
pub(crate) fn fetch_store(
    id: &str,
    root: &Path,
    chromium: &str,
) -> Result<(String, PathBuf), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(60)))
        .build()
        .into();
    let mut resp = agent
        .get(&crx_url(id, chromium))
        .call()
        .map_err(|e| format!("Could not download the extension: {e}"))?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(MAX_CRX as u64)
        .read_to_vec()
        .map_err(|e| format!("Could not download the extension: {e}"))?;
    if bytes.is_empty() {
        return Err("The Chrome Web Store returned nothing for that ID.".into());
    }
    let (id, key, zip) = verify_crx(&bytes, Some(id))?;
    // A fresh folder per install keeps a running extension's files intact.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dir = root.join(&id).join(stamp.to_string());
    if let Err(e) = unzip(zip, &dir) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    // Chrome drops the package's signature folder when it installs.
    let _ = std::fs::remove_dir_all(dir.join("_metadata"));
    // The store's key in the manifest gives the unpacked copy the store's
    // ID, the same for every version: updates keep the extension's data.
    if let Err(e) = add_manifest_key(&dir, key) {
        crate::log(&format!("dsurf: extension {id}: no fixed ID: {e}"));
    }
    Ok((id, dir))
}

/// Write the package's public key into its `manifest.json` (`"key"`).
fn add_manifest_key(dir: &Path, key: &[u8]) -> Result<(), String> {
    use base64::Engine as _;
    let path = dir.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut m: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let obj = m.as_object_mut().ok_or("manifest is not an object")?;
    obj.insert(
        "key".into(),
        Value::String(base64::engine::general_purpose::STANDARD.encode(key)),
    );
    let out = serde_json::to_string_pretty(&m).map_err(|e| e.to_string())?;
    std::fs::write(&path, out).map_err(|e| e.to_string())
}

/// The update service's latest version of store extension `id`, if newer
/// than `have` (None: up to date).
pub(crate) fn newer_version(
    id: &str,
    have: &str,
    chromium: &str,
) -> Result<Option<String>, String> {
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion={chromium}&acceptformat=crx3&x=id%3D{id}%26v%3D{have}%26uc"
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let body = agent
        .get(&url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    Ok(update_version(&body).filter(|v| version_newer(v, have)))
}

/// `version="…"` of the `<updatecheck>` in an update service answer.
fn update_version(xml: &str) -> Option<String> {
    let at = xml.find("<updatecheck")?;
    let tag = &xml[at..at + xml[at..].find('>')?];
    if !tag.contains("status=\"ok\"") {
        return None;
    }
    let v = tag.split("version=\"").nth(1)?.split('"').next()?;
    (!v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.')).then(|| v.to_owned())
}

/// Whether dotted version `a` is later than `b` ("1.10" > "1.9").
pub(crate) fn version_newer(a: &str, b: &str) -> bool {
    let parts = |s: &str| -> Vec<u64> { s.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (mut a, mut b) = (parts(a), parts(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// The Web Store ID an installed store extension came from (its folder is
/// `<root>/<store id>/<stamp>`; older installs had a path-based ID).
pub(crate) fn store_id_of(e: &Installed) -> Option<String> {
    if e.source != "store" {
        return None;
    }
    Path::new(&e.dir)
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| is_id(n))
}

/// The extension ID in a package URL: the update service's `id=` (inside
/// its `x` parameter) or a `.crx` file named `<ID>_<version>.crx`.
fn id_in(url: &str) -> Option<String> {
    let ok = |c: &str| c.len() == 32 && c.bytes().all(|b| matches!(b, b'a'..=b'p'));
    let decoded = url
        .replace("%3D", "=")
        .replace("%3d", "=")
        .replace("%26", "&");
    if let Some(at) = decoded.find("id=") {
        let c: String = decoded[at + 3..]
            .chars()
            .take(32)
            .collect::<String>()
            .to_ascii_lowercase();
        if ok(&c) {
            return Some(c);
        }
    }
    let file = url.split(['?', '#']).next()?.rsplit('/').next()?;
    let c = file.get(..32)?.to_ascii_lowercase();
    ok(&c).then_some(c)
}

// ---------------------------------------------------------------- browser

use dsurf_engine::{CallId, Engine, TabId, WindowId};
use dsurf_engine_tauri::WebEngine;

use super::Browser;
use crate::agent_host::Op;

/// An extension operation waiting for WebView2's answer.
#[derive(Debug)]
pub(crate) enum ExtCall {
    Add {
        window: WindowId,
        key: String,
        dir: PathBuf,
        source: &'static str,
        quiet: bool,
    },
    Enable {
        window: WindowId,
        key: String,
        id: String,
        on: bool,
    },
    Remove {
        window: WindowId,
        key: String,
        id: String,
        quiet: bool,
    },
}

/// How often installed Web Store extensions are checked for updates.
const EXT_CHECK_EVERY_MS: u64 = 24 * 60 * 60 * 1000;

/// The WebView2 Chromium version, for the update service.
fn chromium_version() -> String {
    dsurf_engine_tauri::engine_version()
        .rsplit(' ')
        .next()
        .filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .unwrap_or("131.0.0.0")
        .to_owned()
}

impl Browser {
    /// Where packages are unpacked: the profile folder, or for a profile
    /// that keeps nothing on disk a temporary folder for this session.
    fn ext_root(&self, key: &str) -> PathBuf {
        let dir = self.stores.dir(key);
        if dir.as_os_str().is_empty() {
            std::env::temp_dir()
                .join(format!("dsurf-extensions-{}", std::process::id()))
                .join(if key.is_empty() { "default" } else { key })
        } else {
            dir.join("dsurf-extensions")
        }
    }

    fn ext_load(&self, key: &str) -> Vec<Installed> {
        let dir = self.stores.dir(key);
        if dir.as_os_str().is_empty() {
            self.ext_mem.get(key).cloned().unwrap_or_default()
        } else {
            load(&dir)
        }
    }

    fn ext_save(&mut self, key: &str, list: &[Installed]) {
        let dir = self.stores.dir(key);
        if dir.as_os_str().is_empty() {
            self.ext_mem.insert(key.to_owned(), list.to_vec());
        } else {
            save(&dir, list);
        }
    }

    /// Installed extensions of `window`'s profile.
    pub(super) fn ext_list(&self, window: WindowId) -> Vec<Installed> {
        self.ext_load(&self.win_profile(window))
    }

    pub(super) fn ext_json(&self, window: WindowId) -> Value {
        json!({
            "supported": cfg!(windows) && !self.private_windows.contains(&window),
            "busy": self.ext_busy,
            "list": self.ext_list(window).iter().map(to_json).collect::<Vec<_>>(),
        })
    }

    /// A live web page of `window` to run an extension operation through
    /// (dsurf's own pages have no extensions).
    fn ext_run(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        op: Value,
    ) -> Result<CallId, String> {
        let mut tabs: Vec<TabId> = Vec::new();
        // Tabs of the current space share its profile (where extensions live).
        if let Some(m) = self.windows.get(&window) {
            if let Some(a) = m.active() {
                tabs.push(a);
            }
            tabs.extend(m.workspace_tabs(m.workspace().id));
        }
        for t in tabs {
            if engine.ui_tab_page(t).is_some() {
                continue;
            }
            match engine.extensions(t, op.clone()) {
                Ok(call) => return Ok(call),
                Err(e) => crate::log(&format!("dsurf: extension op via tab {t:?}: {e}")),
            }
        }
        Err("Open a web page in this window first, then try again.".into())
    }

    fn ext_fail(&mut self, engine: &mut WebEngine, window: WindowId, msg: &str) {
        crate::log(&format!("dsurf: extension: {msg}"));
        self.ext_busy = None;
        self.toast(engine, window, msg);
        self.refresh_settings(engine);
        self.dirty.insert(window);
    }

    pub(super) fn run_extensions(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        Some(match cmd {
            "ext_install" => {
                if !cfg!(windows) {
                    self.toast(engine, window, "Extensions need Windows (WebView2).");
                    return Some(false);
                }
                if self.private_windows.contains(&window) {
                    self.toast(
                        engine,
                        window,
                        "Extensions are not available in a private window.",
                    );
                    return Some(false);
                }
                let key = self.win_profile(window);
                let text = s("text");
                if let Some(id) = store_id(&text) {
                    self.ext_busy = Some(format!("Downloading {id} from the Chrome Web Store…"));
                    self.toast(
                        engine,
                        window,
                        "Adding the extension from the Chrome Web Store…",
                    );
                    let root = self.ext_root(&key);
                    let chromium = chromium_version();
                    let _ = std::thread::Builder::new()
                        .name("dsurf-extension".into())
                        .spawn(move || {
                            let result = fetch_store(&id, &root, &chromium)
                                .map(|(_, dir)| dir.display().to_string());
                            crate::agent_host::post(Op::ExtPackage {
                                window,
                                key,
                                result,
                                quiet: false,
                            });
                        });
                    self.refresh_settings(engine);
                    false
                } else {
                    // An unpacked extension folder.
                    let dir = PathBuf::from(text.trim().trim_matches('"'));
                    match read_manifest(&dir) {
                        Ok(_) => self.ext_add(engine, window, key, dir, "folder", false),
                        Err(e) => self.ext_fail(
                            engine,
                            window,
                            &format!("Paste a Chrome Web Store link, an extension ID or an extension folder. {e}"),
                        ),
                    }
                    false
                }
            }
            "ext_enable" => {
                let (id, on) = (s("id"), v["on"].as_bool().unwrap_or(true));
                let key = self.win_profile(window);
                match self.ext_run(engine, window, json!({"op": "enable", "id": id, "on": on})) {
                    Ok(call) => {
                        self.ext_calls.insert(
                            call,
                            ExtCall::Enable {
                                window,
                                key,
                                id,
                                on,
                            },
                        );
                    }
                    Err(e) => self.ext_fail(engine, window, &e),
                }
                false
            }
            "ext_remove" => {
                let id = s("id");
                let key = self.win_profile(window);
                match self.ext_run(engine, window, json!({"op": "remove", "id": id})) {
                    Ok(call) => {
                        self.ext_calls.insert(
                            call,
                            ExtCall::Remove {
                                window,
                                key,
                                id,
                                quiet: false,
                            },
                        );
                    }
                    Err(e) => self.ext_fail(engine, window, &e),
                }
                false
            }
            "ext_popup" => {
                let id = s("id");
                match self.ext_list(window).into_iter().find(|e| e.id == id) {
                    Some(e) if !e.popup.is_empty() && e.enabled => {
                        let url = format!(
                            "chrome-extension://{}/{}",
                            e.id,
                            e.popup.trim_start_matches('/')
                        );
                        self.open_glance(engine, window, &url);
                    }
                    Some(e) if !e.enabled => {
                        self.toast(engine, window, &format!("{} is switched off.", e.name))
                    }
                    Some(e) => self.toast(
                        engine,
                        window,
                        &format!("{} has no popup: it works on pages by itself.", e.name),
                    ),
                    None => {}
                }
                false
            }
            "ext_options" => {
                let id = s("id");
                if let Some(e) = self.ext_list(window).into_iter().find(|e| e.id == id) {
                    let m = std::fs::read(Path::new(&e.dir).join("manifest.json"))
                        .ok()
                        .and_then(|b| {
                            serde_json::from_slice::<Value>(
                                b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b),
                            )
                            .ok()
                        })
                        .unwrap_or_default();
                    let page = m["options_ui"]["page"]
                        .as_str()
                        .or(m["options_page"].as_str())
                        .unwrap_or("");
                    if page.is_empty() {
                        self.toast(engine, window, &format!("{} has no options page.", e.name));
                    } else {
                        let url = format!(
                            "chrome-extension://{}/{}",
                            e.id,
                            page.trim_start_matches('/')
                        );
                        self.open_tab(engine, window, &url, false);
                    }
                }
                true
            }
            _ => return None,
        })
    }

    fn ext_add(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        key: String,
        dir: PathBuf,
        source: &'static str,
        quiet: bool,
    ) {
        if !quiet {
            self.ext_busy = Some("Adding the extension…".into());
        }
        let path = dir.display().to_string();
        match self.ext_run(engine, window, json!({"op": "add", "path": path})) {
            Ok(call) => {
                self.ext_calls.insert(
                    call,
                    ExtCall::Add {
                        window,
                        key,
                        dir,
                        source,
                        quiet,
                    },
                );
                self.refresh_settings(engine);
            }
            Err(e) => {
                if source == "store" {
                    let _ = std::fs::remove_dir_all(&dir);
                }
                if quiet {
                    crate::log(&format!("dsurf: extension update not applied: {e}"));
                } else {
                    self.ext_fail(engine, window, &e);
                }
            }
        }
    }

    /// Look for newer Web Store versions of the extensions in every open
    /// window's profile, on a worker thread; newer ones are downloaded,
    /// checked and swapped in quietly. Runs again in a day.
    pub(super) fn ext_check_updates(&mut self) {
        dsurf_engine_tauri::post_ui_delayed(EXT_CHECK_EVERY_MS, || {
            crate::browser::on_op(Op::ExtCheck);
        });
        if !cfg!(windows) {
            return;
        }
        let mut seen = std::collections::HashSet::new();
        let mut jobs = Vec::new();
        let windows: Vec<WindowId> = self.windows.keys().copied().collect();
        for window in windows {
            if self.private_windows.contains(&window) {
                continue;
            }
            let key = self.win_profile(window);
            if !seen.insert(key.clone()) {
                continue;
            }
            let root = self.ext_root(&key);
            for e in self.ext_load(&key) {
                if let Some(sid) = store_id_of(&e) {
                    jobs.push((window, key.clone(), sid, e.version, root.clone()));
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        let chromium = chromium_version();
        let _ = std::thread::Builder::new()
            .name("dsurf-extension-updates".into())
            .spawn(move || {
                for (window, key, sid, have, root) in jobs {
                    match newer_version(&sid, &have, &chromium) {
                        Ok(Some(v)) => {
                            crate::log(&format!("dsurf: extension {sid}: {have} -> {v}"));
                            let result = fetch_store(&sid, &root, &chromium)
                                .map(|(_, dir)| dir.display().to_string());
                            crate::agent_host::post(Op::ExtPackage {
                                window,
                                key,
                                result,
                                quiet: true,
                            });
                        }
                        Ok(None) => {}
                        Err(e) => crate::log(&format!("dsurf: extension {sid}: update check: {e}")),
                    }
                }
            });
    }

    /// A page (the Chrome Web Store's "Add to Chrome") tried to download
    /// an extension package: install it the checked way instead.
    pub(super) fn on_extension_offered(&mut self, engine: &mut WebEngine, tab: TabId, url: &str) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        // The store page names the extension; else the package URL does.
        let page = engine
            .tab_state(tab)
            .ok()
            .map(|s| s.current().url.clone())
            .unwrap_or_default();
        let id = store_id(&page).or_else(|| id_in(url));
        match id {
            Some(id) => {
                self.toast(engine, window, "Adding the extension to dsurf…");
                self.run(engine, window, "ext_install", &json!({"cmd": "ext_install", "text": id}));
            }
            None => self.toast(engine, window, "Could not tell which extension this is. Paste its Chrome Web Store link in Settings › Extensions."),
        }
    }

    /// "Add to dsurf" on a Chrome Web Store page. Only a tab that is on
    /// the store counts (any page can send this message), and only an
    /// extension page's ID; the package is signature-checked as always.
    pub(super) fn on_store_add(&mut self, engine: &mut WebEngine, tab: TabId, payload: &str) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        let page = engine
            .tab_state(tab)
            .ok()
            .map(|s| s.current().url.clone())
            .unwrap_or_default();
        let on_store = |u: &str| u.starts_with("https://chromewebstore.google.com/");
        if !on_store(&page) || !on_store(payload) {
            return;
        }
        if let Some(id) = store_id(payload) {
            self.run(
                engine,
                window,
                "ext_install",
                &json!({"cmd": "ext_install", "text": id}),
            );
        }
    }

    /// Tell Chrome Web Store pages in `window` which extensions are
    /// installed (their button turns into "Remove from dsurf").
    pub(super) fn ext_push_store(&mut self, engine: &mut WebEngine, window: WindowId) {
        let ids: Vec<String> = self
            .ext_list(window)
            .iter()
            .filter_map(|e| store_id_of(e).or_else(|| is_id(&e.id).then(|| e.id.clone())))
            .collect();
        let js = format!(
            "window.__dsurfExtSet && window.__dsurfExtSet({})",
            Value::from(ids)
        );
        let tabs = self
            .windows
            .get(&window)
            .map(dsurf_tabs::model::Model::all_tabs)
            .unwrap_or_default();
        for t in tabs {
            let on_store = engine.tab_state(t).is_ok_and(|s| {
                s.current()
                    .url
                    .starts_with("https://chromewebstore.google.com/")
            });
            if on_store {
                let _ = engine.devtools_call(t, "Runtime.evaluate", json!({ "expression": js }));
            }
        }
    }

    /// "Remove from dsurf" on a Chrome Web Store page (same checks as Add).
    pub(super) fn on_store_remove(&mut self, engine: &mut WebEngine, tab: TabId, payload: &str) {
        let Some(window) = self.window_of(tab) else {
            return;
        };
        let page = engine
            .tab_state(tab)
            .ok()
            .map(|s| s.current().url.clone())
            .unwrap_or_default();
        let on_store = |u: &str| u.starts_with("https://chromewebstore.google.com/");
        if !on_store(&page) || !on_store(payload) {
            return;
        }
        let Some(sid) = store_id(payload) else { return };
        let found = self
            .ext_list(window)
            .into_iter()
            .find(|e| e.id == sid || store_id_of(e).as_deref() == Some(sid.as_str()));
        if let Some(e) = found {
            self.run(
                engine,
                window,
                "ext_remove",
                &json!({"cmd": "ext_remove", "id": e.id}),
            );
        }
    }

    /// A store package finished downloading (worker thread).
    pub(super) fn on_ext_package(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        key: String,
        result: Result<String, String>,
        quiet: bool,
    ) {
        match result {
            Ok(dir) => self.ext_add(engine, window, key, PathBuf::from(dir), "store", quiet),
            Err(e) if quiet => crate::log(&format!("dsurf: extension update: {e}")),
            Err(e) => self.ext_fail(engine, window, &e),
        }
    }

    /// WebView2 answered an extension operation.
    pub(super) fn on_ext_result(
        &mut self,
        engine: &mut WebEngine,
        call: ExtCall,
        result: Result<Value, String>,
    ) {
        self.ext_busy = None;
        if let Err(e) = &result {
            crate::log(&format!("dsurf: extension {call:?}: {e}"));
        }
        match call {
            ExtCall::Add {
                window,
                key,
                dir,
                source,
                quiet,
            } => match result {
                Ok(info) => {
                    let m = read_manifest(&dir).unwrap_or_default();
                    let id = info["id"].as_str().unwrap_or("").to_owned();
                    let name = info["name"]
                        .as_str()
                        .filter(|n| !n.is_empty())
                        .or(m["name"].as_str())
                        .unwrap_or("Extension")
                        .to_owned();
                    let mut list = self.ext_load(&key);
                    // A reinstall replaces the old copy (and its folder).
                    if let Some(old) = list.iter().position(|e| e.id == id) {
                        let gone = list.remove(old);
                        if gone.dir != dir.display().to_string() && gone.source == "store" {
                            let _ = std::fs::remove_dir_all(&gone.dir);
                        }
                    }
                    list.push(Installed {
                        id: id.clone(),
                        name: name.clone(),
                        version: m["version"].as_str().unwrap_or("").to_owned(),
                        description: m["description"].as_str().unwrap_or("").to_owned(),
                        dir: dir.display().to_string(),
                        enabled: info["enabled"].as_bool().unwrap_or(true),
                        popup: m["popup"].as_str().unwrap_or("").to_owned(),
                        icon: m["icon"].as_str().unwrap_or("").to_owned(),
                        source: source.into(),
                    });
                    // An older copy of the same store extension under a
                    // path-based ID (installed before IDs were fixed):
                    // retire it.
                    let sid = list.last().and_then(store_id_of);
                    let old: Vec<String> = list
                        .iter()
                        .filter(|e| e.id != id && sid.is_some() && store_id_of(e) == sid)
                        .map(|e| e.id.clone())
                        .collect();
                    self.ext_save(&key, &list);
                    for old_id in old {
                        if let Ok(call) =
                            self.ext_run(engine, window, json!({"op": "remove", "id": old_id}))
                        {
                            self.ext_calls.insert(
                                call,
                                ExtCall::Remove {
                                    window,
                                    key: key.clone(),
                                    id: old_id,
                                    quiet: true,
                                },
                            );
                        }
                    }
                    if quiet {
                        crate::log(&format!("dsurf: updated extension {name}"));
                    } else {
                        self.toast(
                            engine,
                            window,
                            &format!("Added {name}. Reload open pages to use it there."),
                        );
                    }
                    self.dirty.insert(window);
                    self.ext_push_store(engine, window);
                }
                Err(e) => {
                    if source == "store" {
                        let _ = std::fs::remove_dir_all(&dir);
                    }
                    if quiet {
                        crate::log(&format!("dsurf: extension update failed: {e}"));
                    } else {
                        self.toast(engine, window, &format!("Could not add the extension: {e}"));
                    }
                }
            },
            ExtCall::Enable {
                window,
                key,
                id,
                on,
            } => match result {
                Ok(_) => {
                    let mut list = self.ext_load(&key);
                    if let Some(e) = list.iter_mut().find(|e| e.id == id) {
                        e.enabled = on;
                    }
                    self.ext_save(&key, &list);
                    self.dirty.insert(window);
                }
                Err(e) => self.toast(
                    engine,
                    window,
                    &format!("Could not change the extension: {e}"),
                ),
            },
            ExtCall::Remove {
                window,
                key,
                id,
                quiet,
            } => {
                // Gone from WebView2 already, or removed now: drop it either way.
                let missing = result
                    .as_ref()
                    .err()
                    .is_some_and(|e| e.contains("not installed"));
                if result.is_ok() || missing {
                    let mut list = self.ext_load(&key);
                    if let Some(i) = list.iter().position(|e| e.id == id) {
                        let gone = list.remove(i);
                        if gone.source == "store" {
                            let _ = std::fs::remove_dir_all(&gone.dir);
                        }
                        if !quiet {
                            self.toast(engine, window, &format!("Removed {}", gone.name));
                        }
                    }
                    self.ext_save(&key, &list);
                    self.dirty.insert(window);
                    self.ext_push_store(engine, window);
                } else if let Err(e) = result {
                    self.toast(
                        engine,
                        window,
                        &format!("Could not remove the extension: {e}"),
                    );
                }
            }
        }
        self.refresh_settings(engine);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_links() {
        let id = "nngceckbapebfimnlniiiahkandclblb";
        assert_eq!(store_id(id).as_deref(), Some(id));
        assert_eq!(
            store_id(&format!(
                "https://chromewebstore.google.com/detail/bitwarden/{id}"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id(&format!(
                "https://chrome.google.com/webstore/detail/x/{id}?hl=en"
            ))
            .as_deref(),
            Some(id)
        );
        assert_eq!(
            store_id("https://example.com/detail/nngceckbapebfimnlniiiahkandclblb"),
            None
        );
        assert_eq!(store_id("not an id"), None);
    }

    #[test]
    fn update_answers() {
        let ok = r#"<?xml version="1.0"?><gupdate><app appid="x" status="ok"><updatecheck codebase="https://x/y.crx" status="ok" version="2.4.3"/></app></gupdate>"#;
        assert_eq!(update_version(ok).as_deref(), Some("2.4.3"));
        let none = r#"<gupdate><app status="ok"><updatecheck status="noupdate"/></app></gupdate>"#;
        assert_eq!(update_version(none), None);
        assert!(version_newer("1.10", "1.9"));
        assert!(version_newer("2.0.1", "2.0"));
        assert!(!version_newer("2.0", "2.0.0"));
        assert!(!version_newer("1.2", "1.10"));
    }

    #[test]
    fn ids_from_hashes() {
        assert_eq!(id_from_hash(&[0u8; 16]), "a".repeat(32));
        assert_eq!(id_from_hash(&[0xff; 16]), "p".repeat(32));
    }

    #[test]
    fn crx_rejects_garbage() {
        assert!(verify_crx(b"PK\x03\x04", None).is_err());
        let mut b = b"Cr24".to_vec();
        b.extend_from_slice(&2u32.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        assert!(verify_crx(&b, None).unwrap_err().contains("version"));
    }

    #[test]
    fn zip_paths_are_confined() {
        assert!(entry_path("../evil.js").is_err());
        assert!(entry_path("/abs.js").is_err());
        assert!(entry_path("a/../../b").is_err());
        assert_eq!(entry_path("dir/").unwrap(), None);
        assert_eq!(
            entry_path("./a/b.js").unwrap(),
            Some(PathBuf::from("a/b.js"))
        );
    }

    #[test]
    fn unzip_stored_and_deflated() {
        use std::io::Write;
        // Build a two-entry ZIP by hand: one stored, one deflated.
        let files: [(&str, &[u8], bool); 2] = [
            (
                "manifest.json",
                br#"{"name":"T","version":"1","manifest_version":3}"#,
                false,
            ),
            (
                "js/a.js",
                b"console.log(1);console.log(1);console.log(1);",
                true,
            ),
        ];
        let (mut out, mut central) = (Vec::new(), Vec::new());
        for (name, data, deflate) in files {
            let body = if deflate {
                let mut e =
                    flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(data).unwrap();
                e.finish().unwrap()
            } else {
                data.to_vec()
            };
            let off = out.len() as u32;
            let method: u16 = if deflate { 8 } else { 0 };
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&[20, 0, 0, 0]);
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&[0; 8]); // time, date, crc
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(&body);
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&[0; 8]);
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0; 12]);
            central.extend_from_slice(&off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        let dir = std::env::temp_dir().join(format!("dsurf-unzip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unzip(&out, &dir).unwrap();
        assert_eq!(std::fs::read(dir.join("js/a.js")).unwrap(), files[1].1);
        let m = read_manifest(&dir).unwrap();
        assert_eq!(m["name"], "T");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_in_package_urls() {
        assert_eq!(
            id_in("https://clients2.googleusercontent.com/crx/blobs/AV8Xwo/DBEPGGEOGBAIBHGNHHNDOJPEPIIHCMEB_2_1_0_0.crx").as_deref(),
            Some("dbepggeogbaibhgnhhndojpepiihcmeb")
        );
        assert_eq!(
            id_in("https://clients2.google.com/service/update2/crx?response=redirect&x=id%3Ddbepggeogbaibhgnhhndojpepiihcmeb%26uc").as_deref(),
            Some("dbepggeogbaibhgnhhndojpepiihcmeb")
        );
        assert_eq!(id_in("https://example.com/aaaa"), None);
    }

    /// Live: downloads Dark Reader from the Chrome Web Store, checks its
    /// signature and unpacks it. `cargo test -- --ignored store_live`
    #[test]
    #[ignore = "network"]
    fn store_live() {
        let root = std::env::temp_dir().join(format!("dsurf-ext-live-{}", std::process::id()));
        let (id, dir) =
            fetch_store("eimadpbcbfnmbkopoojfekhnkhdbieeh", &root, "131.0.0.0").expect("fetch");
        assert_eq!(id, "eimadpbcbfnmbkopoojfekhnkhdbieeh");
        let m = read_manifest(&dir).expect("manifest");
        assert!(m["name"].as_str().is_some_and(|n| !n.is_empty()), "{m}");
        // The store's key went into the manifest (fixed ID).
        let raw: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap())
                .unwrap();
        assert!(
            raw["key"].as_str().is_some_and(|k| k.len() > 100),
            "key added"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The update service reports a newer version than an old one, and
    /// none newer than a huge one. `cargo test -- --ignored update_live`
    #[test]
    #[ignore = "network"]
    fn update_live() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        let newer = newer_version(id, "0.0.1", "131.0.0.0").expect("check");
        assert!(newer.is_some(), "a newer version than 0.0.1");
        assert_eq!(
            newer_version(id, "9999.0", "131.0.0.0").expect("check"),
            None
        );
    }
}
