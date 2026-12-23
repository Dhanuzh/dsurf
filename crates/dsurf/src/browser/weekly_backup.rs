//! The weekly backup: an encrypted copy of everything `backup` holds,
//! written to a folder the user picked, without asking again. A failed one
//! is told, shown in Settings, and tried again an hour later.

use super::*;
use crate::prefs;

const EVERY_SECS: u64 = 7 * 86_400;
const RETRY_SECS: u64 = 3_600;

/// Characters a backup password needs.
const MIN_PASSWORD: usize = 8;

impl Browser {
    /// Heartbeat: write the backup when a week has passed.
    pub(super) fn backup_tick(&mut self) {
        let (dir, at) = prefs::with(|p| (p.backup_dir.clone(), p.backup_at));
        let now = now_secs();
        if dir.is_empty()
            || now.saturating_sub(at) < EVERY_SECS
            || now.saturating_sub(self.backup_tried) < RETRY_SECS
        {
            return;
        }
        self.start_backup();
    }

    /// Write the backup off the UI thread; `Op::BackupDone` tells the end.
    fn start_backup(&mut self) {
        let Some(root) = crate::profile_root() else {
            return;
        };
        if std::mem::replace(&mut self.backup_running, true) {
            return;
        }
        self.backup_tried = now_secs();
        self.save_history();
        let dir = PathBuf::from(prefs::with(|p| p.backup_dir.clone()));
        std::thread::spawn(move || {
            crate::bgwrite::flush(5);
            let password = crate::vault::backup_password().unwrap_or_default();
            let result = crate::backup::auto(root, &notes_folder(), &dir, &password)
                .map_err(|e| crate::bgwrite::reason(&e));
            dsurf_engine_tauri::post_ui(move || on_op(Op::BackupDone { result }));
        });
    }

    pub(super) fn on_backup_done(&mut self, engine: &mut WebEngine, result: Result<usize, String>) {
        self.backup_running = false;
        let text = match &result {
            Ok(n) => {
                log(&format!("dsurf: weekly backup of {n} files written"));
                prefs::update(|p| {
                    p.backup_at = now_secs();
                    p.backup_error.clear();
                });
                // Only the one asked for is worth a message.
                std::mem::take(&mut self.backup_asked)
                    .then(|| format!("Backed up {n} files and checked the backup"))
            }
            Err(e) => {
                log(&format!("dsurf: weekly backup failed: {e}"));
                self.backup_asked = false;
                prefs::update(|p| p.backup_error.clone_from(e));
                Some(format!("The weekly backup failed: {e}"))
            }
        };
        if let Some(text) = text
            && let Some(w) = self.user_window().or_else(|| self.main_window())
        {
            self.toast(engine, w, &text);
        }
        self.refresh_settings(engine);
    }

    /// After a restore at this start: say how it went.
    pub(super) fn tell_restored(&self, engine: &WebEngine, window: WindowId) {
        if prefs::UNREADABLE.swap(false, Ordering::Relaxed) {
            self.toast(
                engine,
                window,
                "Your settings file was damaged, so dsurf started with default settings (the old file is prefs.json.bad)",
            );
        }
        let done = crate::backup::RESTORED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        let text = match done {
            None => return,
            Some((n, 0)) => format!("Restored {n} files from your backup"),
            Some((n, bad)) => format!(
                "Restored {n} files; {bad} could not be written. Your backup file still has them"
            ),
        };
        self.toast(engine, window, &text);
    }

    pub(super) fn run_backup(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim();
        match cmd {
            // Turn the weekly backup on: a folder and a password.
            "backup_weekly_on" => {
                let dir = PathBuf::from(s("dir").trim_matches('"'));
                let password = v.get("password").and_then(Value::as_str).unwrap_or("");
                let had = crate::vault::backup_password().is_some();
                let wrong = if !dir.is_absolute() {
                    Some("Paste the whole path of the folder".to_owned())
                } else if password.is_empty() && !had {
                    Some("The weekly backup needs a password".to_owned())
                } else if !password.is_empty() && password.chars().count() < MIN_PASSWORD {
                    Some(format!("Use at least {MIN_PASSWORD} characters"))
                } else if let Err(e) = std::fs::create_dir_all(&dir) {
                    Some(format!(
                        "That folder does not work: {}",
                        crate::bgwrite::reason(&e)
                    ))
                } else if !password.is_empty() && !crate::vault::set_backup_password(Some(password))
                {
                    Some("Could not store the password in the keychain".to_owned())
                } else {
                    None
                };
                if let Some(text) = wrong {
                    self.toast(engine, window, &text);
                    return Some(false);
                }
                prefs::update(|p| p.backup_dir = dir.to_string_lossy().into_owned());
                self.backup_asked = true;
                self.start_backup();
                self.refresh_settings(engine);
            }
            "backup_weekly_now" => {
                self.backup_asked = true;
                self.start_backup();
            }
            "backup_weekly_off" => {
                prefs::update(|p| {
                    p.backup_dir.clear();
                    p.backup_at = 0;
                    p.backup_error.clear();
                });
                crate::vault::set_backup_password(None);
                self.toast(engine, window, "Weekly backup off (its files stay)");
                self.refresh_settings(engine);
            }
            _ => return None,
        }
        Some(false)
    }
}
