//! Locked spaces: a space that opens only after Windows Hello, and locks
//! again as soon as another space is shown. It hides the space from people
//! at this computer; it does not encrypt anything.

use super::*;

impl Browser {
    fn closed_space(&self, window: WindowId, w: &dsurf_tabs::model::Workspace) -> bool {
        w.locked && !self.open_locked.contains(&(window, w.id))
    }

    /// Whether `tab` is in a locked space nobody opened: its name and
    /// address are not shown anywhere.
    pub(super) fn hidden_tab(&self, tab: TabId) -> bool {
        self.windows.iter().any(|(win, m)| {
            m.workspaces
                .iter()
                .any(|w| self.closed_space(*win, w) && w.contains(tab))
        })
    }

    pub(super) fn space_closed(&self, window: WindowId, w: &dsurf_tabs::model::Workspace) -> bool {
        self.closed_space(window, w)
    }

    /// Before `window` shows its space: a locked one is left again, and the
    /// system asks who is there. Every way into a space ends here.
    pub(super) fn guard_space(&mut self, engine: &mut WebEngine, window: WindowId, ask: bool) {
        let Some(m) = self.windows.get(&window) else {
            return;
        };
        let cur = m.workspace().id;
        if !self.closed_space(window, m.workspace()) {
            // Left a locked space that was open: it locks again.
            if let Some(last) = self.last_space.insert(window, cur)
                && last != cur
            {
                self.open_locked.remove(&(window, last));
            }
            return;
        }
        let back = self
            .last_space
            .get(&window)
            .and_then(|id| m.workspaces.iter().find(|w| w.id == *id))
            .filter(|w| !self.closed_space(window, w))
            .or_else(|| m.workspaces.iter().find(|w| !self.closed_space(window, w)))
            .map(|w| w.id);
        let name = m.workspace().name.clone();
        let m = self.windows.get_mut(&window).expect("window");
        let back = back.unwrap_or_else(|| m.add_workspace("Space", "ph:circle"));
        m.switch_workspace(back);
        self.last_space.insert(window, back);
        self.dirty.insert(window);
        if ask {
            self.ask_who(
                engine,
                window,
                cur,
                &format!("Open the space “{name}”"),
                false,
            );
        }
    }

    /// Ask the system who is there; the answer comes as an [`Op`], which no
    /// page can send.
    fn ask_who(
        &mut self,
        engine: &WebEngine,
        window: WindowId,
        space: u32,
        why: &str,
        toggle: bool,
    ) {
        if self.asking_who {
            return;
        }
        self.asking_who = true;
        let hwnd = engine.native_window_handle(window);
        let why = why.to_owned();
        std::thread::spawn(move || {
            let answer = verify(hwnd, &why);
            crate::agent_host::post(Op::SpaceAnswer {
                window,
                space,
                toggle,
                answer,
            });
        });
    }

    pub(super) fn space_answer(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        space: u32,
        toggle: bool,
        answer: Answer,
    ) {
        self.asking_who = false;
        let Some((locked, name)) = self.windows.get(&window).and_then(|m| {
            let w = m.workspaces.iter().find(|w| w.id == space)?;
            Some((w.locked, w.name.clone()))
        }) else {
            return;
        };
        match answer {
            Answer::No => return,
            Answer::NotSetUp if !locked => {
                self.toast(
                    engine,
                    window,
                    "Set up Windows Hello or a PIN first (Windows Settings › Accounts)",
                );
                return;
            }
            // Hello was taken off this computer: nothing can ask any more,
            // and the tabs must not be lost.
            Answer::NotSetUp | Answer::Yes => {}
        }
        if toggle {
            // The same space in another window locks with it.
            for m in self.windows.values_mut() {
                if m.workspaces.iter().any(|w| w.id == space && w.name == name) {
                    m.set_locked(space, !locked);
                }
            }
            self.open_locked.insert((window, space));
            self.toast(
                engine,
                window,
                if locked {
                    "This space opens without asking again"
                } else {
                    "Locked: it closes when you go to another space"
                },
            );
            self.dirty.extend(self.windows.keys());
            crate::schedule_session_save();
            return;
        }
        self.open_locked.insert((window, space));
        if let Some(m) = self.windows.get_mut(&window) {
            m.switch_workspace(space);
            self.apply(engine, window);
        }
    }

    pub(super) fn run_space_lock(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        if cmd != "space_lock" {
            return None;
        }
        let id = v["workspace"]
            .as_u64()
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
        self.ask_who(
            engine,
            window,
            id,
            &format!("Change the lock of the space “{name}”"),
            true,
        );
        Some(false)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    Yes,
    #[cfg_attr(not(windows), allow(dead_code))]
    No,
    /// This computer has no way to ask.
    NotSetUp,
}

#[cfg(windows)]
fn verify(hwnd: Option<isize>, why: &str) -> Answer {
    use windows::Security::Credentials::UI::{
        UserConsentVerificationResult as R, UserConsentVerifier,
        UserConsentVerifierAvailability as A,
    };
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
    use windows::core::HSTRING;
    use windows_future::IAsyncOperation;

    // The selftest answers for itself (see `caught`).
    if caught(&format!("verify {why}")) {
        return Answer::Yes;
    }
    let run = || -> windows::core::Result<Answer> {
        if UserConsentVerifier::CheckAvailabilityAsync()?.join()? != A::Available {
            return Ok(Answer::NotSetUp);
        }
        let hwnd = HWND(hwnd.unwrap_or(0) as *mut core::ffi::c_void);
        let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        // SAFETY: `hwnd` is a window of this process, or none.
        let op: IAsyncOperation<R> =
            unsafe { interop.RequestVerificationForWindowAsync(hwnd, &HSTRING::from(why)) }?;
        Ok(if op.join()? == R::Verified {
            Answer::Yes
        } else {
            Answer::No
        })
    };
    run().unwrap_or_else(|e| {
        log(&format!("dsurf: Windows Hello: {e}"));
        Answer::No
    })
}

#[cfg(not(windows))]
fn verify(_hwnd: Option<isize>, why: &str) -> Answer {
    if caught(&format!("verify {why}")) {
        return Answer::Yes;
    }
    Answer::NotSetUp
}
