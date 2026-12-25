// System (SystemPage.cs): the PC's settings in the launcher's style, Storage (how much each installed game takes and on
// which drive, with Move to another drive), start with Windows, and Streaming to a TV (Streaming.cs: Sunshine on this
// PC, Moonlight on the TV). The slow facts come from threads into one shared state the pages read each frame.
use crate::data::{paths, settings};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Default)]
pub struct Sys {
    /// the Wi-Fi's name ("" when wired), None while looking
    pub wifi: Option<String>,
    /// each game folder's size, once counted
    pub sizes: HashMap<String, u64>,
    pub counting: bool,
    /// the game being moved, and how far along
    pub moving: Option<String>,
    pub move_note: String,
    /// Streaming: what Sunshine said
    pub stream_note: Option<String>,
    pub stream_apps: Option<Vec<String>>,
    pub stream_paired: Option<Vec<String>>,
    pub installing: bool,
    /// a line for the status bar, taken by the app
    pub step: Option<(String, bool)>,
    /// the game whose folder moved (its new place), for the app to pick up
    pub moved: Option<(String, String)>,
}
pub fn sys() -> std::sync::MutexGuard<'static, Sys> {
    static S: OnceLock<Mutex<Sys>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Sys::default())).lock().unwrap_or_else(|e| e.into_inner())
}

fn hidden(exe: &str) -> Command {
    let mut c = Command::new(exe);
    c.creation_flags(NO_WINDOW).stdin(Stdio::null());
    c
}
fn powershell() -> String {
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    format!("{}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", sys)
}

// ---------- the facts ----------
/// "Windows 11 25H2"
pub fn windows_name() -> String {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let Ok(k) = k.open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") else { return "Windows".into() };
    let build: u32 = k.get_value::<String, _>("CurrentBuild").ok().and_then(|b| b.parse().ok()).unwrap_or(0);
    let ver: String = k.get_value("DisplayVersion").unwrap_or_default();
    format!("{}{}", if build >= 22000 { "Windows 11" } else { "Windows 10" }, if ver.is_empty() { String::new() } else { format!(" {}", ver) })
}
pub fn machine_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}
pub fn look_up_wifi() {
    sys().wifi = None;
    std::thread::spawn(|| {
        let out = hidden("netsh").args(["wlan", "show", "interfaces"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        let re = regex::Regex::new(r"(?m)^\s*SSID\s*:\s*(.+)$").unwrap();
        let name = re.captures(&out).map(|c| c[1].trim().to_string()).unwrap_or_default();
        sys().wifi = Some(name);
    });
}
/// the screens: how many, and each one's size
pub fn screens() -> Vec<(i32, i32)> {
    use windows_sys::Win32::Foundation::{BOOL, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(_m: HMONITOR, _dc: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        let l = &mut *(data as *mut Vec<(i32, i32)>);
        let r = &*r;
        l.push((r.right - r.left, r.bottom - r.top));
        1
    }
    let mut l: Vec<(i32, i32)> = vec![];
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut l as *mut _ as LPARAM);
    }
    l
}

// ---------- drives ----------
pub struct Drive {
    pub letter: String,
    pub label: String,
    pub free: u64,
    pub total: u64,
}
/// the fixed drives big enough for games (over 40 GB)
pub fn game_drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    let mut l = vec![];
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = format!("{}:", (b'A' + i as u8) as char);
        let root: Vec<u16> = format!("{}\\", letter).encode_utf16().chain([0]).collect();
        unsafe {
            if GetDriveTypeW(root.as_ptr()) != 3 {
                continue; // DRIVE_FIXED
            }
            let (mut free, mut total, mut _all) = (0u64, 0u64, 0u64);
            if GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, &mut _all) == 0 || total < 40 << 30 {
                continue;
            }
            let mut name = [0u16; 261];
            let ok = GetVolumeInformationW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0);
            let label = if ok != 0 { String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(0)]) } else { String::new() };
            l.push(Drive { letter, label, free, total });
        }
    }
    l
}
pub fn size_gb(b: u64) -> String {
    let g = b as f64 / 1073741824.0;
    if b < 10 << 30 {
        format!("{:.1} GB", g)
    } else {
        format!("{:.0} GB", g)
    }
}
pub fn storage_line() -> String {
    game_drives().iter().map(|d| format!("{} {} free", d.letter, size_gb(d.free))).collect::<Vec<_>>().join("   ")
}
pub fn bar(f: f64) -> String {
    let n = (f.clamp(0.0, 1.0) * 20.0).round() as usize;
    format!("{}{}", "\u{2588}".repeat(n), "\u{2591}".repeat(20 - n))
}
fn folder_size(dir: &Path) -> u64 {
    let mut n = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(_) => n += e.metadata().map(|m| m.len()).unwrap_or(0),
                _ => {}
            }
        }
    }
    n
}
/// the sizes of the game folders not counted yet, in the background
pub fn count_sizes(dirs: Vec<String>) {
    {
        let mut s = sys();
        if s.counting {
            return;
        }
        s.counting = true;
    }
    std::thread::spawn(move || {
        for d in dirs {
            if sys().sizes.contains_key(&d) {
                continue;
            }
            let n = folder_size(Path::new(&d));
            sys().sizes.insert(d, n);
        }
        sys().counting = false;
    });
}

/// moves a game's folder to another drive (robocopy), then fixes the files that name the old place and the shortcuts
pub fn move_game(id: String, name: String, from: String, to: String) {
    let from = from.trim_end_matches('\\').to_string();
    if Path::new(&to).is_dir() && std::fs::read_dir(&to).map(|mut r| r.next().is_some()).unwrap_or(false) {
        sys().step = Some((format!("{} already has files in it: move it by hand, or empty that folder.", to), false));
        return;
    }
    let total = sys().sizes.get(&from).copied().unwrap_or(0);
    {
        let mut s = sys();
        s.moving = Some(id.clone());
        s.move_note = format!("Moving to {}...", to);
    }
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (d2, to2) = (done.clone(), to.clone());
    std::thread::spawn(move || {
        while !d2.load(std::sync::atomic::Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let n = if Path::new(&to2).is_dir() { folder_size(Path::new(&to2)) } else { 0 };
            let mut s = sys();
            if s.moving.is_some() {
                s.move_note = format!("Moving to {}...  {}", to2, if total > 0 { format!("{}%", (100 * n / total).min(100)) } else { size_gb(n) });
            }
        }
    });
    std::thread::spawn(move || {
        let mut err = None;
        let _ = std::fs::create_dir_all(&to);
        let r = hidden("robocopy").args([&from, &to, "/E", "/MOVE", "/COPY:DAT", "/DCOPY:DAT", "/R:1", "/W:1", "/NP", "/NFL", "/NDL", "/NJH", "/NJS"]).status();
        match r {
            Ok(s) if s.code().unwrap_or(16) >= 8 => err = Some(format!("robocopy stopped (code {})", s.code().unwrap_or(-1))),
            Err(e) => err = Some(e.to_string()),
            _ => {
                fix_paths(Path::new(&to), &from, &to);
                move_shortcuts(&from, &to);
            }
        }
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut s = sys();
        s.moving = None;
        match err {
            None => {
                s.sizes.remove(&from);
                s.sizes.insert(to.clone(), total);
                s.moved = Some((id.clone(), to.clone()));
                s.step = Some((format!("{} is now in {}.", name, to), true));
                crate::online::mail::add(&format!("moved:{}:{}:{}", id, to, chrono::Local::now().timestamp()), "system", &format!("{} moved", name), &format!("It's now in {}.", to), &id);
            }
            Some(e) => s.step = Some((format!("Couldn't move {}: {}. What was copied is in {}; the game still runs from {}.", name, e, to, from), false)),
        }
    });
}
/// small text files in the game's folder that name the old place (its own settings) get the new one
fn fix_paths(dir: &Path, from: &str, to: &str) {
    const EXTS: [&str; 9] = ["json", "ini", "cfg", "toml", "xml", "yml", "yaml", "txt", "conf"];
    let forms = [(from.to_string(), to.to_string()), (from.replace('\\', "\\\\"), to.replace('\\', "\\\\")), (from.replace('\\', "/"), to.replace('\\', "/"))];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !EXTS.contains(&ext.as_str()) || e.metadata().map(|m| m.len() > 2 << 20).unwrap_or(true) {
                continue;
            }
            let Ok(bytes) = std::fs::read(&p) else { continue };
            let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
            let Ok(s) = String::from_utf8(bytes[if bom { 3 } else { 0 }..].to_vec()) else { continue };
            let mut out = s.clone();
            for (a, b) in &forms {
                let re = regex::RegexBuilder::new(&regex::escape(a)).case_insensitive(true).build().unwrap();
                out = re.replace_all(&out, regex::NoExpand(b)).to_string();
            }
            if out == s {
                continue;
            }
            let _ = std::fs::copy(&p, PathBuf::from(format!("{}.before-move.bak", p.display())));
            let mut b = if bom { vec![0xEF, 0xBB, 0xBF] } else { vec![] };
            b.extend_from_slice(out.as_bytes());
            let _ = std::fs::write(&p, b);
        }
    }
}
/// Start menu and desktop shortcuts into the old folder follow it
fn move_shortcuts(from: &str, to: &str) {
    let q = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$sh = New-Object -ComObject WScript.Shell; $from = '{f}'; $to = '{t}'; \
         foreach ($d in @([Environment]::GetFolderPath('StartMenu'), [Environment]::GetFolderPath('DesktopDirectory'))) {{ \
           if (-not (Test-Path $d)) {{ continue }}; \
           Get-ChildItem -LiteralPath $d -Filter *.lnk -Recurse -ErrorAction SilentlyContinue | ForEach-Object {{ \
             try {{ $sc = $sh.CreateShortcut($_.FullName); $t = $sc.TargetPath; \
               if ($t -and $t.StartsWith($from + '\\', 'OrdinalIgnoreCase')) {{ \
                 $sc.TargetPath = $to + $t.Substring($from.Length); \
                 $w = $sc.WorkingDirectory; if ($w -and $w.StartsWith($from, 'OrdinalIgnoreCase')) {{ $sc.WorkingDirectory = $to + $w.Substring($from.Length) }}; \
                 $sc.Save() }} }} catch {{ }} }} }}",
        f = q(from),
        t = q(to)
    );
    let _ = hidden(&powershell()).args(["-NoProfile", "-Command", &script]).status();
}

// ---------- start with Windows, as the PC's console ----------
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_NAME: &str = "Cove";
pub fn starts_with_windows() -> bool {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    k.open_subkey(RUN_KEY).map(|k| k.get_value::<String, _>(RUN_NAME).is_ok()).unwrap_or(false)
}
/// in the Run list (it starts as Windows opens the desktop), full screen on Home; Windows' few seconds' hold on
/// startup apps is turned off so the launcher comes straight up
pub fn set_starts_with_windows(on: bool) {
    let hk = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    if let Ok((k, _)) = hk.create_subkey(RUN_KEY) {
        if on {
            let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let _ = k.set_value(RUN_NAME, &format!("\"{}\" -Full -Startup", exe));
        } else {
            let _ = k.delete_value(RUN_NAME);
        }
    }
    if let Ok((k, _)) = hk.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Serialize") {
        if on {
            let _ = k.set_value("StartupDelayInMSec", &0u32);
            settings::set("StartupDelayOff", "on");
        } else if settings::get("StartupDelayOff") == "on" {
            let _ = k.delete_value("StartupDelayInMSec");
            settings::set("StartupDelayOff", "");
        }
        settings::save();
    }
}

// ---------- Streaming to a TV: Sunshine ----------
pub mod sunshine {
    use super::*;
    pub const PAGE: &str = "https://localhost:47990";
    pub const APP_NAME: &str = "Cove";
    pub const OLD_APP_NAME: &str = "Recomp Launcher";
    pub fn exe() -> PathBuf {
        PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".into())).join("Sunshine").join("sunshine.exe")
    }
    pub fn installed() -> bool {
        exe().is_file()
    }
    pub fn running() -> bool {
        let mut s = sysinfo::System::new();
        s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        s.processes().values().any(|p| p.name().to_string_lossy().eq_ignore_ascii_case("sunshine.exe"))
    }
    pub fn signed_in() -> bool {
        !settings::get("SunshineUser").is_empty()
    }
    /// the controller driver Sunshine needs (ViGEmBus)
    pub fn pad_driver() -> bool {
        winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("SYSTEM\\CurrentControlSet\\Services\\ViGEmBus").is_ok()
    }

    /// Sunshine's own API, on this PC only (its certificate is its own, so curl is told not to check it, and the
    /// address is localhost); the sign-in goes in on curl's standard input, never on its command line
    fn call(method: &str, path: &str, body: Option<serde_json::Value>) -> Result<serde_json::Value, String> {
        let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        let curl = format!("{}\\System32\\curl.exe", sys);
        let user = format!("{}:{}", settings::get("SunshineUser"), settings::get("SunshinePass"));
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let mut cfg = format!("user = \"{}\"\n", esc(&user));
        if let Some(b) = &body {
            cfg.push_str(&format!("data = \"{}\"\nheader = \"Content-Type: application/json\"\n", esc(&b.to_string())));
        }
        let mut c = Command::new(curl);
        c.creation_flags(NO_WINDOW)
            .args(["-s", "-k", "--max-time", "6", "-w", "\n%{http_code}", "-X", method, "--config", "-", &format!("{}{}", PAGE, path)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut ch = c.spawn().map_err(|e| e.to_string())?;
        {
            use std::io::Write;
            let mut si = ch.stdin.take().ok_or("no stdin")?;
            let _ = si.write_all(cfg.as_bytes());
        }
        let out = ch.wait_with_output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
        match code.trim() {
            "401" => Err("Sunshine didn't accept that username and password.".into()),
            "000" => Err("Sunshine isn't answering (is it running?).".into()),
            c if c.starts_with('2') => Ok(serde_json::from_str(body).unwrap_or(serde_json::Value::Null)),
            c => Err(format!("Sunshine answered {}", c)),
        }
    }
    pub fn apps() -> Result<Vec<String>, String> {
        let d = call("GET", "/api/apps", None)?;
        Ok(d["apps"].as_array().map(|a| a.iter().map(|x| x["name"].as_str().unwrap_or("").to_string()).collect()).unwrap_or_default())
    }
    pub fn paired() -> Result<Vec<String>, String> {
        let d = call("GET", "/api/clients/list", None)?;
        Ok(d["named_certs"].as_array().map(|a| a.iter().map(|x| x["name"].as_str().unwrap_or("A device").to_string()).collect()).unwrap_or_default())
    }
    pub fn pair(pin: &str, name: &str) -> Result<bool, String> {
        let d = call("POST", "/api/pin", Some(serde_json::json!({ "pin": pin, "name": name })))?;
        Ok(d["status"].as_bool().unwrap_or(false) || d["status"].as_str() == Some("true"))
    }
    /// the launcher as one of Sunshine's apps: it opens full screen on Home, and Sunshine waits while it runs
    pub fn add_launcher(index: i64) -> Result<(), String> {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let root = paths().root.to_string_lossy().to_string();
        let logo = paths().root.join("logo.png");
        call(
            "POST",
            "/api/apps",
            Some(serde_json::json!({
                "name": APP_NAME, "output": "", "cmd": format!("\"{}\" -Full -Startup", exe), "working-dir": root,
                "index": index, "exclude-global-prep-cmd": false, "elevated": false, "auto-detach": true, "wait-all": true, "exit-timeout": 5,
                "prep-cmd": [], "detached": [], "image-path": if logo.is_file() { logo.to_string_lossy().to_string() } else { String::new() }
            })),
        )
        .map(|_| ())
    }
    /// the app from before the new name: renamed in its place
    fn rename_old(apps: &[String]) -> bool {
        match apps.iter().position(|a| a == OLD_APP_NAME) {
            Some(i) if !apps.iter().any(|a| a == APP_NAME) => add_launcher(i as i64).is_ok(),
            _ => false,
        }
    }
    /// what Sunshine has: its apps and the devices paired
    pub fn refresh() {
        if !installed() || !signed_in() {
            return;
        }
        std::thread::spawn(|| {
            if !running() {
                return;
            }
            let r = (|| {
                let mut a = apps()?;
                if rename_old(&a) {
                    a = apps()?;
                }
                Ok::<_, String>((a, paired()?))
            })();
            let mut s = sys();
            match r {
                Ok((a, p)) => {
                    s.stream_apps = Some(a);
                    s.stream_paired = Some(p);
                }
                Err(e) => s.stream_note = Some(e),
            }
        });
    }
    pub fn run(f: impl FnOnce() -> Result<String, String> + Send + 'static) {
        std::thread::spawn(move || {
            let r = f();
            {
                let mut s = sys();
                match &r {
                    Ok(m) => {
                        s.step = Some((m.clone(), true));
                        s.stream_note = Some(m.clone());
                    }
                    Err(e) => {
                        s.step = Some((e.clone(), false));
                        s.stream_note = Some(e.clone());
                    }
                }
            }
            refresh();
        });
    }

    // ---------- installing: the official installers, checked, then run with Windows' permission (one prompt) ----------
    struct Download {
        url: String,
        name: String,
        sha: String,
        signer: &'static str,
    }
    fn latest_sunshine() -> Result<Download, String> {
        let list: serde_json::Value = ureq::get("https://api.github.com/repos/SunshineStream/Sunshine/releases?per_page=10")
            .set("User-Agent", "Cove")
            .call()
            .map_err(|e| e.to_string())?
            .into_json()
            .map_err(|e| e.to_string())?;
        for r in list.as_array().into_iter().flatten() {
            if r["prerelease"].as_bool() == Some(true) || r["draft"].as_bool() == Some(true) {
                continue;
            }
            for x in r["assets"].as_array().into_iter().flatten() {
                if x["name"].as_str() == Some("Sunshine-Windows-AMD64-installer.msi") {
                    return Ok(Download {
                        url: x["browser_download_url"].as_str().unwrap_or("").into(),
                        name: x["name"].as_str().unwrap_or("").into(),
                        sha: x["digest"].as_str().unwrap_or("").replace("sha256:", ""),
                        signer: "David Lane",
                    });
                }
            }
        }
        Err("couldn't find Sunshine's installer".into())
    }
    fn pad_driver_download() -> Download {
        Download {
            url: "https://github.com/nefarius/ViGEmBus/releases/download/v1.22.0/ViGEmBus_1.22.0_x64_x86_arm64.exe".into(),
            name: "ViGEmBus_1.22.0_x64_x86_arm64.exe".into(),
            sha: "89220a7865076b342892f98865f3499fb7c4cfd673159e89d352c360fd014c6a".into(),
            signer: "Nefarius Software Solutions",
        }
    }
    /// downloads it into a folder of its own and checks it (SHA-256 and a valid signature by its maker)
    fn fetch(d: &Download) -> Result<PathBuf, String> {
        let dir = std::env::temp_dir().join(format!("Cove-setup-{:08x}", rand_u32()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(&d.name);
        let mut bytes = vec![];
        ureq::get(&d.url).set("User-Agent", "Cove").call().map_err(|e| e.to_string())?.into_reader().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if !d.sha.is_empty() && crate::mpv::sha2_lite::sha256_hex(&bytes) != d.sha.to_lowercase() {
            return Err("the download doesn't match its published SHA-256".into());
        }
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
        let script = format!("$s = Get-AuthenticodeSignature -LiteralPath '{}'; $s.Status.ToString() + '|' + $s.SignerCertificate.Subject", file.to_string_lossy().replace('\'', "''"));
        let out = hidden(&powershell()).args(["-NoProfile", "-Command", &script]).output().map_err(|e| e.to_string())?;
        let o = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !o.starts_with("Valid|") || !o.to_lowercase().contains(&d.signer.to_lowercase()) {
            return Err(format!("its signature isn't valid or isn't its maker's ({})", o));
        }
        Ok(file)
    }
    use std::io::Read;
    fn rand_u32() -> u32 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(7)
    }
    /// runs the checked installers and restarts Sunshine in one step, with Windows' permission (its prompt)
    fn install_elevated(msi: Option<&Path>, drv: Option<&Path>) -> bool {
        let mut cmd = String::from("$ErrorActionPreference = 'Continue'; ");
        if let Some(m) = msi {
            cmd.push_str(&format!("Start-Process msiexec.exe -ArgumentList '/i \"{}\" /passive /norestart' -Wait; ", m.to_string_lossy().replace('\'', "''")));
        }
        if let Some(d) = drv {
            cmd.push_str(&format!("Start-Process '{}' -ArgumentList '/passive /norestart' -Wait; ", d.to_string_lossy().replace('\'', "''")));
        }
        cmd.push_str("Restart-Service SunshineService -Force -ErrorAction SilentlyContinue");
        let args = format!("-NoProfile -WindowStyle Hidden -Command \"{}\"", cmd.replace('"', "\\\""));
        crate::win::run_as_admin_wait(&powershell(), &args)
    }
    pub fn install() {
        {
            let mut s = sys();
            if s.installing {
                return;
            }
            s.installing = true;
        }
        let (need_sun, need_pad) = (!installed(), !pad_driver());
        let say = |t: &str| sys().stream_note = Some(t.to_string());
        std::thread::spawn(move || {
            let r = (|| {
                let mut msi = None;
                let mut drv = None;
                if need_sun {
                    say("Getting Sunshine...");
                    msi = Some(latest_sunshine().and_then(|d| fetch(&d)).map_err(|e| format!("Sunshine: {}", e))?);
                }
                if need_pad {
                    say("Getting the controller driver...");
                    drv = Some(fetch(&pad_driver_download()).map_err(|e| format!("the controller driver: {}", e))?);
                }
                say("Installing: press Yes on the Windows prompt on this PC's screen.");
                if !install_elevated(msi.as_deref(), drv.as_deref()) {
                    return Err("Windows' prompt was answered No, or nobody was at the PC".to_string());
                }
                Ok(())
            })();
            let note = match &r {
                Err(e) => format!("Not installed: {}.", e),
                Ok(_) if installed() && pad_driver() => "Installed. Sunshine is starting.".into(),
                Ok(_) => "Done, but something is still missing: try again.".into(),
            };
            {
                let mut s = sys();
                s.installing = false;
                s.stream_note = Some(note.clone());
                s.step = Some((note, r.is_ok()));
            }
            std::thread::sleep(std::time::Duration::from_secs(3));
            refresh();
        });
    }
}
