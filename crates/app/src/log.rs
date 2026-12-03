//! Opt-in diagnostic log. Never pass typed text to it.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static ENABLED: AtomicBool = AtomicBool::new(false);
static PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn init(path: PathBuf, enabled: bool) {
    *PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(path);
    set_enabled(enabled);
}

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn log(msg: &str) {
    if cfg!(debug_assertions) {
        eprintln!("{msg}");
    }
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(path) = PATH.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}
