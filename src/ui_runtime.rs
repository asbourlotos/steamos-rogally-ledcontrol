//! Supervise the web UI separately from the installed lighting service.
use std::{env, io, net::TcpStream, os::unix::process::{CommandExt, ExitStatusExt}, path::PathBuf, process::{Child, Command, Stdio}, sync::{Arc, atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering}}, thread, time::{Duration, Instant}};
use super::{Res, err, ui_log, admin};
static STOP: AtomicI32 = AtomicI32::new(0);
static REQUESTS: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static HARDWARE: AtomicBool = AtomicBool::new(false);
const MAX_CONNECTIONS: usize = 8;
unsafe extern "C" {
    fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
    fn kill(pid: i32, sig: i32) -> i32;
}
extern "C" fn stop(sig: i32) { STOP.store(sig, Ordering::Relaxed); }
pub fn supervise(demo: bool, no_open: bool) -> Res<String> {
    if unsafe { super::geteuid() } == 0 { return Err("Do not run the browser UI as root.".into()); }
    let path = ui_log::create()?;
    ui_log::write(&path, "INFO", &format!("Ally RGB {} supervisor started (demo={demo})", env!("CARGO_PKG_VERSION")), true);
    unsafe { signal(2, stop); signal(15, stop); signal(1, stop); }
    let mut cmd = Command::new(env::current_exe().map_err(err)?);
    cmd.arg("ui-server").arg(&path).process_group(0);
    if demo { cmd.arg("--demo"); }
    if no_open { cmd.arg("--no-open"); }
    let mut child = cmd.spawn().map_err(|e| {
        ui_log::write(&path, "ERROR", &format!("Server launch failed: {e}"), true);
        err(e)
    })?;
    let group = -(child.id() as i32);
    let mut stopping = None;
    loop {
        let sig = STOP.load(Ordering::Relaxed);
        if sig != 0 && stopping.is_none() {
            ui_log::write(&path, "INFO", &format!("User/OS requested shutdown (signal {sig})"), true);
            unsafe { kill(group, 15); }
            stopping = Some(Instant::now());
        }
        if let Some(status) = child.try_wait().map_err(err)? {
            // Terminate any leftover CLI child in the server's isolated process group.
            unsafe { kill(group, 15); }
            let requested = stopping.is_some();
            let msg = format!("Server exited: code={:?}, signal={:?}, requested_shutdown={requested}", status.code(), status.signal());
            ui_log::write(&path, if requested || status.success() {"INFO"} else {"ERROR"}, &msg, true);
            if requested || status.success() { return Ok(String::new()); }
            return Err(format!("{msg}. Diagnostic log: {}", path.display()));
        }
        if stopping.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            unsafe { kill(group, 9); }
        }
        thread::sleep(Duration::from_millis(100));
    }
}
struct Connection;
impl Drop for Connection { fn drop(&mut self) { ACTIVE.fetch_sub(1, Ordering::SeqCst); } }
pub fn run(path: PathBuf, demo: bool, no_open: bool) -> Res<String> {
    ui_log::install(path.clone());
    ui_log::record("INFO", &format!("UI server started, model={}, kernel={}", super::model(), super::read("/proc/sys/kernel/osrelease").unwrap_or_default()), true);
    let r = super::serve(demo, no_open, &path);
    if let Err(e) = &r { ui_log::record("ERROR", &format!("Server failed: {e}"), true); }
    r.map(|_| String::new())
}
pub fn accept(mut stream: TcpStream, host: Arc<str>, tok: Arc<str>, demo: bool) {
    if ACTIVE.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
        let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
        let _ = super::response(&mut stream, "503 Service Unavailable", "application/json", r#"{"error":"UI server busy; retry shortly"}"#);
        ui_log::record("WARN", "Connection limit reached", false);
        return;
    }
    let guard = Connection;
    let id = REQUESTS.fetch_add(1, Ordering::Relaxed) + 1;
    let res = thread::Builder::new().name(format!("http-{id}")).spawn(move || {
        let _guard = guard;
        let start = Instant::now();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::handle_http(&mut stream, &host, &tok, demo, id)));
        match r {
            Ok(Ok(())) => ui_log::record("INFO", &format!("request {id} finished in {}ms", start.elapsed().as_millis()), false),
            Ok(Err(e)) => ui_log::record("WARN", &format!("request {id} I/O: {e} after {}ms", start.elapsed().as_millis()), false),
            Err(_) => {
                ui_log::record("ERROR", &format!("request {id} panicked; server remains available"), true);
                let _ = super::response(&mut stream, "500 Internal Server Error", "application/json", r#"{"error":"Internal UI error; see diagnostic log"}"#);
            }
        }
    });
    if let Err(e) = res { ui_log::record("ERROR", &format!("Cannot start request worker: {e}"), true); }
}
pub fn heartbeat() {
    ui_log::record("INFO", &format!("heartbeat requests={} active={} hardware_busy={}", REQUESTS.load(Ordering::Relaxed), ACTIVE.load(Ordering::Relaxed), HARDWARE.load(Ordering::Relaxed)), false);
}
// Only one hardware subprocess at a time. A timed-out kernel operation keeps
// its lease until reaped; don't stack competing HID or sysfs writes.
struct Hardware;
impl Drop for Hardware { fn drop(&mut self) { HARDWARE.store(false, Ordering::Release); } }
pub fn invoke(a: &[&str]) -> Res<String> {
    if HARDWARE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Relaxed).is_err() {
        return Err("Hardware operation already running. Try refreshing shortly.".into());
    }
    let lease = Hardware;
    let name = a.first().copied().unwrap_or("unknown");
    if admin::is_ui_action(name) {
        let (mut cmd,terminal)=admin::ui_command(a)?;
        ui_log::record("INFO",&format!("Admin action {name} requested; OS authentication"),false);
        let child=cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e|format!("Cannot open authentication: {e}. In Desktop Mode use the terminal authentication option."))?;
        let result=wait_child(child,name,Duration::from_secs(150),lease);
        return if terminal {result.map(|_|"Authentication terminal closed. Check the refreshed profile and permission status.".to_owned())} else {result.map_err(|e|format!("{e}. If an authentication prompt is unavailable, try Desktop Mode or select Terminal authentication."))};
    }
    let timeout = if name == "profile-preview" { Duration::from_secs(20) } else { Duration::from_secs(8) };
    ui_log::record("INFO", &format!("CLI {name} started"), false);
    let child = Command::new(env::current_exe().map_err(err)?).args(a).stdout(Stdio::piped()).stderr(Stdio::piped()).env("RUST_BACKTRACE","1").spawn().map_err(err)?;
    wait_child(child, name, timeout, lease)
}
fn wait_child(mut child: Child, name: &str, timeout: Duration, lease: Hardware) -> Res<String> {
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().map_err(err)?;
                let code = format!("CLI {name} ended code={:?} signal={:?} duration={}ms", status.code(), status.signal(), started.elapsed().as_millis());
                if status.success() {
                    ui_log::record("INFO", &code, false);
                    return Ok(String::from_utf8_lossy(&output.stdout).trim().into());
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                ui_log::record("ERROR", &format!("{code}: {stderr}"), true);
                return Err(if stderr.trim().is_empty() { code } else { stderr.trim().to_owned() });
            }
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            other => {
                let reason = match other { Err(e) => format!("wait failed: {e}"), _ => format!("timed out after {}s", timeout.as_secs()) };
                ui_log::record("ERROR", &format!("CLI {name} {reason}"), true);
                let _ = child.kill();
                // Keep the hardware lock if the kernel has not released the child.
                thread::spawn(move || {
                    let _lease = lease;
                    let _ = child.wait();
                    ui_log::record("INFO", "Timed-out CLI child reaped", false);
                });
                return Err(format!("Hardware command {name} {reason}. Check the diagnostic log."));
            }
        }
    }
}
pub fn open_browser(url: &str) {
    match Command::new("xdg-open").arg(url).process_group(0).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => { thread::spawn(move || { match child.wait() {
            Ok(s) => ui_log::record("INFO", &format!("Browser launcher exited: {s}"), false),
            Err(e) => ui_log::record("WARN", &format!("Browser launcher wait failed: {e}"), false),
        }}); }
        Err(e) => ui_log::record("WARN", &format!("Browser launch failed: {e}"), false),
    }
}
pub fn deadline(stream: &TcpStream, start: Instant) -> io::Result<()> {
    let remaining = Duration::from_secs(4).checked_sub(start.elapsed()).ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "HTTP request deadline exceeded"))?;
    stream.set_read_timeout(Some(remaining.max(Duration::from_millis(1))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hung_subprocess_is_killed_and_reaped() {
        assert!(HARDWARE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Relaxed).is_ok());
        let child=Command::new("/bin/sleep").arg("30").stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let start=Instant::now();
        let e=wait_child(child,"test",Duration::from_millis(100),Hardware).unwrap_err();
        assert!(e.contains("timed out"));
        assert!(start.elapsed()<Duration::from_secs(2));
        while HARDWARE.load(Ordering::Acquire) && start.elapsed()<Duration::from_secs(2) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(!HARDWARE.load(Ordering::Acquire));
    }
}
