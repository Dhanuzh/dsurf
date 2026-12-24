//! "Make dsurf the default browser" and update checks.
//!
//! Windows does not let apps set themselves as default: dsurf registers as
//! a browser for http/https/.html under the user's registry (HKCU, no admin)
//! and opens the Default apps page with dsurf preselected. Linux uses
//! `xdg-settings` with a `.desktop` file in `~/.local/share/applications`.
//!
//! Updates: dsurf asks GitHub for the newest release of its repository and
//! offers it (Settings › About); installing stays the user's choice.

use std::path::PathBuf;

/// dsurf's public releases.
const DEFAULT_RELEASES_API: &str = "https://api.github.com/repos/Dhanuzh/dsurf/releases/latest";

/// GitHub "latest release" API of the repository dsurf is published from,
/// set at build time (`DSURF_RELEASES_API=https://api.github.com/repos/<owner>/<repo>/releases/latest`)
/// or at run time with the same variable. defaults to dsurf's own
/// repository.
fn releases_api() -> Option<String> {
    std::env::var("DSURF_RELEASES_API")
        .ok()
        .or_else(|| option_env!("DSURF_RELEASES_API").map(str::to_owned))
        .or_else(|| Some(DEFAULT_RELEASES_API.to_owned()))
        .filter(|u| u.starts_with("https://"))
}

fn exe() -> Option<PathBuf> {
    std::env::current_exe().ok()
}

/// What Windows runs for a link that dsurf opens.
#[cfg(windows)]
const OPEN_KEY: &str = r"HKCU\Software\Classes\dsurfURL\shell\open\command";
#[cfg(windows)]
const APPS_KEY: &str = r"HKCU\Software\RegisteredApplications";

/// Tell Windows that dsurf is a browser. Without these entries dsurf is in
/// no list of browsers, and Windows asks for an app on every link even when
/// dsurf was chosen as the default.
#[cfg(windows)]
fn register() -> Result<(), String> {
    let exe = exe().ok_or("cannot find dsurf.exe")?;
    let exe = exe.display().to_string();
    let open = format!("\"{exe}\" \"%1\"");
    let icon = format!("{exe},0");
    let base = r"HKCU\Software\Clients\StartMenuInternet\dsurf";
    let cap = format!(r"{base}\Capabilities");
    let entries: Vec<(String, &str, String)> = vec![
        (base.to_owned(), "", "dsurf".to_owned()),
        (format!(r"{base}\DefaultIcon"), "", icon.clone()),
        (
            format!(r"{base}\shell\open\command"),
            "",
            format!("\"{exe}\""),
        ),
        (cap.clone(), "ApplicationName", "dsurf".to_owned()),
        (
            cap.clone(),
            "ApplicationDescription",
            dsurf_branding::PRODUCT_TAGLINE.to_owned(),
        ),
        (cap.clone(), "ApplicationIcon", icon.clone()),
        (
            format!(r"{cap}\URLAssociations"),
            "http",
            "dsurfURL".to_owned(),
        ),
        (
            format!(r"{cap}\URLAssociations"),
            "https",
            "dsurfURL".to_owned(),
        ),
        (
            format!(r"{cap}\FileAssociations"),
            ".html",
            "dsurfURL".to_owned(),
        ),
        (
            format!(r"{cap}\FileAssociations"),
            ".htm",
            "dsurfURL".to_owned(),
        ),
        (
            format!(r"{cap}\StartMenu"),
            "StartMenuInternet",
            "dsurf".to_owned(),
        ),
        (
            APPS_KEY.to_owned(),
            "dsurf",
            r"Software\Clients\StartMenuInternet\dsurf\Capabilities".to_owned(),
        ),
        (
            r"HKCU\Software\Classes\dsurfURL".to_owned(),
            "",
            "dsurf URL".to_owned(),
        ),
        (
            r"HKCU\Software\Classes\dsurfURL".to_owned(),
            "URL Protocol",
            String::new(),
        ),
        (
            r"HKCU\Software\Classes\dsurfURL\DefaultIcon".to_owned(),
            "",
            icon,
        ),
        (OPEN_KEY.to_owned(), "", open),
    ];
    for (key, name, value) in entries {
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["add", &key, "/f", "/t", "REG_SZ", "/d", &value]);
        if name.is_empty() {
            cmd.arg("/ve");
        } else {
            cmd.args(["/v", name]);
        }
        let out = no_window(&mut cmd).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(format!(
                "registry: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    // Windows keeps the old answer until it is told.
    // SAFETY: this event takes no items; both pointers may be null.
    unsafe {
        use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    Ok(())
}

/// Whether the registry value `name` ("" is the key's default one) holds
/// `part`, whatever the case.
#[cfg(windows)]
fn reg_holds(key: &str, name: &str, part: &str) -> bool {
    let mut cmd = std::process::Command::new("reg");
    cmd.args(["query", key]);
    if name.is_empty() {
        cmd.arg("/ve");
    } else {
        cmd.args(["/v", name]);
    }
    no_window(&mut cmd).output().is_ok_and(|o| {
        o.status.success()
            && String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains(&part.to_lowercase())
    })
}

/// The installed copy puts its entries back at start when they are gone
/// (removed by an uninstall or a cleaning tool) or name another dsurf.exe.
/// Which browser is the default stays the user's choice.
pub fn keep_registered() {
    #[cfg(windows)]
    if auto_update_allowed() {
        let _ = std::thread::Builder::new()
            .name("dsurf-register".into())
            .spawn(|| {
                // Not while the first page loads.
                std::thread::sleep(std::time::Duration::from_secs(5));
                let Some(exe) = exe() else { return };
                if reg_holds(OPEN_KEY, "", &exe.display().to_string())
                    && reg_holds(APPS_KEY, "dsurf", "StartMenuInternet")
                {
                    return;
                }
                crate::log(&match register() {
                    Ok(()) => "dsurf: registered as a browser again".to_owned(),
                    Err(e) => format!("dsurf: not registered as a browser: {e}"),
                });
            });
    }
}

/// Register dsurf and open the OS page to make it the default.
#[cfg(windows)]
pub fn make_default() -> Result<String, String> {
    register()?;
    let _ = no_window(std::process::Command::new("cmd").args([
        "/c",
        "start",
        "",
        "ms-settings:defaultapps?registeredAppUser=dsurf",
    ]))
    .spawn();
    Ok("Choose dsurf in the Default apps page that just opened".into())
}

#[cfg(windows)]
fn no_window(cmd: &mut std::process::Command) -> &mut std::process::Command {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
}

/// Register a `.desktop` file and ask xdg-settings to make it the default.
#[cfg(not(windows))]
pub fn make_default() -> Result<String, String> {
    let exe = exe().ok_or("cannot find dsurf")?;
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("no HOME")?;
    let apps = home.join(".local/share/applications");
    std::fs::create_dir_all(&apps).map_err(|e| e.to_string())?;
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=dsurf\nComment={}\nExec=\"{}\" %u\nTerminal=false\nCategories=Network;WebBrowser;\nMimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;\nStartupWMClass=dsurf\n",
        dsurf_branding::PRODUCT_TAGLINE,
        exe.display()
    );
    std::fs::write(apps.join("dsurf.desktop"), desktop).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("xdg-settings")
        .args(["set", "default-web-browser", "dsurf.desktop"])
        .output()
        .map_err(|e| format!("xdg-settings: {e}"))?;
    if out.status.success() {
        Ok("dsurf is now the default browser".into())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Is dsurf the default for https (best effort)?
pub fn is_default() -> bool {
    #[cfg(windows)]
    {
        // Chosen by the user, and still able to open a link.
        reg_holds(
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "ProgId",
            "dsurfURL",
        ) && reg_holds(OPEN_KEY, "", "dsurf.exe")
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-settings")
            .args(["get", "default-web-browser"])
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "dsurf.desktop")
    }
}

/// A newer release, if any: (version, page URL, download URL for this OS).
/// A newer release: its version, release page, the download for this OS,
/// and (Windows) the installer with its published SHA-256.
pub struct Update {
    pub version: String,
    pub page: String,
    pub asset: String,
    pub setup: Option<(String, String)>,
    /// The release notes (Markdown), shown before the update installs.
    pub notes: String,
}

pub fn check_update() -> Result<Option<Update>, String> {
    let api = releases_api().ok_or("no release channel is set up for this build yet")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .user_agent("dsurf-update-check")
        .build()
        .into();
    let body = agent
        .get(&api)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let tag = v["tag_name"]
        .as_str()
        .unwrap_or("")
        .trim_start_matches('v')
        .to_owned();
    if tag.is_empty() || !newer(&tag, env!("CARGO_PKG_VERSION")) {
        return Ok(None);
    }
    let page = v["html_url"].as_str().unwrap_or("").to_owned();
    let want = if cfg!(windows) {
        [".exe", ".msi", "windows"]
    } else {
        [".appimage", ".tar.gz", "linux"]
    };
    let assets: Vec<&serde_json::Value> = v["assets"].as_array().into_iter().flatten().collect();
    let asset = assets
        .iter()
        .filter_map(|a| a["browser_download_url"].as_str())
        .find(|u| want.iter().any(|w| u.to_lowercase().contains(w)))
        .unwrap_or("")
        .to_owned();
    // The installer, with GitHub's digest of it ("sha256:<hex>").
    let setup = assets.iter().find_map(|a| {
        let url = a["browser_download_url"].as_str()?;
        let digest = a["digest"].as_str()?.strip_prefix("sha256:")?;
        (cfg!(windows) && url.ends_with("-setup.exe") && url.starts_with(UPDATE_PREFIX))
            .then(|| (url.to_owned(), digest.to_ascii_lowercase()))
    });
    Ok(Some(Update {
        version: tag,
        page,
        asset,
        setup,
        notes: v["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(32_000)
            .collect(),
    }))
}

/// Where installers may come from.
const UPDATE_PREFIX: &str = "https://github.com/Dhanuzh/dsurf/releases/download/";

/// Download the installer, check it against the published SHA-256 and
/// start it silently. The caller quits dsurf right after; the installer
/// replaces the files and starts dsurf again.
pub fn install_update(url: &str, sha256: &str) -> Result<(), String> {
    let file = download_update(url, sha256)?;
    run_installer(&file, true)
}

/// Download the installer and check it against the published SHA-256.
/// Kept under dsurf's data folder (not Temp, which cleanup tools empty).
pub fn download_update(url: &str, sha256: &str) -> Result<std::path::PathBuf, String> {
    use sha2::Digest;
    use std::io::Read;
    if !url.starts_with(UPDATE_PREFIX) || sha256.len() != 64 {
        return Err("unexpected update source".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(600)))
        .user_agent("dsurf-updater")
        .build()
        .into();
    let mut resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(600 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let got: String = sha2::Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got != sha256 {
        return Err("the download did not match the published checksum".into());
    }
    let dir = crate::profile_root()
        .and_then(|r| r.parent().map(|p| p.join("updates")))
        .unwrap_or_else(|| std::env::temp_dir().join("dsurf-update"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("dsurf-setup.exe");
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    Ok(file)
}

/// Start a downloaded installer silently. It waits for dsurf to quit,
/// replaces the files and, with `relaunch`, starts dsurf again.
pub fn run_installer(file: &std::path::Path, relaunch: bool) -> Result<(), String> {
    let mut args = vec!["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"];
    if !relaunch {
        args.push("/NOLAUNCH");
    }
    std::process::Command::new(file)
        .args(args)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Background updates run only in the installed copy (per-user install
/// under `%LOCALAPPDATA%\Programs\dsurf`), never in a zip or a dev build.
pub fn auto_update_allowed() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let (Ok(exe), Some(local)) = (std::env::current_exe(), std::env::var_os("LOCALAPPDATA")) else {
        return false;
    };
    let home = std::path::Path::new(&local).join("Programs").join("dsurf");
    let norm = |p: &std::path::Path| p.to_string_lossy().to_ascii_lowercase();
    norm(&exe).starts_with(&norm(&home))
}

/// Background updates: shortly after start and then every 6 hours, look
/// for a newer release; download and check its installer, then tell the
/// browser it is ready (installed on restart or when dsurf quits).
pub fn start_auto_update() {
    if !auto_update_allowed() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("dsurf-updater".into())
        .spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(60));
            let mut ready: Option<String> = None;
            loop {
                if crate::prefs::with(|p| p.auto_update) {
                    match check_update() {
                        Ok(Some(Update {
                            version,
                            setup: Some((url, sum)),
                            notes,
                            ..
                        })) if ready.as_deref() != Some(version.as_str()) => {
                            match download_update(&url, &sum) {
                                Ok(path) => {
                                    crate::log(&format!("dsurf: update {version} downloaded"));
                                    ready = Some(version.clone());
                                    crate::agent_host::post(crate::agent_host::Op::UpdateReady {
                                        version,
                                        notes,
                                        path: path.display().to_string(),
                                    });
                                }
                                Err(e) => crate::log(&format!("dsurf: update download: {e}")),
                            }
                        }
                        Ok(_) => {}
                        Err(e) => crate::log(&format!("dsurf: update check: {e}")),
                    }
                }
                std::thread::sleep(std::time::Duration::from_secs(6 * 3600));
            }
        });
}

/// `a` is a newer dotted version than `b`.
pub fn newer(a: &str, b: &str) -> bool {
    let parse = |s: &str| -> Vec<u64> {
        s.split(['.', '-', '+'])
            .take(3)
            .map(|x| x.parse().unwrap_or(0))
            .collect()
    };
    parse(a) > parse(b)
}

#[cfg(test)]
mod tests {
    /// Live: downloads the v0.0.2 installer and checks it against GitHub's
    /// digest. `cargo test -- --ignored update_download_live`
    #[test]
    #[ignore = "network"]
    fn update_download_live() {
        let v: serde_json::Value =
            ureq::get("https://api.github.com/repos/Dhanuzh/dsurf/releases/tags/v0.0.2")
                .header("User-Agent", "dsurf-test")
                .call()
                .expect("api")
                .body_mut()
                .read_json()
                .expect("json");
        let a = v["assets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"].as_str().unwrap().ends_with("-setup.exe"))
            .expect("setup asset");
        let url = a["browser_download_url"].as_str().unwrap();
        let sum = a["digest"]
            .as_str()
            .unwrap()
            .strip_prefix("sha256:")
            .unwrap();
        let f = super::download_update(url, sum).expect("verified download");
        assert!(std::fs::metadata(&f).unwrap().len() > 1_000_000);
        let bad = "0".repeat(64);
        assert!(
            super::download_update(url, &bad).is_err(),
            "a wrong checksum is refused"
        );
    }

    #[test]
    fn versions_compare() {
        assert!(super::newer("0.0.2", "0.0.1"));
        assert!(super::newer("1.0.0", "0.9.9"));
        assert!(!super::newer("0.0.1", "0.0.1"));
        assert!(!super::newer("0.0.1-beta", "0.0.2"));
    }
}
