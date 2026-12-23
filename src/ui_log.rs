//! Local-only per-session diagnostics. Never log authorization tokens or URLs.
use std::{fs::{self, OpenOptions}, io::Write, os::unix::fs::{OpenOptionsExt, PermissionsExt}, path::{Path, PathBuf}, process, sync::{OnceLock, atomic::{AtomicBool, Ordering}}, time::{SystemTime, UNIX_EPOCH}};
static LOG: OnceLock<PathBuf> = OnceLock::new();
static CAPPED: AtomicBool = AtomicBool::new(false);
const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() }
pub fn create() -> Result<PathBuf, String> {
    let dir = super::state_dir().join("logs");
    fs::create_dir_all(&dir).map_err(super::err)?;
    // The directory belongs to the desktop user; log contents are private.
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(super::err)?;
    let path = dir.join(format!("ui-{}-{}.log", now(), process::id()));
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(super::err)?;
    Ok(path)
}
pub fn write(path: &Path, level: &str, msg: &str, force: bool) {
    let result = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().append(true).open(path)?;
        let size = f.metadata()?.len();
        if !force && size >= MAX_LOG_BYTES {
            if !CAPPED.swap(true, Ordering::Relaxed) { f.write_all(b"Detailed log size limit reached; errors and final exit will still be recorded.\n")?; }
            return Ok(());
        }
        // Escape control characters and bound individual messages, even on malformed requests.
        let message: String = msg.chars().take(4096).flat_map(char::escape_default).collect();
        let line = format!("{} pid={} {} {}\n", now(), process::id(), level, message);
        f.write_all(line.as_bytes())?;
        if force { f.sync_data()?; }
        Ok(())
    })();
    if let Err(e) = result { eprintln!("Could not write UI log: {e}"); }
}
pub fn install(path: PathBuf) {
    let _ = LOG.set(path);
    std::panic::set_hook(Box::new(|info| {
        record("PANIC", &format!("{info}\n{}", std::backtrace::Backtrace::force_capture()), true);
    }));
}
pub fn record(level: &str, msg: &str, force: bool) {
    if let Some(path) = LOG.get() { write(path, level, msg, force); }
}
