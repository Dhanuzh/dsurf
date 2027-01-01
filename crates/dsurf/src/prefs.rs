//! User settings (Zen-style preference panes), saved as `<profile root>/prefs.json`.
//!
//! One file, read once at startup and rewritten on every change. The
//! settings page edits it through [`Prefs::patch`] (a JSON object of
//! top-level keys), so unknown or mistyped values are rejected by serde
//! instead of being stored.
//!
//! Also here: per-site **Boosts** (colour / filters / font / case / custom
//! CSS for web pages), dsurf UI **mods** (CSS for dsurf's own pages) and
//! the keyboard-shortcut table.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Process-wide settings (read from the IO thread by the page hook).
static PREFS: OnceLock<RwLock<Prefs>> = OnceLock::new();
static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Load `path` (or defaults) as the process-wide settings.
pub fn init(path: PathBuf) {
    let p = Prefs::load(&path);
    let _ = PATH.set(path);
    let _ = PREFS.set(RwLock::new(p));
}

/// Current settings (defaults before [`init`]).
pub fn get() -> Prefs {
    PREFS
        .get()
        .map(|l| l.read().expect("prefs lock").clone())
        .unwrap_or_default()
}

/// Read the settings without cloning them.
pub fn with<R>(f: impl FnOnce(&Prefs) -> R) -> R {
    match PREFS.get() {
        Some(l) => f(&l.read().expect("prefs lock")),
        None => f(&Prefs::default()),
    }
}

/// The settings file could not be read at this start (told once).
pub static UNREADABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Change the settings and save them.
pub fn update<R>(f: impl FnOnce(&mut Prefs) -> R) -> R {
    let lock = PREFS.get_or_init(|| RwLock::new(Prefs::default()));
    let (r, snapshot) = {
        let mut p = lock.write().expect("prefs lock");
        let r = f(&mut p);
        (r, p.clone())
    };
    if let Some(path) = PATH.get()
        && let Err(e) = crate::bgwrite::write_soon(path, &snapshot.bytes())
    {
        crate::bgwrite::failed(path, &e);
    }
    r
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    // ---- Look and feel
    /// "system" | "light" | "dark".
    pub theme_mode: String,
    /// Dark theme style: "default" | "night" (pure black) | "colorful".
    pub dark_style: String,
    /// Everything that uses AI is off: no buttons, no commands, no tools.
    #[serde(default)]
    pub ai_off: bool,
    /// Your own Tab searches (word, Tab, search that site).
    #[serde(default)]
    pub site_searches: Vec<SiteSearch>,
    /// Your own JavaScript, by site. Never synced: whoever could write
    /// the sync file would act as you on that site.
    #[serde(default)]
    pub site_scripts: BTreeMap<String, String>,
    /// Links from other programs: "tab" | "little" (a little window).
    pub outside_links: String,
    /// What dsurf shows at the bottom: "simple" | "work" | "dev".
    pub level: String,
    /// Page questions go to a model on this computer when one runs.
    pub local_first: bool,
    /// Set once the black glass look became the default (0.0.12): older
    /// settings that still had the old defaults move to it once.
    #[serde(default)]
    pub black_look: bool,
    /// The agent panel was opened at least once: dsurf then loads it ahead
    /// of time in each window so it opens at once (it costs some memory).
    #[serde(default)]
    pub agent_used: bool,
    /// Tasks & Notes was opened once (its panel is then made ahead of time).
    #[serde(default)]
    pub hub_used: bool,
    /// Reader view: text size (px), line width (px) and "serif" | "sans".
    pub reader_size: u32,
    pub reader_width: u32,
    pub reader_font: String,
    /// Read aloud speed in percent (80, 100, 125, 150, 200).
    pub reader_rate: u32,
    /// Now and then say how many tabs were unused for a week.
    pub stale_tip: bool,
    /// When it last did (Unix seconds).
    pub stale_tip_at: u64,
    /// A link to another site in a pinned tab opens in a new tab.
    pub pinned_links_out: bool,
    /// Highlight colour: "" follows the space colour, else "#rrggbb".
    pub accent: String,
    /// UI font size in px.
    pub ui_font_size: u32,
    /// Sidebar width in DIP.
    pub sidebar_width: u32,
    /// Width of the agent panel on the right.
    pub agent_width: u32,
    /// "list" (after the tabs) | "top" | "hidden".
    pub new_tab_button: String,
    /// Address pill shows only the domain (else the full URL).
    pub domain_only: bool,
    /// Compact mode: briefly show the sidebar when switching tabs.
    pub compact_flash: bool,
    // ---- Tabs
    /// Closing a tab selects the most recently used one.
    pub recent_on_close: bool,
    /// Back with no history closes a link-opened tab and returns to its opener.
    pub close_on_back: bool,
    /// Closing a pinned tab: "reset_unload_switch" | "unload_switch" |
    /// "reset_switch" | "switch" | "reset" | "close".
    pub pinned_close: String,
    /// On startup, pinned tabs go back to their pinned URL.
    pub restore_pinned_on_start: bool,
    /// Ctrl+Tab cycles by most recent use (else sidebar order).
    pub ctrl_tab_mru: bool,
    /// Tab sleep: background tabs are paused, then unloaded, after
    /// `sleep_after_minutes`. Off by default (Firefox/Safari style: tabs
    /// keep running, and restored tabs load in the background).
    pub tab_sleep: bool,
    /// Put hidden tabs to sleep after this many minutes (0 = never).
    pub sleep_after_minutes: u32,
    /// Set once the 0.1.3 move from 10 to 30 minutes has been applied.
    pub sleep_30_migrated: bool,
    /// Background tab memory: "save" | "balanced" | "ready" (how many
    /// recent tabs stay ready and how long paused tabs stay loaded).
    pub memory_mode: String,
    /// Sites (hosts) whose tabs are never paused or unloaded.
    pub awake_sites: Vec<String>,
    /// Sites shown dark by dsurf (their own design has no dark mode).
    pub dark_sites: Vec<String>,
    /// Zoom remembered per site (Chromium zoom level; 0 = 100%).
    pub site_zoom: BTreeMap<String, f64>,
    /// Delete cookies (sign-ins) when dsurf closes, except `keep_cookies`.
    pub clear_cookies_on_exit: bool,
    /// Sites whose cookies stay when `clear_cookies_on_exit` is on.
    pub keep_cookies: Vec<String>,
    /// Try `http` addresses over `https` first, and ask before opening a
    /// site that has no secure connection.
    pub https_first: bool,
    /// Sites opened without encryption after asking.
    pub http_sites: Vec<String>,
    /// Warn about dangerous sites and lookalike addresses.
    pub warn_sites: bool,
    /// Language of dsurf's own screens ("" = English).
    pub language: String,
    /// The user's own name, address, email… for "Fill in my details".
    pub details: BTreeMap<String, String>,
    /// Joining a meeting opens a note for it.
    pub meeting_notes: bool,
    /// Task and focus alerts wait until a call is over.
    pub call_quiet: bool,
    /// Offer the day's summary at this hour (0 = no).
    pub day_summary_hour: u32,
    /// Downloads go into folders: "" (no), "type" or "site".
    pub download_sort: String,
    // ---- Glance
    pub glance: bool,
    /// "alt" | "ctrl" | "shift" | "meta".
    pub glance_trigger: String,
    // ---- Search
    pub search_engine: String,
    /// Template with `{q}` for `search_engine == "custom"`.
    pub custom_search: String,
    pub search_suggestions: bool,
    // ---- Calendar
    /// Minutes before a meeting with a link to say so (0 = never).
    pub meeting_notice: u32,
    // ---- Startup
    /// "restore" | "home" | "blank".
    pub startup: String,
    pub home_url: String,
    // ---- Privacy
    /// Shields mode for sites without their own setting.
    pub shields_default: String,
    pub clear_history_on_exit: bool,
    // ---- Downloads
    /// Empty = the user's Downloads folder.
    pub download_dir: String,
    pub download_animation: bool,
    /// Where agents and MCP clients (dcode-ai) browse: "agent" = a separate
    /// profile with its own logins (safest), "default" = your default
    /// profile, or a profile id. They always work in their own window.
    pub agent_profile: String,
    /// Sync folder (cloud drive or git checkout); empty = off.
    pub sync_dir: String,
    /// Folder of the weekly encrypted backup (empty = off).
    pub backup_dir: String,
    /// When the last one was written (Unix seconds).
    pub backup_at: u64,
    /// Why the last try failed ("" = it did not).
    pub backup_error: String,
    /// Offer to save a login when a sign-in form is sent.
    pub passwords_offer: bool,
    /// Naps: only the five most recent background tabs keep running.
    pub naps: bool,
    /// Animations in dsurf's own screens: "system" follows Windows'
    /// animation setting, "on" always, "off" never.
    pub motion: String,
    /// Version the user last ran (for "What's new" after an update).
    pub seen_version: String,
    /// Sites the user said "Never" for.
    pub passwords_never: Vec<String>,
    /// Per-site rules for agents: "allow" | "ask" | "block".
    pub agent_sites: Vec<AgentSite>,
    /// Ctrl+Shift+Space anywhere on the desktop opens dsurf's command bar
    /// (Windows; applies after a restart).
    pub global_launcher: bool,
    /// New tab opens the Start page (clock, search, top sites, tasks).
    pub start_page: bool,
    /// Sites a focus round blocks.
    pub focus_sites: Vec<String>,
    /// Picture-in-picture for a playing video when you leave its tab.
    pub auto_pip: bool,
    /// Close regular (unpinned) tabs not looked at for this many hours
    /// (0 = never); they stay in Recently closed.
    pub archive_after_hours: u32,
    /// Bookmarks bar above the page (shown when there are bookmarks).
    pub bookmarks_bar: bool,
    /// Windows 11 glass: the desktop shows through the sidebar, blurred.
    pub glass: bool,
    /// How see-through the glass is: 0 = a hint, 100 = clear.
    pub glass_strength: u32,
    /// Mouse gestures: hold the right button and draw (← back, → forward…).
    pub gestures: bool,
    /// Icons-only sidebar: a narrow strip of favicons and buttons.
    pub sidebar_narrow: bool,
    /// Check for, download and install updates in the background.
    pub auto_update: bool,
    // ---- Shortcuts: command → combo ("Ctrl+Shift+K"; "" = disabled).
    pub shortcuts: BTreeMap<String, String>,
    // ---- Mods (CSS for dsurf's own UI)
    pub mods: Vec<Mod>,
    // ---- Boosts: site host → boost
    pub boosts: BTreeMap<String, Boost>,
    // ---- Profiles (cookie jars a space can use)
    pub profiles: Vec<ProfileInfo>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme_mode: "dark".into(),
            dark_style: "night".into(),
            black_look: true,
            agent_used: false,
            ai_off: false,
            site_searches: Vec::new(),
            site_scripts: BTreeMap::new(),
            outside_links: "tab".into(),
            level: "work".into(),
            local_first: false,
            hub_used: false,
            reader_size: 19,
            reader_width: 680,
            reader_font: "serif".into(),
            reader_rate: 100,
            stale_tip: true,
            stale_tip_at: 0,
            pinned_links_out: true,
            accent: String::new(),
            ui_font_size: 13,
            sidebar_width: 264,
            agent_width: 380,
            new_tab_button: "list".into(),
            domain_only: true,
            compact_flash: true,
            recent_on_close: true,
            close_on_back: true,
            pinned_close: "reset_unload_switch".into(),
            restore_pinned_on_start: false,
            ctrl_tab_mru: false,
            tab_sleep: false,
            sleep_after_minutes: 30,
            memory_mode: "balanced".into(),
            awake_sites: Vec::new(),
            dark_sites: Vec::new(),
            site_zoom: BTreeMap::new(),
            clear_cookies_on_exit: false,
            keep_cookies: Vec::new(),
            https_first: true,
            http_sites: Vec::new(),
            warn_sites: true,
            language: String::new(),
            details: BTreeMap::new(),
            meeting_notes: true,
            call_quiet: true,
            day_summary_hour: 0,
            download_sort: String::new(),
            sleep_30_migrated: true,
            glance: true,
            glance_trigger: "alt".into(),
            search_engine: "duckduckgo".into(),
            custom_search: String::new(),
            search_suggestions: true,
            meeting_notice: 5,
            startup: "restore".into(),
            home_url: "https://duckduckgo.com/".into(),
            shields_default: "standard".into(),
            clear_history_on_exit: false,
            download_dir: String::new(),
            download_animation: true,
            bookmarks_bar: true,
            glass: true,
            glass_strength: 50,
            gestures: true,
            sidebar_narrow: false,
            auto_pip: true,
            auto_update: true,
            start_page: true,
            global_launcher: true,
            agent_profile: "agent".into(),
            agent_sites: Vec::new(),
            passwords_offer: true,
            naps: false,
            motion: "system".into(),
            seen_version: String::new(),
            sync_dir: String::new(),
            backup_dir: String::new(),
            backup_at: 0,
            backup_error: String::new(),
            passwords_never: Vec::new(),
            focus_sites: [
                "youtube.com",
                "x.com",
                "twitter.com",
                "reddit.com",
                "instagram.com",
                "facebook.com",
                "tiktok.com",
                "netflix.com",
            ]
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
            archive_after_hours: 0,
            shortcuts: BTreeMap::new(),
            mods: builtin_mods(),
            boosts: BTreeMap::new(),
            profiles: Vec::new(),
        }
    }
}

impl Prefs {
    /// Load; a missing or corrupt file gives defaults (corrupt files are
    /// kept as `prefs.json.bad`). Built-in mods added in newer versions are
    /// merged in (disabled).
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = std::fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(mut p) => {
                for m in builtin_mods() {
                    // Built-ins follow dsurf's UI: refresh their CSS, keep
                    // the user's on/off choice.
                    if let Some(x) = p.mods.iter_mut().find(|x| x.id == m.id && x.builtin) {
                        x.css = m.css;
                        x.name = m.name;
                        x.description = m.description;
                    } else if !p.mods.iter().any(|x| x.id == m.id) {
                        p.mods.push(m);
                    }
                }
                // 0.1.3: tabs slept after 10 minutes by default, which was
                // too soon; the old default becomes 30 (other choices stay).
                if !p.sleep_30_migrated {
                    if p.sleep_after_minutes == 10 {
                        p.sleep_after_minutes = 30;
                    }
                    p.sleep_30_migrated = true;
                }
                p.normalize();
                p
            }
            Err(e) => {
                crate::log(&format!(
                    "dsurf: settings file unreadable ({e}); using defaults"
                ));
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                UNREADABLE.store(true, std::sync::atomic::Ordering::Relaxed);
                Self::default()
            }
        }
    }

    fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("prefs serialize")
    }

    /// Clamp values into their allowed ranges / sets.
    pub(crate) fn normalize(&mut self) {
        let pick = |v: &mut String, ok: &[&str], dflt: &str| {
            if !ok.contains(&v.as_str()) {
                *v = dflt.to_owned();
            }
        };
        pick(&mut self.theme_mode, &["system", "light", "dark"], "dark");
        pick(&mut self.outside_links, &["tab", "little"], "tab");
        pick(&mut self.level, &["simple", "work", "dev"], "work");
        pick(&mut self.motion, &["system", "on", "off"], "system");
        pick(
            &mut self.dark_style,
            &["default", "night", "colorful"],
            "night",
        );
        // Black see-through glass is the default look: settings saved
        // before it, still on the old defaults, take it once.
        if !self.black_look {
            if self.theme_mode == "system" {
                self.theme_mode = "dark".into();
            }
            if self.dark_style == "default" {
                self.dark_style = "night".into();
            }
            self.black_look = true;
        }
        pick(&mut self.new_tab_button, &["list", "top", "hidden"], "list");
        pick(
            &mut self.pinned_close,
            &[
                "reset_unload_switch",
                "unload_switch",
                "reset_switch",
                "switch",
                "reset",
                "close",
            ],
            "reset_unload_switch",
        );
        pick(
            &mut self.glance_trigger,
            &["alt", "ctrl", "shift", "meta"],
            "alt",
        );
        pick(&mut self.startup, &["restore", "home", "blank"], "restore");
        pick(
            &mut self.shields_default,
            &["off", "standard", "aggressive"],
            "standard",
        );
        if !SEARCH_ENGINES.iter().any(|e| e.0 == self.search_engine)
            && self.search_engine != "custom"
        {
            self.search_engine = "duckduckgo".into();
        }
        if self.search_engine == "custom" && !self.custom_search.contains("{q}") {
            self.search_engine = "duckduckgo".into();
        }
        SiteSearch::tidy(&mut self.site_searches);
        self.ui_font_size = self.ui_font_size.clamp(11, 20);
        if !matches!(
            self.language.as_str(),
            "" | "ta" | "hi" | "es" | "fr" | "de"
        ) {
            self.language.clear();
        }
        self.day_summary_hour = self.day_summary_hour.min(23);
        if !matches!(self.download_sort.as_str(), "" | "type" | "site") {
            self.download_sort.clear();
        }
        if !matches!(self.meeting_notice, 0 | 1 | 5 | 10) {
            self.meeting_notice = 5;
        }
        self.glass_strength = self.glass_strength.min(100);
        self.sidebar_width = self.sidebar_width.clamp(200, 420);
        if !matches!(self.agent_profile.as_str(), "agent" | "default" | "window")
            && !self.profiles.iter().any(|p| p.id == self.agent_profile)
        {
            self.agent_profile = "agent".into();
        }
        self.agent_width = self.agent_width.clamp(300, 900);
        // "" = neutral graphite (default), "space" = follow each space's
        // colour, else a #rrggbb accent.
        if !(self.accent.is_empty()
            || self.accent == "space"
            || (self.accent.len() == 7
                && self.accent.starts_with('#')
                && self.accent[1..].chars().all(|c| c.is_ascii_hexdigit())))
        {
            self.accent.clear();
        }
        for s in &mut self.agent_sites {
            let raw = s.host.trim().to_owned();
            let host = dsurf_tabs::omnibox::host_of(&raw).map_or_else(
                || raw.split('/').next().unwrap_or("").to_owned(),
                str::to_owned,
            );
            s.host = host.trim_start_matches("www.").to_ascii_lowercase();
        }
        self.agent_sites
            .retain(|s| !s.host.is_empty() && matches!(s.rule.as_str(), "allow" | "ask" | "block"));
        self.agent_sites.truncate(200);
        self.sleep_after_minutes = self.sleep_after_minutes.min(24 * 60);
        if self.sleep_after_minutes == 0 {
            // "Never" is the tab_sleep switch now.
            self.sleep_after_minutes = 30;
        }
        if !matches!(self.memory_mode.as_str(), "save" | "balanced" | "ready") {
            self.memory_mode = "balanced".into();
        }
        let mut seen = std::collections::HashSet::new();
        self.awake_sites = self
            .awake_sites
            .iter()
            .map(|s| site_host(s))
            .filter(|h| !h.is_empty() && seen.insert(h.clone()))
            .take(200)
            .collect();
        for list in [&mut self.dark_sites, &mut self.keep_cookies] {
            let mut seen = std::collections::HashSet::new();
            *list = list
                .iter()
                .map(|s| site_host(s))
                .filter(|h| !h.is_empty() && seen.insert(h.clone()))
                .take(500)
                .collect();
        }
        self.site_zoom
            .retain(|h, z| !h.is_empty() && z.is_finite() && *z != 0.0);
        for z in self.site_zoom.values_mut() {
            *z = z.clamp(-4.0, 5.0);
        }
        while self.site_zoom.len() > 500 {
            let first = self.site_zoom.keys().next().cloned().unwrap_or_default();
            self.site_zoom.remove(&first);
        }
        if !(self.home_url.starts_with("https://") || self.home_url.starts_with("http://")) {
            self.home_url = "https://duckduckgo.com/".into();
        }
        self.mods.retain(|m| !m.id.is_empty());
        self.profiles.retain(|p| valid_profile_id(&p.id));
    }

    /// Apply `{key: value, …}` from the settings page. Only plain settings
    /// keys are accepted here (mods, boosts, profiles and shortcuts have
    /// their own commands). Returns the keys changed.
    pub fn patch(&mut self, patch: &Value) -> Result<Vec<String>, String> {
        let Value::Object(map) = patch else {
            return Err("settings patch must be an object".into());
        };
        let mut whole = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let mut changed = Vec::new();
        for (k, v) in map {
            if matches!(
                k.as_str(),
                "mods" | "boosts" | "profiles" | "shortcuts" | "site_scripts"
            ) {
                return Err(format!("{k} is not set here"));
            }
            let slot = whole
                .get_mut(k)
                .ok_or_else(|| format!("unknown setting {k:?}"))?;
            if std::mem::discriminant(slot) != std::mem::discriminant(v) {
                return Err(format!("wrong type for {k:?}"));
            }
            if slot != v {
                *slot = v.clone();
                changed.push(k.clone());
            }
        }
        let mut next: Self = serde_json::from_value(whole).map_err(|e| e.to_string())?;
        next.normalize();
        *self = next;
        Ok(changed)
    }

    /// Search URL template (`{q}`).
    pub fn search_template(&self) -> String {
        if self.search_engine == "custom" {
            return self.custom_search.clone();
        }
        SEARCH_ENGINES
            .iter()
            .find(|e| e.0 == self.search_engine)
            .map_or(dsurf_tabs::omnibox::DEFAULT_SEARCH, |e| e.2)
            .to_owned()
    }

    /// Enabled UI mods, concatenated.
    pub fn mods_css(&self) -> String {
        let mut out = String::new();
        for m in self.mods.iter().filter(|m| m.enabled) {
            out.push_str(&format!("/* {} */\n{}\n", m.name.replace("*/", ""), m.css));
        }
        out
    }

    /// The JSON the UI pages get (everything except boost/mod bodies they
    /// do not need on every push).
    pub fn ui_json(&self) -> Value {
        json!({
            "theme_mode": self.theme_mode,
            "dark_style": self.dark_style,
            "accent": self.accent,
            "ui_font_size": self.ui_font_size,
            "sidebar_width": self.sidebar_width,
            "new_tab_button": self.new_tab_button,
            "domain_only": self.domain_only,
            "compact_flash": self.compact_flash,
            "download_animation": self.download_animation,
            "bookmarks_bar": self.bookmarks_bar,
            "glass": self.glass && dsurf_engine_tauri::glass_supported(),
            "agent_memory": crate::skills::memory(),
            "glass_strength": self.glass_strength,
            "gestures": self.gestures,
            "sidebar_narrow": self.sidebar_narrow,
            "auto_pip": self.auto_pip,
            "start_page": self.start_page,
            "global_launcher": self.global_launcher,
            "agent_profile": self.agent_profile,
            "agent_sites": self.agent_sites,
            "ai_off": self.ai_off,
            "site_searches": self.site_searches,
            "passwords_offer": self.passwords_offer,
            "naps": self.naps,
            "stale_tip": self.stale_tip,
            "pinned_links_out": self.pinned_links_out,
            "memory_mode": self.memory_mode,
            "tab_sleep": self.tab_sleep,
            "awake_sites": self.awake_sites,
            "dark_sites": self.dark_sites,
            "clear_cookies_on_exit": self.clear_cookies_on_exit,
            "keep_cookies": self.keep_cookies,
            "motion": self.motion,
            "passwords_never": self.passwords_never,
            "archive_after_hours": self.archive_after_hours,
            "glance": self.glance,
            "glance_trigger": self.glance_trigger,
            "search_suggestions": self.search_suggestions,
            "meeting_notice": self.meeting_notice,
            "day_summary_hour": self.day_summary_hour,
            "outside_links": self.outside_links,
            "level": self.level,
            "local_first": self.local_first,
            "call_quiet": self.call_quiet,
            "language": self.language,
        })
    }
}

/// A site searched with Tab from the command bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteSearch {
    pub name: String,
    /// The word typed before Tab.
    pub key: String,
    /// Address with `{q}` for the words searched.
    pub url: String,
}

impl SiteSearch {
    /// Drop what cannot work (no web address, no `{q}`, no word, a word
    /// used twice); trim the rest.
    fn tidy(list: &mut Vec<Self>) {
        let mut seen = std::collections::HashSet::new();
        for s in list.iter_mut() {
            s.url = s.url.trim().to_owned();
            s.key = s
                .key
                .to_lowercase()
                .chars()
                .filter(|c| !c.is_whitespace())
                .take(24)
                .collect();
            s.name = s.name.trim().chars().take(60).collect();
            if s.name.is_empty() {
                s.name.clone_from(&s.key);
            }
        }
        list.retain(|s| {
            !s.key.is_empty()
                && s.url.len() <= 2000
                && s.url.contains("{q}")
                && dsurf_import::is_allowed_str(&s.url.replace("{q}", "x"))
                && seen.insert(s.key.clone())
        });
        list.truncate(100);
    }
}

/// (id, name, template).
pub const SEARCH_ENGINES: &[(&str, &str, &str)] = &[
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q={q}"),
    ("google", "Google", "https://www.google.com/search?q={q}"),
    ("bing", "Bing", "https://www.bing.com/search?q={q}"),
    (
        "brave",
        "Brave Search",
        "https://search.brave.com/search?q={q}",
    ),
    (
        "startpage",
        "Startpage",
        "https://www.startpage.com/do/search?q={q}",
    ),
    ("kagi", "Kagi", "https://kagi.com/search?q={q}"),
    ("ecosia", "Ecosia", "https://www.ecosia.org/search?q={q}"),
    (
        "perplexity",
        "Perplexity",
        "https://www.perplexity.ai/search?q={q}",
    ),
];

/// A per-site agent rule (Settings › AI Agent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentSite {
    pub host: String,
    pub rule: String,
}

impl AgentSite {
    pub fn rules(list: &[AgentSite]) -> Vec<(String, dsurf_agent::safety::SiteRule)> {
        use dsurf_agent::safety::SiteRule;
        list.iter()
            .filter_map(|s| {
                let r = match s.rule.as_str() {
                    "allow" => SiteRule::Allow,
                    "ask" => SiteRule::Ask,
                    "block" => SiteRule::Block,
                    _ => return None,
                };
                Some((s.host.clone(), r))
            })
            .collect()
    }
}

// ------------------------------------------------------------------ profiles

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileInfo {
    /// Stable id; the cookie jar lives in `<root>/Profile-<id>`.
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
}

/// Profile ids are short lowercase slugs (they name a directory).
pub fn valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Slug for a new profile named `name`, unique among `taken`.
pub fn profile_slug(name: &str, taken: &[ProfileInfo]) -> String {
    let mut base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    base = base.trim_matches('-').chars().take(24).collect();
    if base.is_empty() || base == "default" {
        base = "profile".into();
    }
    let mut id = base.clone();
    let mut n = 2;
    while taken.iter().any(|p| p.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Engine spec of profile `id` (same spec → same loaded profile).
pub fn profile_spec(id: &str) -> dsurf_engine::ProfileSpec {
    dsurf_engine::ProfileSpec {
        name: format!("Profile {id}"),
        purpose: dsurf_engine::ProfilePurpose::User,
        storage: dsurf_engine::ProfileStorage::Persistent {
            dir_name: profile_dir(id),
        },
    }
}

/// Directory name of a profile's cookie jar under the data root.
pub fn profile_dir(id: &str) -> String {
    format!("Profile-{id}")
}

// ------------------------------------------------------------------ mods

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mod {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub css: String,
    pub enabled: bool,
    #[serde(default)]
    pub builtin: bool,
}

fn builtin(id: &str, name: &str, description: &str, css: &str) -> Mod {
    Mod {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        css: css.into(),
        enabled: false,
        builtin: true,
    }
}

/// dsurf's own mod gallery (CSS for dsurf's UI pages).
pub fn builtin_mods() -> Vec<Mod> {
    vec![
        builtin(
            "hide-close",
            "Hide tab close buttons",
            "Close tabs with middle-click or Ctrl+W only.",
            ".tab .close { display: none !important; }",
        ),
        builtin(
            "compact-tabs",
            "Compact tab rows",
            "Shorter tab rows; more tabs fit.",
            ".tab, .row { height: 28px !important; } .ess { height: 38px !important; }",
        ),
        builtin(
            "mono-favicons",
            "Monochrome favicons",
            "Grey site icons until hovered.",
            ".fav img { filter: grayscale(1) opacity(.8); } .tab:hover .fav img, .tab.active .fav img { filter: none; }",
        ),
        builtin(
            "big-essentials",
            "Larger Essentials",
            "Three bigger Essentials per row.",
            "#essentials { grid-template-columns: repeat(3, 1fr) !important; } .ess { height: 54px !important; }",
        ),
        builtin(
            "hide-ws-title",
            "Hide space title",
            "No space name above the pinned tabs.",
            "#ws-title { display: none !important; }",
        ),
        builtin(
            "tab-dividers",
            "Tab dividers",
            "A thin line between tabs.",
            "#tabs .tab + .tab:not(.active) { box-shadow: 0 -1px 0 var(--border); }",
        ),
        builtin(
            "minimal-toolbar",
            "Minimal toolbar",
            "Show only Back / Forward / Reload; the rest appears on hover.",
            "#toolbar > button:not(#back):not(#forward):not(#reload) { opacity: 0; transition: opacity var(--d2); } #toolbar:hover > button { opacity: 1; }",
        ),
        builtin(
            "no-gradient",
            "Flat sidebar",
            "Turn off the space gradient behind the sidebar.",
            "#side { background: var(--bg) !important; } .grain { display: none !important; }",
        ),
        builtin(
            "pill-tabs",
            "Pill tabs",
            "Fully rounded tab rows.",
            ".tab, .row, #address { border-radius: 999px !important; }",
        ),
        builtin(
            "accent-active",
            "Accent active tab",
            "The selected tab uses the space colour.",
            ".tab.active { background: color-mix(in srgb, var(--accent) 30%, var(--panel)) !important; }",
        ),
    ]
}

// ------------------------------------------------------------------ boosts

/// Per-site page styling (Zen Boosts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boost {
    pub enabled: bool,
    /// Tint the page with a colour (hue/strength from the wheel).
    pub color: bool,
    /// Hue in degrees (wheel angle).
    pub hue: f64,
    /// 0…1 (wheel distance): tint strength.
    pub strength: f64,
    /// 0…1, 0.5 = unchanged.
    pub brightness: f64,
    pub saturation: f64,
    pub contrast: f64,
    /// Dark mode for light pages (invert, keep images).
    pub smart_invert: bool,
    /// CSS font-family ("" = the site's).
    pub font: String,
    /// Page zoom in percent (100 = unchanged).
    pub size: u32,
    /// "none" | "uppercase" | "lowercase" | "capitalize".
    pub case: String,
    /// Extra CSS for the site.
    pub css: String,
}

impl Default for Boost {
    fn default() -> Self {
        Self {
            enabled: true,
            color: false,
            hue: 250.0,
            strength: 0.5,
            brightness: 0.5,
            saturation: 0.5,
            contrast: 0.5,
            smart_invert: false,
            font: String::new(),
            size: 100,
            case: "none".into(),
            css: String::new(),
        }
    }
}

impl Boost {
    fn normalize(&mut self) {
        let unit = |v: &mut f64| {
            *v = if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.5
            }
        };
        unit(&mut self.strength);
        unit(&mut self.brightness);
        unit(&mut self.saturation);
        unit(&mut self.contrast);
        self.hue = if self.hue.is_finite() {
            self.hue.rem_euclid(360.0)
        } else {
            0.0
        };
        self.size = self.size.clamp(50, 200);
        if !["none", "uppercase", "lowercase", "capitalize"].contains(&self.case.as_str()) {
            self.case = "none".into();
        }
        // A font family list: letters, digits, spaces, commas, quotes, dashes.
        if !self
            .font
            .chars()
            .all(|c| c.is_alphanumeric() || " ,'\"-_".contains(c))
        {
            self.font.clear();
        }
        self.css.truncate(64 * 1024);
    }

    /// Validated copy from the boost editor.
    pub fn from_json(v: &Value) -> Result<Self, String> {
        let mut b: Self = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
        b.normalize();
        Ok(b)
    }

    /// Whether anything differs from the site as-is.
    pub fn changes_page(&self) -> bool {
        let d = Self::default();
        self.enabled
            && (self.color
                || self.smart_invert
                || (self.brightness - d.brightness).abs() > 0.01
                || (self.saturation - d.saturation).abs() > 0.01
                || (self.contrast - d.contrast).abs() > 0.01
                || !self.font.is_empty()
                || self.case != "none"
                || !self.css.trim().is_empty())
    }

    /// The page CSS for this boost (empty when it changes nothing).
    pub fn page_css(&self) -> String {
        if !self.changes_page() {
            return String::new();
        }
        let mut css = String::new();
        // 0.5 → 1.0; 0 → 0.5×; 1 → 1.5× (saturation up to 2×).
        let scale = |v: f64, span: f64| 1.0 + (v - 0.5) * 2.0 * span;
        let mut filters = Vec::new();
        if self.smart_invert {
            filters.push("invert(1) hue-rotate(180deg)".to_owned());
        }
        let b = scale(self.brightness, 0.5);
        let s = scale(self.saturation, 1.0);
        let c = scale(self.contrast, 0.5);
        if (b - 1.0).abs() > 0.01 {
            filters.push(format!("brightness({b:.2})"));
        }
        if (s - 1.0).abs() > 0.01 {
            filters.push(format!("saturate({s:.2})"));
        }
        if (c - 1.0).abs() > 0.01 {
            filters.push(format!("contrast({c:.2})"));
        }
        if !filters.is_empty() {
            css.push_str(&format!(
                "html {{ filter: {} !important; }}\n",
                filters.join(" ")
            ));
        }
        if self.smart_invert {
            // Undo the inversion for media so photos and video look right.
            css.push_str(
                "img, video, picture, canvas, iframe, svg image, [style*=\"background-image\"] \
                 { filter: invert(1) hue-rotate(180deg) !important; }\n",
            );
        }
        if self.color {
            let alpha = 0.12 + self.strength * 0.5;
            css.push_str(&format!(
                "html::after {{ content: \"\"; position: fixed; inset: 0; pointer-events: none; \
                 z-index: 2147483647; background: hsl({:.0} 85% 55%); mix-blend-mode: color; \
                 opacity: {alpha:.2}; }}\n",
                self.hue
            ));
        }
        if !self.font.is_empty() {
            css.push_str(&format!(
                "body, body :not(code):not(pre):not(kbd):not(samp):not(i):not([class*=\"icon\"]):not([class*=\"Icon\"]) \
                 {{ font-family: {} !important; }}\n",
                self.font
            ));
        }
        if self.case != "none" {
            css.push_str(&format!(
                "body :not(input):not(textarea):not(code):not(pre) {{ text-transform: {} !important; }}\n",
                self.case
            ));
        }
        if !self.css.trim().is_empty() {
            css.push_str(&self.css);
            css.push('\n');
        }
        css
    }
}

/// Site key for boosts: the host without `www.`.
pub fn boost_host(url: &str) -> Option<String> {
    let host = dsurf_tabs::omnibox::host_of(url)?;
    Some(
        host.strip_prefix("www.")
            .unwrap_or(host)
            .to_ascii_lowercase(),
    )
}

/// Script that installs (or replaces) the boost style in a document.
pub fn boost_script(css: &str) -> String {
    let css = serde_json::to_string(css).expect("string serializes");
    // Smart invert needs an opaque page: a page without its own background
    // shows the (uninvertible) white canvas, so give it a white backdrop —
    // only then, or an already-dark page would turn black-on-black.
    format!(
        "(() => {{ const css = {css}; const de = () => document.documentElement; \
         const clear = c => !c || c === 'transparent' || c === 'rgba(0, 0, 0, 0)'; \
         const backdrop = () => {{ const r = de(); if (!r) return; \
           if (r.dataset.dsurfBg) {{ r.style.removeProperty('background-color'); delete r.dataset.dsurfBg; }} \
           if (!css.includes('invert(1)')) return; \
           const b = document.body; \
           if (clear(getComputedStyle(r).backgroundColor) && (!b || clear(getComputedStyle(b).backgroundColor))) {{ \
             r.style.setProperty('background-color', '#fff', 'important'); r.dataset.dsurfBg = '1'; }} }}; \
         const put = () => {{ let s = document.getElementById('dsurf-boost'); \
           if (!css) {{ if (s) s.remove(); backdrop(); return; }} \
           if (!s) {{ s = document.createElement('style'); s.id = 'dsurf-boost'; }} \
           s.textContent = css; (document.head || de()).appendChild(s); backdrop(); }}; \
         if (de()) put(); \
         if (document.readyState === 'loading') addEventListener('DOMContentLoaded', put, {{ once: true }}); }})()"
    )
}

/// Glance trigger hook for the configured modifier (`None` = Glance off).
pub fn glance_script(trigger: &str) -> String {
    let key = match trigger {
        "ctrl" => "ctrlKey",
        "shift" => "shiftKey",
        "meta" => "metaKey",
        _ => "altKey",
    };
    format!(
        "addEventListener('click', e => {{ if (!e.{key} || e.button !== 0 || e.defaultPrevented) return; \
         const a = e.target.closest && e.target.closest('a[href]'); if (!a || !/^https?:/.test(a.href)) return; \
         e.preventDefault(); e.stopImmediatePropagation(); window.open(a.href, '_dsurf_glance'); }}, true);"
    )
}

/// The store is a single-page app: the button follows the address.
/// Clicking sends the page's address to dsurf (`_dsurf_ext`), which checks
/// that the tab is on the store and installs the extension it names.
/// Mouse gestures: hold the right button and draw; the path (L, R, U, D
/// moves, at most 3) goes to dsurf, and the right-click menu that follows a
/// gesture is held back. A plain right-click is untouched.
const GESTURE_SCRIPT: &str = r#"(()=>{if(window.__dsurfGest)return;window.__dsurfGest=1;
let on=false,path='',lx=0,ly=0,used=false;
const dir=(dx,dy)=>Math.abs(dx)>Math.abs(dy)?(dx>0?'R':'L'):(dy>0?'D':'U');
addEventListener('mousedown',e=>{if(e.button===2){on=true;path='';lx=e.screenX;ly=e.screenY;used=false;}},true);
addEventListener('mousemove',e=>{if(!on||!(e.buttons&2))return;const dx=e.screenX-lx,dy=e.screenY-ly;if(dx*dx+dy*dy<900)return;
const d=dir(dx,dy);if(path.slice(-1)!==d)path+=d;lx=e.screenX;ly=e.screenY;},true);
addEventListener('mouseup',e=>{if(e.button!==2||!on)return;on=false;if(path&&path.length<=3){used=true;window.open('https://gesture.dsurf.invalid/#'+path,'_dsurf_gesture');}},true);
addEventListener('contextmenu',e=>{if(used){used=false;e.preventDefault();e.stopImmediatePropagation();}},true);})();"#;

/// Calls: a page (or a frame in it) that uses the microphone, camera or
/// screen, or has a live audio/video connection, tells dsurf when that
/// starts and ends, and again every 20 s while it lasts. Nothing about the
/// call itself is read.
const CALL_SCRIPT: &str = r"(()=>{if(window.__dsurfCall)return;window.__dsurfCall=1;
const open=window.open.bind(window),streams=new Set(),links=new Set();let on=false,last=0,timer=0;
const live=()=>{for(const s of streams)if(!s.getTracks().some(t=>t.readyState==='live'))streams.delete(s);
for(const p of links)if(p.connectionState==='closed'||p.connectionState==='failed')links.delete(p);
if(streams.size)return true;
for(const p of links)if(p.connectionState==='connected'&&p.getReceivers().some(r=>r.track&&r.track.readyState==='live'&&!r.track.muted))return true;
return false;};
const tick=()=>{const n=live(),now=Date.now();if(n!==on||(n&&now-last>20000)){on=n;last=now;open('https://call.dsurf.invalid/#'+(n?1:0),'_dsurf_call');}
if(!streams.size&&!links.size&&timer){clearInterval(timer);timer=0;}};
const watch=()=>{if(!timer)timer=setInterval(tick,2000);};
const after=(o,k,f)=>{const d=o&&o[k];if(typeof d!=='function')return;o[k]=new Proxy(d,{apply(t,self,args){const r=Reflect.apply(t,self,args);try{f(self,r);}catch{}return r;}});};
const stream=(_,p)=>p.then(s=>{streams.add(s);watch();},()=>{});
if(window.MediaDevices){after(MediaDevices.prototype,'getUserMedia',stream);after(MediaDevices.prototype,'getDisplayMedia',stream);}
if(window.RTCPeerConnection)after(RTCPeerConnection.prototype,'setRemoteDescription',pc=>{links.add(pc);watch();});})();";

const STORE_SCRIPT: &str = r#"(()=>{if(window.top!==window)return;
const ID=/\/detail\/(?:[^/]+\/)?([a-p]{32})(?:[/?#]|$)/;
let have=new Set(),busy=false;
const cur=()=>{const m=location.pathname.match(ID);return m?m[1]:null;};
const installed=()=>{const id=cur();return !!id&&have.has(id);};
const label=()=>busy?(installed()?'Removing…':'Adding…'):(installed()?'✓ In dsurf · Remove':'Add to dsurf');
const paint=()=>{const b=document.getElementById('__dsurf_ext_add');if(!b)return;const t=label();if(b.textContent!==t)b.textContent=t;b.style.background=installed()&&!busy?'#2b2b30':'#1f1f22';};
const act=()=>{const rm=installed();busy=true;paint();setTimeout(()=>{busy=false;paint();},8000);window.open(location.href,rm?'_dsurf_extrm':'_dsurf_ext');};
// dsurf tells the page which extensions are installed.
window.__dsurfExtSet=(ids)=>{have=new Set(ids);busy=false;paint();};
// The store's own "Add to Chrome" / "Remove from Chrome" buttons act on
// dsurf too.
document.addEventListener('click',e=>{if(!cur())return;const t=e.target.closest&&e.target.closest('button,a,[role=button]');
if(!t||t.id==='__dsurf_ext_add')return;const s=(t.textContent||'').trim().toLowerCase();
const want=installed()?/^remove from (chrome|browser)$/:/^add to (chrome|browser)$/;if(!want.test(s))return;
e.preventDefault();e.stopImmediatePropagation();act();},true);
const sync=()=>{if(!document.body)return;let b=document.getElementById('__dsurf_ext_add');
if(!cur()){if(b)b.remove();return;}
if(!b){b=document.createElement('button');b.id='__dsurf_ext_add';b.type='button';
b.style.cssText='position:fixed;right:28px;bottom:28px;z-index:2147483647;padding:12px 22px;border-radius:999px;border:0;background:#1f1f22;color:#f4f4f6;font:600 14px system-ui,sans-serif;box-shadow:0 8px 28px rgba(0,0,0,.3);cursor:pointer';
b.onclick=act;document.body.appendChild(b);}
paint();};
document.addEventListener('DOMContentLoaded',sync);setInterval(sync,700);})();"#;

/// A site as typed in Settings (`https://mail.google.com/x`, `www.x.com`)
/// as a bare lowercase host.
pub fn site_host(raw: &str) -> String {
    let raw = raw.trim();
    let host = dsurf_tabs::omnibox::host_of(raw).map_or_else(
        || raw.split('/').next().unwrap_or("").to_owned(),
        str::to_owned,
    );
    host.trim_start_matches("www.").to_ascii_lowercase()
}

/// Whether `url`'s host is `site` or one of its subdomains.
pub fn url_on_site(url: &str, site: &str) -> bool {
    dsurf_tabs::omnibox::host_of(url).is_some_and(|h| {
        let h = h.to_ascii_lowercase();
        h == site || h.ends_with(&format!(".{site}"))
    })
}

/// Early document script for a navigation (engine page hook): Glance with
/// the chosen modifier, plus the site's boost.
pub fn page_hook(url: &str) -> String {
    let Some(lock) = PREFS.get() else {
        return glance_script("alt");
    };
    let p = lock.read().expect("prefs lock");
    let mut out = String::new();
    if p.glance {
        out.push_str(&glance_script(&p.glance_trigger));
        out.push('\n');
    }
    out.push_str(CALL_SCRIPT);
    out.push('\n');
    if p.gestures {
        out.push_str(GESTURE_SCRIPT);
        out.push('\n');
    }
    // Chrome Web Store: an "Add to dsurf" button on extension pages (the
    // store offers WebView2 only "Switch to Chrome").
    if url.starts_with("https://chromewebstore.google.com/") {
        out.push_str(STORE_SCRIPT);
        out.push('\n');
    }
    if let Some(host) = boost_host(url)
        && let Some(b) = p.boosts.get(&host)
    {
        let css = b.page_css();
        if !css.is_empty() {
            out.push_str(&boost_script(&css));
            out.push('\n');
        }
    }
    out
}

/// A space or profile icon: `ph:<name>` (an icon of dsurf's set) or one
/// emoji / letter (its first character, plus a variation selector).
pub fn icon_value(text: &str) -> Option<String> {
    let t = text.trim();
    if let Some(name) = t.strip_prefix("ph:") {
        let ok = !name.is_empty()
            && name.len() <= 40
            && name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        return ok.then(|| t.to_owned());
    }
    let mut it = t.chars();
    let first = it.next()?;
    let mut out = first.to_string();
    if let Some(vs @ '\u{FE0F}') = it.next() {
        out.push(vs);
    }
    Some(out)
}

// ------------------------------------------------------------------ shortcuts

/// (command, label, default combos). The defaults mirror
/// `dsurf_tabs::omnibox::accelerator`.
pub const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("new_tab", "New tab", "Ctrl+T"),
    ("close_tab", "Close tab", "Ctrl+W"),
    ("reopen_closed_tab", "Reopen closed tab", "Ctrl+Shift+T"),
    ("new_window", "New window", "Ctrl+N"),
    ("focus_address", "Address bar", "Ctrl+L"),
    ("palette", "Command palette", "Ctrl+K"),
    ("next_tab", "Next tab", "Ctrl+Tab"),
    ("prev_tab", "Previous tab", "Ctrl+Shift+Tab"),
    ("reload", "Reload", "Ctrl+R"),
    ("hard_reload", "Reload without cache", "Ctrl+Shift+R"),
    ("back", "Back", "Alt+Left"),
    ("forward", "Forward", "Alt+Right"),
    ("toggle_compact", "Toggle compact mode", "Ctrl+S"),
    (
        "toggle_peek",
        "Show the sidebar (compact mode)",
        "Ctrl+Alt+S",
    ),
    ("toggle_split", "Toggle split view", "Ctrl+Shift+S"),
    ("pip", "Picture in picture (video)", "Ctrl+Shift+]"),
    (
        "agent_summarize",
        "Summarize this page (agent)",
        "Ctrl+Shift+U",
    ),
    ("shortcut_sheet", "All keyboard shortcuts", "Ctrl+/"),
    (
        "device_preview",
        "Preview the page as phone / tablet / laptop",
        "Ctrl+Shift+M",
    ),
    ("split_layout_grid", "Split view grid", "Ctrl+Alt+G"),
    ("split_layout_vertical", "Split view vertical", "Ctrl+Alt+V"),
    (
        "split_layout_horizontal",
        "Split view horizontal",
        "Ctrl+Alt+H",
    ),
    ("unsplit", "Close split view", "Ctrl+Alt+U"),
    ("workspace_1", "Switch to space 1", "Alt+1"),
    ("workspace_2", "Switch to space 2", "Alt+2"),
    ("workspace_3", "Switch to space 3", "Alt+3"),
    ("workspace_4", "Switch to space 4", "Alt+4"),
    ("workspace_5", "Switch to space 5", "Alt+5"),
    ("workspace_6", "Switch to space 6", "Alt+6"),
    ("workspace_7", "Switch to space 7", "Alt+7"),
    ("workspace_8", "Switch to space 8", "Alt+8"),
    ("workspace_9", "Switch to space 9", "Alt+9"),
    ("workspace_10", "Switch to space 10", "Alt+0"),
    ("next_workspace", "Next space", "Ctrl+Alt+Right"),
    ("prev_workspace", "Previous space", "Ctrl+Alt+Left"),
    ("find", "Find in page", "Ctrl+F"),
    ("zoom_in", "Zoom in", "Ctrl+="),
    ("zoom_out", "Zoom out", "Ctrl+-"),
    ("zoom_reset", "Reset zoom", "Ctrl+0"),
    ("devtools", "Developer tools", "F12"),
    ("toggle_pin", "Pin / unpin tab", "Ctrl+Shift+D"),
    ("toggle_agent", "Agent panel", "Ctrl+Shift+E"),
    ("copy_url", "Copy current URL", "Ctrl+Shift+C"),
    (
        "copy_url_markdown",
        "Copy current URL as Markdown",
        "Ctrl+Alt+Shift+C",
    ),
    ("rename_tab", "Rename tab", "F2"),
    ("show_history", "History", "Ctrl+H"),
    ("open_settings", "Settings", "Ctrl+,"),
    ("open_library", "Library", "Alt+Shift+L"),
    ("open_downloads", "Downloads", "Ctrl+J"),
    ("glance_expand", "Open Glance as a tab", "Ctrl+O"),
    ("boost_site", "Boost this site", "Ctrl+Alt+B"),
    ("toggle_sidebar_side", "Sidebar on the other side", ""),
    ("close_unpinned", "Close all unpinned tabs", "Ctrl+Shift+K"),
    ("reset_pinned", "Reset pinned tab", ""),
    ("share", "Share page", ""),
    ("open_work", "Work canvas", "Ctrl+Shift+J"),
    ("new_private_window", "New private window", "Ctrl+Shift+P"),
    ("little_window", "New little window", "Alt+L"),
    ("little_expand", "Little window ↔ main window", ""),
    (
        "tidy_up",
        "Tidy up (close tabs untouched for 30 min)",
        "Ctrl+Alt+K",
    ),
    ("close_duplicates", "Close duplicate tabs", ""),
    ("print", "Print…", "Ctrl+P"),
    ("save_page", "Save page as…", ""),
    ("reader_view", "Reader view", "Ctrl+Alt+R"),
    ("read_aloud", "Read this page aloud", ""),
    ("open_hub", "Notes, tasks & focus", "Ctrl+Alt+N"),
    (
        "toggle_bookmarks_bar",
        "Show / hide the bookmarks bar",
        "Ctrl+Shift+B",
    ),
    ("bookmark_toggle", "Bookmark this page", "Ctrl+D"),
    ("import_browser", "Import from another browser", ""),
];

/// Combo string for a key press ("Ctrl+Shift+K"), `None` for bare
/// modifiers / unknown keys.
pub fn combo(key: i32, ctrl: bool, shift: bool, alt: bool) -> Option<String> {
    let name = match key {
        0x41..=0x5A | 0x30..=0x39 => char::from(u8::try_from(key).ok()?).to_string(),
        0x70..=0x7B => format!("F{}", key - 0x6F),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x09 => "Tab".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x20 => "Space".into(),
        0xBB => "=".into(),
        0xBD => "-".into(),
        0xBC => ",".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xDB => "[".into(),
        0xDD => "]".into(),
        0xBA => ";".into(),
        0xDE => "'".into(),
        0xC0 => "`".into(),
        _ => return None,
    };
    let mut s = String::new();
    if ctrl {
        s.push_str("Ctrl+");
    }
    if alt {
        s.push_str("Alt+");
    }
    if shift {
        s.push_str("Shift+");
    }
    s.push_str(&name);
    Some(s)
}

/// A combo is usable if it has a modifier, or is a function key.
pub fn valid_combo(c: &str) -> bool {
    if c.is_empty() {
        return true; // disabled
    }
    let key = c.rsplit('+').next().unwrap_or("");
    let has_mod = c.contains("Ctrl+") || c.contains("Alt+");
    (has_mod || (key.starts_with('F') && key.len() > 1 && key[1..].parse::<u8>().is_ok()))
        && !key.is_empty()
}

/// Shortcut lookup with the user's overrides: a rebound combo runs its
/// command; a command's default combo stops working once it is rebound.
/// `default` is the built-in mapping for this press.
pub fn shortcut_for(combo: &str, default: Option<&str>) -> Option<String> {
    let Some(lock) = PREFS.get() else {
        return default.map(str::to_owned);
    };
    let p = lock.read().expect("prefs lock");
    if let Some((cmd, _)) = p.shortcuts.iter().find(|(_, c)| c.as_str() == combo) {
        return Some(cmd.clone());
    }
    match default {
        Some(d) if !p.shortcuts.contains_key(d) => Some(d.to_owned()),
        Some(_) => None,
        // Built-in combos for commands the engine table lacks.
        None => SHORTCUTS
            .iter()
            .find(|(cmd, _, dflt)| *dflt == combo && !p.shortcuts.contains_key(*cmd))
            .map(|(cmd, _, _)| (*cmd).to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_validates_keys_and_types() {
        let mut p = Prefs::default();
        let ch = p
            .patch(&json!({"theme_mode": "light", "sleep_after_minutes": 60}))
            .unwrap();
        assert_eq!(ch, vec!["sleep_after_minutes", "theme_mode"]);
        assert_eq!(p.theme_mode, "light");
        assert!(p.patch(&json!({"nope": 1})).is_err());
        assert!(p.patch(&json!({"glance": "yes"})).is_err());
        assert!(p.patch(&json!({"mods": []})).is_err());
        // Out-of-set values fall back.
        p.patch(&json!({"theme_mode": "purple"})).unwrap();
        assert_eq!(p.theme_mode, "dark");
        p.patch(&json!({"search_engine": "custom", "custom_search": "https://x.test/?s="}))
            .unwrap();
        assert_eq!(p.search_engine, "duckduckgo", "custom needs {{q}}");
    }

    #[test]
    fn own_site_searches_are_checked() {
        let mut p = Prefs::default();
        let s = |k: &str, u: &str| json!({"name": "", "key": k, "url": u});
        p.patch(&json!({"site_searches": [
            s(" Jira ", "https://jira.test/?q={q}"),
            s("jira", "https://other.test/?q={q}"),
            s("none", "https://a.test/?q=x"),
            s("bad", "javascript:{q}"),
            s("", "https://a.test/?q={q}"),
            s("lan", "http://localhost:3000/search/{q}"),
        ]}))
        .unwrap();
        let keys: Vec<&str> = p.site_searches.iter().map(|s| s.key.as_str()).collect();
        assert_eq!(keys, ["jira", "lan"]);
        assert_eq!(p.site_searches[0].name, "jira");
    }

    #[test]
    fn load_merges_new_builtin_mods_and_survives_garbage() {
        let dir = std::env::temp_dir().join(format!("dsurf-prefs-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("prefs.json");
        std::fs::write(&path, r#"{"theme_mode":"light","mods":[]}"#).unwrap();
        let p = Prefs::load(&path);
        assert_eq!(p.theme_mode, "light");
        assert_eq!(p.mods.len(), builtin_mods().len());
        std::fs::write(&path, b"{not json").unwrap();
        assert_eq!(Prefs::load(&path), Prefs::default());
        assert!(path.with_extension("json.bad").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn black_look_once() {
        // Saved before 0.0.12 on the old defaults: moves to black glass.
        let mut old: Prefs =
            serde_json::from_value(json!({"theme_mode": "system", "dark_style": "default"}))
                .unwrap();
        old.normalize();
        assert_eq!(
            (old.theme_mode.as_str(), old.dark_style.as_str()),
            ("dark", "night")
        );
        // Chosen afterwards: kept.
        let mut later = old.clone();
        later
            .patch(&json!({"theme_mode": "system", "dark_style": "default"}))
            .unwrap();
        assert_eq!(
            (later.theme_mode.as_str(), later.dark_style.as_str()),
            ("system", "default")
        );
        // A light theme chosen before is kept too.
        let mut light: Prefs = serde_json::from_value(json!({"theme_mode": "light"})).unwrap();
        light.normalize();
        assert_eq!(light.theme_mode, "light");
    }

    #[test]
    fn boost_css() {
        let mut b = Boost::default();
        assert!(b.page_css().is_empty(), "default boost changes nothing");
        b.smart_invert = true;
        b.font = "Georgia, serif".into();
        b.case = "uppercase".into();
        let css = b.page_css();
        assert!(css.contains("invert(1)"));
        assert!(css.contains("Georgia"));
        assert!(css.contains("uppercase"));
        b.enabled = false;
        assert!(b.page_css().is_empty());
        let bad = Boost::from_json(&json!({"font": "x;}body{display:none", "size": 999})).unwrap();
        assert!(bad.font.is_empty(), "font cannot break out of the rule");
        assert_eq!(bad.size, 200);
    }

    #[test]
    fn profile_slugs() {
        let taken = vec![ProfileInfo {
            id: "work".into(),
            name: "Work".into(),
            icon: String::new(),
            color: String::new(),
        }];
        assert_eq!(profile_slug("Work", &taken), "work-2");
        assert_eq!(profile_slug("Côte d'Azur!", &[]), "c-te-d-azur");
        assert_eq!(profile_slug("Default", &[]), "profile");
        assert!(valid_profile_id("a-1"));
        assert!(!valid_profile_id("../x"));
    }

    #[test]
    fn combos() {
        assert_eq!(
            combo(0x4B, true, true, false).as_deref(),
            Some("Ctrl+Shift+K")
        );
        assert_eq!(combo(0xBC, true, false, false).as_deref(), Some("Ctrl+,"));
        assert_eq!(combo(0x10, false, true, false), None);
        assert!(valid_combo("Ctrl+K"));
        assert!(valid_combo("F7"));
        assert!(!valid_combo("K"));
        assert!(valid_combo(""));
    }

    #[test]
    fn hook_scripts_are_quoted() {
        let s = boost_script("a{content:\"</script>\"}");
        assert!(s.contains(r#"const css = "a{content:\"</script>\"}""#));
        assert!(glance_script("ctrl").contains("e.ctrlKey"));
    }
}
