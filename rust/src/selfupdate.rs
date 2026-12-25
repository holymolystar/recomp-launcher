// Cove's own updates: when GitHub has a newer release, Settings > General offers Update now. The installer is downloaded
// and checked against the size and SHA-256 GitHub gives for it, Cove closes, the installer runs over the installed copy
// (settings, profiles, saves and play time are kept), and Cove opens again.
// Also the move from the old name, Recomp Launcher (Brand.cs): its pictures, its setup files and its start-up entry.
use crate::json;
use eframe::egui;
use serde_json::Value;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub url: String,
    pub size: u64,
    pub sha: String,
}
impl Setup {
    /// a release's installer: only from this repository's own releases, and only with a checksum
    pub fn of(release: &Value) -> Option<Setup> {
        let name = regex::Regex::new(r"^Cove-Setup-[0-9.]+\.exe$").unwrap();
        let home = format!("https://github.com/{}/releases/download/", crate::online::LAUNCHER_REPO);
        json::arr(release.as_object(), "assets").into_iter().find_map(|a| {
            let s = |k: &str| json::str_(Some(&a), k).unwrap_or_default();
            let sha = s("digest").strip_prefix("sha256:")?.to_lowercase();
            (name.is_match(&s("name")) && s("browser_download_url").starts_with(&home) && sha.len() == 64).then(|| Setup { url: s("browser_download_url"), size: json::num(Some(&a), "size") as u64, sha })
        })
    }
}
static SAYS: Mutex<Option<String>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
fn say(s: String, ctx: &egui::Context) {
    *SAYS.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
    ctx.request_repaint();
}
pub fn says() -> Option<String> {
    SAYS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
pub fn busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}
/// Cove can close: the installer waits for that
pub fn ready() -> bool {
    READY.load(Ordering::SeqCst)
}
/// put here by the installer (its uninstaller is beside Cove)
pub fn installed() -> bool {
    crate::data::paths().root.join("unins000.exe").is_file()
}
fn powershell() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}
fn download(s: &Setup, ctx: &egui::Context) -> Result<PathBuf, String> {
    let again = "The download didn't finish: try again.";
    let r = ureq::AgentBuilder::new().user_agent("Cove").timeout(Duration::from_secs(900)).build().get(&s.url).call().map_err(|_| again.to_string())?;
    let mut from = r.into_reader().take(s.size + 1);
    let (mut all, mut part, mut told) = (Vec::with_capacity(s.size as usize), vec![0u8; 1 << 16], 0);
    loop {
        let n = from.read(&mut part).map_err(|_| again.to_string())?;
        if n == 0 {
            break;
        }
        all.extend_from_slice(&part[..n]);
        let pct = all.len() as u64 * 100 / s.size.max(1);
        if pct != told {
            told = pct;
            say(format!("Downloading the new version... {}%", pct.min(100)), ctx);
        }
    }
    if all.len() as u64 != s.size {
        return Err(again.into());
    }
    if crate::mpv::sha2_lite::sha256_hex(&all) != s.sha {
        return Err("The download didn't match its checksum, so it wasn't used. Try again, or get it from the release page.".into());
    }
    let dir = std::env::temp_dir().join(format!("Cove-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("Cove-Setup.exe");
    std::fs::write(&file, &all).map_err(|e| e.to_string())?;
    Ok(file)
}
/// a small hidden helper: waits for Cove to close, runs the installer, and opens Cove again
fn helper(setup: &Path, exe: &Path, pid: u32) -> String {
    let q = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    format!(
        "Wait-Process -Id {} -Timeout 60 -ErrorAction SilentlyContinue; Start-Process -Wait -FilePath {} -ArgumentList '/SILENT','/SUPPRESSMSGBOXES','/NORESTART','/CLOSEAPPLICATIONS'; Start-Process -FilePath {}",
        pid,
        q(setup),
        q(exe)
    )
}
pub fn start(s: Setup, ctx: egui::Context) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let done = download(&s, &ctx).and_then(|f| {
            let exe = crate::data::paths().root.join("Cove.exe");
            Command::new(powershell())
                .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", &helper(&f, &exe, std::process::id())])
                .creation_flags(0x0800_0000)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Couldn't start the installer: {}", e))
        });
        match done {
            Ok(()) => {
                say("Cove closes now, and opens again when it's updated.".into(), &ctx);
                READY.store(true, Ordering::SeqCst);
            }
            Err(e) => {
                say(e, &ctx);
                BUSY.store(false, Ordering::SeqCst);
            }
        }
        ctx.request_repaint();
    });
}

// ---------- from Recomp Launcher ----------
const OLD_NAME: &str = "Recomp Launcher";
/// started as "Recomp Launcher.exe" (old shortcuts, 2.5's update step) with Cove.exe beside it: starts that one
pub fn forward(root: &Path, args: &[String]) -> bool {
    let me = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default();
    let cove = root.join("Cove.exe");
    me.eq_ignore_ascii_case("Recomp Launcher.exe") && cove.is_file() && Command::new(cove).args(args).current_dir(root).spawn().is_ok()
}
fn move_dir(from: PathBuf, to: PathBuf) {
    if from.is_dir() && !to.exists() {
        if let Some(p) = to.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let _ = std::fs::rename(from, to);
    }
}
/// once: the old name's folders and start-up entry become Cove's
pub fn move_over(root: &Path) {
    let pics = crate::album::pictures();
    move_dir(pics.join(OLD_NAME), pics.join("Cove"));
    if let Ok(local) = std::env::var("LOCALAPPDATA").map(PathBuf::from) {
        // only Cove's own folders: another program can live there too
        for e in std::fs::read_dir(local.join("RecompLauncher")).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n == "browser" || n == "trailer" || n.ends_with("-setup") {
                move_dir(e.path(), local.join("Cove").join(n));
            }
        }
    }
    let cove = root.join("Cove.exe");
    let run = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", winreg::enums::KEY_READ | winreg::enums::KEY_WRITE);
    if let (Ok(k), true) = (run, cove.is_file()) {
        if k.get_value::<String, _>(OLD_NAME).is_ok() && k.set_value("Cove", &format!("\"{}\" -Full -Startup", cove.display())).is_ok() {
            let _ = k.delete_value(OLD_NAME);
        }
    }
    // the installer's stand-in for the old program goes once it has closed
    let old = root.join("Recomp Launcher.exe");
    if old.is_file() && cove.is_file() {
        std::thread::spawn(move || {
            for _ in 0..20 {
                if std::fs::remove_file(&old).is_ok() || !old.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(name: &str, url: &str, digest: &str) -> Value {
        serde_json::json!({ "assets": [{ "name": "notes.txt" }, { "name": name, "size": 12, "digest": digest, "browser_download_url": url }] })
    }
    #[test]
    fn only_our_installer() {
        let sha = format!("sha256:{}", "a".repeat(64));
        let url = "https://github.com/holymolystar/recomp-launcher/releases/download/v9.0.0/Cove-Setup-9.0.0.exe";
        assert_eq!(Setup::of(&release("Cove-Setup-9.0.0.exe", url, &sha)).unwrap().size, 12);
        assert!(Setup::of(&release("Cove-Setup-9.0.0.exe", url, "")).is_none());
        assert!(Setup::of(&release("Cove-Setup-9.0.0.exe", "https://example.com/Cove-Setup-9.0.0.exe", &sha)).is_none());
        assert!(Setup::of(&release("RecompLauncher-Setup-9.0.0.exe", url, &sha)).is_none());
    }
    #[test]
    fn quotes_in_paths() {
        let s = helper(Path::new(r"C:\Users\O'Neil\a.exe"), Path::new(r"C:\x\Cove.exe"), 7);
        assert!(s.contains(r"'C:\Users\O''Neil\a.exe'") && s.starts_with("Wait-Process -Id 7 "));
    }
}
