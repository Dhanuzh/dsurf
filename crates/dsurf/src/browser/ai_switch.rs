//! One switch for everything that uses AI (Settings › AI Agent). Off, its
//! buttons are gone (the UI reads the `ai_off` setting), its commands do
//! nothing, and connected tools are refused.

use super::*;

/// True while AI is turned off.
pub(crate) fn off() -> bool {
    crate::prefs::with(|p| p.ai_off)
}

/// Commands that start AI work or open a screen made for it. Stopping,
/// answering and deleting stay possible.
fn is_ai(cmd: &str) -> bool {
    matches!(
        cmd,
        "toggle_agent"
            | "agent_warm"
            | "agent_ask"
            | "agent_summarize"
            | "agent_run"
            | "agent_resume"
            | "agent_compare_tabs"
            | "agent_test"
            | "agent_models_fetch"
            | "open_agents"
            | "open_work"
            | "work_start"
            | "work_watch"
            | "schedule_add"
            | "schedule_run"
            | "task_retry"
            | "task_resume"
            | "translate_page"
            | "recall_ask"
            | "fix_this"
            | "fix_errors"
            | "send_page"
            | "send_selection"
    )
}

impl Browser {
    /// Hold back `cmd` while AI is off. True when it was held back.
    pub(super) fn ai_held(&self, engine: &WebEngine, window: WindowId, cmd: &str) -> bool {
        if !is_ai(cmd) || !off() {
            return false;
        }
        if cmd != "agent_warm" {
            let t = Value::String("AI is turned off".to_owned());
            let a = json!({"label": "Settings", "cmd": "open_settings", "args": {"pane": "agent"}, "stay": 5000});
            engine.ui_execute(window, &format!("window.dsurf && dsurf.toast({t}, {a})"));
        }
        true
    }

    /// AI was just turned off: what runs stops, what asks is told no.
    pub(super) fn ai_stop_all(&mut self, engine: &mut WebEngine) {
        for c in self.agents.values() {
            c.store(true, Ordering::SeqCst);
        }
        for t in &mut self.tasks {
            t.cancel.store(true, Ordering::SeqCst);
            if let Some((_, tx)) = t.approval.take() {
                let _ = tx.send(false);
            }
        }
        for (_, tx) in std::mem::take(&mut self.approvals) {
            let _ = tx.send(false);
        }
        for (_, tx) in std::mem::take(&mut self.agent_questions) {
            let _ = tx.send(None);
        }
        if let Some((_, tx)) = self.doorbell.take() {
            let _ = tx.send(false);
        }
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        for w in ids {
            if matches!(
                engine.dock_page(w).as_deref(),
                Some("agent.html" | "work.html")
            ) {
                engine.dock_hide(w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn stopping_and_settings_stay_possible() {
        for c in ["agent_ask", "open_work", "translate_page", "schedule_run"] {
            assert!(super::is_ai(c), "{c}");
        }
        for c in [
            "agent_stop",
            "task_stop",
            "work_stop",
            "agent_provider",
            "agent_set_key",
            "schedule_remove",
            "new_tab",
        ] {
            assert!(!super::is_ai(c), "{c}");
        }
    }
}
