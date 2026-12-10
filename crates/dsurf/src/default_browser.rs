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

/// Register dsurf and open the OS page to make it the default.
#[cfg(windows)]
pub fn make_default() -> Result<String, String> {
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
            r"HKCU\Software\RegisteredApplications".to_owned(),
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
        (
            r"HKCU\Software\Classes\dsurfURL\shell\open\command".to_owned(),
            "",
            open,
        ),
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
        let out = no_window(std::process::Command::new("reg").args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ]))
        .output();
        out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("dsurfURL"))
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
    }))
}

/// Where installers may come from.
const UPDATE_PREFIX: &str = "https://github.com/Dhanuzh/dsurf/releases/download/";

/// Download the installer, check it against the published SHA-256 and
/// start it silently. The caller quits dsurf right after; the installer
/// replaces the files and starts dsurf again.
pub fn install_update(url: &str, sha256: &str) -> Result<(), String> {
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
    let dir = std::env::temp_dir().join("dsurf-update");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("dsurf-setup.exe");
    std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    std::process::Command::new(&file)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"])
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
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
    #[test]
    fn versions_compare() {
        assert!(super::newer("0.0.2", "0.0.1"));
        assert!(super::newer("1.0.0", "0.9.9"));
        assert!(!super::newer("0.0.1", "0.0.1"));
        assert!(!super::newer("0.0.1-beta", "0.0.2"));
    }
}
