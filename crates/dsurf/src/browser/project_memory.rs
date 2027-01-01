//! What a project should remember, as plain files in its code folder, read
//! and written here and by dcode-ai: notes, tasks and decisions.

use super::*;

/// The folder inside the project.
const DIR: &str = ".dcode-ai/project";
const FILES: [&str; 3] = ["notes", "tasks", "decisions"];
const MAX: usize = 200_000;

/// `folder`'s file `name` as this system opens it. A folder inside WSL is
/// reached only through its `\\wsl.localhost` name.
fn file(folder: &str, name: &str) -> Option<PathBuf> {
    if !FILES.contains(&name) {
        return None;
    }
    let base = if cfg!(windows) {
        project::windows_path(folder)
    } else {
        folder.to_owned()
    };
    let base = PathBuf::from(base);
    (base.is_absolute() && base.is_dir()).then(|| base.join(DIR).join(format!("{name}.md")))
}

/// Write `text` unless the file is no longer what the page showed.
fn save(path: &std::path::Path, was: &str, text: &str) -> std::result::Result<(), String> {
    let now = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    if now.replace("\r\n", "\n") != was {
        return Err("changed".into());
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

impl Browser {
    pub(super) fn run_project_memory(
        &mut self,
        engine: &mut WebEngine,
        window: WindowId,
        cmd: &str,
        v: &Value,
    ) -> Option<bool> {
        match cmd {
            "project_page" => {
                if self.project_of(window).is_empty() {
                    self.toast(engine, window, "Link this space to a code folder first");
                    return Some(false);
                }
                self.open_page_tab(engine, window, "project.html");
                self.push_project(engine, window, false);
            }
            "project_ready" => {
                self.push_state(engine, window);
                self.push_project(engine, window, false);
            }
            "project_save" => {
                let folder = self.project_of(window);
                // The page may still show another space's project.
                if folder != vs(v, "folder") {
                    return Some(false);
                }
                let text = vs(v, "text");
                let done = match file(&folder, &vs(v, "file")) {
                    Some(_) if text.len() > MAX => Err("too long".to_owned()),
                    Some(p) => save(&p, &vs(v, "was"), &text),
                    None => Err("the folder cannot be opened from here".to_owned()),
                };
                match done {
                    Ok(()) => self.push_project(engine, window, false),
                    Err(e) if e == "changed" => {
                        self.toast(
                            engine,
                            window,
                            "dcode-ai or another program changed this file; your text is still here, below the new one",
                        );
                        self.push_project(engine, window, true);
                    }
                    Err(e) => self.toast(engine, window, &format!("Not saved: {e}")),
                }
            }
            _ => return None,
        }
        Some(false)
    }

    fn push_project(&self, engine: &WebEngine, window: WindowId, merge: bool) {
        let folder = self.project_of(window);
        let files: serde_json::Map<String, Value> = FILES
            .iter()
            .map(|f| {
                let t = file(&folder, f).and_then(|p| std::fs::read_to_string(p).ok());
                let t = t.unwrap_or_default().replace("\r\n", "\n");
                ((*f).to_owned(), json!(t))
            })
            .collect();
        let d = json!({
            "folder": folder, "files": files, "merge": merge,
            "ok": file(&folder, FILES[0]).is_some(),
        });
        engine.dock_execute(
            window,
            &format!("window.dsurf && dsurf.project && dsurf.project({d})"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changed_elsewhere_is_not_overwritten() {
        let d = std::env::temp_dir().join(format!("dsurf-project-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let folder = d.to_string_lossy().into_owned();
        assert!(file(&folder, "../../x").is_none());
        assert!(file("relative", "notes").is_none());
        let p = file(&folder, "notes").unwrap();
        save(&p, "", "one").unwrap();
        save(&p, "one", "two").unwrap();
        assert_eq!(save(&p, "one", "three"), Err("changed".into()));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&d);
    }
}
