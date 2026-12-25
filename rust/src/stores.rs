// Games from the stores (Steam.cs, Stores.cs): a tile each in their own group, installed, started and kept up to
// date by the store. Steam from its own files (libraryfolders.vdf, appmanifest_<id>.acf, appinfo.vdf), Epic from the
// launcher's manifests and catalog cache, GOG from the registry. Artwork: Steam's library cache, else downloaded once
// from the store to cache\art.
use crate::data::{paths, settings, Catalog, Game, Installed, Release};
use crate::json::{self, Obj};
use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub fn tile(store: &str, id: &str, name: &str) -> Game {
    let initials: String = name
        .split([' ', '-', ':'])
        .filter(|w| !w.is_empty() && w.chars().next().map(|c| c.is_alphanumeric()).unwrap_or(false))
        .take(3)
        .filter_map(|w| w.chars().next())
        .flat_map(|c| c.to_uppercase())
        .collect();
    let mut g = Game {
        id: format!("{}-{}", store, Regex::new("[^A-Za-z0-9]").unwrap().replace_all(id, "")),
        name: name.into(),
        short: if initials.is_empty() { "?".into() } else { initials },
        store: Some(store.into()),
        store_id: Some(id.into()),
        series: store.into(),
        accent: if store == "epic" { "#2a2a2a" } else { "#5c2d91" }.into(),
        accent2: if store == "epic" { "#5a5a5a" } else { "#a56de2" }.into(),
        source: if store == "epic" { "EPIC GAMES" } else { "GOG" }.into(),
        rom: crate::data::RomSpec { kind: "none".into(), ..Default::default() },
        ..Default::default()
    };
    g.needs = format!(
        "{} from your {} library: the launcher asks {} to install it, and it keeps it up to date.",
        name,
        g.store_name().unwrap_or(""),
        if store == "epic" { "the Epic Games Launcher" } else { "GOG" }
    );
    g
}

pub fn add_libraries(cat: &mut Catalog) {
    steam::add_installed(cat);
    if settings::get("OtherStores") == "off" {
        return;
    }
    let mut found = vec![];
    found.extend(epic::library());
    found.extend(gog::installed());
    found.sort_by_key(|g| g.name.to_lowercase());
    let mut rank = 2000;
    for mut g in found {
        if cat.games.iter().any(|x| x.id == g.id) {
            continue;
        }
        g.from_library = true;
        g.settings_label = g.name.clone();
        g.check_file = String::new();
        g.exe = String::new();
        g.rank = rank;
        rank += 1;
        let s = g.series.clone();
        cat.series_rank.entry(s.clone()).or_insert(if s == "epic" { 10 } else { 11 });
        cat.games.push(g);
    }
}

pub fn detect(g: &mut Game) -> Option<Installed> {
    if g.steam.is_some() {
        return steam::detect(g);
    }
    match g.store.as_deref() {
        Some("epic") => epic::detect(g),
        Some("gog") => gog::detect(g),
        _ => None,
    }
}

pub fn note(g: &Game) -> Release {
    if g.steam.is_some() {
        return Release {
            tag: "Steam".into(),
            notes: Some(format!("## Kept up to date by Steam\n{} is bought, installed and updated through Steam: the launcher starts it there. Its patch notes are on its page in your Steam library (the news on the game's page).", g.name)),
            ..Default::default()
        };
    }
    let s = g.store_name().unwrap_or("the store");
    Release {
        tag: s.into(),
        notes: Some(format!("## Kept up to date by {s}\n{} is installed and updated through {s}: the launcher starts it there. Its patch notes are on its page in {s}.", g.name)),
        ..Default::default()
    }
}

pub fn known_size(g: &Game) -> u64 {
    if g.steam.is_some() {
        return steam::size_on_disk(g);
    }
    if g.store.as_deref() == Some("epic") {
        return epic::install_size(g);
    }
    0
}

// ---------- artwork ----------
fn art_dir() -> PathBuf {
    paths().root.join("cache").join("art")
}
static FETCHING: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// the picture file for a store game's tile (tall), if there is one yet; starts a download when needed
pub fn art_file(g: &Game, on_ready: impl Fn() + Send + 'static) -> Option<(PathBuf, bool)> {
    if g.steam.is_some() {
        return steam::art(g);
    }
    let file = art_dir().join(format!("{}.jpg", g.id));
    if fs::metadata(&file).map(|m| m.len() > 0).unwrap_or(false) {
        return Some((file, true));
    }
    fetch(g, file, g.store_art.clone(), "boxArtImage", on_ready);
    None
}
/// the wide picture for the game page's background
pub fn hero_file(g: &Game, on_ready: impl Fn() + Send + 'static) -> Option<PathBuf> {
    if let Some(id) = &g.steam {
        let dir = Path::new(&steam::root()).join(r"appcache\librarycache").join(id);
        return find_file(&dir, "library_hero.jpg");
    }
    if g.store.is_some() {
        let f = art_dir().join(format!("{}-hero.jpg", g.id));
        if fs::metadata(&f).map(|m| m.len() > 0).unwrap_or(false) {
            return Some(f);
        }
        fetch(g, f, g.store_hero.clone(), "galaxyBackgroundImage", on_ready);
    }
    None
}
/// where your own logo for a game goes
pub fn own_logo(g: &Game) -> PathBuf {
    paths().root.join("icons").join(format!("{}-logo.png", g.id))
}
/// the game's name as its own see-through logo: yours, else the store's (Steam keeps them on the PC)
pub fn logo_file(g: &Game, on_ready: impl Fn() + Send + 'static) -> Option<PathBuf> {
    let own = own_logo(g);
    if own.is_file() {
        return Some(own);
    }
    let mut url = g.store_logo.clone();
    if let Some(id) = &g.steam {
        let dir = Path::new(&steam::root()).join(r"appcache\librarycache").join(id);
        if let Some(f) = find_file(&dir, "logo.png") {
            return Some(f);
        }
        url = Some(format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}/logo.png", id));
    }
    url.as_ref()?;
    let f = art_dir().join(format!("{}-logo.png", g.id));
    if fs::metadata(&f).map(|m| m.len() > 0).unwrap_or(false) {
        return Some(f);
    }
    fetch(g, f, url, "", on_ready);
    None
}
fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    None
}
fn all_jpgs(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            all_jpgs(&p, out);
        } else if p.extension().map(|x| x.eq_ignore_ascii_case("jpg")).unwrap_or(false) {
            out.push(p);
        }
    }
}
fn fetch(g: &Game, file: PathBuf, url: Option<String>, gog_key: &'static str, done: impl Fn() + Send + 'static) {
    {
        let mut f = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
        if !f.get_or_insert_with(HashSet::new).insert(file.clone()) {
            return;
        }
    }
    let (store, sid) = (g.store.clone(), g.store_id.clone());
    std::thread::spawn(move || {
        let agent = ureq::AgentBuilder::new().user_agent("Cove").build();
        let mut url = url;
        if url.is_none() && store.as_deref() == Some("gog") {
            if let Some(text) = sid.and_then(|id| agent.get(&format!("https://api.gog.com/v2/games/{}", id)).call().ok()?.into_string().ok()) {
                let re = Regex::new(&format!("\"{}\":\\{{\"href\":\"([^\"]+)\"", gog_key)).unwrap();
                url = re.captures(&text).map(|c| c[1].replace("\\/", "/"));
            }
        }
        let Some(url) = url else { return };
        let _ = fs::create_dir_all(art_dir());
        let part = file.with_extension("jpg.part");
        let ok = (|| -> Option<()> {
            let resp = agent.get(&url).call().ok()?;
            let mut buf = vec![];
            std::io::Read::read_to_end(&mut resp.into_reader(), &mut buf).ok()?;
            fs::write(&part, buf).ok()?;
            let _ = fs::remove_file(&file);
            fs::rename(&part, &file).ok()
        })();
        if ok.is_some() {
            done();
        } else {
            let _ = fs::remove_file(&part);
        }
    });
}

pub fn open(uri: &str) {
    let _ = crate::win::shell_execute(uri, None, None, false);
}

// ---------- Steam ----------
pub mod steam {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;
    use std::sync::OnceLock;

    static ROOT: OnceLock<String> = OnceLock::new();
    pub fn root() -> String {
        ROOT.get_or_init(|| {
            RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(r"Software\Valve\Steam")
                .and_then(|k| k.get_value::<String, _>("SteamPath"))
                .map(|s| s.replace('/', "\\"))
                .unwrap_or_default()
        })
        .clone()
    }
    fn libraries() -> Vec<PathBuf> {
        let root = root();
        let mut l: Vec<PathBuf> = vec![];
        if root.is_empty() {
            return l;
        }
        l.push(Path::new(&root).join("steamapps"));
        if let Ok(t) = fs::read_to_string(Path::new(&root).join(r"steamapps\libraryfolders.vdf")) {
            for c in Regex::new("\"path\"\\s+\"([^\"]+)\"").unwrap().captures_iter(&t) {
                l.push(Path::new(&c[1].replace(r"\\", r"\")).join("steamapps"));
            }
        }
        let mut seen = HashSet::new();
        l.retain(|p| seen.insert(p.to_string_lossy().to_lowercase()));
        l
    }
    fn val(t: &str, k: &str) -> Option<String> {
        Regex::new(&format!("\"{}\"\\s+\"([^\"]*)\"", regex::escape(k))).unwrap().captures(t).map(|c| c[1].to_string())
    }
    struct Manifest {
        lib: PathBuf,
        flags: i64,
        installdir: Option<String>,
        buildid: Option<String>,
        size: u64,
        language: Option<String>,
    }
    fn manifest(g: &Game) -> Option<Manifest> {
        let id = g.steam.as_ref()?;
        for l in libraries() {
            let f = l.join(format!("appmanifest_{}.acf", id));
            let Ok(t) = fs::read_to_string(&f) else { continue };
            let lang = Regex::new("\"UserConfig\"\\s*\\{[^}]*\"language\"\\s+\"([^\"]*)\"").unwrap().captures(&t).map(|c| c[1].to_string());
            return Some(Manifest {
                flags: val(&t, "StateFlags").and_then(|x| x.parse().ok()).unwrap_or(0),
                installdir: val(&t, "installdir"),
                buildid: val(&t, "buildid"),
                size: val(&t, "SizeOnDisk").and_then(|x| x.parse().ok()).unwrap_or(0),
                language: lang,
                lib: l,
            });
        }
        None
    }
    pub fn size_on_disk(g: &Game) -> u64 {
        manifest(g).map(|m| m.size).unwrap_or(0)
    }
    pub fn install_dir(g: &Game) -> Option<String> {
        let m = manifest(g)?;
        Some(m.lib.join("common").join(m.installdir?).to_string_lossy().to_string())
    }
    pub fn language(g: &Game) -> Option<String> {
        let l = manifest(g)?.language?;
        let mut c = l.chars();
        let first = c.next()?;
        Some(first.to_uppercase().collect::<String>() + c.as_str())
    }
    pub fn detect(g: &mut Game) -> Option<Installed> {
        let m = manifest(g)?;
        let dir = m.lib.join("common").join(m.installdir.clone()?);
        if m.flags & 4 == 0 || !dir.is_dir() {
            return None;
        }
        g.dir = dir.to_string_lossy().to_string();
        let lang = language(g);
        let sub = format!(
            "Steam{}{}",
            m.buildid.as_ref().map(|b| format!("  \u{2022}  build {}", b)).unwrap_or_default(),
            match lang {
                Some(l) if !g.languages.is_empty() => format!("  \u{2022}  {}", l),
                _ => String::new(),
            }
        );
        Some(Installed { version: "Steam".into(), tag: m.buildid, sub, ..Default::default() })
    }
    pub fn running_app() -> String {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|k| k.get_value::<u32, _>("RunningAppID"))
            .map(|v| if v > 0 { v.to_string() } else { String::new() })
            .unwrap_or_default()
    }

    // ---------- what Steam knows about your play ----------
    #[derive(Default, Clone)]
    pub struct Stats {
        pub minutes: i64,
        pub last: Option<chrono::DateTime<chrono::Local>>,
        pub achieved: i64,
        pub ach_total: i64,
    }
    pub fn user_config_dir() -> Option<PathBuf> {
        user_config()
    }
    /// this PC's Steam user as a 64-bit Steam ID (the most recently used userdata folder)
    pub fn my_id() -> Option<String> {
        let d = Path::new(&root()).join("userdata");
        let best = fs::read_dir(d)
            .ok()?
            .flatten()
            .filter(|x| {
                let n = x.file_name().to_string_lossy().to_string();
                !n.is_empty() && n != "0" && n.chars().all(|c| c.is_ascii_digit())
            })
            .max_by_key(|x| fs::metadata(x.path().join(r"config\localconfig.vdf")).and_then(|m| m.modified()).ok())?;
        let n: i64 = best.file_name().to_string_lossy().parse().ok()?;
        Some((76561197960265728i64 + n).to_string())
    }
    fn user_config() -> Option<PathBuf> {
        let d = Path::new(&root()).join("userdata");
        fs::read_dir(d)
            .ok()?
            .flatten()
            .map(|x| x.path().join(r"config\localconfig.vdf"))
            .filter(|f| f.is_file())
            .max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())
            .and_then(|f| f.parent().map(|p| p.to_path_buf()))
    }
    static LOCALCONFIG: Mutex<Option<(PathBuf, std::time::SystemTime, String)>> = Mutex::new(None);
    /// what Steam knows, kept: localconfig.vdf is looked at again at most every 2 seconds (Home and the sorts ask
    /// for every Steam game, many times a frame)
    pub fn stats_of(g: &Game) -> Option<Stats> {
        type Cache = (Option<std::time::Instant>, Option<std::time::SystemTime>, std::collections::HashMap<String, Option<Stats>>);
        static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
        let id = g.steam.as_ref()?;
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let c = c.get_or_insert_with(|| (None, None, Default::default()));
        if c.0.map(|t| t.elapsed() > std::time::Duration::from_secs(2)).unwrap_or(true) {
            c.0 = Some(std::time::Instant::now());
            let t = if root().is_empty() { None } else { user_config().and_then(|u| fs::metadata(u.join("localconfig.vdf")).and_then(|m| m.modified()).ok()) };
            if t != c.1 {
                c.1 = t;
                c.2.clear();
            }
        }
        if let Some(v) = c.2.get(id) {
            return v.clone();
        }
        let v = stats_read(g);
        c.2.insert(id.clone(), v.clone());
        v
    }
    fn stats_read(g: &Game) -> Option<Stats> {
        let id = g.steam.as_ref()?;
        if root().is_empty() {
            return None;
        }
        let uc = user_config()?;
        let f = uc.join("localconfig.vdf");
        let t = fs::metadata(&f).and_then(|m| m.modified()).ok()?;
        let mut lc = LOCALCONFIG.lock().unwrap_or_else(|e| e.into_inner());
        if lc.as_ref().map(|x| x.0 != f || x.1 != t).unwrap_or(true) {
            *lc = Some((f.clone(), t, fs::read_to_string(&f).ok()?));
        }
        let text = &lc.as_ref()?.2;
        let mut s = Stats::default();
        if let Some(m) = Regex::new("\"apps\"\\s*\\{").unwrap().find(text) {
            let needle = format!("\"{}\"", id);
            let mut at = text[m.end()..].find(&needle).map(|i| i + m.end());
            while let Some(a) = at {
                let bytes = text.as_bytes();
                let mut open = a + needle.len();
                while open < bytes.len() && (bytes[open] as char).is_whitespace() {
                    open += 1;
                }
                if open < bytes.len() && bytes[open] == b'{' {
                    let mut depth = 0;
                    let mut end = open;
                    while end < bytes.len() {
                        if bytes[end] == b'{' {
                            depth += 1;
                        } else if bytes[end] == b'}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        end += 1;
                    }
                    let block = &text[open..end.min(text.len())];
                    if let Some(c) = Regex::new("\"Playtime\"\\s+\"(\\d+)\"").unwrap().captures(block) {
                        s.minutes = c[1].parse().unwrap_or(0);
                    }
                    if let Some(c) = Regex::new("\"LastPlayed\"\\s+\"(\\d+)\"").unwrap().captures(block) {
                        let t: i64 = c[1].parse().unwrap_or(0);
                        if t > 0 {
                            s.last = chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local));
                        }
                    }
                    break;
                }
                at = text[a + 1..].find(&needle).map(|i| i + a + 1);
            }
        }
        if let Ok(j) = fs::read_to_string(uc.join("librarycache").join(format!("{}.json", id))) {
            if let Some(c) = Regex::new("\"nTotal\":(\\d+)").unwrap().captures(&j) {
                s.ach_total = c[1].parse().unwrap_or(0);
            }
            if let Some(c) = Regex::new("\"nAchieved\":(\\d+)").unwrap().captures(&j) {
                s.achieved = c[1].parse().unwrap_or(0);
            }
        }
        Some(s)
    }

    fn not_a_game(n: &str) -> bool {
        Regex::new(r"(?i)Redistributable|Steamworks|Proton|Steam Linux Runtime|SteamVR|Dedicated Server|Soundtrack|\bSDK\b|Wallpaper Engine").unwrap().is_match(n)
    }
    fn steam_tile(id: &str, name: &str) -> Game {
        let mut g = tile("steam", id, name);
        g.id = format!("steam{}", id);
        g.store = None;
        g.store_id = None;
        g.steam = Some(id.into());
        g.source = "STEAM".into();
        if g.short == "?" {
            g.short = "S".into();
        }
        g.series = "steam".into();
        g.needs = format!("{} from your Steam library: the launcher asks Steam to install it, and Steam keeps it up to date.", name);
        g.accent = "#3d6f9e".into();
        g.accent2 = "#9fc6e8".into();
        g
    }
    /// the games in your Steam library (Settings > General > Steam games): "library" (the default) every game you
    /// own, "installed" only the installed ones, "listed" only games.json's
    pub fn add_installed(cat: &mut Catalog) {
        let mode = settings::get("SteamLibrary");
        let root = root();
        if mode == "listed" || root.is_empty() {
            return;
        }
        let mut known: HashSet<String> = cat.games.iter().filter_map(|x| x.steam.clone()).collect();
        let mut found = vec![];
        if mode != "installed" && mode != "all" {
            let art: HashSet<String> = fs::read_dir(Path::new(&root).join(r"appcache\librarycache"))
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.path().is_dir())
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            for (id, name) in app_info_games(&root) {
                if art.contains(&id) && !known.contains(&id) && !not_a_game(&name) && !name.to_lowercase().ends_with(" public test") {
                    known.insert(id.clone());
                    found.push(steam_tile(&id, &name));
                }
            }
        }
        for lib in libraries() {
            for e in fs::read_dir(&lib).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                    continue;
                }
                let Ok(t) = fs::read_to_string(e.path()) else { continue };
                let (id, name) = (val(&t, "appid"), val(&t, "name"));
                let fl: i64 = val(&t, "StateFlags").and_then(|x| x.parse().ok()).unwrap_or(0);
                let (Some(id), Some(name)) = (id, name) else { continue };
                if name.is_empty() || fl & 4 == 0 || known.contains(&id) || id == "228980" || not_a_game(&name) {
                    continue;
                }
                known.insert(id.clone());
                found.push(steam_tile(&id, &name));
            }
        }
        found.sort_by_key(|g| g.name.to_lowercase());
        let mut rank = 1000;
        for mut g in found {
            g.from_library = true;
            g.settings_label = g.name.clone();
            g.check_file = String::new();
            g.rank = rank;
            rank += 1;
            cat.games.push(g);
        }
    }

    /// appinfo.vdf (binary): app id -> name, for the apps whose type is "game". Versions 27-29.
    fn app_info_games(root: &str) -> Vec<(String, String)> {
        let mut r = vec![];
        let Ok(b) = fs::read(Path::new(root).join(r"appcache\appinfo.vdf")) else { return r };
        if b.len() < 16 {
            return r;
        }
        let u32_at = |p: usize| -> Option<u32> { b.get(p..p + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())) };
        let magic = u32_at(0).unwrap_or(0);
        let (mut pos, mut hdr) = (8usize, 60usize);
        let mut keys: Option<Vec<String>> = None;
        if magic == 0x0756_4429 {
            let st = i64::from_le_bytes(b[8..16].try_into().unwrap()) as usize;
            pos = 16;
            let Some(n) = u32_at(st) else { return r };
            let mut p = st + 4;
            let mut k = vec![];
            for _ in 0..n {
                let Some(e) = b[p..].iter().position(|x| *x == 0) else { return r };
                k.push(String::from_utf8_lossy(&b[p..p + e]).to_string());
                p += e + 1;
            }
            keys = Some(k);
        } else if magic == 0x0756_4427 {
            hdr = 40;
        } else if magic != 0x0756_4428 {
            return r;
        }
        while pos + 8 <= b.len() {
            let app = u32_at(pos).unwrap_or(0);
            if app == 0 {
                break;
            }
            let size = u32_at(pos + 4).unwrap_or(0) as usize;
            let start = pos + 8;
            let mut p = start + hdr;
            if let Some(root) = read_kv(&b, &mut p, keys.as_deref()) {
                let top = match root.get("appinfo") {
                    Some(Kv::Map(m)) => m,
                    _ => &root,
                };
                if let Some(Kv::Map(c)) = top.get("common") {
                    if let (Some(Kv::Str(t)), Some(Kv::Str(nm))) = (c.get("type"), c.get("name")) {
                        if t.eq_ignore_ascii_case("game") && !nm.is_empty() {
                            r.push((app.to_string(), nm.trim().to_string()));
                        }
                    }
                }
            }
            pos = start + size;
        }
        r
    }
    enum Kv {
        Map(std::collections::HashMap<String, Kv>),
        Str(String),
        Num,
    }
    fn read_kv(b: &[u8], p: &mut usize, keys: Option<&[String]>) -> Option<std::collections::HashMap<String, Kv>> {
        let mut d = std::collections::HashMap::new();
        loop {
            let t = *b.get(*p)?;
            *p += 1;
            if t == 8 {
                return Some(d);
            }
            let k = if let Some(keys) = keys {
                let i = u32::from_le_bytes(b.get(*p..*p + 4)?.try_into().ok()?) as usize;
                *p += 4;
                keys.get(i)?.to_lowercase()
            } else {
                let e = b[*p..].iter().position(|x| *x == 0)?;
                let s = String::from_utf8_lossy(&b[*p..*p + e]).to_lowercase();
                *p += e + 1;
                s
            };
            let v = match t {
                0 => Kv::Map(read_kv(b, p, keys)?),
                1 => {
                    let e = b[*p..].iter().position(|x| *x == 0)?;
                    let s = String::from_utf8_lossy(&b[*p..*p + e]).to_string();
                    *p += e + 1;
                    Kv::Str(s)
                }
                2 | 3 | 4 | 6 => {
                    *p += 4;
                    Kv::Num
                }
                7 | 10 => {
                    *p += 8;
                    Kv::Num
                }
                _ => return None,
            };
            d.insert(k, v);
        }
    }

    pub fn open(what: &str, g: &Game) {
        super::open(&format!("steam://{}/{}", what, g.steam.clone().unwrap_or_default()));
    }
    /// Steam's own artwork: the tall library picture, else the header (true when tall)
    pub fn art(g: &Game) -> Option<(PathBuf, bool)> {
        let dir = Path::new(&root()).join(r"appcache\librarycache").join(g.steam.as_ref()?);
        if !dir.is_dir() {
            return None;
        }
        let mut files = vec![];
        all_jpgs(&dir, &mut files);
        let pick = |names: &[&str]| {
            names.iter().find_map(|n| files.iter().find(|f| f.file_name().map(|x| x.to_string_lossy().eq_ignore_ascii_case(n)).unwrap_or(false)).cloned())
        };
        if let Some(t) = pick(&["library_600x900.jpg", "library_capsule.jpg"]) {
            return Some((t, true));
        }
        pick(&["header.jpg", "library_header.jpg"]).map(|w| (w, false))
    }
}

// ---------- Epic Games ----------
pub mod epic {
    use super::*;
    fn data() -> PathBuf {
        let pd = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
        Path::new(&pd).join(r"Epic\EpicGamesLauncher\Data")
    }
    fn manifests() -> Vec<Obj> {
        fs::read_dir(data().join("Manifests"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().map(|x| x == "item").unwrap_or(false))
            .filter_map(|e| json::read_file(&e.path()))
            .collect()
    }
    fn is_game(m: &Obj) -> bool {
        let c = json::strings(Some(m), "AppCategories");
        c.iter().any(|x| x == "games") && !c.iter().any(|x| x == "addons")
    }
    pub fn library() -> Vec<Game> {
        let mut r: Vec<(String, Game)> = vec![];
        for m in manifests() {
            let (Some(app), Some(name)) = (json::str_(Some(&m), "AppName"), json::str_(Some(&m), "DisplayName")) else { continue };
            if !is_game(&m) || json::bool_(Some(&m), "bIsIncompleteInstall") {
                continue;
            }
            let mut g = tile("epic", &app, &name);
            g.store_ns = json::str_(Some(&m), "CatalogNamespace");
            g.store_item = json::str_(Some(&m), "CatalogItemId");
            r.push((app.to_lowercase(), g));
        }
        let cat = data().join(r"Catalog\catcache.bin");
        if let Ok(t) = fs::read_to_string(&cat) {
            use base64::Engine as _;
            if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(t.trim()) {
                if let Some(serde_json::Value::Array(items)) = json::parse(&String::from_utf8_lossy(&bytes)) {
                    let tm = Regex::new(r"(\w)\?([\s:]|$)").unwrap();
                    for it in items.iter().filter_map(|x| x.as_object()) {
                        let it = Some(it);
                        let cats: Vec<String> = json::arr(it, "categories").iter().filter_map(|c| json::str_(Some(c), "path")).collect();
                        if !cats.iter().any(|c| c == "games") || cats.iter().any(|c| c == "addons") {
                            continue;
                        }
                        let rel = json::arr(it, "releaseInfo").into_iter().next();
                        let (Some(app), Some(title)) = (rel.and_then(|r| json::str_(Some(r), "appId")), json::str_(it, "title")) else { continue };
                        let title = tm.replace_all(&title, "$1\u{2122}$2").to_string();
                        let imgs = json::arr(it, "keyImages");
                        let img = |ty: &str| imgs.iter().find(|k| json::str_(Some(k), "type").as_deref() == Some(ty)).and_then(|k| json::str_(Some(k), "url"));
                        let key = app.to_lowercase();
                        let idx = match r.iter().position(|(k, _)| *k == key) {
                            Some(i) => i,
                            None => {
                                let mut g = tile("epic", &app, &title);
                                g.store_ns = json::str_(it, "namespace");
                                g.store_item = json::str_(it, "id");
                                r.push((key, g));
                                r.len() - 1
                            }
                        };
                        let g = &mut r[idx].1;
                        if let Some(a) = img("DieselGameBoxTall") {
                            g.store_art = Some(format!("{}{}h=480&w=360&resize=1", a, if a.contains('?') { "&" } else { "?" }));
                        }
                        if let Some(l) = img("DieselGameBoxLogo") {
                            g.store_logo = Some(format!("{}{}w=900&resize=1", l, if l.contains('?') { "&" } else { "?" }));
                        }
                        if let Some(w) = img("DieselGameBox") {
                            g.store_hero = Some(format!("{}{}w=1600&resize=1", w, if w.contains('?') { "&" } else { "?" }));
                        }
                    }
                }
            }
        }
        r.into_iter().map(|x| x.1).collect()
    }
    fn manifest_of(g: &Game) -> Option<Obj> {
        let id = g.store_id.as_deref()?;
        manifests().into_iter().find(|x| json::str_(Some(x), "AppName").map(|a| a.eq_ignore_ascii_case(id)).unwrap_or(false))
    }
    pub fn detect(g: &mut Game) -> Option<Installed> {
        let m = manifest_of(g)?;
        if json::bool_(Some(&m), "bIsIncompleteInstall") {
            return None;
        }
        let dir = json::str_(Some(&m), "InstallLocation")?;
        if !Path::new(&dir).is_dir() {
            return None;
        }
        g.dir = dir;
        let ver = json::str_(Some(&m), "AppVersionString");
        Some(Installed {
            version: "Epic".into(),
            sub: format!("Epic Games{}", ver.as_ref().map(|v| format!("  \u{2022}  {}", v)).unwrap_or_default()),
            tag: ver,
            ..Default::default()
        })
    }
    pub fn install_size(g: &Game) -> u64 {
        manifest_of(g).map(|m| json::num(Some(&m), "InstallSize") as u64).unwrap_or(0)
    }
    pub fn uri(g: &Game, action: &str) -> String {
        let id = format!(
            "{}:{}:{}",
            g.store_ns.clone().unwrap_or_default(),
            g.store_item.clone().unwrap_or_default(),
            g.store_id.clone().unwrap_or_default()
        );
        let esc: String = id
            .bytes()
            .map(|c| if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) { (c as char).to_string() } else { format!("%{:02X}", c) })
            .collect();
        format!("com.epicgames.launcher://apps/{}?action={}{}", esc, action, if action == "launch" { "&silent=true" } else { "" })
    }
}

// ---------- GOG ----------
pub mod gog {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;
    const KEY: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    fn s(k: &RegKey, n: &str) -> Option<String> {
        k.get_value::<String, _>(n).ok().filter(|x| !x.is_empty())
    }
    fn fill(g: &mut Game, k: &RegKey) {
        g.store_exe = s(k, "launchCommand").or_else(|| s(k, "exe"));
        g.store_args = s(k, "launchParam");
        g.store_uninstall = s(k, "uninstallCommand");
    }
    pub fn installed() -> Vec<Game> {
        let mut l = vec![];
        let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(KEY) else { return l };
        for id in k.enum_keys().flatten() {
            let Ok(sk) = k.open_subkey(&id) else { continue };
            let Some(name) = s(&sk, "gameName") else { continue };
            if s(&sk, "dependsOn").is_some() {
                continue; // a DLC: part of its game
            }
            let mut g = tile("gog", &id, &name);
            fill(&mut g, &sk);
            l.push(g);
        }
        l
    }
    pub fn detect(g: &mut Game) -> Option<Installed> {
        let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(format!(r"{}\{}", KEY, g.store_id.as_deref()?)).ok()?;
        let dir = s(&k, "path")?;
        if !Path::new(&dir).is_dir() {
            return None;
        }
        g.dir = dir;
        fill(g, &k);
        let ver = s(&k, "ver");
        Some(Installed {
            version: "GOG".into(),
            sub: format!("GOG{}", ver.as_ref().map(|v| format!("  \u{2022}  {}", v)).unwrap_or_default()),
            tag: ver,
            ..Default::default()
        })
    }
}

/// games that run in ScummVM: turn on its controller support before each start (Settings > Controller)
pub fn prepare_scummvm(g: &Game) {
    if settings::get("PadScummVm") == "off" || g.dir.is_empty() || !Path::new(&g.dir).is_dir() {
        return;
    }
    for dir in [PathBuf::from(&g.dir), Path::new(&g.dir).join("ScummVM_Windows")] {
        if !dir.join("scummvm.exe").is_file() {
            continue;
        }
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !(n.starts_with("scummvm") && n.ends_with(".ini")) {
                continue;
            }
            let Ok(text) = fs::read_to_string(e.path()) else { continue };
            let mut lines: Vec<String> = text.lines().map(String::from).collect();
            let sec = match lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[scummvm]")) {
                Some(s) => s,
                None => {
                    lines.insert(0, "[scummvm]".into());
                    0
                }
            };
            let end = lines.iter().skip(sec + 1).position(|l| l.trim_start().starts_with('[')).map(|i| i + sec + 1).unwrap_or(lines.len());
            let at = (sec + 1..end).find(|i| lines[*i].trim_start().to_lowercase().starts_with("joystick_num="));
            if let Some(a) = at {
                if lines[a].trim() == "joystick_num=0" {
                    continue;
                }
                lines[a] = "joystick_num=0".into();
            } else {
                lines.insert(sec + 1, "joystick_num=0".into());
            }
            let _ = fs::write(e.path(), lines.join("\r\n") + "\r\n");
        }
    }
}
