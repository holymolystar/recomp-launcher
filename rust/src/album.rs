// The Album (Album.cs): "Take a screenshot" in the in-game menu saves a picture of the game's screen to
// Pictures\Cove\<game>\ (Pictures\Recomp Launcher while that couldn't be moved yet). The Album page shows them, newest
// first, game by game; the screensaver shows them as a slideshow; the phone remote has them too.
use std::path::{Path, PathBuf};

/// a known folder of yours (Pictures, Videos...), where Windows says it is
pub fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::SHGetKnownFolderPath;
    unsafe {
        let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
        if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null() {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            windows_sys::Win32::System::Com::CoTaskMemFree(p as *const _);
            return Some(PathBuf::from(s));
        }
    }
    None
}
pub fn pictures() -> PathBuf {
    known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Pictures).unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Pictures"))
}
/// Pictures\Cove, or the old Pictures\Recomp Launcher when only that one is there
pub fn dir() -> PathBuf {
    // another folder, for trying things out
    if let Ok(d) = std::env::var("COVE_ALBUM") {
        return PathBuf::from(d);
    }
    let p = pictures();
    let new = p.join("Cove");
    let old = p.join("Recomp Launcher");
    if !new.is_dir() && old.is_dir() { old } else { new }
}

#[derive(Clone)]
pub struct Shot {
    pub file: PathBuf,
    pub game: String,
    pub time: std::time::SystemTime,
}
/// every screenshot, newest first (not Flip book's frame sheets)
pub fn all() -> Vec<Shot> {
    let mut r = vec![];
    for d in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        if !d.path().is_dir() {
            continue;
        }
        let game = d.file_name().to_string_lossy().to_string();
        for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".png") || name.ends_with(".flip.png") {
                continue;
            }
            let time = f.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            r.push(Shot { file: f.path(), game: game.clone(), time });
        }
    }
    others(&mut r);
    r.sort_by(|a, b| b.time.cmp(&a.time));
    r
}
/// your games' names and Steam numbers: only their pictures are looked for outside Cove's own folder
static GAMES: std::sync::Mutex<Vec<(String, Option<String>)>> = std::sync::Mutex::new(Vec::new());
pub fn know(games: &[crate::data::Game]) {
    let mut g = GAMES.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() != games.len() {
        *g = games.iter().map(|x| (x.name.clone(), x.steam.clone())).collect();
    }
}
/// the pictures Steam (F12) and the Xbox Game Bar (Win + Alt + Print Screen) made of your games
fn others(r: &mut Vec<Shot>) {
    let games = GAMES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let time = |f: &std::fs::DirEntry| f.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
    for user in std::fs::read_dir(Path::new(&crate::stores::steam::root()).join("userdata")).into_iter().flatten().flatten() {
        for app in std::fs::read_dir(user.path().join(r"760\remote")).into_iter().flatten().flatten() {
            let id = app.file_name().to_string_lossy().to_string();
            let Some((name, _)) = games.iter().find(|g| g.1.as_deref() == Some(&id)) else { continue };
            for f in std::fs::read_dir(app.path().join("screenshots")).into_iter().flatten().flatten() {
                let n = f.file_name().to_string_lossy().to_lowercase();
                if n.ends_with(".jpg") || n.ends_with(".png") {
                    r.push(Shot { file: f.path(), game: safe_name(name), time: time(&f) });
                }
            }
        }
    }
    // Game Bar names them "<window title> 24-12-2026 18-01-33.png"
    let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let names: Vec<(String, &String)> = games.iter().map(|g| (plain(&g.0), &g.0)).filter(|g| g.0.chars().count() > 2).collect();
    if let Some(v) = known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Videos) {
        for f in std::fs::read_dir(v.join("Captures")).into_iter().flatten().flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if !n.to_lowercase().ends_with(".png") {
                continue;
            }
            // the title is what's before the date
            let title = plain(&n.split_whitespace().take_while(|w| !(w.contains('-') && w.chars().all(|c| c.is_ascii_digit() || c == '-'))).collect::<Vec<_>>().join(" "));
            if let Some((_, name)) = names.iter().find(|x| x.0 == title) {
                r.push(Shot { file: f.path(), game: safe_name(name), time: time(&f) });
            }
        }
    }
}
/// every screenshot as it was a few seconds ago at most, looked for in the background (Home asks on every frame)
pub fn recent() -> std::sync::Arc<Vec<Shot>> {
    use std::sync::{Arc, Mutex};
    type Kept = (Option<std::time::Instant>, Arc<Vec<Shot>>);
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let k = k.get_or_insert_with(|| (None, Arc::new(vec![])));
    if k.0.map(|t| t.elapsed().as_secs() >= 5).unwrap_or(true) {
        k.0 = Some(std::time::Instant::now());
        std::thread::spawn(|| {
            let l = Arc::new(all());
            if let Some(k) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                k.1 = l;
            }
        });
    }
    k.1.clone()
}
pub fn safe_name(s: &str) -> String {
    let bad = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    s.chars().map(|c| if bad.contains(&c) || (c as u32) < 32 { '-' } else { c }).collect::<String>().trim().to_string()
}
/// a screenshot of a screen area, into the game's folder; the file it was saved as
pub fn save(game: Option<&str>, area: crate::desk::Area) -> Result<PathBuf, String> {
    let safe = safe_name(game.unwrap_or("Screenshots"));
    let folder = dir().join(if safe.is_empty() { "Screenshots".to_string() } else { safe });
    let file = folder.join(format!("{}.png", chrono::Local::now().format("%Y-%m-%d %H.%M.%S")));
    crate::desk::screenshot(area, &file)?;
    Ok(file)
}
/// a picture, made smaller to a width (for tiles and the slideshow)
pub fn load(file: &Path, width: u32) -> Option<(Vec<u8>, usize, usize)> {
    let img = image::open(file).ok()?;
    let img = if width > 0 && img.width() > width { img.resize(width, width * img.height() / img.width().max(1), image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    Some((rgba.into_raw(), w, h))
}
