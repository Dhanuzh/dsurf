//! Default filter lists. Downloaded at runtime, never bundled: several lists
//! are GPL-3.0 or CC BY-SA, so shipping them inside an MPL-2.0 binary would
//! need extra licence handling (PLAN.md §3b).

/// One subscribable filter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListSource {
    /// Stable id, also the cache file name.
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// Enabled in Standard mode by default.
    pub default_on: bool,
}

/// Lists dsurf knows about.
pub const LISTS: &[ListSource] = &[
    ListSource {
        id: "easylist",
        name: "EasyList",
        url: "https://easylist.to/easylist/easylist.txt",
        default_on: true,
    },
    ListSource {
        id: "easyprivacy",
        name: "EasyPrivacy",
        url: "https://easylist.to/easylist/easyprivacy.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-filters",
        name: "uBlock filters",
        url: "https://ublockorigin.github.io/uAssets/filters/filters.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-privacy",
        name: "uBlock filters – Privacy",
        url: "https://ublockorigin.github.io/uAssets/filters/privacy.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-badware",
        name: "uBlock filters – Badware risks",
        url: "https://ublockorigin.github.io/uAssets/filters/badware.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-unbreak",
        name: "uBlock filters – Unbreak",
        url: "https://ublockorigin.github.io/uAssets/filters/unbreak.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-quick-fixes",
        name: "uBlock filters – Quick fixes",
        url: "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt",
        default_on: true,
    },
    ListSource {
        id: "peter-lowe",
        name: "Peter Lowe's Ad and tracking server list",
        url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
        default_on: true,
    },
    ListSource {
        id: "easylist-cookie",
        name: "EasyList Cookie",
        url: "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt",
        default_on: true,
    },
    ListSource {
        id: "ubo-cookies",
        name: "uBlock filters – Cookie notices",
        url: "https://ublockorigin.github.io/uAssets/filters/annoyances-cookies.txt",
        default_on: true,
    },
    ListSource {
        id: "brave-specific",
        name: "Brave specific",
        url: "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt",
        default_on: true,
    },
    ListSource {
        id: "brave-cookie",
        name: "Brave cookie notices",
        url: "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-cookie-specific.txt",
        default_on: true,
    },
    ListSource {
        id: "indianlist",
        name: "IndianList (regional)",
        url: "https://easylist-downloads.adblockplus.org/indianlist.txt",
        default_on: false,
    },
];

/// Lists enabled by default.
/// Scriptlet and redirect resources used by `+js(...)` rules: Brave's
/// MPL-2.0 pack (cookie-banner rejecters, YouTube fixes, de-AMP).
pub const RESOURCES: ListSource = ListSource {
    id: "brave-resources",
    name: "Brave scriptlet resources",
    url: "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json",
    default_on: true,
};

pub fn default_lists() -> impl Iterator<Item = &'static ListSource> {
    LISTS.iter().filter(|l| l.default_on)
}
