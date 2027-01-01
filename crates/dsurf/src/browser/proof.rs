//! Seeing what the coding agent did: pictures of a local site before and
//! after its run, its attempts next to each other, its questions answered
//! here or in the terminal, and its session carried between the two.

use super::*;

/// A picture that did not come out must not hold a run up.
const MAX_SHOT: usize = 8_000_000;

/// A run on a local site, for the picture before and after.
pub(super) struct Proof {
    tab: TabId,
    url: String,
    before: Option<String>,
    after: Option<String>,
    /// The page was loaded again to look for a change.
    reloaded: bool,
}

/// A session id dcode-ai could have made (it goes into a command line).
fn session_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// `dcode-ai --resume …` in `folder`, for a terminal.
fn resume_line(folder: &str, id: &str, wsl: bool) -> String {
    if folder.is_empty() {
        return format!("dcode-ai --resume {id}");
    }
    if wsl || !cfg!(windows) {
        let f = project::unix_path(folder).replace('\'', r"'\''");
        format!("cd '{f}' && dcode-ai --resume {id}")
    } else {
        format!(
            "cd '{}'; dcode-ai --resume {id}",
            project::windows_path(folder).replace('\'', "''")
        )
    }
}

impl Browser {
    /// A run starts in `window`: picture the local site it is about.
    pub(super) fn proof_start(&mut self, engine: &mut WebEngine, window: WindowId, tab: TabId) {
        self.proofs.remove(&window);
        if !self.dev.contains_key(&tab) {
            return;
        }
        let Ok(url) = engine.tab_state(tab).map(|s| s.current().url.clone()) else {
            return;
        };
        self.proofs.insert(
            window,
            Proof {
                tab,
                url,
                before: None,
                after: None,
                reloaded: false,
            },
        );
        self.proof_shot(engine, window, tab, false);
    }

    fn proof_shot(&mut self, engine: &mut WebEngine, window: WindowId, tab: TabId, after: bool) {
        let args = json!({"format": "jpeg", "quality": 80});
        if let Ok(call) = engine.devtools_call(tab, "Page.captureScreenshot", args) {
            self.proof_calls.insert(call, (window, after));
        }
    }

    /// The run ended: picture the site again once it had time to update.
    pub(super) fn proof_end(&self, window: WindowId) {
        if self.proofs.get(&window).is_some_and(|p| p.before.is_some()) {
            later(window, "proof_look", 1500);
        }
    }

    pub(super) fn proof_picture(
        &mut self,
        engine: &mut WebEngine,
        (window, after): (WindowId, bool),
        result: &std::result::Result<Value, String>,
    ) {
        let data = result
            .as_ref()
            .ok()
            .and_then(|r| r["data"].as_str())
            .filter(|d| d.len() < MAX_SHOT)
            .map(str::to_owned);
        let (Some(p), Some(data)) = (self.proofs.get_mut(&window), data) else {
            return;
        };
        if !after {
            p.before = Some(data);
            return;
        }
        if p.before.as_ref() == Some(&data) {
            // No change to see: maybe the site does not update by itself.
            if p.reloaded {
                self.proofs.remove(&window);
            } else {
                p.reloaded = true;
                let _ = engine.reload(p.tab, true);
                later(window, "proof_look", 2500);
            }
            return;
        }
        p.after = Some(data);
        engine.dock_execute(window, "window.dsurf && dsurf.proof && dsurf.proof()");
    }

    /// Show `urls` (this computer's) next to each other. Answers how many.
    pub(super) fn show_attempts(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        urls: &[String],
    ) -> usize {
        let mut tabs = Vec::new();
        for u in urls.iter().filter(|u| dev::is_dev_url(u)).take(4) {
            tabs.extend(self.open_tab(engine, window, u, true));
        }
        if tabs.len() > 1
            && let Some(m) = self.windows.get_mut(&window)
            && m.split(&tabs)
        {
            self.apply(engine, window);
        }
        self.dirty.insert(window);
        tabs.len()
    }

    /// A question of a dcode-ai in a terminal, shown here too; whoever
    /// answers first decides.
    pub(super) fn client_approval(
        &mut self,
        engine: &mut WebEngine,
        id: String,
        who: &str,
        why: String,
        reply: Sender<bool>,
    ) {
        // Another question is open here: that one goes first, and this one
        // is still asked in the terminal.
        let Some(w) = self
            .user_window()
            .filter(|w| !self.approvals.contains_key(w))
        else {
            return;
        };
        self.approvals.insert(w, reply);
        self.approval_why.insert(w, (who.to_owned(), why));
        self.client_asks.insert(w, id);
        // No window is raised: the user may be typing in the terminal.
        let _ = engine;
        self.dirty.insert(w);
    }

    /// Answered in the terminal, or its program is gone.
    pub(super) fn client_approval_over(&mut self, id: &str) {
        let Some(w) = self
            .client_asks
            .iter()
            .find(|(_, i)| *i == id)
            .map(|(w, _)| *w)
        else {
            return;
        };
        self.client_asks.remove(&w);
        self.approvals.remove(&w);
        self.approval_why.remove(&w);
        self.dirty.insert(w);
    }

    /// Something else needs `window`'s card: the terminal's question goes on
    /// there only. It gets no answer from here, which is not a "no".
    pub(super) fn yield_card(&mut self, window: WindowId) {
        if self.client_asks.remove(&window).is_some() {
            self.approvals.remove(&window);
            self.approval_why.remove(&window);
        }
    }

    /// Commands of this part; `None` = another command.
    pub(super) fn run_proof(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        Some(match cmd {
            "proof_look" => {
                if let Some(tab) = self.proofs.get(&window).map(|p| p.tab) {
                    self.proof_shot(engine, window, tab, true);
                }
                false
            }
            "proof_page" => {
                if self.proofs.get(&window).is_none_or(|p| p.after.is_none()) {
                    self.toast(engine, window, "No before and after to show yet");
                    return Some(false);
                }
                self.open_page_tab(engine, window, "proof.html");
                self.push_proof(engine, window);
                false
            }
            "proof_ready" => {
                self.push_state(engine, window);
                self.push_proof(engine, window);
                false
            }
            // The panel's session goes on in a terminal. Only one program
            // may have it open, so the panel lets go of it.
            "session_to_terminal" => {
                let Some((id, folder, wsl)) = crate::acp::session_of(window) else {
                    self.toast(engine, window, "No dcode-ai session in this panel yet");
                    return Some(false);
                };
                if !session_ok(&id) || self.agents.contains_key(&window) {
                    self.toast(engine, window, "Wait until dcode-ai has finished");
                    return Some(false);
                }
                crate::acp::forget(window);
                self.copy_to_clipboard(
                    engine,
                    window,
                    &resume_line(&folder, &id, wsl),
                    "Copied. Paste it in a terminal to go on there",
                );
                false
            }
            "session_from_terminal" => {
                let folder = self.project_of(window);
                let Some(id) = self.terminal_session(&folder) else {
                    return Some(false);
                };
                crate::acp::forget(window);
                crate::acp::resume_next(window, id);
                self.toast(
                    engine,
                    window,
                    "Your next message goes on with the terminal's session",
                );
                false
            }
            "space_test_logins" => {
                let id = v
                    .get("workspace")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .or_else(|| self.windows.get(&window).map(|m| m.workspace().id))?;
                let name = self
                    .windows
                    .get(&window)?
                    .workspaces
                    .iter()
                    .find(|w| w.id == id)?
                    .name
                    .clone();
                let name = format!("{name} test");
                let known = |n: &str| {
                    crate::prefs::with(|p| {
                        p.profiles
                            .iter()
                            .find(|x| x.name == n)
                            .map(|x| x.id.clone())
                    })
                };
                if known(&name).is_none() {
                    self.run(
                        engine,
                        window,
                        "profile_new",
                        &json!({"cmd": "profile_new", "name": name, "icon": "ph:flask", "color": "#f2a541"}),
                    );
                }
                let profile = known(&name)?;
                self.run(
                    engine,
                    window,
                    "set_workspace_profile",
                    &json!({"cmd": "set_workspace_profile", "workspace": id, "profile": profile}),
                );
                true
            }
            _ => return None,
        })
    }

    /// The session a terminal's dcode-ai has in `folder`.
    pub(super) fn terminal_session(&self, folder: &str) -> Option<String> {
        if folder.is_empty() {
            return None;
        }
        self.terminal_sessions
            .get(&project::unix_path(folder))
            .filter(|id| session_ok(id))
            .cloned()
    }

    fn push_proof(&self, engine: &WebEngine, window: WindowId) {
        let Some(p) = self.proofs.get(&window) else {
            return;
        };
        let data = json!({"before": p.before, "after": p.after, "url": p.url});
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.proof && dsurf.proof({data})"),
        );
    }
}

/// Run `cmd` in `window` after `ms`.
fn later(window: WindowId, cmd: &'static str, ms: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms));
        super::on_command(window, json!({ "cmd": cmd }).to_string());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_session_id_reaches_a_command_line() {
        assert!(session_ok("session-1793474746604452-3"));
        for no in ["", "a b", "x; rm -rf ~", "$(id)", "a/../b"] {
            assert!(!session_ok(no), "{no}");
        }
        assert_eq!(
            resume_line(r"D:\it's here", "s-1", true),
            r"cd '/mnt/d/it'\''s here' && dcode-ai --resume s-1"
        );
        assert_eq!(resume_line("", "s-1", true), "dcode-ai --resume s-1");
    }
}
