// Phone remote (Remote.cs, Settings > Phone remote): a small web page for a phone on the same Wi-Fi, on port 8770.
// It shows the installed games and what's playing; tap a game to start it on the PC, close the running game, change
// the volume, the music, or put the PC to sleep. A 6-digit PIN is needed for everything but the page itself; after
// 8 wrong PINs it stops answering for a minute. Off unless turned on.
// The launcher keeps a snapshot here (games, what's playing) a few times a second, so the server never waits on the
// window, which doesn't run while it's hidden in the tray; starting a game is sent to the window as a message.
use crate::app::Msg;
use crate::data::{settings, Game};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const PORT: u16 = 8770;

#[derive(Default, Clone)]
pub struct Snapshot {
    /// installed games, most recently played first: (game, "Recomp" or the store)
    pub games: Vec<(Game, String)>,
    pub playing: Option<(Game, Instant)>,
    /// something is open on the PC's screen (a game can't be started from the phone then)
    pub busy: bool,
}
static SNAP: Mutex<Option<Snapshot>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<(Sender<Msg>, eframe::egui::Context)> = OnceLock::new();
static FAILS: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));
static ART: Mutex<Option<HashMap<String, Vec<u8>>>> = Mutex::new(None);

pub fn set_snapshot(s: Snapshot) {
    *SNAP.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
}
fn snap() -> Snapshot {
    SNAP.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

pub fn pin() -> String {
    let p = settings::get("RemotePin");
    if p.len() == 6 && p.chars().all(|c| c.is_ascii_digit()) {
        return p;
    }
    new_pin()
}
pub fn new_pin() -> String {
    let mut b = [0u8; 4];
    // the system's random numbers (RtlGenRandom)
    unsafe {
        windows_sys::Win32::Security::Cryptography::BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 4, windows_sys::Win32::Security::Cryptography::BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    let p = format!("{:06}", u32::from_le_bytes(b) % 1_000_000);
    settings::set("RemotePin", &p);
    settings::save();
    p
}

/// this PC's addresses on the home network
pub fn lan_addresses() -> Vec<String> {
    let mut l = vec![];
    // the address the PC would use to reach the internet; no packet is sent
    if let Ok(s) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if s.connect("8.8.8.8:80").is_ok() {
            if let Ok(a) = s.local_addr() {
                let ip = a.ip().to_string();
                if !ip.starts_with("169.254.") && ip != "0.0.0.0" {
                    l.push(ip);
                }
            }
        }
    }
    l
}
pub fn address() -> String {
    lan_addresses().first().map(|a| format!("http://{}:{}", a, PORT)).unwrap_or_else(|| "(no network found)".into())
}

/// turns the server on or off by the PhoneRemote setting; Err with why it couldn't start
pub fn apply(tx: &Sender<Msg>, ctx: &eframe::egui::Context) -> Result<(), String> {
    let _ = TX.set((tx.clone(), ctx.clone()));
    let on = settings::get("PhoneRemote") == "on";
    if on && !RUNNING.load(Ordering::SeqCst) {
        let l = TcpListener::bind(("0.0.0.0", PORT)).map_err(|e| e.to_string())?;
        l.set_nonblocking(true).ok();
        STOP.store(false, Ordering::SeqCst);
        RUNNING.store(true, Ordering::SeqCst);
        std::thread::Builder::new()
            .name("Phone remote".into())
            .spawn(move || {
                while !STOP.load(Ordering::SeqCst) {
                    match l.accept() {
                        Ok((c, _)) => {
                            std::thread::spawn(move || {
                                let _ = serve(c);
                            });
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(100)),
                    }
                }
                RUNNING.store(false, Ordering::SeqCst);
            })
            .map_err(|e| e.to_string())?;
    } else if !on && RUNNING.load(Ordering::SeqCst) {
        STOP.store(true, Ordering::SeqCst);
    }
    Ok(())
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn reply(s: &mut TcpStream, code: u16, kind: &str, body: &[u8], extra: &str) -> std::io::Result<()> {
    let status = match code {
        200 => "OK",
        401 => "Unauthorized",
        404 => "Not Found",
        429 => "Too Many Requests",
        _ => "Error",
    };
    let h = format!("HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}Connection: close\r\n\r\n", code, status, kind, body.len(), extra);
    s.write_all(h.as_bytes())?;
    s.write_all(body)?;
    s.flush()
}
fn text(s: &mut TcpStream, msg: &str) -> std::io::Result<()> {
    reply(s, 200, "text/plain; charset=utf-8", msg.as_bytes(), "")
}
fn serve(mut s: TcpStream) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while head.len() < 8192 {
        if s.read(&mut b)? == 0 {
            return Ok(());
        }
        head.push(b[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let first: Vec<&str> = head.lines().next().unwrap_or("").trim().split(' ').collect();
    if first.len() < 2 {
        return Ok(());
    }
    let (method, target) = (first[0], first[1]);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let args: HashMap<String, String> = query.split('&').filter_map(|x| x.split_once('=')).map(|(k, v)| (unescape(k), unescape(v))).collect();
    if path == "/" || path == "/index.html" {
        return reply(&mut s, 200, "text/html; charset=utf-8", PAGE.as_bytes(), "");
    }
    // everything else needs the PIN
    {
        let mut f = FAILS.lock().unwrap_or_else(|e| e.into_inner());
        if f.1.map(|t| Instant::now() < t).unwrap_or(false) {
            drop(f);
            return reply(&mut s, 429, "text/plain", b"wait", "");
        }
        if args.get("pin").map(|p| p.as_str()) != Some(pin().as_str()) {
            f.0 += 1;
            if f.0 >= 8 {
                *f = (0, Some(Instant::now() + Duration::from_secs(60)));
            }
            drop(f);
            return reply(&mut s, 401, "text/plain", b"pin", "");
        }
        f.0 = 0;
    }
    let post = method == "POST";
    if path == "/api/state" {
        return reply(&mut s, 200, "application/json; charset=utf-8", state().as_bytes(), "");
    }
    if let Some(id) = path.strip_prefix("/art/") {
        return match art_of(&unescape(id)) {
            Some(png) => reply(&mut s, 200, "image/png", &png, "Cache-Control: max-age=86400\r\n"),
            None => reply(&mut s, 404, "text/plain", b"", ""),
        };
    }
    if post {
        if let Some(id) = path.strip_prefix("/api/start/") {
            let m = start(&unescape(id));
            return text(&mut s, &m);
        }
        if let Some(what) = path.strip_prefix("/api/") {
            if what.starts_with("volume/") || what.starts_with("music/") || what.starts_with("power/") {
                let m = control(what);
                return text(&mut s, &m);
            }
        }
        if path == "/api/close" {
            let m = close_game();
            return text(&mut s, &m);
        }
    }
    if path == "/api/album" {
        let list: Vec<serde_json::Value> = crate::album::all().iter().take(40).enumerate().map(|(i, x)| serde_json::json!({"id": i, "game": x.game})).collect();
        return reply(&mut s, 200, "application/json; charset=utf-8", serde_json::Value::Array(list).to_string().as_bytes(), "");
    }
    if let Some(n) = path.strip_prefix("/shot/") {
        let all = crate::album::all();
        return match n.parse::<usize>().ok().filter(|&n| n < all.len().min(40)).and_then(|n| std::fs::read(&all[n].file).ok()) {
            Some(b) => reply(&mut s, 200, "image/png", &b, ""),
            None => reply(&mut s, 404, "text/plain", b"", ""),
        };
    }
    reply(&mut s, 404, "text/plain", b"", "")
}

fn state() -> String {
    let sn = snap();
    let games: Vec<serde_json::Value> = sn.games.iter().map(|(g, from)| serde_json::json!({"id": g.id, "name": g.name, "from": from})).collect();
    let mut d = serde_json::json!({"games": games, "volume": crate::audio::level(), "muted": crate::audio::muted()});
    if let Some((song, artist, paused)) = crate::online::music::spotify() {
        d["music"] = true.into();
        d["song"] = song.into();
        d["artist"] = artist.into();
        d["paused"] = paused.into();
    }
    if let Some((g, since)) = &sn.playing {
        d["playing"] = g.name.clone().into();
        d["playingId"] = g.id.clone().into();
        d["minutes"] = ((since.elapsed().as_secs() / 60) as i64).into();
    }
    d.to_string()
}
fn hexrgb(s: &str) -> [u8; 3] {
    let c = crate::theme::hex(s);
    [c.r(), c.g(), c.b()]
}
fn art_of(id: &str) -> Option<Vec<u8>> {
    if let Some(p) = ART.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(id).cloned()) {
        return Some(p);
    }
    let sn = snap();
    let g = sn.games.iter().map(|(g, _)| g).find(|g| g.id == id)?.clone();
    let face = crate::icons::load(&g, false, || {});
    let (a, b) = (hexrgb(&g.accent), hexrgb(&g.accent2));
    let mut img = image::RgbaImage::new(192, 192);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let t = (x + y) as f32 / 382.0;
        let mix = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t) as u8;
        *p = image::Rgba([mix(0), mix(1), mix(2), 255]);
    }
    if let Some(src) = image::RgbaImage::from_raw(face.w as u32, face.h as u32, face.rgba) {
        let (size, at) = if face.is_art { (192, 0) } else { (112, 40) };
        let small = image::imageops::resize(&src, size, size, image::imageops::FilterType::Triangle);
        image::imageops::overlay(&mut img, &small, at, at);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut png, image::ImageFormat::Png).ok()?;
    let png = png.into_inner();
    ART.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id.to_string(), png.clone());
    Some(png)
}
fn start(id: &str) -> String {
    let sn = snap();
    let Some((g, _)) = sn.games.iter().find(|(g, _)| g.id == id) else { return "That game isn't installed.".into() };
    if let Some((p, _)) = &sn.playing {
        return format!("{} is still running: close it first.", p.name);
    }
    if sn.busy {
        return "Something is open on the PC's screen: close it there first.".into();
    }
    if let Some((tx, ctx)) = TX.get() {
        let _ = tx.send(Msg::RemoteStart(g.id.clone()));
        ctx.request_repaint();
    }
    format!("Starting {}...", g.name)
}
fn control(what: &str) -> String {
    use crate::audio;
    match what {
        "volume/up" => {
            audio::set_muted(false);
            audio::set_level((audio::level() / 5 + 1) * 5);
            format!("Volume {}%", audio::level())
        }
        "volume/down" => {
            audio::set_level(((audio::level() + 4) / 5 - 1).max(0) * 5);
            format!("Volume {}%", audio::level())
        }
        "volume/mute" => {
            audio::set_muted(!audio::muted());
            if audio::muted() { "Muted".into() } else { "Sound on".into() }
        }
        "music/prev" => {
            crate::online::music::prev();
            "Previous song".into()
        }
        "music/toggle" => {
            crate::online::music::toggle();
            "Play / pause".into()
        }
        "music/next" => {
            crate::online::music::next();
            "Next song".into()
        }
        "power/sleep" | "power/restart" | "power/shutdown" => {
            let kind = what[6..].to_string();
            // a moment later, so this answer still reaches the phone
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1500));
                if kind == "sleep" {
                    unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0) };
                } else {
                    let _ = crate::win::shell_execute("shutdown", Some(if kind == "restart" { "/r /t 0" } else { "/s /t 0" }), None, true);
                }
            });
            match &what[6..] {
                "sleep" => "The PC is going to sleep.".into(),
                "restart" => "The PC is restarting.".into(),
                _ => "The PC is shutting down.".into(),
            }
        }
        _ => "?".into(),
    }
}
fn close_game() -> String {
    let sn = snap();
    let Some((g, _)) = sn.playing else { return "Nothing is running.".into() };
    let procs = crate::engine::Procs::now();
    for pid in crate::engine::game_pids(&g, &procs) {
        // asks its windows to close (taskkill without /F); what doesn't, is stopped
        let ok = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string()])
            .creation_flags_no_window()
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            crate::win::kill(pid);
        }
    }
    format!("Closing {}...", g.name)
}
trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}
impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
}

const PAGE: &str = include_str!("remote.html");
