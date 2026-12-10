//! Product identity for dsurf.
//!
//! # Stability
//!
//! Several of these values are **load-bearing and must never change after the
//! first public build**:
//!
//! - [`SAFE_STORAGE_NAME`] / [`SAFE_STORAGE_ACCOUNT`]: Chromium encrypts saved
//!   passwords and cookies with a key stored under this name in the OS keychain
//!   (DPAPI on Windows, libsecret/kwallet on Linux). Renaming it makes every
//!   existing profile's secrets undecryptable.
//! - [`APP_ID`] / [`PROFILE_DIR_NAME`]: changing them orphans user profiles,
//!   default-browser registrations and pinned taskbar entries.
//!
//! Display strings ([`PRODUCT_NAME`], [`PRODUCT_TAGLINE`]) may change freely.

/// Human-readable product name shown in UI.
pub const PRODUCT_NAME: &str = "dsurf";

/// Short tagline for installers and the about page.
pub const PRODUCT_TAGLINE: &str = "The agent browser with you in the loop";

/// Reverse-DNS application identifier (Windows AppUserModelID, Linux app id,
/// future macOS bundle id). **Load-bearing.**
pub const APP_ID: &str = "dev.dsurf.browser";

/// Directory name for user data: `%LOCALAPPDATA%\dsurf` on Windows,
/// `$XDG_CONFIG_HOME/dsurf` on Linux. **Load-bearing.**
pub const PROFILE_DIR_NAME: &str = "dsurf";

/// OS keychain item name used by Chromium's OSCrypt. **Load-bearing.**
pub const SAFE_STORAGE_NAME: &str = "dsurf Safe Storage";

/// OS keychain account name used by Chromium's OSCrypt. **Load-bearing.**
pub const SAFE_STORAGE_ACCOUNT: &str = "dsurf";

/// Name of the built-in content blocker shown in UI.
pub const SHIELDS_NAME: &str = "dsurf Shields";

/// Windows named-pipe base name for the local control channel (MCP bridge,
/// CLI). The full name is suffixed with the user SID at runtime.
pub const CONTROL_PIPE_BASE: &str = r"\\.\pipe\dsurf-control";

/// Internal scheme serving the browser UI (sidebar, palette, agent panel).
pub const UI_SCHEME: &str = "dsurf";

/// dsurf's app icon (window, taskbar), PNG at 32/64/256 px.
pub const ICON_PNG_32: &[u8] = include_bytes!("../assets/icon-32.png");
pub const ICON_PNG_64: &[u8] = include_bytes!("../assets/icon-64.png");
pub const ICON_PNG_256: &[u8] = include_bytes!("../assets/icon-256.png");

#[cfg(test)]
mod tests {
    use super::*;

    /// Guards against accidental edits. If this test fails, you are about to
    /// break every existing user's saved passwords and profiles.
    #[test]
    fn load_bearing_ids_are_frozen() {
        assert_eq!(APP_ID, "dev.dsurf.browser");
        assert_eq!(PROFILE_DIR_NAME, "dsurf");
        assert_eq!(SAFE_STORAGE_NAME, "dsurf Safe Storage");
        assert_eq!(SAFE_STORAGE_ACCOUNT, "dsurf");
    }
}
