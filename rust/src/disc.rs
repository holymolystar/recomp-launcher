// GameCube and Wii discs in the form a port needs, with Dolphin's DolphinTool (DiscTool.cs; games.json Rom "Disc"):
//   "iso"      an .rvz, .wia or .gcz you pick is converted to an .iso in the game's folder first; an .iso, .gcm or
//              .wbfs is handed over as it is
//   "extract"  the disc you pick is unpacked into the game folder's "game" folder, where the port finds it by itself
// DolphinTool comes from a Dolphin you have installed, or is downloaded once (about 20 MB) from dolphin-emu.org into
// tools\dolphin. Your own disc file is only read, never changed.
use crate::app::{App, Msg};
use crate::data::{paths, RomSpec};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const PACKED: [&str; 3] = [".rvz", ".wia", ".gcz"];
fn ext(f: &str) -> String {
    Path::new(f).extension().map(|x| format!(".{}", x.to_string_lossy().to_lowercase())).unwrap_or_default()
}
pub fn is_packed(f: &str) -> bool {
    PACKED.contains(&ext(f).as_str())
}
fn own() -> PathBuf {
    paths().root.join(r"tools\dolphin")
}
fn find_in(d: &Path, depth: u32) -> Option<PathBuf> {
    let f = d.join("DolphinTool.exe");
    if f.is_file() {
        return Some(f);
    }
    if depth == 0 {
        return None;
    }
    std::fs::read_dir(d).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find_in(&e.path(), depth - 1))
}
/// a DolphinTool.exe: the launcher's own, then Dolphin installs in the usual places
pub fn find() -> Option<PathBuf> {
    let mut places = vec![own()];
    let env = |k: &str| std::env::var(k).ok().map(PathBuf::from);
    for pf in [env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA").map(|p| p.join("Programs"))].into_iter().flatten() {
        for e in std::fs::read_dir(&pf).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().to_lowercase().starts_with("dolphin") {
                places.push(e.path());
            }
        }
    }
    places.iter().filter(|d| d.is_dir()).find_map(|d| find_in(d, 4))
}
/// what the picker says about a disc you picked
pub fn note(s: &RomSpec, file: &str) -> String {
    let extra = if find().is_none() { " Dolphin's DolphinTool (about 20 MB) is downloaded once from dolphin-emu.org to do it." } else { "" };
    match s.disc.as_deref() {
        Some("iso") if is_packed(file) => format!(". It's converted to an ISO in the game's folder first (a few minutes; yours stays as it is).{}", extra),
        Some("extract") => format!(". After the install it's unpacked into the game's folder, where the game finds it (a few minutes; yours stays as it is).{}", extra),
        _ => String::new(),
    }
}

// ---------- getting DolphinTool: the newest Dolphin release's 7z, unpacked with Windows' own tar ----------
const FALLBACK: &str = "2609b";
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("Mozilla/5.0 (Cove)").timeout(Duration::from_secs(10)).build()
}
fn exists(url: &str) -> bool {
    agent().head(url).call().map(|r| r.status() == 200).unwrap_or(false)
}
fn url(v: &str) -> String {
    format!("https://dl.dolphin-emu.org/releases/{}/dolphin-{}-x64.7z", v, v)
}
/// Dolphin's releases are named year-month ("2609"), with hotfix letters ("2609b"): the newest one of the last year
fn newest() -> String {
    let now = chrono::Local::now().date_naive();
    for back in 0..14 {
        let m = now.checked_sub_months(chrono::Months::new(back)).unwrap_or(now);
        let v = m.format("%y%m").to_string();
        if !exists(&url(&v)) {
            continue;
        }
        let mut best = v.clone();
        for l in "abcdef".chars() {
            let x = format!("{}{}", v, l);
            if exists(&url(&x)) {
                best = x;
            } else {
                break;
            }
        }
        return best;
    }
    FALLBACK.into()
}
pub fn get(say: &dyn Fn(String)) -> Result<PathBuf, String> {
    if let Some(t) = find() {
        return Ok(t);
    }
    let v = newest();
    say(format!("Downloading Dolphin {} for its DolphinTool (about 20 MB, from dolphin-emu.org)...", v));
    std::fs::create_dir_all(own()).map_err(|e| e.to_string())?;
    let arc = own().join(format!("dolphin-{}-x64.7z", v));
    let resp = ureq::AgentBuilder::new().user_agent("Mozilla/5.0 (Cove)").build().get(&url(&v)).call().map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create(&arc).map_err(|e| e.to_string())?;
    std::io::copy(&mut resp.into_reader(), &mut f).map_err(|e| e.to_string())?;
    drop(f);
    say("Unpacking DolphinTool...".into());
    let tar = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\tar.exe");
    let _ = no_window(Command::new(tar).arg("-xf").arg(&arc).arg("-C").arg(own())).status();
    let _ = std::fs::remove_file(&arc);
    find().ok_or_else(|| format!("DolphinTool wasn't in Dolphin {}'s download.", v))
}
fn no_window(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000)
}
/// runs DolphinTool; while it works, every 2 seconds says how far it got
fn run(tool: &Path, args: &[&str], progress: &dyn Fn() -> String, say: &dyn Fn(String)) -> Result<(), String> {
    let mut p = no_window(Command::new(tool).args(args).current_dir(tool.parent().unwrap_or(Path::new("."))))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut err = p.stderr.take();
    let errt = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = err.as_mut() {
            let _ = std::io::Read::read_to_string(e, &mut s);
        }
        s
    });
    loop {
        if let Some(st) = p.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                return Err(format!("DolphinTool stopped (code {}): {}", st.code().unwrap_or(-1), errt.join().unwrap_or_default().trim()));
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_secs(2));
        say(progress());
    }
}
fn folder_size(d: &Path) -> u64 {
    std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| if e.path().is_dir() { folder_size(&e.path()) } else { e.metadata().map(|m| m.len()).unwrap_or(0) }).sum()
}

impl App {
    /// before a game's first start: the disc in the form it needs. True when it's working on that (the first start
    /// comes after)
    pub fn prepare_disc(&mut self, i: usize) -> bool {
        if self.disc_ready.remove(&i) {
            return false;
        }
        let g = self.games[i].clone();
        let Some(rom) = g.rom_path.clone().filter(|r| Path::new(r).is_file()) else { return false };
        let to_iso = g.rom.disc.as_deref() == Some("iso") && is_packed(&rom);
        let extract = g.rom.disc.as_deref() == Some("extract");
        if !to_iso && !extract {
            return false;
        }
        self.indeterminate = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let send = |m: Msg| {
                let _ = tx.send(m);
                ctx.request_repaint();
            };
            let say = |t: String| send(Msg::DiscSay(format!("{}: {}", g.name, t)));
            let log = |t: String| send(Msg::DiscLog(t));
            let r = (|| -> Result<Option<String>, String> {
                let tool = get(&|t| {
                    say(t.clone());
                    log(t);
                })?;
                let dir = Path::new(&g.dir);
                let name = Path::new(&rom).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                if to_iso {
                    let iso = dir.join(format!("{}.iso", Path::new(&rom).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()));
                    log(format!("Converting {} to {} with DolphinTool.", name, iso.display()));
                    say("converting your disc to ISO...".into());
                    let iso2 = iso.clone();
                    run(&tool, &["convert", "-i", &rom, "-o", &iso.to_string_lossy(), "-f", "iso"], &|| format!("converting your disc to ISO: {} so far", crate::app::gb(std::fs::metadata(&iso2).map(|m| m.len()).unwrap_or(0))), &say)?;
                    log(format!("Your disc is now {}.", iso.display()));
                    Ok(Some(iso.to_string_lossy().to_string()))
                } else {
                    // unpacked next to the game as game\sys and game\files (the DATA partition)
                    let work = dir.join("game-unpacking");
                    let dest = dir.join("game");
                    let _ = std::fs::remove_dir_all(&work);
                    log(format!("Unpacking {} into {} with DolphinTool.", name, dest.display()));
                    let w2 = work.clone();
                    run(&tool, &["extract", "-i", &rom, "-o", &work.to_string_lossy(), "-g", "-q"], &|| format!("unpacking your disc: {} so far", crate::app::gb(folder_size(&w2))), &say)?;
                    let from = if work.join("DATA").is_dir() { work.join("DATA") } else { work.clone() };
                    let _ = std::fs::remove_dir_all(&dest);
                    std::fs::rename(&from, &dest).map_err(|e| e.to_string())?;
                    let _ = std::fs::remove_dir_all(&work);
                    log(format!("Your disc is unpacked in {} ({}).", dest.display(), crate::app::gb(folder_size(&dest))));
                    Ok(None) // nothing to hand over: the game finds its "game" folder
                }
            })();
            send(Msg::DiscDone(i, r));
        });
        true
    }
    pub fn disc_done(&mut self, i: usize, r: Result<Option<String>, String>) {
        self.indeterminate = false;
        let name = self.games[i].name.clone();
        match r {
            Err(e) => {
                self.log(format!("{}: your disc couldn't be prepared: {}", name, e), self.pal.red());
                self.set_step(format!("{}: your disc couldn't be prepared (details in What's new > Activity)", name), self.pal.red());
            }
            Ok(rom) => {
                self.games[i].rom_path = rom;
                self.set_step(format!("{}: your disc is ready", name), self.pal.teal());
                self.disc_ready.insert(i);
                self.first_run(i);
            }
        }
    }
}
