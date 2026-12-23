//! Saving files off the UI thread.
//!
//! History, page text, bookmarks and the session are rewritten a few
//! seconds after every page load. Big files (history is often several MB)
//! took long enough to write that the browser stuttered. The UI thread now
//! only serializes; one background thread compresses and writes, keeping
//! the latest version of each file (an older queued copy is skipped).
//! [`flush`] waits for pending writes (dsurf calls it before it quits).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Instant;

type Job = Box<dyn FnOnce() -> std::io::Result<()> + Send>;

struct Queue {
    /// Latest save job per file.
    pending: HashMap<PathBuf, Job>,
    /// Files being written right now.
    busy: usize,
}

struct Writer {
    queue: Mutex<Queue>,
    idle: Condvar,
    wake: Mutex<Sender<()>>,
}

fn writer() -> &'static Writer {
    static W: OnceLock<Writer> = OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = channel::<()>();
        let _ = std::thread::Builder::new()
            .name("dsurf-save".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    loop {
                        let w = writer();
                        let job = {
                            let mut q = w.queue.lock().unwrap_or_else(|e| e.into_inner());
                            let next = q.pending.keys().next().cloned();
                            next.and_then(|p| q.pending.remove(&p).map(|j| (p, j)))
                                .inspect(|_| q.busy += 1)
                        };
                        let Some((path, job)) = job else {
                            break;
                        };
                        if let Err(e) = job() {
                            failed(&path, &e);
                        }
                        let mut q = w.queue.lock().unwrap_or_else(|e| e.into_inner());
                        q.busy -= 1;
                        if q.pending.is_empty() && q.busy == 0 {
                            w.idle.notify_all();
                        }
                    }
                }
            });
        Writer {
            queue: Mutex::new(Queue {
                pending: HashMap::new(),
                busy: 0,
            }),
            idle: Condvar::new(),
            wake: Mutex::new(tx),
        }
    })
}

/// Write `bytes` (gzipped first when `gzip`) to `path` (via a temporary
/// file, so a crash never leaves half a file).
pub fn write_now(path: &Path, bytes: &[u8], gzip: bool) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let data = if gzip {
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gz.write_all(bytes)?;
        gz.finish()?
    } else {
        bytes.to_vec()
    };
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&data)?;
        // On disk before it replaces the old one: after a power cut the
        // file is the old text or the new one, never an empty one.
        f.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

/// Like [`write_now`], for the UI thread: the wait for the disk happens on
/// the background thread right after.
pub fn write_soon(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    let at = path.to_path_buf();
    save_with(path.with_extension("sync"), move || {
        // Gone or replaced meanwhile: then there is nothing to wait for.
        if let Ok(f) = std::fs::OpenOptions::new().write(true).open(at) {
            f.sync_all()?;
        }
        Ok(())
    });
    Ok(())
}

/// Write `bytes` to `path` now; a failure is told to the user.
pub fn save(path: &Path, bytes: &[u8]) {
    if let Err(e) = write_soon(path, bytes) {
        failed(path, &e);
    }
}

/// What a dsurf file holds, in the user's words.
fn what(path: &Path) -> &'static str {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match name.split('.').next().unwrap_or("") {
        "prefs" => "Your settings were",
        "session" => "Your open tabs were",
        "dsurf-bookmarks" => "Your bookmarks were",
        "dsurf-history" | "dsurf-page-text" => "Your history was",
        "dsurf-tasks" | "dsurf-task-lists" => "Your tasks were",
        "dsurf-notes" => "Your favourite notes were",
        "dsurf-chats" => "This chat was",
        "dsurf-tab-sets" => "Your saved tabs were",
        "calendars" => "Your calendars were",
        "routes" | "schedules" => "Your rules were",
        _ => "Some dsurf data was",
    }
}

/// Seconds between two warnings about files that could not be saved.
const WARN_EVERY: u64 = 60;

/// A save failed: log it and tell the user, at most once a minute (a full
/// disk fails every save).
pub fn failed(path: &Path, e: &std::io::Error) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    crate::log(&format!("dsurf: cannot save {}: {e}", path.display()));
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed().as_secs() < WARN_EVERY) {
            return;
        }
        *last = Some(Instant::now());
    }
    let text = format!("{} not saved: {}", what(path), reason(e));
    dsurf_engine_tauri::post_ui(move || {
        crate::browser::on_op(crate::agent_host::Op::Warn { text });
    });
}

/// Why a save failed, in plain words.
pub fn reason(e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::StorageFull => "the disk is full".into(),
        ErrorKind::PermissionDenied => "access to the file was denied".into(),
        ErrorKind::ReadOnlyFilesystem => "the disk is read-only".into(),
        ErrorKind::NotFound => "the folder is not there".into(),
        _ => e.to_string(),
    }
}

/// Queue `bytes` for `path`; returns at once.
pub fn write(path: PathBuf, bytes: Vec<u8>, gzip: bool) {
    let p = path.clone();
    save_with(path, move || write_now(&p, &bytes, gzip));
}

/// Queue a save of `path` done by `job` (replaces one still waiting).
pub fn save_with(path: PathBuf, job: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
    let w = writer();
    w.queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pending
        .insert(path, Box::new(job));
    let _ = w.wake.lock().unwrap_or_else(|e| e.into_inner()).send(());
}

/// Wait until every queued file is on disk (at most `secs` seconds).
pub fn flush(secs: u64) {
    let w = writer();
    let q = w.queue.lock().unwrap_or_else(|e| e.into_inner());
    let _ = w
        .idle
        .wait_timeout_while(q, std::time::Duration::from_secs(secs), |q| {
            !q.pending.is_empty() || q.busy > 0
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latest_version_lands_and_flush_waits() {
        let dir = std::env::temp_dir().join(format!("dsurf-bgwrite-{}", std::process::id()));
        let plain = dir.join("a.json");
        let packed = dir.join("b.json.gz");
        for n in 0..50 {
            write(plain.clone(), format!("{{\"n\":{n}}}").into_bytes(), false);
        }
        write(packed.clone(), b"hello hello hello".to_vec(), true);
        flush(10);
        assert_eq!(std::fs::read_to_string(&plain).unwrap(), "{\"n\":49}");
        let gz = std::fs::read(&packed).unwrap();
        let mut out = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut out)
            .unwrap();
        assert_eq!(out, "hello hello hello");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Saving again while the disk still works on the last save must neither
    /// fail nor leave half a file (Windows refuses some renames then).
    #[test]
    fn saves_in_a_row_never_fail_or_leave_half_a_file() {
        let dir = std::env::temp_dir().join(format!("dsurf-bgwrite-soon-{}", std::process::id()));
        let at = dir.join("c.json");
        for n in 0..300 {
            let text = format!("{{\"n\":{n},\"pad\":\"{}\"}}", "x".repeat(20_000));
            write_soon(&at, text.as_bytes()).unwrap();
            assert_eq!(std::fs::read_to_string(&at).unwrap(), text);
        }
        flush(10);
        assert!(
            std::fs::read_to_string(&at)
                .unwrap()
                .starts_with("{\"n\":299,")
        );
        assert!(!at.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
