use std::{
    env, fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{self},
    time::{Duration, Instant},
    sync::Arc,
    thread,
};
mod protocol;
mod profile;
mod ui_log;
mod ui_runtime;
mod admin;

const HELP: &str = "allyrgb 0.4.0 — ROG Ally / Ally X (SteamOS)\n\nCommands:\n  status [--json]         Read available driver settings and last requests\n  diagnose               Read-only device, firmware and interface report\n  hid-node               Print verified Aura device path for temporary access\n  sleep-node             Print verified sleep animation attribute\n  brightness 0..100      Set driver brightness (percent)\n  off                    Set driver brightness to zero\n  brightness 0..100 --experimental  Send MCU brightness (4 levels)\n  off --experimental     Turn MCU brightness to zero\n  sleep on|off           Enable/disable sleep animation if exposed\n  color #RRGGBB          Set all zone intensities via the Linux driver\n  color #RRGGBB --experimental  Set static color through Aura\n  effect MODE #RRGGBB SPEED DIRECTION --experimental\n                         static|breathe|chroma|rainbow; slow|medium|fast; left|right\n  power BOOT AWAKE SLEEP SHUTDOWN --experimental\n                         Explicit on/off values for all four MCU power states\n  profile-save MODE COLOR SPEED DIRECTION BRIGHTNESS\n                         Save validated profile (COLOR: #RRGGBB or random)\n  profile-preview MODE COLOR SPEED DIRECTION BRIGHTNESS\n                         Apply or preview software animation for 8 seconds\n  profile-export         Print saved profile for installation\n  profile-run            Restore installed system profile (service only)\n  ui [--demo] [--no-open] Launch local browser UI; no network access\n  --help                 Show help\n\nRaw HID effect/power commands are experimental. No arbitrary reports.\n";
type Res<T> = Result<T, String>;
fn read(p: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_owned())
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn json(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if c.is_control() => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn jopt(s: Option<String>) -> String {
    s.as_deref().map(json).unwrap_or("null".into())
}
fn state_dir() -> PathBuf {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("allyrgb")
}
fn model() -> String {
    read("/sys/class/dmi/id/product_name").unwrap_or("Unknown".into())
}
fn supported(m: &str) -> bool {
    m.contains("RC71L") || m.contains("RC72L")
}
fn sys_led(m: &str) -> Option<PathBuf> {
    if !supported(m) {
        return None;
    }
    ["ally:rgb:joystick_rings", "go_s:rgb:joystick_rings"]
        .into_iter()
        .map(|n| Path::new("/sys/class/leds").join(n))
        .find(|p| p.join("brightness").is_file())
}
fn device(m: &str) -> Res<protocol::HidDevice> {
    if !supported(m) {
        return Err(format!(
            "Unsupported model: {m}; only RC71L and RC72L are enabled."
        ));
    }
    protocol::discover(m)
}
fn writable(p: &Path) -> bool {
    fs::OpenOptions::new().write(true).open(p).is_ok()
}
fn state_key(m: &str) -> String {
    if m.contains("RC71L") {
        "RC71L".into()
    } else if m.contains("RC72L") {
        "RC72L".into()
    } else {
        "other".into()
    }
}
fn read_state(m: &str, key: &str) -> Option<String> {
    read(state_dir().join(format!("{}.{key}", state_key(m))))
}
fn save_state(m: &str, key: &str, value: &str) -> Res<()> {
    let dir = state_dir();
    fs::create_dir_all(&dir).map_err(err)?;
    let dst = dir.join(format!("{}.{key}", state_key(m)));
    let tmp = dir.join(format!(".{}.{}", key, process::id()));
    fs::write(&tmp, value).map_err(err)?;
    fs::rename(tmp, dst).map_err(err)
}
fn record(m: &str, key: &str, value: &str) {
    if let Err(e) = save_state(m, key, value) {
        eprintln!("Command sent; couldn't save last request: {e}")
    }
}
fn status(m: &str) -> String {
    let p = sys_led(m);
    let found = device(m);
    let hid = found.as_ref().ok();
    let get = |name: &str| p.as_ref().and_then(|p| read(p.join(name)));
    let b = get("brightness").and_then(|v| v.parse::<u32>().ok());
    let max = get("max_brightness")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|&v| v > 0);
    let percent = b
        .zip(max)
        .map(|(x, y)| ((x.min(y) * 100 + y / 2) / y).to_string())
        .unwrap_or("null".into());
    let can = |n: &str| p.as_ref().is_some_and(|p| writable(&p.join(n)));
    let service_state=admin::run_state();
    format!(
        concat!(
            "{{\"model\":{},\"supported\":{},\"sysfs\":{},\"hid\":{},\"hid_writable\":{},\"hid_details\":{},\"hid_error\":{},\"zones_supported\":{},",
            "\"brightness\":{},\"brightness_raw\":{},\"max_brightness\":{},\"brightness_writable\":{},",
            "\"sleep\":{},\"sleep_writable\":{},\"color_layout\":{},\"color_raw\":{},\"color_writable\":{},",
            "\"effect_driver\":{},\"speed_driver\":{},\"last_effect\":{},\"last_power\":{},\"last_mcu_brightness\":{},\"saved_profile\":{},\"system_profile\":{},\"service_installed\":{},\"service_enabled\":{},\"service_active\":{},\"service_state\":{},\"demo\":false}}"
        ),
        json(m),
        supported(m),
        jopt(p.as_ref().map(|p| p.display().to_string())),
        jopt(hid.as_ref().map(|d| d.path.display().to_string())),
        hid.is_some_and(|d| fs::OpenOptions::new().read(true).write(true).open(&d.path).is_ok()),
        jopt(hid.map(|d|d.description())),
        jopt(found.as_ref().err().cloned()),
        hid.is_some_and(|d|d.supports_zones()),
        percent,
        jopt(get("brightness")),
        jopt(get("max_brightness")),
        can("brightness"),
        jopt(get("sleep_animation")),
        can("sleep_animation"),
        jopt(get("multi_index")),
        jopt(get("multi_intensity")),
        can("multi_intensity") && get("multi_index").is_some_and(|v|v.split_whitespace().collect::<Vec<_>>()==["red","green","blue"]),
        jopt(get("effect")),
        jopt(get("speed")),
        jopt(read_state(m, "effect")),
        jopt(read_state(m, "power")),
        jopt(read_state(m, "mcu-brightness")),
        jopt(read_state(m, "profile")),
        jopt(profile::bounded_file(profile::SYSTEM_PROFILE).ok().map(|p|p.encode())),
        admin::installed(),admin::enabled(),matches!(service_state.as_str(),"active"|"activating"|"deactivating"),json(&service_state)
    )
}
fn write_sys(p: &Path, v: &str) -> Res<()> {
    // sysfs doesn't need a truncate, create, or shell; open the existing attribute only.
    let mut f = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .map_err(|e| format!("{}: {e}. Check permission and driver support.", p.display()))?;
    f.write_all(v.as_bytes()).map_err(err)
}
fn brightness_at(p: &Path, n: u32) -> Res<()> {
    if n > 100 {
        return Err("Brightness must be 0..100".into());
    }
    let max = read(p.join("max_brightness"))
        .and_then(|x| x.parse::<u32>().ok())
        .filter(|&x| x > 0 && x <= 65535)
        .ok_or("Invalid max_brightness")?;
    let raw = (n * max + 50) / 100;
    write_sys(&p.join("brightness"), &raw.to_string())?;
    if read(p.join("brightness")).and_then(|x| x.parse::<u32>().ok()) != Some(raw) {
        return Err("Driver readback differs from requested value".into());
    }
    Ok(())
}
fn onoff(v: &str) -> Res<bool> {
    match v {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("Expected on or off".into()),
    }
}
fn rgb(v: &str) -> Res<[u8; 3]> {
    let v = v.strip_prefix('#').unwrap_or(v);
    if v.len() != 6 || !v.bytes().all(|x| x.is_ascii_hexdigit()) {
        return Err("Color must be #RRGGBB".into());
    }
    let n = u32::from_str_radix(v, 16).map_err(err)?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
fn color_at(p: &Path, c: [u8; 3]) -> Res<()> {
    let layout = read(p.join("multi_index")).ok_or("No multi_index")?;
    let labels: Vec<_> = layout.split_whitespace().collect();
    let values = if labels == ["red", "green", "blue"] {
        format!("{} {} {}", c[0], c[1], c[2])
    } else if labels == ["rgb", "rgb", "rgb", "rgb"] {
        return Err("Stock packed-zone driver can clamp 24-bit colors to 255. Use color #RRGGBB --experimental on the detected Aura interface.".into());
    } else {
        return Err(format!("Unknown color layout: {layout}"));
    };
    write_sys(&p.join("multi_intensity"), &values)?;
    if read(p.join("multi_intensity")).map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
        != Some(values)
    {
        return Err("Driver color readback differs".into());
    }
    Ok(())
}
fn execute(args: &[String]) -> Res<String> {
    let m = model();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    if a.is_empty() || a == ["--help"] || a == ["help"] {
        return Ok(HELP.into());
    }
    if a == ["--version"] {
        return Ok("allyrgb 0.4.0".into());
    }
    if a == ["status", "--json"] || a == ["status"] {
        return Ok(status(&m));
    }
    if a == ["diagnose"] {
        return Ok(format!("{}\nKernel: {}\nFirmware: {}\nAura candidates:\n{}",status(&m),read("/proc/sys/kernel/osrelease").unwrap_or_default(),read("/sys/class/dmi/id/bios_version").unwrap_or_default(),protocol::diagnostics(&m)));
    }
    if a == ["hid-node"] {return Ok(device(&m)?.path.display().to_string());}
    if a == ["sleep-node"] {
        let p=sys_led(&m).ok_or("No supported LED interface")?.join("sleep_animation");
        if !p.is_file(){return Err("No sleep animation attribute".into());}
        return Ok(p.display().to_string());
    }
    if a == ["profile-export"] {
        let p=profile::Profile::parse(&read_state(&m,"profile").ok_or("Save a profile in the UI first")?)?;
        return Ok(p.encode());
    }
    if a.first()==Some(&"admin-root"){return admin::root(&a[1..]);}
    if a == ["profile-run"] {
        return profile::apply(&profile::bounded_file(profile::SYSTEM_PROFILE)?,false,true);
    }
    if a.first()==Some(&"profile-save") || a.first()==Some(&"profile-preview") {
        let p=profile::Profile::parse(&a[1..].join(" "))?;
        if !supported(&m){return Err("Unsupported model".into());}
        if a[0]=="profile-save" {
            save_state(&m,"profile",&p.encode())?;
            return Ok("Profile draft saved. Activate it when you are ready.".into());
        }
        return profile::apply(&p,true,false);
    }
    if !supported(&m) {
        return Err(format!(
            "Hardware controls unavailable on {m}. Use ui --demo to preview."
        ));
    }
    match a.as_slice(){
 ["off","--experimental"]|["brightness","0","--experimental"]=>{device(&m)?.send(&[protocol::hardware_brightness(0)?])?;record(&m,"mcu-brightness","0");Ok("Experimental MCU brightness zero sent; verify rings physically off.".into())}
 ["brightness",n,"--experimental"]=>{let n:u32=n.parse().map_err(|_|"Expected 0..100")?;device(&m)?.send(&[protocol::hardware_brightness(n)?])?;record(&m,"mcu-brightness",&n.to_string());Ok("Experimental MCU brightness sent (four hardware levels); verify physically.".into())}
 ["off"]|["brightness","0"]=>{brightness_at(&sys_led(&m).ok_or("LED sysfs interface not found")?,0)?;Ok("Driver brightness set to zero. Verify rings are physically off.".into())}
 ["brightness",n]=>{brightness_at(&sys_led(&m).ok_or("LED sysfs interface not found")?,n.parse().map_err(|_|"Expected 0..100")?)?;Ok("Driver brightness updated".into())}
 ["sleep",v]=>{let p=sys_led(&m).ok_or("LED sysfs interface not found")?.join("sleep_animation");let v=if onoff(v)?{"1"}else{"0"};write_sys(&p,v)?;if !read(&p).is_some_and(|x| match v {"1"=>["1","Y","y","true"].contains(&x.as_str()),_=>["0","N","n","false"].contains(&x.as_str())}){return Err("Sleep setting readback differs".into())}Ok("Sleep animation updated".into())}
 ["color",v,"--experimental"]=>{let packets=protocol::effect("static",profile::choose_color(v)?,"medium","right")?;device(&m)?.send(&packets)?;record(&m,"effect",&format!("static {v} medium right"));Ok("Aura static color sent; verify physically, and if brightness is zero use MCU brightness.".into())}
 ["color",v]=>{color_at(&sys_led(&m).ok_or("LED sysfs interface not found")?,rgb(v)?)?;Ok("Driver color updated; actual lighting may differ from driver state".into())}
 ["effect",mode,col,speed,direction,"--experimental"]=>{let packets=protocol::effect(mode,profile::choose_color(col)?,speed,direction)?;device(&m)?.send(&packets)?;record(&m,"effect",&format!("{mode} {col} {speed} {direction}"));Ok("Experimental effect commands sent; verify physically (no MCU readback).".into())}
 ["power",boot,awake,sleep,shutdown,"--experimental"]=>{let flags=[onoff(boot)?,onoff(awake)?,onoff(sleep)?,onoff(shutdown)?];device(&m)?.send(&[protocol::power(flags)])?;record(&m,"power",&format!("{boot} {awake} {sleep} {shutdown}"));Ok("Experimental power command sent; verify physically (no MCU readback).".into())}
 _=>Err("Invalid command. See allyrgb --help. Effect/power require --experimental and explicit values.".into())
 }
}
fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let r = if args.first().map(String::as_str) == Some("ui") {
        if args
            .iter()
            .skip(1)
            .all(|a| a == "--demo" || a == "--no-open")
        {
            ui_runtime::supervise(
                args.iter().any(|a| a == "--demo"),
                args.iter().any(|a| a == "--no-open"),
            )
        } else {
            Err("Unknown UI option".into())
        }
    } else if args.first().map(String::as_str) == Some("ui-server") && args.len() >= 2 && args[2..].iter().all(|a| a == "--demo" || a == "--no-open") {
        ui_runtime::run(PathBuf::from(&args[1]), args[2..].iter().any(|a| a == "--demo"), args[2..].iter().any(|a| a == "--no-open"))
    } else {
        execute(&args)
    };
    match r {
        Ok(s) => {
            if !s.is_empty() {
                println!("{s}")
            }
        }
        Err(e) => {
            eprintln!("{e}");
            process::exit(1)
        }
    }
}
const DEMO: &str = r#"{"model":"Demo · ROG Ally","supported":true,"sysfs":"demo","hid":"demo","hid_writable":true,"hid_details":"Demo Aura report / 64 bytes","hid_error":null,"zones_supported":true,"brightness":60,"brightness_raw":"153","max_brightness":"255","brightness_writable":true,"sleep":"0","sleep_writable":true,"color_layout":"red green blue","color_raw":"120 80 255","color_writable":true,"effect_driver":null,"speed_driver":null,"last_effect":null,"last_power":null,"last_mcu_brightness":null,"saved_profile":null,"system_profile":null,"service_installed":false,"service_enabled":false,"service_active":false,"service_state":"not-installed","demo":true}"#;
fn token() -> Res<String> {
    let mut b = [0u8; 24];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(err)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}
fn serve(demo: bool, no_open: bool, log_path: &Path) -> Res<()> {
    #[cfg(target_os = "linux")]
    {
        if unsafe { geteuid() } == 0 {
            return Err(
                "Do not run the browser UI as root. Run the CLI separately for elevated writes."
                    .into(),
            );
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(err)?;
    listener.set_nonblocking(true).map_err(err)?;
    let host: Arc<str> = Arc::from(listener.local_addr().map_err(err)?.to_string());
    let tok: Arc<str> = Arc::from(token()?);
    let url = format!("http://{host}/{tok}/");
    println!("Open {url}\nDiagnostic log: {}\nClose this terminal or press Ctrl+C to stop.", log_path.display());
    ui_log::record("INFO", "Loopback listener ready", true);
    if !no_open { ui_runtime::open_browser(&url); }
    let mut last = Instant::now();
    loop {
        if last.elapsed() >= Duration::from_secs(60) {
            ui_runtime::heartbeat();
            last = Instant::now();
        }
        match listener.accept() {
            Ok((s, _)) => {
                if let Err(e) = s.set_nonblocking(false) {
                    ui_log::record("WARN", &format!("Socket setup failed: {e}"), false);
                } else {
                    ui_runtime::accept(s, host.clone(), tok.clone(), demo);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(20)),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Listener failure: {e}")),
        }
    }
}
#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn geteuid() -> u32;
}
fn response(s: &mut TcpStream, code: &str, mime: &str, body: &str) -> io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {code}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n{body}",
        body.len()
    )
}
fn handle_http(s: &mut TcpStream, host: &str, tok: &str, demo: bool, id: usize) -> io::Result<()> {
    let started = Instant::now();
    s.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut data = Vec::new();
    let mut chunk = [0u8; 1024];
    let end = loop {
        ui_runtime::deadline(s, started)?;
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        data.extend_from_slice(&chunk[..n]);
        if data.len() > 8192 {
            return response(s, "413 Payload Too Large", "text/plain", "Too large");
        }
        if let Some(x) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break x + 4;
        }
    };
    let h = String::from_utf8_lossy(&data[..end]).into_owned();
    let mut lines = h.split("\r\n");
    let req = lines
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>();
    if req.len() != 3 {
        return response(s, "400 Bad Request", "text/plain", "Bad request");
    }
    let headers: Vec<_> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim()))
        .collect();
    let get = |key: &str| headers.iter().find(|(k, _)| k == key).map(|(_, v)| *v);
    if get("host") != Some(host) || get("transfer-encoding").is_some() {
        return response(s, "403 Forbidden", "text/plain", "Invalid host");
    }
    let base = format!("/{tok}/");
    let origin = format!("http://{host}");
    if req[0] == "GET" && req[1] == base {
        return response(
            s,
            "200 OK",
            "text/html; charset=utf-8",
            include_str!("ui.html"),
        );
    }
    if req[0] == "GET" && req[1] == format!("{base}health") {
        return response(s, "200 OK", "application/json", r#"{"ok":true}"#);
    }
    if req[0] == "GET" && req[1] == format!("{base}status") {
        ui_log::record("INFO", &format!("request {id}: status"), false);
        let result = if demo {
            DEMO.into()
        } else {
            match ui_runtime::invoke(&["status", "--json"]) {
                Ok(v) => v,
                Err(e) => format!("{{\"error\":{}}}", json(&e)),
            }
        };
        return response(s, "200 OK", "application/json", &result);
    }
    if req[0] != "POST"
        || req[1] != format!("{base}command")
        || get("origin") != Some(origin.as_str())
        || get("content-type") != Some("text/plain")
    {
        return response(s, "403 Forbidden", "text/plain", "Unauthorized request");
    }
    let size = get("content-length")
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|&n| n <= 512);
    let Some(size) = size else {
        return response(s, "400 Bad Request", "text/plain", "Invalid length");
    };
    while data.len() < end + size {
        ui_runtime::deadline(s, started)?;
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let Ok(body) = std::str::from_utf8(&data[end..end + size]) else {
        return response(s, "400 Bad Request", "text/plain", "Invalid UTF-8");
    };
    let parts: Vec<_> = body.split_whitespace().collect();
    if !matches!(
        parts.first().copied(),
        Some("off" | "brightness" | "sleep" | "color" | "effect" | "power" | "profile-save" | "profile-preview" | "profile-activate" | "profile-stop" | "permission-grant" | "permission-revoke" | "permission-sleep-grant" | "permission-sleep-revoke")
    ) {
        return response(s, "403 Forbidden", "text/plain", "Invalid action");
    }
    if admin::is_ui_action(parts[0]) {
        let a=if parts.last()==Some(&"--terminal"){&parts[..parts.len()-1]}else{&parts[..]};
        if admin::parse(a,false).is_err(){return response(s,"403 Forbidden","application/json",r#"{"error":"Invalid administrative action"}"#);}
    }
    ui_log::record("INFO", &format!("request {id}: command {}", parts[0]), false);
    let result = if demo {
        Ok("Demo mode — no hardware commands sent.".into())
    } else {
        ui_runtime::invoke(&parts)
    };
    let (code, body) = match result {
        Ok(v) => ("200 OK", format!("{{\"message\":{}}}", json(&v))),
        Err(e) => (
            "422 Unprocessable Entity",
            format!("{{\"error\":{}}}", json(&e)),
        ),
    };
    response(s, code, "application/json", &body)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors() {
        assert_eq!(rgb("#aB01ff").unwrap(), [171, 1, 255]);
        assert!(rgb("é1234").is_err());
        assert!(rgb("1234567").is_err());
    }
    #[test]
    fn models() {
        assert!(supported("ROG Ally RC71L"));
        assert!(supported("ROG Ally X RC72LA"));
        assert!(!supported("ROG Xbox Ally X RC73XA"));
        assert!(!supported("Steam Deck"));
    }
    #[test]
    fn escaping() {
        assert_eq!(json("a\"\\\n"), "\"a\\\"\\\\\\n\"");
    }
    #[test]
    fn packed_color_refuses_unreliable_driver() {
        let p=env::temp_dir().join(format!("allyrgb-color-test-{}",process::id()));
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("multi_index"),"rgb rgb rgb rgb").unwrap();
        fs::write(p.join("multi_intensity"),"0 0 0 0").unwrap();
        assert!(color_at(&p,[255,100,5]).is_err());
        assert_eq!(read(p.join("multi_intensity")).unwrap(),"0 0 0 0");
        fs::write(p.join("multi_index"),"red green blue").unwrap();
        fs::write(p.join("multi_intensity"),"0 0 0").unwrap();
        assert!(color_at(&p,[255,100,5]).is_ok());
        assert_eq!(read(p.join("multi_intensity")).unwrap(),"255 100 5");
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn percent_mapping() {
        let p = env::temp_dir().join(format!("allyrgb-test-{}", process::id()));
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("brightness"), "0").unwrap();
        fs::write(p.join("max_brightness"), "3").unwrap();
        assert!(brightness_at(&p, 50).is_ok());
        assert_eq!(read(p.join("brightness")).unwrap(), "2");
        assert!(brightness_at(&p, 101).is_err());
        fs::remove_dir_all(p).unwrap();
    }
}
