//! `cargo xtask bundle [--release] [-o DIR]`
//! `cargo xtask package [-o DIR]` (release bundle + archive; Linux: tar.gz
//! with launcher and .desktop file)
//! `cargo xtask deb [-o DIR]` (Linux: Debian package)
//!
//! Builds dsurf and copies the CEF runtime next to it. On Windows the bundle's
//! `dsurf.exe` is CEF's `bootstrap.exe` (renamed), which loads `dsurf.dll`
//! inside Chromium's sandbox.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(task) = args.next() else {
        eprintln!("usage: cargo xtask bundle [--release] [-o DIR] | package [-o DIR]");
        return ExitCode::from(2);
    };
    if task != "bundle" && task != "package" && task != "deb" {
        eprintln!("unknown task {task:?}");
        return ExitCode::from(2);
    }
    let mut release = task == "package" || task == "deb";
    let mut out: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--release" => release = true,
            "-o" | "--output" => out = args.next().map(PathBuf::from),
            other => {
                eprintln!("unknown argument {other:?}");
                return ExitCode::from(2);
            }
        }
    }
    let out = out.unwrap_or_else(|| {
        PathBuf::from("target").join(if release { "bundle-release" } else { "bundle" })
    });
    if let Err(e) = std::fs::create_dir_all(&out) {
        eprintln!("cannot create {}: {e}", out.display());
        return ExitCode::FAILURE;
    }
    let result = bundle(&out, release).and_then(|p| add_mcp_bridge(&out, release).map(|()| p));
    let result = match task.as_str() {
        "package" => result.and_then(|_| package(&out)),
        "deb" => result.and_then(|_| deb(&out)),
        _ => result,
    };
    match result {
        Ok(path) => {
            println!("bundle ready: {}", path.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("bundle failed: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Archive a release bundle next to it.
fn package(out: &std::path::Path) -> Result<PathBuf, String> {
    let version = env!("CARGO_PKG_VERSION");
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let name = format!("dsurf-{version}-{os}-{arch}");
    // Absolute: tar runs inside `parent`, so a relative archive path would
    // point one level too deep.
    let out = &std::path::absolute(out).map_err(|e| e.to_string())?;
    let parent = out.parent().unwrap_or(std::path::Path::new("."));
    #[cfg(target_os = "linux")]
    {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/linux");
        for (from, to) in [
            ("dsurf.sh", "dsurf-launch"),
            ("dev.dsurf.browser.desktop", "dev.dsurf.browser.desktop"),
        ] {
            std::fs::copy(root.join(from), out.join(to))
                .map_err(|e| format!("copy {from}: {e}"))?;
        }
    }
    // Build leftovers users do not need (debug symbols, link library, CMake).
    for junk in ["dsurf.pdb", "libcef.lib", "CMakeLists.txt", "archive.json"] {
        let _ = std::fs::remove_file(out.join(junk));
    }
    let archive = parent.join(if cfg!(windows) {
        format!("{name}.zip")
    } else {
        format!("{name}.tar.gz")
    });
    let dir = out
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("bad output dir")?;
    let status = if cfg!(windows) {
        std::process::Command::new("tar")
            .current_dir(parent)
            .args(["-a", "-c", "-f"])
            .arg(&archive)
            .arg(dir)
            .status()
    } else {
        std::process::Command::new("tar")
            .current_dir(parent)
            .args(["-czf"])
            .arg(&archive)
            .arg(dir)
            .status()
    }
    .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("tar failed".into());
    }
    Ok(archive)
}

/// Debian package built with `ar` + `tar` (no dpkg needed): the bundle in
/// /opt/dsurf, a `dsurf` launcher in /usr/bin, a desktop entry, and the
/// shared libraries CEF needs as dependencies.
#[cfg(target_os = "linux")]
fn deb(out: &std::path::Path) -> Result<PathBuf, String> {
    use std::process::Command;
    let version = env!("CARGO_PKG_VERSION");
    let parent = out
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    let work = parent.join("deb-build");
    let _ = std::fs::remove_dir_all(&work);
    let data = work.join("data");
    let control = work.join("control");
    let opt = data.join("opt/dsurf");
    for d in [
        &opt,
        &data.join("usr/bin"),
        &data.join("usr/share/applications"),
        &control,
    ] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let run = |cmd: &mut Command| -> Result<(), String> {
        let st = cmd.status().map_err(|e| e.to_string())?;
        if st.success() {
            Ok(())
        } else {
            Err(format!("{cmd:?} failed"))
        }
    };
    run(Command::new("cp")
        .arg("-a")
        .arg(format!("{}/.", out.display()))
        .arg(&opt))?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../packaging/linux");
    std::fs::copy(root.join("dsurf.sh"), opt.join("dsurf-launch")).map_err(|e| e.to_string())?;
    std::fs::copy(
        root.join("dev.dsurf.browser.desktop"),
        data.join("usr/share/applications/dev.dsurf.browser.desktop"),
    )
    .map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink("/opt/dsurf/dsurf-launch", data.join("usr/bin/dsurf"))
        .map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink("/opt/dsurf/dsurf-mcp", data.join("usr/bin/dsurf-mcp"))
        .map_err(|e| e.to_string())?;
    let size_kb = String::from_utf8_lossy(
        &Command::new("du")
            .args(["-sk"])
            .arg(&data)
            .output()
            .map_err(|e| e.to_string())?
            .stdout,
    )
    .split_whitespace()
    .next()
    .unwrap_or("0")
    .to_owned();
    std::fs::write(
        control.join("control"),
        format!(
            "Package: dsurf\nVersion: {version}\nArchitecture: amd64\nMaintainer: dsurf developers\n\
             Installed-Size: {size_kb}\nSection: web\nPriority: optional\n\
             Depends: libnss3, libatk1.0-0, libatk-bridge2.0-0, libcups2, libdrm2, libxkbcommon0, libxcomposite1, \
             libxdamage1, libxrandr2, libgbm1, libpango-1.0-0, libcairo2, libasound2 | libasound2t64, libgtk-3-0 | libgtk-3-0t64\n\
             Description: Low-RAM Chromium browser with a Zen-style UI and a built-in agent\n \
             dsurf embeds Chromium (CEF) with built-in ad blocking, a RAM governor,\n \
             a vertical-tab sidebar and an AI agent that asks before risky actions.\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    // chrome-sandbox must be setuid root for the Linux sandbox.
    std::fs::write(control.join("postinst"), "#!/bin/sh\nset -e\nchown root:root /opt/dsurf/chrome-sandbox\nchmod 4755 /opt/dsurf/chrome-sandbox\n")
        .map_err(|e| e.to_string())?;
    run(Command::new("chmod")
        .arg("0755")
        .arg(control.join("postinst")))?;
    std::fs::write(work.join("debian-binary"), "2.0\n").map_err(|e| e.to_string())?;
    run(Command::new("tar").current_dir(&control).args([
        "--owner=0",
        "--group=0",
        "-czf",
        "../control.tar.gz",
        ".",
    ]))?;
    run(Command::new("tar").current_dir(&data).args([
        "--owner=0",
        "--group=0",
        "-czf",
        "../data.tar.gz",
        ".",
    ]))?;
    let deb = parent.join(format!("dsurf_{version}_amd64.deb"));
    let _ = std::fs::remove_file(&deb);
    run(Command::new("ar")
        .current_dir(&work)
        .arg("rc")
        .arg(&deb)
        .args(["debian-binary", "control.tar.gz", "data.tar.gz"]))?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(deb)
}

#[cfg(not(target_os = "linux"))]
fn deb(_out: &std::path::Path) -> Result<PathBuf, String> {
    Err("deb packages are built on Linux".into())
}

/// Build `dsurf-mcp` (the MCP stdio bridge) and put it in the bundle.
fn add_mcp_bridge(out: &std::path::Path, release: bool) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = std::process::Command::new(cargo);
    cmd.args(["build", "-p", "dsurf-mcp", "--bin", "dsurf-mcp"]);
    if release {
        cmd.arg("--release");
    }
    if !cmd.status().map_err(|e| e.to_string())?.success() {
        return Err("building dsurf-mcp failed".into());
    }
    let exe = format!("dsurf-mcp{}", std::env::consts::EXE_SUFFIX);
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
        .join(if release { "release" } else { "debug" });
    std::fs::copy(target.join(&exe), out.join(&exe))
        .map(drop)
        .map_err(|e| format!("copy {exe}: {e}"))
}

#[cfg(target_os = "windows")]
fn bundle(out: &std::path::Path, release: bool) -> Result<PathBuf, String> {
    let exe =
        cef::build_util::win::build_bundle(out, "dsurf", release).map_err(|e| e.to_string())?;
    brand_exe(&exe)?;
    Ok(exe)
}

/// `dsurf.exe` is CEF's prebuilt `bootstrap.exe`: give it dsurf's icon,
/// product name and version (shown by Windows, required for code signing).
/// Uses rcedit (`RCEDIT` env var, or `rcedit-x64.exe`/`rcedit.exe` on PATH);
/// skipped with a warning when it is not installed.
#[cfg(target_os = "windows")]
fn brand_exe(exe: &std::path::Path) -> Result<(), String> {
    let tool = std::env::var_os("RCEDIT").map(PathBuf::from).or_else(|| {
        ["rcedit-x64.exe", "rcedit.exe"].iter().find_map(|name| {
            std::env::var_os("PATH").and_then(|p| {
                std::env::split_paths(&p)
                    .map(|d| d.join(name))
                    .find(|f| f.is_file())
            })
        })
    });
    let Some(tool) = tool else {
        eprintln!("warning: rcedit not found; dsurf.exe keeps CEF's icon and version info");
        return Ok(());
    };
    let version = env!("CARGO_PKG_VERSION");
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/dsurf-branding/assets/dsurf.ico");
    let status = std::process::Command::new(tool)
        .arg(exe)
        .arg("--set-icon")
        .arg(icon)
        .args([
            "--set-file-version",
            version,
            "--set-product-version",
            version,
        ])
        .args(["--set-version-string", "ProductName", "dsurf"])
        .args(["--set-version-string", "FileDescription", "dsurf browser"])
        .args(["--set-version-string", "CompanyName", "dsurf"])
        .args(["--set-version-string", "OriginalFilename", "dsurf.exe"])
        .args(["--set-version-string", "InternalName", "dsurf"])
        .args([
            "--set-version-string",
            "LegalCopyright",
            "dsurf contributors, MPL-2.0",
        ])
        .status()
        .map_err(|e| format!("rcedit: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("rcedit failed".into())
    }
}

#[cfg(target_os = "linux")]
fn bundle(out: &std::path::Path, release: bool) -> Result<PathBuf, String> {
    // cef's build_bundle runs `cargo build --bin dsurf` without `-p`, which
    // misses crates outside default-members; build explicitly, then copy.
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut cmd = std::process::Command::new(cargo);
    cmd.args(["build", "-p", "dsurf", "--bin", "dsurf"]);
    if release {
        cmd.arg("--release");
    }
    let status = cmd.status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err("cargo build failed".into());
    }
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target"))
        .join(if release { "release" } else { "debug" });
    cef::build_util::linux::bundle(out, &target, "dsurf").map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn bundle(_out: &std::path::Path, _release: bool) -> Result<PathBuf, String> {
    Err("macOS bundling is not supported yet".into())
}
