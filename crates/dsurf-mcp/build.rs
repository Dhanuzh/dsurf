//! Windows: product name, version and icon in `dsurf-mcp.exe` (needed for
//! code signing and shown in file properties).
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "dsurf")
            .set("FileDescription", "dsurf MCP bridge")
            .set("CompanyName", "dsurf")
            .set("LegalCopyright", "dsurf contributors, MPL-2.0")
            .set("OriginalFilename", "dsurf-mcp.exe")
            .set_icon("../dsurf-branding/assets/dsurf.ico");
        if let Err(e) = res.compile() {
            println!("cargo::warning=version resource not embedded: {e}");
        }
    }
}
