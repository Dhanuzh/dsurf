//! Saving files off the UI thread.
//!
//! History, page text, bookmarks and the session are rewritten a few
//! seconds after every page load. Big files (history is often several MB)
//! took long enough to write that the browser stuttered. The UI thread now
//! only serializes; one background thread compresses and writes, keeping
//! the latest version of each file (an older queued copy is skipped).
//! [`flush`] waits for pending writes (dsurf calls it before it quits).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Condvar, Mutex, OnceLock};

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
                            eprintln!("dsurf: cannot save {}: {e}", path.display());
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
pub fn write_now(path: &std::path::Path, bytes: &[u8], gzip: bool) -> std::io::Result<()> {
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
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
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
}
