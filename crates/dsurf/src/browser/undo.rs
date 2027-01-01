//! Undo: closed tabs, deleted spaces, folders, bookmarks, tasks and notes
//! come back from the message that says they are gone. Closed tabs are also
//! on the Ctrl+Shift+T list and go back to the place they had.

use dsurf_tabs::bookmarks::Node;
use dsurf_tabs::model::{Place, TakenFolder, TakenSpace};

use super::*;

/// Most undo steps kept (only the message on screen offers one).
const KEEP: usize = 10;

pub(super) struct ClosedTab {
    pub window: WindowId,
    pub history: Vec<HistoryEntry>,
    pub index: usize,
    /// The id it had, and where it sat (unknown for a page a pinned tab
    /// left behind).
    pub tab: Option<(TabId, Place)>,
    /// Tabs closed in one go share a number.
    pub batch: u64,
}

pub(super) enum Undo {
    /// The closed tabs of a batch.
    Tabs(u64),
    /// A space; its tabs are the closed tabs of the batch.
    Space(WindowId, Box<TakenSpace>, u64),
    Folder(WindowId, TakenFolder),
    Bookmark {
        profile: String,
        node: Node,
        folder: Option<u64>,
        index: usize,
    },
    Tasks(String, Vec<(usize, hub::Task)>),
    Note {
        profile: String,
        /// The note's name, and whether it was a favourite.
        name: String,
        favorite: bool,
        from: PathBuf,
        to: PathBuf,
    },
}

/// "1 tab", "4 tabs".
pub(super) fn tabs_text(n: usize) -> String {
    if n == 1 {
        "1 tab".to_owned()
    } else {
        format!("{n} tabs")
    }
}

impl Browser {
    /// Put a closed tab on the reopen list. The oldest go past
    /// [`MAX_CLOSED`], but never part of the batch being closed.
    pub(super) fn remember_closed(&mut self, c: ClosedTab) {
        let batch = c.batch;
        self.closed.push(c);
        while self.closed.len() > MAX_CLOSED && self.closed[0].batch != batch {
            self.closed.remove(0);
        }
    }

    pub(super) fn next_batch(&mut self) -> u64 {
        self.batch += 1;
        self.batch
    }

    /// Say `text` with an Undo button that does `undo`.
    pub(super) fn toast_undo(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        text: &str,
        undo: Undo,
    ) {
        let id = self.next_batch();
        self.undos.push((id, undo));
        if self.undos.len() > KEEP {
            self.undos.remove(0);
        }
        let t = Value::String(text.to_owned());
        let a = json!({"label": "Undo", "cmd": "undo", "args": {"id": id}});
        engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
    }

    /// Close `tabs` of `window` in one go; those in a call stay. Returns how
    /// many closed and the batch to undo.
    pub(super) fn close_many(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tabs: &[TabId],
    ) -> (usize, u64) {
        let batch = self.next_batch();
        let Some(m) = self.windows.get_mut(&window) else {
            return (0, batch);
        };
        // Places first: each tab that goes moves the ones after it.
        let gone: Vec<(TabId, Place)> = tabs
            .iter()
            .filter(|t| !engine.is_in_call(**t))
            .filter_map(|t| Some((*t, m.place_of(*t)?)))
            .collect();
        for (t, _) in &gone {
            m.remove_tab(*t);
        }
        let n = gone.len();
        for (t, place) in gone {
            self.end_tab(engine, window, t, Some(place), batch);
        }
        if n > 0 {
            self.apply(engine, window);
        }
        (n, batch)
    }

    /// Close `tabs` and say so, with Undo. `text` is given the count.
    pub(super) fn close_with_undo(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tabs: &[TabId],
        text: impl Fn(usize) -> String,
    ) -> usize {
        let (n, batch) = self.close_many(engine, window, tabs);
        if n > 0 {
            self.toast_undo(engine, window, &text(n), Undo::Tabs(batch));
        }
        n
    }

    /// A tab already out of the model: onto the reopen list, view gone.
    pub(super) fn end_tab(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        tab: TabId,
        place: Option<Place>,
        batch: u64,
    ) {
        if let Ok(state) = engine.tab_state(tab) {
            self.remember_closed(ClosedTab {
                window,
                history: state.history,
                index: state.history_index,
                tab: place.map(|p| (tab, p)),
                batch,
            });
        }
        self.meta.remove(&tab);
        let _ = engine.close_tab(tab);
    }

    /// Delete a space and close its tabs, with Undo.
    pub(super) fn delete_space(&mut self, engine: &mut WebEngine, window: WindowId, id: u32) {
        let Some(m) = self.windows.get_mut(&window) else {
            return;
        };
        let tabs = m.workspace_tabs(id);
        if tabs.iter().any(|t| engine.is_in_call(*t)) {
            self.toast(
                engine,
                window,
                "A tab in this space is in a call: end it first",
            );
            return;
        }
        if m.workspaces.len() < 2 {
            self.toast(engine, window, "This is your only space");
            return;
        }
        let places: Vec<(TabId, Option<Place>)> =
            tabs.iter().map(|t| (*t, m.place_of(*t))).collect();
        let Some(taken) = m.take_space(id) else {
            return;
        };
        let batch = self.next_batch();
        for (t, place) in places {
            self.end_tab(engine, window, t, place, batch);
        }
        self.apply(engine, window);
        let text = format!(
            "Deleted “{}” with {}",
            taken.space.name,
            tabs_text(tabs.len())
        );
        self.toast_undo(
            engine,
            window,
            &text,
            Undo::Space(window, Box::new(taken), batch),
        );
    }

    /// Bring one closed tab's page back (asleep until shown); it is not in
    /// the model yet.
    fn revive(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        c: &ClosedTab,
        profile: Option<ProfileId>,
    ) -> Option<TabId> {
        let tab = engine
            .restore_tab(
                window,
                c.history.clone(),
                c.index,
                TabOptions {
                    background: true,
                    profile,
                    ..Default::default()
                },
            )
            .ok()?;
        self.meta.insert(tab, Meta::default());
        Some(tab)
    }

    /// Ctrl+Shift+T: the last closed tab goes back where it was. False when
    /// there is none.
    pub(super) fn reopen_last(&mut self, engine: &mut WebEngine, window: WindowId) -> bool {
        while let Some(c) = self.closed.pop() {
            let target = if self.windows.contains_key(&c.window) {
                c.window
            } else {
                window
            };
            // Its own space, if that is still there: and its own profile.
            let space = c.tab.as_ref().and_then(|(_, p)| p.space).filter(|id| {
                target == c.window
                    && self
                        .windows
                        .get(&target)
                        .is_some_and(|m| m.workspaces.iter().any(|w| w.id == *id))
            });
            let profile = self.space_profile(engine, target, space);
            let Some(tab) = self.revive(engine, target, &c, profile) else {
                continue; // a page that cannot come back: try the one before
            };
            if let Some(m) = self.windows.get_mut(&target) {
                match &c.tab {
                    Some((_, place)) if space.is_some() => {
                        m.put_at(tab, place);
                        m.activate(tab);
                    }
                    _ => m.add_tab(tab, false),
                }
            }
            self.apply(engine, target);
            engine.focus_tab(tab);
            return true;
        }
        false
    }

    /// The closed tabs of `batch` in `window`, off the reopen list.
    fn take_batch(&mut self, batch: u64) -> Vec<ClosedTab> {
        let (mut got, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.closed)
            .into_iter()
            .partition(|c| c.batch == batch);
        self.closed = rest;
        got.sort_by_key(|c| c.tab.as_ref().map(|(_, p)| (p.space, p.section, p.index)));
        got
    }

    /// Undo commands; `None` = not one of them.
    pub(super) fn run_undo(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        if cmd != "undo" {
            return None;
        }
        let id = v.get("id").and_then(Value::as_u64);
        let at = match id {
            Some(id) => self.undos.iter().position(|(i, _)| *i == id),
            None => self.undos.len().checked_sub(1),
        };
        let Some(i) = at else {
            return Some(false);
        };
        let (_, undo) = self.undos.remove(i);
        let gone = match undo {
            Undo::Tabs(batch) => self.undo_tabs(engine, batch),
            Undo::Space(w, taken, batch) => self.undo_space(engine, w, *taken, batch),
            Undo::Folder(w, taken) => {
                let back = self
                    .windows
                    .get_mut(&w)
                    .is_some_and(|m| m.put_folder(taken));
                self.dirty.insert(w);
                !back
            }
            Undo::Bookmark {
                profile,
                node,
                folder,
                index,
            } => {
                let store = self.stores.get(&profile);
                store.bookmarks.put_back(node, folder, index);
                store.bookmarks_dirty += 1;
                store.save();
                self.dirty.insert(window);
                self.refresh_library(engine, window);
                false
            }
            Undo::Tasks(profile, tasks) => {
                self.put_back_tasks(engine, window, &profile, tasks);
                false
            }
            Undo::Note {
                profile,
                name,
                favorite,
                from,
                to,
            } => !self.put_back_note(engine, window, &profile, &name, favorite, &from, &to),
        };
        if gone {
            self.toast(engine, window, "That could not be brought back");
        }
        Some(true)
    }

    /// True when nothing came back.
    fn undo_tabs(&mut self, engine: &mut WebEngine, batch: u64) -> bool {
        let mut back = None;
        for c in self.take_batch(batch) {
            let Some((_, place)) = &c.tab else { continue };
            if !self.windows.contains_key(&c.window) {
                continue;
            }
            let profile = self.space_profile(engine, c.window, place.space);
            let Some(t) = self.revive(engine, c.window, &c, profile) else {
                continue;
            };
            if let Some(m) = self.windows.get_mut(&c.window) {
                m.put_at(t, place);
            }
            back = Some(c.window);
        }
        if let Some(w) = back {
            self.apply(engine, w);
            self.dirty.insert(w);
        }
        back.is_none()
    }

    /// True when the space could not come back.
    fn undo_space(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        taken: TakenSpace,
        batch: u64,
    ) -> bool {
        if !self.windows.contains_key(&window) {
            return true;
        }
        let id = taken.space.id;
        let profile = self.profile_named(engine, &taken.space.profile);
        let mut new = HashMap::new();
        for c in self.take_batch(batch) {
            if let Some(t) = self.revive(engine, window, &c, profile)
                && let Some((old, _)) = c.tab
            {
                new.insert(old, t);
            }
        }
        if let Some(m) = self.windows.get_mut(&window) {
            m.put_space(taken, |t| new.get(&t).copied());
            m.switch_workspace(id);
        }
        self.apply(engine, window);
        self.dirty.insert(window);
        false
    }

    /// A private window closed: nothing of it stays on the reopen list.
    pub(super) fn forget_closed(&mut self, window: WindowId) {
        self.closed.retain(|c| c.window != window);
        self.undos.retain(|(_, u)| match u {
            Undo::Space(w, ..) | Undo::Folder(w, _) => *w != window,
            _ => true,
        });
    }
}
