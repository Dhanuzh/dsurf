//! Linux/macOS entry. On Windows, dsurf ships as CEF's `bootstrap.exe`
//! (renamed `dsurf.exe`) + `dsurf.dll`; build it with `cargo xtask bundle`.

#[cfg(not(target_os = "windows"))]
fn main() {
    dsurf::init_cef_api();
    let args = cef::args::Args::new();
    let Some(cmd_line) = args.as_cmd_line() else {
        eprintln!("dsurf: failed to parse command line");
        std::process::exit(1);
    };
    std::process::exit(dsurf::run(
        args.as_main_args(),
        &cmd_line,
        std::ptr::null_mut(),
    ));
}

#[cfg(target_os = "windows")]
fn main() {
    eprintln!("dsurf on Windows runs through the sandboxed bootstrap: use `cargo xtask bundle`.");
    std::process::exit(2);
}
