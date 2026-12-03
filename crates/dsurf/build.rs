//! Linux: make libcef.so the first NEEDED library.
//!
//! Chromium wraps libc's `close` and finds the real one with
//! `dlsym(RTLD_NEXT, "close")`, i.e. in libraries loaded *after* libcef. If
//! libc comes first in the NEEDED list (which happens once crates such as
//! `ring` pull in `-lc` early), the lookup fails and CEF aborts at startup with
//! "close symbol missing".
//!
//! Windows: embed product name, version and icon in `dsurf.dll` (needed for
//! code signing and shown in file properties).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "dsurf")
            .set("FileDescription", "dsurf browser")
            .set("CompanyName", "dsurf")
            .set("LegalCopyright", "dsurf contributors, MPL-2.0")
            .set("OriginalFilename", "dsurf.dll")
            .set_icon("../dsurf-branding/assets/dsurf.ico");
        if let Err(e) = res.compile() {
            println!("cargo::warning=version resource not embedded: {e}");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        // Native libs of the crate being linked come before upstream ones
        // (std/libc's `-lc`). The search path comes from cef-dll-sys.
        println!("cargo::rustc-link-lib=dylib=cef");
    }
}
