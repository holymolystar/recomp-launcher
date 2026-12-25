// Online play through Tailscale (Tailscale.cs), for the games that find each other over it (games.json "Online":
// "tailscale"): the game asks Tailscale for the other players' PCs by itself, so the launcher only gets Tailscale
// ready. The game page's Online play button shows where it stands and the next step: install it (winget, Tailscale's
// own package), sign in (Tailscale's own page in the browser: you sign in there yourself), connect, and who else is on
// your Tailscale network. Starting such a game connects Tailscale first when it's signed in and switched off.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone)]
pub struct Peer {
    pub name: String,
    pub os: String,
    pub ip: String,
    pub online: bool,
}
#[derive(Clone, Default)]
pub struct Status {
    pub installed: bool,
    /// Running, NeedsLogin, Stopped, NoState, Starting... or None when the service doesn't answer
    pub state: Option<String>,
    pub name: String,
    pub ip: String,
    pub error: String,
    pub peers: Vec<Peer>,
}
impl Status {
    pub fn connected(&self) -> bool {
        self.state.as_deref() == Some("Running")
    }
}
/// what the Online play page shows: None while asking, and a note while something runs
pub struct Page {
    pub status: Option<Status>,
    pub note: Option<String>,
}
pub static PAGE: Mutex<Page> = Mutex::new(Page { status: None, note: None });
fn page() -> std::sync::MutexGuard<'static, Page> {
    PAGE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn exe() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .map(|p| PathBuf::from(p).join("Tailscale").join("tailscale.exe"))
        .find(|f| f.is_file())
}
/// runs tailscale.exe and gives back what it printed (stdout, else stderr); None when it didn't finish in time
fn run(args: &[&str], wait: Duration) -> Option<String> {
    let exe = exe()?;
    let mut ch = Command::new(exe).args(args).creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match ch.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < wait => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = ch.kill();
                return None;
            }
        }
    }
    let out = ch.wait_with_output().ok()?;
    let o = String::from_utf8_lossy(&out.stdout).to_string();
    Some(if o.trim().is_empty() { String::from_utf8_lossy(&out.stderr).to_string() } else { o })
}
fn host_name(n: &serde_json::Value) -> String {
    let dns = n["DNSName"].as_str().unwrap_or("").trim_end_matches('.');
    let first = dns.split('.').next().unwrap_or("");
    if first.is_empty() {
        n["HostName"].as_str().unwrap_or("?").to_string()
    } else {
        first.to_string()
    }
}
fn first_ip(n: &serde_json::Value) -> String {
    n["TailscaleIPs"].as_array().and_then(|a| a.iter().filter_map(|x| x.as_str()).find(|x| x.starts_with("100."))).unwrap_or("").to_string()
}
pub fn status() -> Status {
    let mut s = Status { installed: exe().is_some(), ..Default::default() };
    if !s.installed {
        return s;
    }
    let text = run(&["status", "--json"], Duration::from_secs(8));
    let Some(d) = text.as_deref().and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok()) else {
        s.error = text.unwrap_or_default().trim().to_string();
        return s;
    };
    s.state = d["BackendState"].as_str().map(String::from);
    if d["Self"].is_object() {
        s.name = host_name(&d["Self"]);
        s.ip = first_ip(&d["Self"]);
    }
    if let Some(peers) = d["Peer"].as_object() {
        for p in peers.values() {
            s.peers.push(Peer { name: host_name(p), os: p["OS"].as_str().unwrap_or("").to_string(), ip: first_ip(p), online: p["Online"].as_bool().unwrap_or(false) });
        }
    }
    s.peers.sort_by(|a, b| b.online.cmp(&a.online).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    s
}
/// asks Tailscale again (in the background), after waiting a little when something was just started
pub fn refresh(after: Duration) {
    page().status = None;
    std::thread::spawn(move || {
        std::thread::sleep(after);
        let s = status();
        let mut p = page();
        p.status = Some(s);
        p.note = None;
    });
}
pub fn up() {
    let _ = run(&["up"], Duration::from_secs(20));
}
pub fn down() {
    let _ = run(&["down"], Duration::from_secs(10));
}
/// signing in opens Tailscale's page in the browser
pub fn login() {
    if let Some(e) = exe() {
        let _ = Command::new(e).arg("login").creation_flags(NO_WINDOW).spawn();
    }
}
pub fn start_app() {
    if let Some(ipn) = exe().and_then(|e| e.parent().map(|p| p.join("tailscale-ipn.exe"))).filter(|p| p.is_file()) {
        let _ = Command::new(ipn).spawn();
    }
}
/// something that takes a moment, then the page asks again
pub fn run_then(work: fn()) {
    {
        let mut p = page();
        p.note = Some("One moment...".into());
        p.status = None;
    }
    std::thread::spawn(move || {
        work();
        refresh(Duration::ZERO);
    });
}
/// before an online game starts: switch Tailscale on when it's installed, signed in and off
pub fn ensure_up() {
    if exe().is_none() {
        return;
    }
    std::thread::spawn(|| {
        if status().state.as_deref() == Some("Stopped") {
            up();
        }
    });
}
/// winget installs Tailscale's own package (Windows shows its permission prompt); the page checks again after
pub fn install() {
    {
        let mut p = page();
        p.note = Some("Installing Tailscale... Windows may ask for permission. This page refreshes when it's done.".into());
        p.status = None;
    }
    std::thread::spawn(|| {
        let r = Command::new("winget")
            .args(["install", "--id", "Tailscale.Tailscale", "-e", "--accept-source-agreements", "--accept-package-agreements", "--silent"])
            .creation_flags(NO_WINDOW)
            .status();
        let err = match r {
            Ok(s) if !s.success() && exe().is_none() => Some(format!("winget ended with code {}.", s.code().unwrap_or(-1))),
            Err(e) => Some(format!("winget isn't available ({}).", e)),
            _ => None,
        };
        match err {
            Some(e) if exe().is_none() => {
                let mut p = page();
                p.status = Some(Status::default());
                p.note = Some(format!("Tailscale didn't install: {} Get it from tailscale.com/download instead.", e));
            }
            _ => {
                start_app();
                refresh(Duration::from_secs(3));
            }
        }
    });
}
