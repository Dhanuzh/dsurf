//! Window tab model for the Zen-style UI (PLAN.md §4): essentials,
//! workspaces with pinned and regular tabs, split view, compact mode.
//!
//! Pure data: the shell applies [`Model::visible`] to the engine (visible
//! tabs `Active`, everything else hidden and left to the RAM governor).

use dsurf_engine::TabId;
use serde::{Deserialize, Serialize};

/// Most panes in a split view.
pub const MAX_SPLIT: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u32,
    pub name: String,
    /// Short glyph shown in the workspace switcher (an emoji or letter).
    pub icon: String,
    /// Accent colour, CSS syntax.
    pub color: String,
    pub pinned: Vec<TabId>,
    pub tabs: Vec<TabId>,
    /// Active tab; may be an essential.
    pub active: Option<TabId>,
    /// Collapsible groups shown after the pinned tabs (Zen folders).
    #[serde(default)]
    pub folders: Vec<Folder>,
    /// Browser profile (cookie jar) of this space; empty = the default.
    #[serde(default)]
    pub profile: String,
    /// Space theme (gradient picker state), opaque JSON owned by the UI.
    #[serde(default)]
    pub theme: String,
    /// Code folder this space belongs to, as the user wrote it; empty = none.
    #[serde(default)]
    pub project: String,
    /// Opens only after Windows Hello (or the system's own check).
    #[serde(default)]
    pub locked: bool,
}

/// A named, collapsible group of tabs inside a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u32,
    pub name: String,
    pub collapsed: bool,
    pub tabs: Vec<TabId>,
    /// Live folder: RSS/Atom feed whose items are listed in the folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<String>,
    /// "ph:<name>" symbol or an emoji; empty = the folder icon.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// The folder this one is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u32>,
}

/// Folders inside folders, at most this deep.
pub const MAX_FOLDER_DEPTH: usize = 4;

/// Which list of the sidebar a tab sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Section {
    Essential,
    Pinned,
    Folder(u32),
    Tabs,
}

/// Where a tab sits, so that a closed one can come back there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    /// The space (`None` for an essential).
    pub space: Option<u32>,
    pub section: Section,
    pub index: usize,
    pub pinned_url: Option<String>,
    pub name: Option<String>,
}

/// A space or folder taken out, with all that is needed to put it back.
#[derive(Debug, Clone)]
pub struct TakenSpace {
    pub space: Workspace,
    /// Its position among the spaces.
    pub index: usize,
    pinned_urls: Vec<(TabId, String)>,
    names: Vec<(TabId, String)>,
}

#[derive(Debug, Clone)]
pub struct TakenFolder {
    pub folder: Folder,
    space: u32,
    index: usize,
    /// Folders that were in it.
    children: Vec<u32>,
}

/// How split panes are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitLayout {
    /// Side by side.
    #[default]
    Vertical,
    /// Stacked.
    Horizontal,
    /// 2×2 grid (3–4 panes).
    Grid,
}

impl Workspace {
    fn new(id: u32, name: &str, icon: &str, color: &str) -> Self {
        Self {
            id,
            name: name.to_owned(),
            icon: icon.to_owned(),
            color: color.to_owned(),
            pinned: Vec::new(),
            tabs: Vec::new(),
            active: None,
            folders: Vec::new(),
            profile: String::new(),
            theme: String::new(),
            project: String::new(),
            locked: false,
        }
    }

    pub fn contains(&self, tab: TabId) -> bool {
        self.pinned.contains(&tab)
            || self.tabs.contains(&tab)
            || self.folders.iter().any(|f| f.tabs.contains(&tab))
    }

    /// Pinned, folder, then regular tabs, in display order.
    pub fn ordered(&self) -> impl Iterator<Item = TabId> + '_ {
        self.pinned
            .iter()
            .chain(self.folders.iter().flat_map(|f| f.tabs.iter()))
            .chain(self.tabs.iter())
            .copied()
    }

    /// Remove a tab from every list of this workspace.
    fn detach(&mut self, tab: TabId) {
        self.pinned.retain(|t| *t != tab);
        self.tabs.retain(|t| *t != tab);
        for f in &mut self.folders {
            f.tabs.retain(|t| *t != tab);
        }
    }

    /// Pinned or in a folder (both survive "close unpinned").
    pub fn is_pinned(&self, tab: TabId) -> bool {
        self.pinned.contains(&tab) || self.folders.iter().any(|f| f.tabs.contains(&tab))
    }
}

/// Palette used for new workspaces.
fn yes() -> bool {
    true
}

const COLORS: &[&str] = &[
    "#7c6cf0", "#ef6f6c", "#3fb68b", "#f2a541", "#4aa3df", "#d66bd1",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model {
    /// Tabs shared by every workspace (Zen "essentials").
    pub essentials: Vec<TabId>,
    pub workspaces: Vec<Workspace>,
    /// Index into `workspaces`.
    pub current: usize,
    /// Tabs shown side by side (2..=MAX_SPLIT); empty = no split.
    pub split: Vec<TabId>,
    /// Sidebar hidden.
    pub compact: bool,
    #[serde(default)]
    pub split_layout: SplitLayout,
    /// Sidebar on the right edge.
    #[serde(default)]
    pub sidebar_right: bool,
    /// URL a pinned tab returns to on reset (set when pinned).
    #[serde(default)]
    pub pinned_urls: std::collections::HashMap<TabId, String>,
    /// User-given tab names.
    #[serde(default)]
    pub names: std::collections::HashMap<TabId, String>,
    /// When each tab was last on screen (Unix seconds); filled in for
    /// saving, so it survives a restart.
    #[serde(default)]
    pub seen: std::collections::HashMap<TabId, u64>,
    /// Most recently used first (not saved).
    #[serde(skip)]
    mru: Vec<TabId>,
    /// Closing the active tab selects the most recently used one (else the
    /// neighbour). A setting, not saved with the layout.
    #[serde(skip, default = "yes")]
    pub prefer_recent: bool,
    #[serde(default)]
    next_folder: u32,
    next_workspace: u32,
    /// (active tab, last background tab opened from it): consecutive
    /// background tabs keep their opening order.
    #[serde(skip)]
    bg_anchor: Option<(TabId, TabId)>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            essentials: Vec::new(),
            workspaces: vec![Workspace::new(1, "Home", "ph:house", COLORS[0])],
            current: 0,
            split: Vec::new(),
            compact: false,
            split_layout: SplitLayout::Vertical,
            sidebar_right: false,
            pinned_urls: std::collections::HashMap::new(),
            names: std::collections::HashMap::new(),
            seen: std::collections::HashMap::new(),
            mru: Vec::new(),
            prefer_recent: true,
            next_folder: 1,
            next_workspace: 2,
            bg_anchor: None,
        }
    }
}

impl Model {
    pub fn workspace(&self) -> &Workspace {
        &self.workspaces[self.current]
    }

    fn workspace_mut(&mut self) -> &mut Workspace {
        &mut self.workspaces[self.current]
    }

    /// Link a space to a code folder ("" = no longer).
    pub fn set_project(&mut self, workspace: u32, folder: &str) {
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == workspace) {
            folder.clone_into(&mut w.project);
        }
    }

    pub fn active(&self) -> Option<TabId> {
        self.workspace().active
    }

    /// Every tab in the window.
    pub fn all_tabs(&self) -> Vec<TabId> {
        let mut v = self.essentials.clone();
        for w in &self.workspaces {
            v.extend(w.ordered());
        }
        v
    }

    pub fn contains(&self, tab: TabId) -> bool {
        self.essentials.contains(&tab) || self.workspaces.iter().any(|w| w.contains(tab))
    }

    /// Tabs to show, left to right.
    pub fn visible(&self) -> Vec<TabId> {
        match self.active() {
            Some(a) if self.split.contains(&a) => self.split.clone(),
            Some(a) => vec![a],
            None => Vec::new(),
        }
    }

    /// Add a tab to the current workspace after the active regular tab (or
    /// at the end) and, unless `background`, activate it.
    pub fn add_tab(&mut self, tab: TabId, background: bool) {
        if self.contains(tab) {
            return;
        }
        let anchor = self.bg_anchor;
        let ws = &mut self.workspaces[self.current];
        let after = match (background, anchor, ws.active) {
            (true, Some((a, last)), Some(active)) if a == active && ws.tabs.contains(&last) => {
                Some(last)
            }
            _ => ws.active,
        };
        let pos = after
            .and_then(|a| ws.tabs.iter().position(|t| *t == a))
            .map_or(ws.tabs.len(), |i| i + 1);
        ws.tabs.insert(pos, tab);
        let active = ws.active;
        if !background || active.is_none() {
            self.bg_anchor = None;
            self.activate(tab);
        } else if let Some(a) = active {
            self.bg_anchor = Some((a, tab));
        }
    }

    /// Remove a tab from wherever it is. Returns the tab that became active
    /// in its workspace, if the closed tab was active.
    pub fn remove_tab(&mut self, tab: TabId) -> Option<TabId> {
        self.split.retain(|t| *t != tab);
        if self.split.len() < 2 {
            self.split.clear();
        }
        let was_essential = self.essentials.contains(&tab);
        self.essentials.retain(|t| *t != tab);
        self.mru.retain(|t| *t != tab);
        self.pinned_urls.remove(&tab);
        self.names.remove(&tab);
        self.seen.remove(&tab);
        let mru = if self.prefer_recent {
            self.mru.clone()
        } else {
            Vec::new()
        };
        let mut replacement = None;
        for w in &mut self.workspaces {
            let order: Vec<TabId> = w.ordered().collect();
            let pos = order.iter().position(|t| *t == tab);
            w.detach(tab);
            if w.active == Some(tab) {
                // The most recently used tab of this workspace, else the
                // tab below, else the one above.
                let rest: Vec<TabId> = w.ordered().collect();
                w.active = mru
                    .iter()
                    .copied()
                    .find(|t| rest.contains(t))
                    .or(match pos {
                        Some(p) if !rest.is_empty() => Some(rest[p.min(rest.len() - 1)]),
                        _ => rest.first().copied(),
                    });
                if was_essential && w.active.is_none() {
                    w.active = self.essentials.first().copied();
                }
                replacement = replacement.or(w.active);
            }
        }
        replacement
    }

    /// Show `tab`, switching workspace if needed. Activating a tab outside
    /// the split group leaves split view.
    pub fn activate(&mut self, tab: TabId) -> bool {
        if !self.essentials.contains(&tab) {
            let Some(i) = self.workspaces.iter().position(|w| w.contains(tab)) else {
                return false;
            };
            self.current = i;
        }
        if !self.split.contains(&tab) {
            self.split.clear();
        }
        self.workspace_mut().active = Some(tab);
        self.mru.retain(|t| *t != tab);
        self.mru.insert(0, tab);
        self.mru.truncate(64);
        true
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab: cycle essentials + workspace tabs.
    pub fn cycle(&mut self, forward: bool) -> Option<TabId> {
        let order: Vec<TabId> = self
            .essentials
            .iter()
            .copied()
            .chain(self.workspace().ordered())
            .collect();
        if order.is_empty() {
            return None;
        }
        let i = self
            .active()
            .and_then(|a| order.iter().position(|t| *t == a))
            .unwrap_or(0);
        let n = order.len();
        let next = order[if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        }];
        self.activate(next);
        Some(next)
    }

    /// Ctrl+Tab by recent use: forward = the previously used tab, backward
    /// = the least recently used one (essentials and this space only).
    /// This space's tabs (and essentials), most recently used first: the
    /// active tab, then the others by last use, then never-used ones.
    pub fn recent_order(&self) -> Vec<TabId> {
        let order: Vec<TabId> = self
            .essentials
            .iter()
            .copied()
            .chain(self.workspace().ordered())
            .collect();
        let active = self.active();
        let mut out: Vec<TabId> = active.into_iter().filter(|t| order.contains(t)).collect();
        for t in self.mru.iter().copied().chain(order.iter().copied()) {
            if order.contains(&t) && !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }

    pub fn cycle_recent(&mut self, forward: bool) -> Option<TabId> {
        let order: Vec<TabId> = self
            .essentials
            .iter()
            .copied()
            .chain(self.workspace().ordered())
            .collect();
        let active = self.active();
        let mut recent: Vec<TabId> = self
            .mru
            .iter()
            .copied()
            .filter(|t| order.contains(t) && Some(*t) != active)
            .collect();
        // Never-used tabs come after the used ones, in sidebar order.
        let unused: Vec<TabId> = order
            .iter()
            .copied()
            .filter(|t| !recent.contains(t) && Some(*t) != active)
            .collect();
        recent.extend(unused);
        let next = if forward {
            recent.first().copied()
        } else {
            recent.last().copied()
        }?;
        self.activate(next);
        Some(next)
    }

    pub fn toggle_pin(&mut self, tab: TabId) {
        for w in &mut self.workspaces {
            if w.folders.iter().any(|f| f.tabs.contains(&tab)) {
                w.detach(tab);
                w.tabs.insert(0, tab);
                self.pinned_urls.remove(&tab);
                return;
            }
            if let Some(i) = w.pinned.iter().position(|t| *t == tab) {
                w.pinned.remove(i);
                w.tabs.insert(0, tab);
                self.pinned_urls.remove(&tab);
                return;
            }
            if let Some(i) = w.tabs.iter().position(|t| *t == tab) {
                w.tabs.remove(i);
                w.pinned.push(tab);
                return;
            }
        }
    }

    /// Move a tab into or out of the essentials.
    pub fn toggle_essential(&mut self, tab: TabId) {
        if let Some(i) = self.essentials.iter().position(|t| *t == tab) {
            self.essentials.remove(i);
            let ws = self.workspace_mut();
            ws.pinned.push(tab);
            return;
        }
        let active_here = self.active() == Some(tab);
        for w in &mut self.workspaces {
            w.detach(tab);
            if w.active == Some(tab) && !active_here {
                let first = w.ordered().next();
                w.active = first;
            }
        }
        self.essentials.push(tab);
    }

    /// The current space's loose tabs (not pinned, not in a folder).
    pub fn loose_tabs(&self) -> Vec<TabId> {
        self.workspace().tabs.clone()
    }

    /// Put the current space's loose tabs in `order` (tabs it leaves out
    /// keep their place after the others).
    pub fn set_loose_order(&mut self, order: &[TabId]) {
        let ws = &mut self.workspaces[self.current];
        let mut out: Vec<TabId> = order
            .iter()
            .copied()
            .filter(|t| ws.tabs.contains(t))
            .collect();
        out.extend(ws.tabs.iter().copied().filter(|t| !order.contains(t)));
        ws.tabs = out;
    }

    /// Move a tab within its list (pinned or regular) to `index`.
    pub fn move_tab(&mut self, tab: TabId, index: usize) {
        for list in
            std::iter::once(&mut self.essentials).chain(self.workspaces.iter_mut().flat_map(|w| {
                std::iter::once(&mut w.pinned)
                    .chain(w.folders.iter_mut().map(|f| &mut f.tabs))
                    .chain(std::iter::once(&mut w.tabs))
            }))
        {
            if let Some(i) = list.iter().position(|t| *t == tab) {
                list.remove(i);
                list.insert(index.min(list.len()), tab);
                self.split_follow_sidebar();
                return;
            }
        }
    }

    /// Split panes in sidebar order (dragging a split tab above its partner
    /// swaps the panes).
    fn split_follow_sidebar(&mut self) {
        if self.split.len() < 2 {
            return;
        }
        let order: Vec<TabId> = self
            .essentials
            .iter()
            .copied()
            .chain(self.workspace().ordered())
            .collect();
        self.split
            .sort_by_key(|t| order.iter().position(|o| o == t).unwrap_or(usize::MAX));
    }

    /// Swap the split panes (the last one comes first).
    pub fn swap_split(&mut self) {
        if self.split.len() >= 2 {
            self.split.rotate_right(1);
        }
    }

    /// Move a tab to another workspace (end of its regular tabs).
    pub fn move_to_workspace(&mut self, tab: TabId, workspace: u32) -> bool {
        let Some(target) = self.workspaces.iter().position(|w| w.id == workspace) else {
            return false;
        };
        if self.workspaces[target].contains(tab) || !self.contains(tab) {
            return false;
        }
        let current = self.current;
        let was_active = self.active() == Some(tab);
        self.remove_tab(tab);
        self.workspaces[target].tabs.push(tab);
        if self.workspaces[target].active.is_none() {
            self.workspaces[target].active = Some(tab);
        }
        self.current = current;
        if was_active && self.active().is_none() {
            self.workspace_mut().active = None;
        }
        true
    }

    /// Show `tabs` side by side, left to right. The active tab stays active
    /// if it is in the group; otherwise the first one becomes active.
    pub fn split(&mut self, tabs: &[TabId]) -> bool {
        let mut set: Vec<TabId> = Vec::new();
        for t in tabs {
            if self.contains(*t) && !set.contains(t) {
                set.push(*t);
            }
        }
        if !(2..=MAX_SPLIT).contains(&set.len()) {
            return false;
        }
        // Keep the active tab focused if it is part of the group.
        let focus = self.active().filter(|a| set.contains(a)).unwrap_or(set[0]);
        self.split = set;
        self.activate(focus);
        true
    }

    pub fn unsplit(&mut self) {
        self.split.clear();
    }

    pub fn add_workspace(&mut self, name: &str, icon: &str) -> u32 {
        let id = self.next_workspace;
        self.next_workspace += 1;
        let color = COLORS[(id as usize - 1) % COLORS.len()];
        self.workspaces.push(Workspace::new(id, name, icon, color));
        id
    }

    pub fn switch_workspace(&mut self, id: u32) -> bool {
        let Some(i) = self.workspaces.iter().position(|w| w.id == id) else {
            return false;
        };
        if i != self.current {
            self.current = i;
            self.split.clear();
        }
        true
    }

    /// Next/previous workspace (Ctrl+Alt+Arrow).
    pub fn cycle_workspace(&mut self, forward: bool) {
        let n = self.workspaces.len();
        let i = if forward {
            (self.current + 1) % n
        } else {
            (self.current + n - 1) % n
        };
        let id = self.workspaces[i].id;
        self.switch_workspace(id);
    }

    pub fn rename_workspace(&mut self, id: u32, name: &str, icon: Option<&str>) {
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == id) {
            name.clone_into(&mut w.name);
            if let Some(icon) = icon {
                icon.clone_into(&mut w.icon);
            }
        }
    }

    /// Delete a workspace (never the last one). Returns its tabs, which the
    /// caller closes.
    pub fn remove_workspace(&mut self, id: u32) -> Vec<TabId> {
        if self.workspaces.len() < 2 {
            return Vec::new();
        }
        let Some(i) = self.workspaces.iter().position(|w| w.id == id) else {
            return Vec::new();
        };
        let w = self.workspaces.remove(i);
        self.split.retain(|t| !w.contains(*t));
        if self.split.len() < 2 {
            self.split.clear();
        }
        if self.current >= i && self.current > 0 {
            self.current -= 1;
        }
        w.ordered().collect()
    }

    /// Like [`Model::remove_workspace`], keeping what [`Model::put_space`]
    /// needs. `None` when there is no such space or it is the last one.
    pub fn take_space(&mut self, id: u32) -> Option<TakenSpace> {
        let index = self.workspaces.iter().position(|w| w.id == id)?;
        let space = self.workspaces[index].clone();
        if self.workspaces.len() < 2 {
            return None;
        }
        let tabs = self.remove_workspace(id);
        let mut taken = TakenSpace {
            space,
            index,
            pinned_urls: Vec::new(),
            names: Vec::new(),
        };
        for t in tabs {
            if let Some(u) = self.pinned_urls.remove(&t) {
                taken.pinned_urls.push((t, u));
            }
            if let Some(n) = self.names.remove(&t) {
                taken.names.push((t, n));
            }
            self.seen.remove(&t);
            self.mru.retain(|x| *x != t);
        }
        Some(taken)
    }

    /// Put a space back where it was. `new` names the tab that now stands
    /// for each old one; tabs it does not know are left out. Folder ids
    /// stay, so nothing that remembers them breaks.
    pub fn put_space(&mut self, taken: TakenSpace, new: impl Fn(TabId) -> Option<TabId>) {
        let TakenSpace {
            mut space,
            index,
            pinned_urls,
            names,
        } = taken;
        let map = |v: &[TabId]| v.iter().filter_map(|t| new(*t)).collect::<Vec<_>>();
        space.pinned = map(&space.pinned);
        space.tabs = map(&space.tabs);
        for f in &mut space.folders {
            f.tabs = map(&f.tabs);
        }
        space.active = space
            .active
            .and_then(&new)
            .filter(|t| space.contains(*t))
            .or_else(|| space.ordered().next());
        let current = self.workspace().id;
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == space.id) {
            // Another window still had it and it came back from there.
            w.pinned.extend(&space.pinned);
            w.tabs.extend(&space.tabs);
            w.folders.append(&mut space.folders);
            w.active = w.active.or(space.active);
        } else {
            self.next_workspace = self.next_workspace.max(space.id + 1);
            let at = index.min(self.workspaces.len());
            self.workspaces.insert(at, space);
        }
        self.current = self
            .workspaces
            .iter()
            .position(|w| w.id == current)
            .unwrap_or(0);
        for (t, u) in pinned_urls {
            if let Some(t) = new(t) {
                self.pinned_urls.insert(t, u);
            }
        }
        for (t, n) in names {
            if let Some(t) = new(t) {
                self.names.insert(t, n);
            }
        }
    }

    /// Where `tab` sits now.
    pub fn place_of(&self, tab: TabId) -> Option<Place> {
        let at = |v: &[TabId]| v.iter().position(|t| *t == tab);
        let (space, section, index) = if let Some(i) = at(&self.essentials) {
            (None, Section::Essential, i)
        } else {
            self.workspaces.iter().find_map(|w| {
                let (section, i) = at(&w.pinned)
                    .map(|i| (Section::Pinned, i))
                    .or_else(|| at(&w.tabs).map(|i| (Section::Tabs, i)))
                    .or_else(|| {
                        w.folders
                            .iter()
                            .find_map(|f| at(&f.tabs).map(|i| (Section::Folder(f.id), i)))
                    })?;
                Some((Some(w.id), section, i))
            })?
        };
        Some(Place {
            space,
            section,
            index,
            pinned_url: self.pinned_urls.get(&tab).cloned(),
            name: self.names.get(&tab).cloned(),
        })
    }

    /// Put `tab` (new to this window) at `place`, without showing it. A
    /// folder or space that is gone: the open tabs, of the current space.
    /// Several tabs go back to their old order when put lowest index first.
    pub fn put_at(&mut self, tab: TabId, place: &Place) {
        if self.contains(tab) {
            return;
        }
        let ws = place
            .space
            .and_then(|id| self.workspaces.iter().position(|w| w.id == id));
        let here = ws.unwrap_or(self.current);
        let w = &mut self.workspaces[here];
        let list = match place.section {
            Section::Essential => &mut self.essentials,
            Section::Pinned if ws.is_some() => &mut w.pinned,
            Section::Folder(id) => match w.folders.iter().position(|f| f.id == id) {
                Some(i) => &mut w.folders[i].tabs,
                None => &mut w.tabs,
            },
            _ => &mut w.tabs,
        };
        list.insert(place.index.min(list.len()), tab);
        if place.section != Section::Essential {
            let w = &mut self.workspaces[here];
            w.active = w.active.or(Some(tab));
        }
        if let Some(u) = &place.pinned_url {
            self.set_pinned_url(tab, &u.clone());
        }
        if let Some(n) = &place.name {
            self.names.insert(tab, n.clone());
        }
    }

    /// A new window's model with the same spaces (name, icon, colour) but
    /// no tabs, so spaces look the same in every window.
    pub fn spaces_like(other: &Model) -> Self {
        let mut m = Self::default();
        m.workspaces = other
            .workspaces
            .iter()
            .map(|w| Workspace::new(w.id, &w.name, &w.icon, &w.color))
            .collect();
        m.next_workspace = other.next_workspace;
        m.current = other.current.min(m.workspaces.len().saturating_sub(1));
        m
    }

    /// Take `other`'s space definitions: same ids get its name, icon and
    /// colour; spaces it has and we lack are added (empty). Our own extra
    /// spaces and all tabs are kept.
    pub fn sync_spaces_from(&mut self, other: &Model) {
        for o in &other.workspaces {
            match self.workspaces.iter_mut().find(|w| w.id == o.id) {
                Some(w) => {
                    o.name.clone_into(&mut w.name);
                    o.icon.clone_into(&mut w.icon);
                    o.color.clone_into(&mut w.color);
                    o.theme.clone_into(&mut w.theme);
                    w.locked = o.locked;
                }
                None => {
                    let mut w = Workspace::new(o.id, &o.name, &o.icon, &o.color);
                    o.theme.clone_into(&mut w.theme);
                    o.profile.clone_into(&mut w.profile);
                    w.locked = o.locked;
                    self.workspaces.push(w);
                }
            }
        }
        self.next_workspace = self.next_workspace.max(other.next_workspace);
    }

    /// Put `new` where `old` is (essentials, pinned, tabs, folders, split,
    /// active, recent use, pinned URL, name): a tab reopened in another
    /// profile keeps its place.
    pub fn replace_tab(&mut self, old: TabId, new: TabId) {
        let swap = |v: &mut Vec<TabId>| {
            for t in v.iter_mut() {
                if *t == old {
                    *t = new;
                }
            }
        };
        swap(&mut self.essentials);
        swap(&mut self.split);
        swap(&mut self.mru);
        for w in &mut self.workspaces {
            swap(&mut w.pinned);
            swap(&mut w.tabs);
            for f in &mut w.folders {
                swap(&mut f.tabs);
            }
            if w.active == Some(old) {
                w.active = Some(new);
            }
        }
        if let Some(u) = self.pinned_urls.remove(&old) {
            self.pinned_urls.insert(new, u);
        }
        if let Some(n) = self.names.remove(&old) {
            self.names.insert(new, n);
        }
        if let Some(at) = self.seen.remove(&old) {
            self.seen.insert(new, at);
        }
        if let Some((a, b)) = self.bg_anchor {
            self.bg_anchor = Some((
                if a == old { new } else { a },
                if b == old { new } else { b },
            ));
        }
    }

    /// Profile id of the space holding `tab` (`""` = default; essentials
    /// belong to no space and use the default).
    pub fn profile_of(&self, tab: TabId) -> &str {
        self.workspaces
            .iter()
            .find(|w| w.contains(tab))
            .map_or("", |w| w.profile.as_str())
    }

    /// Tabs of workspace `id` (pinned, folders, tabs).
    pub fn workspace_tabs(&self, id: u32) -> Vec<TabId> {
        self.workspaces
            .iter()
            .find(|w| w.id == id)
            .map(|w| {
                w.pinned
                    .iter()
                    .chain(w.folders.iter().flat_map(|f| &f.tabs))
                    .chain(&w.tabs)
                    .copied()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Remember the page a pinned tab resets to.
    pub fn set_pinned_url(&mut self, tab: TabId, url: &str) {
        if self.workspaces.iter().any(|w| w.is_pinned(tab)) || self.essentials.contains(&tab) {
            self.pinned_urls.insert(tab, url.to_owned());
        }
    }

    /// Give a tab a custom name (`""` restores the page title).
    pub fn rename(&mut self, tab: TabId, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            self.names.remove(&tab);
        } else {
            self.names.insert(tab, name.chars().take(120).collect());
        }
    }

    /// New folder in the current workspace; `with` moves those tabs in.
    pub fn add_folder(&mut self, name: &str, with: &[TabId]) -> u32 {
        let id = self.next_folder.max(1);
        self.next_folder = id + 1;
        let ws = self.workspace_mut();
        let mut tabs = Vec::new();
        for t in with {
            if ws.contains(*t) {
                ws.detach(*t);
                tabs.push(*t);
            }
        }
        ws.folders.push(Folder {
            id,
            name: name.to_owned(),
            collapsed: false,
            tabs,
            feed: None,
            icon: String::new(),
            parent: None,
        });
        id
    }

    /// Drop `tab` onto `target` (both in the current workspace): `tab` joins
    /// `target`'s folder, or the two start a new folder named `name` at
    /// `target`'s place. Returns the folder id.
    pub fn group_tabs(&mut self, target: TabId, tab: TabId, name: &str) -> Option<u32> {
        if target == tab {
            return None;
        }
        let ws = self.workspace();
        if !ws.contains(target) || !ws.contains(tab) || ws.pinned.contains(&target) {
            return None;
        }
        if let Some(f) = ws.folders.iter().find(|f| f.tabs.contains(&target)) {
            let id = f.id;
            let ws = self.workspace_mut();
            ws.detach(tab);
            let f = ws.folders.iter_mut().find(|f| f.id == id)?;
            let at = f
                .tabs
                .iter()
                .position(|t| *t == target)
                .map_or(f.tabs.len(), |i| i + 1);
            f.tabs.insert(at, tab);
            return Some(id);
        }
        Some(self.add_folder(name, &[target, tab]))
    }

    /// A live folder showing the items of an RSS/Atom feed.
    pub fn add_live_folder(&mut self, name: &str, feed: &str) -> u32 {
        let id = self.add_folder(name, &[]);
        for w in &mut self.workspaces {
            if let Some(f) = w.folders.iter_mut().find(|f| f.id == id) {
                f.feed = Some(feed.to_owned());
            }
        }
        id
    }

    /// Every live folder: (folder id, feed URL).
    pub fn live_folders(&self) -> Vec<(u32, String)> {
        self.workspaces
            .iter()
            .flat_map(|w| w.folders.iter())
            .filter_map(|f| f.feed.clone().map(|u| (f.id, u)))
            .collect()
    }

    /// Move a tab into a folder of its workspace.
    pub fn move_to_folder(&mut self, tab: TabId, folder: u32) -> bool {
        for w in &mut self.workspaces {
            if w.contains(tab) && w.folders.iter().any(|f| f.id == folder) {
                w.detach(tab);
                if let Some(f) = w.folders.iter_mut().find(|f| f.id == folder) {
                    f.tabs.push(tab);
                }
                return true;
            }
        }
        false
    }

    pub fn toggle_folder(&mut self, folder: u32) {
        for w in &mut self.workspaces {
            if let Some(f) = w.folders.iter_mut().find(|f| f.id == folder) {
                f.collapsed = !f.collapsed;
            }
        }
    }

    pub fn rename_folder(&mut self, folder: u32, name: &str) {
        for w in &mut self.workspaces {
            if let Some(f) = w.folders.iter_mut().find(|f| f.id == folder) {
                name.clone_into(&mut f.name);
            }
        }
    }

    pub fn set_folder_icon(&mut self, folder: u32, icon: &str) {
        for w in &mut self.workspaces {
            if let Some(f) = w.folders.iter_mut().find(|f| f.id == folder) {
                icon.clone_into(&mut f.icon);
            }
        }
    }

    /// Delete a folder; its tabs become pinned tabs.
    pub fn remove_folder(&mut self, folder: u32) {
        for w in &mut self.workspaces {
            if let Some(i) = w.folders.iter().position(|f| f.id == folder) {
                let f = w.folders.remove(i);
                // What was in it moves up.
                for c in w.folders.iter_mut().filter(|c| c.parent == Some(f.id)) {
                    c.parent = f.parent;
                }
                w.pinned.extend(f.tabs);
            }
        }
    }

    /// Like [`Model::remove_folder`], keeping what [`Model::put_folder`]
    /// needs.
    pub fn take_folder(&mut self, folder: u32) -> Option<TakenFolder> {
        let taken = self.workspaces.iter().find_map(|w| {
            let index = w.folders.iter().position(|f| f.id == folder)?;
            Some(TakenFolder {
                folder: w.folders[index].clone(),
                space: w.id,
                index,
                children: w
                    .folders
                    .iter()
                    .filter(|c| c.parent == Some(folder))
                    .map(|c| c.id)
                    .collect(),
            })
        })?;
        self.remove_folder(folder);
        Some(taken)
    }

    /// Put a deleted folder back with those of its tabs still in its space.
    pub fn put_folder(&mut self, taken: TakenFolder) -> bool {
        let TakenFolder {
            mut folder,
            space,
            index,
            children,
        } = taken;
        let Some(w) = self.workspaces.iter_mut().find(|w| w.id == space) else {
            return false;
        };
        if w.folders.iter().any(|f| f.id == folder.id) {
            return false;
        }
        folder.tabs.retain(|t| w.contains(*t));
        for t in &folder.tabs {
            w.detach(*t);
        }
        if folder
            .parent
            .is_some_and(|p| !w.folders.iter().any(|f| f.id == p))
        {
            folder.parent = None;
        }
        for c in w.folders.iter_mut().filter(|c| children.contains(&c.id)) {
            c.parent = Some(folder.id);
        }
        w.folders.insert(index.min(w.folders.len()), folder);
        true
    }

    /// Put `folder` inside `parent` (`None` = at the top). Refused across
    /// spaces, into itself or its own folders, and when too deep.
    pub fn nest_folder(&mut self, folder: u32, parent: Option<u32>) -> bool {
        let Some(w) = self
            .workspaces
            .iter_mut()
            .find(|w| w.folders.iter().any(|f| f.id == folder))
        else {
            return false;
        };
        let up = |id: u32| w.folders.iter().find(|f| f.id == id).and_then(|f| f.parent);
        // Above the new place, and below the folder itself.
        let mut above = Vec::new();
        let mut at = parent;
        while let Some(id) = at {
            if id == folder || above.len() >= MAX_FOLDER_DEPTH {
                return false;
            }
            if !w.folders.iter().any(|f| f.id == id) {
                return false;
            }
            above.push(id);
            at = up(id);
        }
        let below = w
            .folders
            .iter()
            .filter_map(|f| {
                let (mut n, mut at) = (1, Some(f.id));
                while let Some(id) = at {
                    if id == folder {
                        return Some(n);
                    }
                    n += 1;
                    at = up(id).filter(|_| n <= w.folders.len() + 1);
                }
                None
            })
            .max()
            .unwrap_or(1);
        if above.len() + below > MAX_FOLDER_DEPTH {
            return false;
        }
        if let Some(f) = w.folders.iter_mut().find(|f| f.id == folder) {
            f.parent = parent;
        }
        true
    }

    /// Lock or unlock space `id` for good.
    pub fn set_locked(&mut self, id: u32, locked: bool) {
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == id) {
            w.locked = locked;
        }
    }

    /// Put `tabs` of the current space, in that order, into folder `folder`
    /// or a new one called `name`. Returns the folder.
    pub fn gather(&mut self, tabs: &[TabId], folder: Option<u32>, name: &str) -> Option<u32> {
        let here: Vec<TabId> = tabs
            .iter()
            .copied()
            .filter(|t| self.workspace().contains(*t))
            .collect();
        if here.is_empty() {
            return None;
        }
        let Some(id) = folder else {
            return Some(self.add_folder(name, &here));
        };
        if !self.workspace().folders.iter().any(|f| f.id == id) {
            return None;
        }
        for t in here {
            self.move_to_folder(t, id);
        }
        Some(id)
    }

    /// Move `tabs` of the current space in front of `before` (the end of the
    /// open tabs if `None`), in sidebar order.
    pub fn move_many(&mut self, tabs: &[TabId], before: Option<TabId>) {
        let w = &mut self.workspaces[self.current];
        let moving: Vec<TabId> = w.ordered().filter(|t| tabs.contains(t)).collect();
        if moving.is_empty() || before.is_some_and(|b| moving.contains(&b)) {
            return;
        }
        let pinned = before.is_some_and(|b| w.pinned.contains(&b));
        let folder = before.and_then(|b| w.folders.iter().position(|f| f.tabs.contains(&b)));
        for t in &moving {
            w.detach(*t);
        }
        let list = match folder {
            Some(i) => &mut w.folders[i].tabs,
            None if pinned => &mut w.pinned,
            None => &mut w.tabs,
        };
        let at = before
            .and_then(|b| list.iter().position(|t| *t == b))
            .unwrap_or(list.len());
        list.splice(at..at, moving.iter().copied());
        self.split_follow_sidebar();
    }

    /// Regular (unpinned) tabs of the current workspace.
    pub fn unpinned(&self) -> Vec<TabId> {
        self.workspace().tabs.clone()
    }

    /// Positional form for the session file.
    pub fn to_layout(&self, index_of: impl Fn(TabId) -> Option<usize>) -> Layout {
        let map = |v: &[TabId]| v.iter().filter_map(|t| index_of(*t)).collect();
        Layout {
            essentials: map(&self.essentials),
            workspaces: self
                .workspaces
                .iter()
                .map(|w| WorkspaceLayout {
                    name: w.name.clone(),
                    icon: w.icon.clone(),
                    color: w.color.clone(),
                    profile: w.profile.clone(),
                    theme: w.theme.clone(),
                    project: w.project.clone(),
                    locked: w.locked,
                    pinned: map(&w.pinned),
                    tabs: map(&w.tabs),
                    active: w.active.and_then(&index_of),
                    folders: w
                        .folders
                        .iter()
                        .map(|f| FolderLayout {
                            name: f.name.clone(),
                            collapsed: f.collapsed,
                            tabs: map(&f.tabs),
                            feed: f.feed.clone(),
                            icon: f.icon.clone(),
                            parent: f
                                .parent
                                .and_then(|p| w.folders.iter().position(|x| x.id == p)),
                        })
                        .collect(),
                })
                .collect(),
            current: self.current,
            split: map(&self.split),
            compact: self.compact,
            split_layout: self.split_layout,
            sidebar_right: self.sidebar_right,
            pinned_urls: self
                .pinned_urls
                .iter()
                .filter_map(|(t, u)| index_of(*t).map(|i| (i, u.clone())))
                .collect(),
            names: self
                .names
                .iter()
                .filter_map(|(t, n)| index_of(*t).map(|i| (i, n.clone())))
                .collect(),
            seen: self
                .seen
                .iter()
                .filter_map(|(t, at)| index_of(*t).map(|i| (i, *at)))
                .collect(),
        }
    }

    /// Rebuild from a saved layout; `tabs[i]` is the restored tab for saved
    /// index `i`. Tabs the layout does not mention go to the current
    /// workspace.
    pub fn from_layout(layout: &Layout, tabs: &[TabId]) -> Self {
        let get = |v: &[usize]| -> Vec<TabId> {
            v.iter().filter_map(|i| tabs.get(*i).copied()).collect()
        };
        let mut m = Self {
            essentials: get(&layout.essentials),
            workspaces: Vec::new(),
            current: 0,
            split: Vec::new(),
            compact: layout.compact,
            split_layout: layout.split_layout,
            sidebar_right: layout.sidebar_right,
            pinned_urls: layout
                .pinned_urls
                .iter()
                .filter_map(|(i, u)| tabs.get(*i).map(|t| (*t, u.clone())))
                .collect(),
            names: layout
                .names
                .iter()
                .filter_map(|(i, n)| tabs.get(*i).map(|t| (*t, n.clone())))
                .collect(),
            seen: layout
                .seen
                .iter()
                .filter_map(|(i, at)| tabs.get(*i).map(|t| (*t, *at)))
                .collect(),
            mru: Vec::new(),
            prefer_recent: true,
            next_folder: 1,
            next_workspace: 1,
            bg_anchor: None,
        };
        for wl in &layout.workspaces {
            let id = m.next_workspace;
            m.next_workspace += 1;
            let mut w = Workspace::new(id, &wl.name, &wl.icon, &wl.color);
            w.pinned = get(&wl.pinned);
            w.tabs = get(&wl.tabs);
            w.active = wl.active.and_then(|i| tabs.get(i).copied());
            w.profile = wl.profile.clone();
            w.theme = wl.theme.clone();
            w.project = wl.project.clone();
            w.locked = wl.locked;
            let first = m.next_folder.max(1);
            for (i, fl) in wl.folders.iter().enumerate() {
                let fid = m.next_folder.max(1);
                m.next_folder = fid + 1;
                w.folders.push(Folder {
                    id: fid,
                    name: fl.name.clone(),
                    collapsed: fl.collapsed,
                    tabs: get(&fl.tabs),
                    feed: fl.feed.clone(),
                    icon: fl.icon.clone(),
                    // A parent that is itself, or not there, is none.
                    parent: fl
                        .parent
                        .filter(|p| *p < wl.folders.len() && *p != i)
                        .and_then(|p| Some(first + u32::try_from(p).ok()?)),
                });
            }
            // A damaged file could put folders in a circle.
            for i in 0..w.folders.len() {
                let (mut at, mut n) = (w.folders[i].parent, 0);
                while let Some(id) = at {
                    n += 1;
                    if n > MAX_FOLDER_DEPTH {
                        w.folders[i].parent = None;
                        break;
                    }
                    at = w.folders.iter().find(|f| f.id == id).and_then(|f| f.parent);
                }
            }
            m.workspaces.push(w);
        }
        if m.workspaces.is_empty() {
            let d = Self::default();
            m.workspaces = d.workspaces;
            m.next_workspace = d.next_workspace;
        }
        m.current = layout.current.min(m.workspaces.len() - 1);
        for t in tabs {
            if !m.contains(*t) {
                m.workspace_mut().tabs.push(*t);
            }
        }
        if m.active().is_none() {
            let first = m
                .workspace()
                .ordered()
                .next()
                .or(m.essentials.first().copied());
            m.workspace_mut().active = first;
        }
        let split = get(&layout.split);
        if split.len() >= 2 {
            m.split = split;
        }
        m
    }
}

/// [`Model`] with tabs replaced by positions in the saved tab list.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Layout {
    pub essentials: Vec<usize>,
    pub workspaces: Vec<WorkspaceLayout>,
    pub current: usize,
    pub split: Vec<usize>,
    pub compact: bool,
    #[serde(default)]
    pub split_layout: SplitLayout,
    #[serde(default)]
    pub sidebar_right: bool,
    #[serde(default)]
    pub pinned_urls: Vec<(usize, String)>,
    #[serde(default)]
    pub names: Vec<(usize, String)>,
    /// When tabs were last on screen (Unix seconds).
    #[serde(default)]
    pub seen: Vec<(usize, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FolderLayout {
    pub name: String,
    pub collapsed: bool,
    pub tabs: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Index of the folder it is in, in the same space.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WorkspaceLayout {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub pinned: Vec<usize>,
    pub tabs: Vec<usize>,
    pub active: Option<usize>,
    #[serde(default)]
    pub folders: Vec<FolderLayout>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub profile: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub theme: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
}

impl WorkspaceLayout {
    /// Saved tab indices that belong to this space (pinned, tabs, folders).
    pub fn tab_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.pinned
            .iter()
            .chain(&self.tabs)
            .chain(self.folders.iter().flat_map(|f| &f.tabs))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_tabs_reorder() {
        let mut m = Model::default();
        for t in [1, 2, 3] {
            m.add_tab(TabId(t), false);
        }
        let before = m.loose_tabs();
        m.set_loose_order(&[TabId(3), TabId(1)]);
        let after = m.loose_tabs();
        assert_eq!(after.len(), before.len());
        assert_eq!(after[0], TabId(3));
        assert_eq!(after[1], TabId(1));
    }

    fn t(n: u64) -> TabId {
        TabId(n)
    }

    #[test]
    fn replace_tab_keeps_place() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        m.add_tab(t(2), false);
        m.toggle_pin(t(1));
        m.set_pinned_url(t(1), "https://a.test/");
        m.replace_tab(t(1), t(9));
        assert_eq!(m.workspace().pinned, vec![t(9)]);
        assert_eq!(
            m.pinned_urls.get(&t(9)).map(String::as_str),
            Some("https://a.test/")
        );
        assert_eq!(m.workspace_tabs(m.workspace().id), vec![t(9), t(2)]);
    }

    #[test]
    fn cycle_recent_and_neighbour_close() {
        let mut m = Model::default();
        for n in 1..=3 {
            m.add_tab(t(n), false);
        }
        m.activate(t(1));
        m.activate(t(3));
        assert_eq!(m.cycle_recent(true), Some(t(1)), "back to the previous tab");
        m.prefer_recent = false;
        m.activate(t(2));
        m.remove_tab(t(2));
        assert_eq!(
            m.active(),
            Some(t(3)),
            "neighbour below, not the recent tab"
        );
    }

    #[test]
    fn new_tabs_open_after_active_and_activate() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        m.add_tab(t(2), false);
        m.activate(t(1));
        m.add_tab(t(3), false);
        assert_eq!(m.workspace().tabs, [t(1), t(3), t(2)]);
        assert_eq!(m.active(), Some(t(3)));
        m.add_tab(t(4), true);
        assert_eq!(m.active(), Some(t(3)));
        assert_eq!(m.visible(), [t(3)]);
    }

    #[test]
    fn dropping_a_tab_on_a_tab_groups_them() {
        let mut m = Model::default();
        for i in 1..=4 {
            m.add_tab(t(i), false);
        }
        let f = m.group_tabs(t(1), t(3), "Group").unwrap();
        assert_eq!(m.workspace().folders[0].tabs, [t(1), t(3)]);
        assert_eq!(m.workspace().tabs, [t(2), t(4)]);
        // Onto a tab already in a folder: joins it, right after the target.
        assert_eq!(m.group_tabs(t(1), t(4), "x"), Some(f));
        assert_eq!(m.workspace().folders[0].tabs, [t(1), t(4), t(3)]);
        assert_eq!(m.workspace().folders.len(), 1);
        assert_eq!(m.group_tabs(t(2), t(2), "x"), None);
    }

    #[test]
    fn folders_go_into_folders() {
        let mut m = Model::default();
        m.add_tab(t(1), true);
        let ids: Vec<u32> = ["a", "b", "c", "d", "e"]
            .iter()
            .map(|n| m.add_folder(n, &[]))
            .collect();
        assert!(m.move_to_folder(t(1), ids[1]));
        for i in 1..4 {
            assert!(m.nest_folder(ids[i], Some(ids[i - 1])), "{i}");
        }
        assert!(!m.nest_folder(ids[4], Some(ids[3])), "too deep");
        assert!(!m.nest_folder(ids[0], Some(ids[2])), "into its own folder");
        assert!(!m.nest_folder(ids[0], Some(ids[0])), "into itself");
        assert!(!m.nest_folder(ids[0], Some(99)), "into nothing");
        let parents = |m: &Model| -> Vec<Option<u32>> {
            m.workspace().folders.iter().map(|f| f.parent).collect()
        };
        let before = parents(&m);
        // Deleted: what was inside moves up; put back: as it was.
        let taken = m.take_folder(ids[1]).unwrap();
        assert_eq!(parents(&m), [None, Some(ids[0]), Some(ids[2]), None]);
        assert!(m.put_folder(taken));
        assert_eq!(parents(&m), before);
        // Kept over a restart, and a broken file makes no circle.
        let index = |x: TabId| usize::try_from(x.0).ok().map(|n| n - 1);
        let mut l = m.to_layout(index);
        assert_eq!(parents(&Model::from_layout(&l, &[t(1)])), before);
        l.workspaces[0].folders[0].parent = Some(1);
        let broken = Model::from_layout(&l, &[t(1)]);
        assert!(
            broken
                .workspace()
                .folders
                .iter()
                .any(|f| f.parent.is_none())
        );
    }

    #[test]
    fn folders_group_tabs_and_round_trip() {
        let mut m = Model::default();
        for i in 1..=4 {
            m.add_tab(t(i), false);
        }
        let f = m.add_folder("Reading", &[t(2), t(3)]);
        assert_eq!(m.workspace().folders[0].tabs, [t(2), t(3)]);
        assert_eq!(m.workspace().tabs, [t(1), t(4)]);
        assert_eq!(
            m.workspace().ordered().collect::<Vec<_>>(),
            [t(2), t(3), t(1), t(4)]
        );
        assert!(m.workspace().is_pinned(t(2)));
        assert!(m.move_to_folder(t(4), f));
        m.toggle_folder(f);
        m.rename(t(1), "Mail");
        m.seen.insert(t(3), 1_700_000_000);
        m.set_pinned_url(t(2), "https://pinned.test/");
        m.split_layout = SplitLayout::Horizontal;
        let order = m.all_tabs();
        let layout = m.to_layout(|x| order.iter().position(|o| *o == x));
        let back: Layout = serde_json::from_str(&serde_json::to_string(&layout).unwrap()).unwrap();
        let fresh: Vec<TabId> = (10..14).map(TabId).collect();
        let r = Model::from_layout(&back, &fresh);
        let map = |x: TabId| fresh[order.iter().position(|o| *o == x).unwrap()];
        assert_eq!(r.workspace().folders[0].name, "Reading");
        assert!(r.workspace().folders[0].collapsed);
        assert_eq!(
            r.workspace().folders[0].tabs,
            [map(t(2)), map(t(3)), map(t(4))]
        );
        assert_eq!(r.seen.get(&map(t(3))), Some(&1_700_000_000));
        assert_eq!(r.names.get(&map(t(1))).map(String::as_str), Some("Mail"));
        assert_eq!(
            r.pinned_urls.get(&map(t(2))).map(String::as_str),
            Some("https://pinned.test/")
        );
        assert_eq!(r.split_layout, SplitLayout::Horizontal);
        m.remove_folder(f);
        assert_eq!(m.workspace().pinned, [t(2), t(3), t(4)]);
    }

    #[test]
    fn new_windows_share_space_definitions() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        let w = m.add_workspace("Work", "W");
        m.switch_workspace(w);
        let n = Model::spaces_like(&m);
        assert_eq!(n.workspaces.len(), 2);
        assert_eq!(n.workspace().name, "Work");
        assert!(n.all_tabs().is_empty());
        let mut other = n.clone();
        m.rename_workspace(w, "Office", Some("O"));
        let z = m.add_workspace("Zen", "Z");
        other.sync_spaces_from(&m);
        assert_eq!(
            other.workspaces.iter().find(|x| x.id == w).unwrap().name,
            "Office"
        );
        assert!(other.workspaces.iter().any(|x| x.id == z));
    }

    #[test]
    fn closing_picks_most_recently_used() {
        let mut m = Model::default();
        for i in 1..=4 {
            m.add_tab(t(i), false);
        }
        m.activate(t(1));
        m.activate(t(3));
        assert_eq!(m.remove_tab(t(3)), Some(t(1)), "MRU wins over neighbour");
    }

    #[test]
    fn background_tabs_keep_opening_order() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        for i in 2..=4 {
            m.add_tab(t(i), true);
        }
        assert_eq!(m.workspace().tabs, [t(1), t(2), t(3), t(4)]);
        m.add_tab(t(5), false);
        assert_eq!(m.workspace().tabs, [t(1), t(5), t(2), t(3), t(4)]);
    }

    #[test]
    fn closing_active_picks_tab_below_then_above() {
        let mut m = Model::default();
        for i in 1..=3 {
            m.add_tab(t(i), false);
        }
        m.activate(t(2));
        assert_eq!(m.remove_tab(t(2)), Some(t(3)));
        assert_eq!(m.remove_tab(t(3)), Some(t(1)));
        assert_eq!(m.remove_tab(t(1)), None);
        assert!(m.visible().is_empty());
    }

    #[test]
    fn split_shows_group_until_other_tab_activated() {
        let mut m = Model::default();
        for i in 1..=3 {
            m.add_tab(t(i), false);
        }
        assert!(m.split(&[t(1), t(2)]));
        assert_eq!(m.visible(), [t(1), t(2)]);
        m.activate(t(2));
        assert_eq!(m.visible(), [t(1), t(2)]);
        m.activate(t(3));
        assert_eq!(m.visible(), [t(3)]);
        assert!(!m.split(&[t(1)]));
        // Unknown tabs are dropped: three known tabs still split.
        assert!(m.split(&[t(1), t(2), t(3), t(9)]));
        assert_eq!(m.visible(), [t(1), t(2), t(3)]);
    }

    #[test]
    fn closing_split_member_collapses_split() {
        let mut m = Model::default();
        for i in 1..=2 {
            m.add_tab(t(i), false);
        }
        m.split(&[t(1), t(2)]);
        m.remove_tab(t(2));
        assert!(m.split.is_empty());
        assert_eq!(m.visible(), [t(1)]);
    }

    #[test]
    fn workspaces_keep_their_own_active_tab() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        let work = m.add_workspace("Work", "W");
        m.switch_workspace(work);
        assert_eq!(m.visible(), Vec::<TabId>::new());
        m.add_tab(t(2), false);
        assert_eq!(m.visible(), [t(2)]);
        m.cycle_workspace(true);
        assert_eq!(m.visible(), [t(1)]);
        // Activating a tab in another workspace switches to it.
        m.activate(t(2));
        assert_eq!(m.workspace().id, work);
        assert_eq!(m.remove_workspace(work), [t(2)]);
        assert_eq!(m.workspaces.len(), 1);
        assert_eq!(m.remove_workspace(m.workspaces[0].id), Vec::<TabId>::new());
    }

    #[test]
    fn essentials_are_shared_across_workspaces() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        m.add_tab(t(2), false);
        m.toggle_essential(t(1));
        assert_eq!(m.essentials, [t(1)]);
        assert_eq!(m.workspace().tabs, [t(2)]);
        let w = m.add_workspace("Two", "2");
        m.switch_workspace(w);
        m.activate(t(1));
        assert_eq!(m.workspace().id, w, "essentials do not switch workspace");
        assert_eq!(m.visible(), [t(1)]);
        m.toggle_essential(t(1));
        assert_eq!(m.workspace().pinned, [t(1)]);
    }

    #[test]
    fn pin_moves_between_sections_and_cycle_wraps() {
        let mut m = Model::default();
        for i in 1..=3 {
            m.add_tab(t(i), false);
        }
        m.toggle_pin(t(3));
        assert_eq!(m.workspace().pinned, [t(3)]);
        assert_eq!(
            m.workspace().ordered().collect::<Vec<_>>(),
            [t(3), t(1), t(2)]
        );
        m.activate(t(2));
        assert_eq!(m.cycle(true), Some(t(3)));
        assert_eq!(m.cycle(false), Some(t(2)));
        m.toggle_pin(t(3));
        assert_eq!(m.workspace().tabs, [t(3), t(1), t(2)]);
        m.move_tab(t(3), 9);
        assert_eq!(m.workspace().tabs, [t(1), t(2), t(3)]);
    }

    #[test]
    fn move_to_workspace() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        m.add_tab(t(2), false);
        let w = m.add_workspace("B", "B");
        assert!(m.move_to_workspace(t(2), w));
        assert_eq!(m.active(), Some(t(1)));
        assert_eq!(m.workspaces[1].tabs, [t(2)]);
        assert_eq!(m.workspaces[1].active, Some(t(2)));
        assert!(!m.move_to_workspace(t(2), w));
    }

    #[test]
    fn closed_tabs_go_back_where_they_were() {
        let mut m = Model::default();
        for i in 1..=6 {
            m.add_tab(t(i), false);
        }
        m.toggle_pin(t(1));
        m.set_pinned_url(t(1), "https://one.test/");
        m.rename(t(1), "One");
        let f = m.add_folder("Docs", &[t(5), t(6)]);
        let before = m.workspace().clone();
        let mut gone: Vec<(TabId, Place)> = [1, 3, 4, 6]
            .map(|i| (t(i), m.place_of(t(i)).unwrap()))
            .to_vec();
        for (x, _) in &gone {
            m.remove_tab(*x);
        }
        gone.sort_by_key(|(_, p)| (p.section, p.index));
        for (x, p) in &gone {
            m.put_at(*x, p);
        }
        assert_eq!(m.workspace().pinned, before.pinned);
        assert_eq!(m.workspace().tabs, before.tabs);
        assert_eq!(m.workspace().folders, before.folders);
        assert_eq!(m.names[&t(1)], "One");
        assert_eq!(m.pinned_urls[&t(1)], "https://one.test/");
        // Its folder is gone meanwhile: back among the open tabs.
        let p = m.place_of(t(6)).unwrap();
        m.remove_tab(t(6));
        m.remove_folder(f);
        m.put_at(t(6), &p);
        assert!(m.workspace().tabs.contains(&t(6)));
    }

    #[test]
    fn a_deleted_space_or_folder_comes_back_whole() {
        let mut m = Model::default();
        m.add_tab(t(1), false);
        let w = m.add_workspace("Work", "W");
        let last = m.add_workspace("Last", "L");
        m.switch_workspace(w);
        for i in 2..=5 {
            m.add_tab(t(i), false);
        }
        m.toggle_pin(t(2));
        m.rename(t(2), "Mail");
        let f = m.add_folder("Docs", &[t(3), t(4)]);
        let before = m.workspaces[1].clone();

        let taken = m.take_folder(f).unwrap();
        assert!(m.workspace().folders.is_empty());
        assert!(m.put_folder(taken));
        assert_eq!(m.workspaces[1], before);

        let taken = m.take_space(w).unwrap();
        assert!(m.names.is_empty() && m.workspaces.len() == 2);
        m.switch_workspace(last);
        // Tab 5 could not be brought back.
        m.put_space(taken, |x| (x != t(5)).then(|| TabId(x.0 + 100)));
        assert_eq!(m.workspace().id, last, "still on the space in front");
        let back = &m.workspaces[1];
        assert_eq!((back.id, back.name.as_str()), (w, "Work"));
        assert_eq!(back.pinned, [t(102)]);
        assert_eq!(back.folders[0].tabs, [t(103), t(104)]);
        assert!(back.tabs.is_empty() && back.active == Some(t(102)));
        assert_eq!(m.names[&t(102)], "Mail");
        assert!(m.take_space(99).is_none());
    }

    #[test]
    fn several_tabs_move_together() {
        let mut m = Model::default();
        for i in 1..=6 {
            m.add_tab(t(i), false);
        }
        m.move_many(&[t(6), t(2)], Some(t(4)));
        assert_eq!(
            m.workspace().tabs,
            [1, 3, 2, 6, 4, 5].map(t),
            "in sidebar order"
        );
        m.move_many(&[t(1), t(4)], Some(t(4)));
        assert_eq!(m.workspace().tabs, [1, 3, 2, 6, 4, 5].map(t));
        let f = m.gather(&[t(4), t(1)], None, "Trip").unwrap();
        assert_eq!(m.workspace().folders[0].tabs, [t(4), t(1)]);
        m.gather(&[t(5)], Some(f), "");
        m.move_many(&[t(3)], Some(t(1)));
        assert_eq!(m.workspace().folders[0].tabs, [4, 3, 1, 5].map(t));
        m.move_many(&[t(4)], None);
        assert_eq!(m.workspace().tabs, [2, 6, 4].map(t));
        assert!(m.gather(&[t(99)], None, "x").is_none());
    }

    #[test]
    fn layout_round_trip() {
        let mut m = Model::default();
        for i in 1..=5 {
            m.add_tab(t(i), false);
        }
        m.toggle_essential(t(1));
        m.toggle_pin(t(2));
        let w = m.add_workspace("Work", "W");
        m.move_to_workspace(t(5), w);
        m.split(&[t(3), t(4)]);
        m.compact = true;
        let order = m.all_tabs();
        let layout = m.to_layout(|tab| order.iter().position(|x| *x == tab));
        let json = serde_json::to_string(&layout).unwrap();
        let back: Layout = serde_json::from_str(&json).unwrap();
        let fresh: Vec<TabId> = (100..105).map(TabId).collect();
        let r = Model::from_layout(&back, &fresh);
        let map = |x: TabId| fresh[order.iter().position(|o| *o == x).unwrap()];
        assert_eq!(r.essentials, [map(t(1))]);
        assert_eq!(r.workspace().pinned, [map(t(2))]);
        assert_eq!(r.workspaces[1].tabs, [map(t(5))]);
        assert_eq!(r.visible(), [map(t(3)), map(t(4))]);
        assert!(r.compact);
    }

    #[test]
    fn from_empty_layout_puts_tabs_in_default_workspace() {
        let r = Model::from_layout(&Layout::default(), &[t(7), t(8)]);
        assert_eq!(r.workspace().tabs, [t(7), t(8)]);
        assert_eq!(r.active(), Some(t(7)));
    }
}
