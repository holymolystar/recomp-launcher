// Data the launcher keeps: the game catalog (games.json), settings.json, cache.json (last known releases),
// playtime.json (written by playtime-worker.ps1) and roms.json (the game files picked before). Every file keeps the
// format Cove.exe uses, so both launchers can be used on the same folder.
use crate::json::{self, Obj};
use chrono::{DateTime, Local, NaiveDate};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

// ---------- paths ----------
pub struct Paths {
    pub root: PathBuf,
    pub logs: PathBuf,
    pub backups: PathBuf,
}
static PATHS: OnceLock<Paths> = OnceLock::new();
pub fn paths() -> &'static Paths {
    PATHS.get().expect("paths set at start")
}
pub fn set_root(root: PathBuf) {
    let _ = PATHS.set(Paths { logs: root.join("logs"), backups: root.join("backups"), root });
}
/// %VARIABLES% expanded, as Environment.ExpandEnvironmentVariables does
pub fn expand(p: &str) -> String {
    let re = regex::Regex::new(r"%([^%]+)%").unwrap();
    re.replace_all(p, |c: &regex::Captures| std::env::var(&c[1]).unwrap_or_else(|_| c[0].to_string())).to_string()
}
pub fn under(file: &str, dir: &str) -> bool {
    if file.is_empty() || dir.is_empty() {
        return false;
    }
    let d = format!("{}\\", dir.trim_end_matches('\\')).to_lowercase();
    file.to_lowercase().starts_with(&d)
}
pub fn is_rooted(p: &str) -> bool {
    let b = p.as_bytes();
    (b.len() >= 2 && b[1] == b':') || p.starts_with('\\') || p.starts_with('/')
}
pub fn combine(dir: &str, rel: &str) -> String {
    if is_rooted(rel) {
        return rel.to_string();
    }
    if dir.is_empty() {
        return rel.to_string();
    }
    format!("{}\\{}", dir.trim_end_matches('\\'), rel)
}

// ---------- the catalog ----------
#[derive(Clone, Default, Debug)]
pub struct RomSpec {
    pub kind: String, // file, folder, both, none
    pub formats: Vec<String>,
    pub ext: Vec<String>,
    pub folder_needs: Vec<Vec<String>>,
    pub filter: Option<String>,
    pub handoff: Option<String>,
    pub title_id: Option<String>,
    pub copy_as: Option<String>,
    pub copy_in: Vec<String>,
    pub has_nsp: bool,
    pub nsp_update: bool,
    /// an update may be given, but the base game is enough
    pub nsp_update_optional: bool,
    pub nsp_hint: Option<String>,
    pub nsp_update_id: Option<String>,
    pub disc: Option<String>,
}

#[derive(Clone, Default, Debug)]
pub struct Release {
    pub tag: String,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub url: Option<String>,
    pub sha: Option<String>,
    pub problem: Option<String>,
    pub checked: Option<String>,
    pub tool_tag: Option<String>,
    pub size: f64,
    pub older: Vec<Release>,
}
impl Release {
    pub fn to_obj(&self) -> Obj {
        let mut d = Obj::new();
        d.insert("Tag".into(), Value::String(self.tag.clone()));
        d.insert("Notes".into(), self.notes.clone().map(Value::String).unwrap_or(Value::Null));
        d.insert("Date".into(), self.date.clone().map(Value::String).unwrap_or(Value::Null));
        d.insert("Checked".into(), self.checked.clone().map(Value::String).unwrap_or(Value::Null));
        if let Some(u) = &self.url {
            d.insert("Url".into(), Value::String(u.clone()));
        }
        if self.size > 0.0 {
            d.insert("Size".into(), serde_json::json!(self.size));
        }
        if let Some(s) = &self.sha {
            d.insert("Sha".into(), Value::String(s.clone()));
        }
        if let Some(p) = &self.problem {
            d.insert("Problem".into(), Value::String(p.clone()));
        }
        if let Some(t) = &self.tool_tag {
            d.insert("ToolTag".into(), Value::String(t.clone()));
        }
        if !self.older.is_empty() {
            let l: Vec<Value> = self
                .older
                .iter()
                .map(|o| serde_json::json!({ "Tag": o.tag, "Date": o.date, "Notes": o.notes }))
                .collect();
            d.insert("Older".into(), Value::Array(l));
        }
        d
    }
    pub fn from_obj(d: &Obj) -> Option<Release> {
        let d = Some(d);
        let tag = json::str_(d, "Tag")?;
        let mut r = Release {
            tag,
            notes: json::str_(d, "Notes"),
            date: json::str_(d, "Date"),
            url: json::str_(d, "Url"),
            sha: json::str_(d, "Sha"),
            problem: json::str_(d, "Problem"),
            checked: json::str_(d, "Checked"),
            size: json::num(d, "Size"),
            tool_tag: json::str_(d, "ToolTag"),
            older: vec![],
        };
        for o in json::arr(d, "Older") {
            if let Some(t) = json::str_(Some(o), "Tag") {
                r.older.push(Release { tag: t, date: json::str_(Some(o), "Date"), notes: json::str_(Some(o), "Notes"), ..Default::default() });
            }
        }
        Some(r)
    }
    pub fn checked_at(&self) -> Option<DateTime<Local>> {
        parse_time(self.checked.as_deref()?)
    }
}

/// a time the way .NET's DateTime.TryParse reads the files: ISO 8601 with or without an offset
pub fn parse_time(s: &str) -> Option<DateTime<Local>> {
    if let Ok(t) = DateTime::parse_from_rfc3339(s.trim()) {
        return Some(t.with_timezone(&Local));
    }
    // "2026-11-29T00:11:20.1234567+01:00" (7 decimals) or without an offset
    let re = regex::Regex::new(r"^(\d{4}-\d{2}-\d{2})[T ](\d{2}:\d{2}:\d{2})(\.\d+)?(Z|[+-]\d{2}:\d{2})?$").ok()?;
    let c = re.captures(s.trim())?;
    let base = format!("{}T{}", &c[1], &c[2]);
    if let Some(off) = c.get(4) {
        let o = if off.as_str() == "Z" { "+00:00" } else { off.as_str() };
        return DateTime::parse_from_rfc3339(&format!("{}{}", base, o)).ok().map(|t| t.with_timezone(&Local));
    }
    let naive = chrono::NaiveDateTime::parse_from_str(&base, "%Y-%m-%dT%H:%M:%S").ok()?;
    naive.and_local_timezone(Local).single()
}
pub fn now_iso() -> String {
    iso7(&Local::now())
}
/// a time as .NET's "o" format writes it: seven digits after the second (chrono has no %.7f)
pub fn iso7(t: &DateTime<Local>) -> String {
    use chrono::Timelike;
    format!("{}.{:07}{}", t.format("%Y-%m-%dT%H:%M:%S"), t.nanosecond().min(999_999_999) / 100, t.format("%:z"))
}

#[derive(Clone, Debug)]
pub struct Installed {
    pub version: String, // what the launcher shows, without a leading v
    pub tag: Option<String>,
    pub when: Option<DateTime<Local>>,
    pub sub: String,
    pub tool_version: Option<String>,
}
impl Default for Installed {
    fn default() -> Self {
        Installed { version: "?".into(), tag: None, when: None, sub: String::new(), tool_version: None }
    }
}
impl Installed {
    /// "v1.2.0", but a named release ("low-vram") as it is
    pub fn label(&self) -> String {
        if self.version.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
            format!("v{}", self.version)
        } else if self.version == "?" {
            "installed".into()
        } else {
            self.version.clone()
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Missing,
    Checking,
    Current,
    Update,
    Problem,
    Offline,
    Installing,
    Updating,
    Uninstalling,
    Converting,
}

#[derive(Clone, Default, Debug)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub short: String,
    pub source: String,
    pub exe: String,
    pub proc_: Option<String>,
    pub settings_key: Option<String>,
    pub launch: Option<String>,
    pub repo: Option<String>,
    pub asset: Option<String>,
    pub not_asset: Option<String>,
    pub accent: String,
    pub accent2: String,
    pub backup: Option<String>,
    pub keep: Option<String>,
    pub replace: Option<String>,
    pub first_run: Option<String>,
    pub setup_arg: Option<String>,
    pub rebuild: Option<String>,
    pub needs: String,
    pub default_dir: Option<String>,
    pub series: String,
    pub settings_label: String,
    pub check_file: String,
    pub saves: Option<String>,
    pub play_args: Option<String>,
    pub play_if: Option<String>,
    pub build_version: Option<String>,
    pub builds: Option<String>,
    pub online: Option<String>,
    pub pre: bool,
    pub no_sha: bool,
    pub console: bool,
    pub free: bool,
    pub own_guide: bool,
    pub steam: Option<String>,
    pub setup: Option<String>,
    pub languages: Vec<String>,
    pub store: Option<String>,
    pub store_id: Option<String>,
    pub store_ns: Option<String>,
    pub store_item: Option<String>,
    pub store_exe: Option<String>,
    pub store_args: Option<String>,
    pub store_uninstall: Option<String>,
    pub store_art: Option<String>,
    pub store_hero: Option<String>,
    pub store_logo: Option<String>,
    pub platform: Option<String>,
    pub helpers: Option<String>,
    pub port_watch: bool,
    pub watch: bool,
    pub ready: Option<String>,
    pub from_library: bool,
    pub rom: RomSpec,
    pub rank: i32,

    // live state
    pub dir: String,
    pub worker: String,
    pub backups: String,
    pub inst: Option<Installed>,
    pub latest: Option<Release>,
    pub state: Option<State>,
    pub rom_path: Option<String>,
    pub hidden: bool,
}
impl Game {
    pub fn state(&self) -> State {
        self.state.unwrap_or(State::Missing)
    }
    pub fn by_store(&self) -> bool {
        self.steam.is_some() || self.store.is_some()
    }
    pub fn store_name(&self) -> Option<&'static str> {
        if self.steam.is_some() {
            Some("Steam")
        } else {
            match self.store.as_deref() {
                Some("epic") => Some("Epic Games"),
                Some("gog") => Some("GOG"),
                _ => None,
            }
        }
    }
    pub fn is_busy(&self) -> bool {
        matches!(self.state(), State::Installing | State::Updating | State::Uninstalling | State::Converting)
    }
}

pub struct Catalog {
    pub games: Vec<Game>,
    pub series_rank: HashMap<String, i32>,
}
impl Catalog {
    pub fn load(path: &Path) -> Result<Catalog, String> {
        let root = json::read_file(path).ok_or_else(|| format!("games.json is missing or broken: {}", path.display()))?;
        let root = Some(&root);
        let mut series_rank = HashMap::new();
        if let Some(sr) = json::obj(root, "SeriesRank") {
            for (k, v) in sr {
                series_rank.insert(k.clone(), v.as_f64().unwrap_or(50.0) as i32);
            }
        }
        let order = json::strings(root, "Order");
        let mut games = vec![];
        for (i, d) in json::arr(root, "Games").into_iter().enumerate() {
            let d = Some(d);
            let s = |k: &str| json::str_(d, k);
            let mut g = Game {
                id: s("Id").unwrap_or_default(),
                name: s("Name").unwrap_or_default(),
                short: s("Short").unwrap_or_default(),
                source: s("Source").unwrap_or_default(),
                exe: s("Exe").unwrap_or_default(),
                proc_: s("Proc"),
                settings_key: s("SettingsKey"),
                launch: s("Launch"),
                repo: s("Repo"),
                asset: s("Asset"),
                not_asset: s("NotAsset"),
                accent: s("Accent").unwrap_or_else(|| "#3fb8a0".into()).to_lowercase(),
                accent2: s("Accent2").unwrap_or_else(|| "#d9b45a".into()).to_lowercase(),
                backup: s("Backup"),
                keep: s("Keep"),
                replace: s("Replace"),
                first_run: s("FirstRun"),
                setup_arg: s("SetupArg"),
                play_args: s("PlayArgs"),
                play_if: s("PlayIf"),
                rebuild: s("Rebuild"),
                online: s("Online"),
                builds: s("Builds"),
                build_version: s("BuildVersion"),
                needs: s("Needs").unwrap_or_default(),
                default_dir: s("DefaultDir"),
                series: s("Series").unwrap_or_else(|| "nintendo".into()),
                settings_label: s("SettingsLabel").unwrap_or_default(),
                check_file: s("CheckFile").unwrap_or_default(),
                saves: s("Saves"),
                own_guide: json::bool_(d, "OwnGuide"),
                pre: json::bool_(d, "Pre"),
                free: json::bool_(d, "Free"),
                watch: json::bool_(d, "Watch"),
                port_watch: json::bool_(d, "PortWatch"),
                no_sha: json::bool_(d, "NoSha"),
                console: json::bool_(d, "Console"),
                setup: s("Setup"),
                platform: s("Platform"),
                helpers: s("Helpers"),
                ready: s("Ready"),
                steam: s("Steam"),
                languages: json::strings(d, "Languages"),
                ..Default::default()
            };
            if g.settings_label.is_empty() {
                g.settings_label = g.name.clone();
            }
            if g.check_file.is_empty() {
                g.check_file = g.exe.clone();
            }
            g.rank = order.iter().position(|x| *x == g.id).map(|r| r as i32).unwrap_or(100 + i as i32);
            if let Some(rs) = json::obj(d, "Rom") {
                let rs = Some(rs);
                g.rom.kind = json::str_(rs, "Kind").unwrap_or_else(|| "none".into());
                g.rom.formats = json::strings(rs, "Formats");
                g.rom.ext = json::strings(rs, "Ext").into_iter().map(|x| x.to_lowercase()).collect();
                if let Some(Value::Array(fnd)) = rs.and_then(|r| r.get("FolderNeeds")) {
                    for set in fnd {
                        match set {
                            Value::String(x) => g.rom.folder_needs.push(vec![x.clone()]),
                            Value::Array(a) => g.rom.folder_needs.push(a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
                            _ => {}
                        }
                    }
                }
                g.rom.filter = json::str_(rs, "Filter");
                g.rom.handoff = json::str_(rs, "Handoff");
                g.rom.title_id = json::str_(rs, "TitleId");
                g.rom.copy_as = json::str_(rs, "CopyAs");
                g.rom.copy_in = json::strings(rs, "CopyIn");
                g.rom.disc = json::str_(rs, "Disc");
                if let Some(nsp) = json::obj(rs, "Nsp") {
                    g.rom.has_nsp = true;
                    g.rom.nsp_update = json::bool_(Some(nsp), "Update");
                    g.rom.nsp_update_optional = json::bool_(Some(nsp), "UpdateOptional");
                    g.rom.nsp_hint = json::str_(Some(nsp), "Hint");
                    g.rom.nsp_update_id = json::str_(Some(nsp), "UpdateId");
                }
            } else {
                g.rom.kind = "none".into();
            }
            games.push(g);
        }
        Ok(Catalog { games, series_rank })
    }
    pub fn series_of(&self, g: &Game) -> i32 {
        *self.series_rank.get(&g.series).unwrap_or(&50)
    }
}

// ---------- settings.json: string values, the same keys as Cove.exe (game folders are "<Name>Dir") ----------
pub struct SettingsData {
    pub path: PathBuf,
    pub values: Obj,
    /// SettingsKey -> DefaultDir, from the catalog
    pub dir_defaults: HashMap<String, String>,
}
static SETTINGS: OnceLock<Mutex<SettingsData>> = OnceLock::new();
fn settings() -> std::sync::MutexGuard<'static, SettingsData> {
    SETTINGS.get().expect("settings loaded").lock().unwrap_or_else(|e| e.into_inner())
}
fn builtin_default(key: &str) -> Option<&'static str> {
    Some(match key {
        "TotkUpdaterDir" => r"C:\Games\TOTK Updater",
        "Fullscreen" => "",
        "LastGame" => "totk",
        "SortMode" => "default",
        "CloseOnPlay" => "on",
        "AutoCheck" => "on",
        "GitHubToken" => "",
        "ViewMode" => "home",
        "Hidden" => "",
        "SoundVolume" => "50",
        _ => return None,
    })
}
pub mod settings {
    use super::*;
    pub fn load(path: &Path, games: &[Game]) {
        let values = json::read_file(path).unwrap_or_default();
        let dir_defaults = games
            .iter()
            .filter_map(|g| Some((g.settings_key.clone()?, g.default_dir.clone().unwrap_or_default())))
            .collect();
        let _ = SETTINGS.set(Mutex::new(SettingsData { path: path.to_path_buf(), values, dir_defaults }));
    }
    pub fn get(key: &str) -> String {
        if super::SETTINGS.get().is_none() {
            return builtin_default(key).unwrap_or("").into();
        }
        let s = super::settings();
        if let Some(v) = json::str_(Some(&s.values), key) {
            if !v.is_empty() {
                return v;
            }
        }
        if let Some(d) = builtin_default(key) {
            return d.into();
        }
        s.dir_defaults.get(key).cloned().unwrap_or_default()
    }
    pub fn default(key: &str) -> String {
        if let Some(d) = builtin_default(key) {
            return d.into();
        }
        super::settings().dir_defaults.get(key).cloned().unwrap_or_default()
    }
    pub fn set(key: &str, value: &str) {
        super::settings().values.insert(key.into(), Value::String(value.into()));
    }
    pub fn on(key: &str) -> bool {
        get(key) != "off"
    }
    /// a run that only takes a picture (-snapshot) writes nothing
    pub static READ_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub fn save() {
        if READ_ONLY.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let mut s = super::settings();
        let missing: Vec<(String, String)> =
            s.dir_defaults.iter().filter(|(k, _)| !s.values.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
        for (k, v) in missing {
            s.values.insert(k, Value::String(v));
        }
        let _ = json::write_file(&s.path, &s.values);
    }
    pub fn in_list(key: &str, id: &str) -> bool {
        format!(",{},", get(key)).contains(&format!(",{},", id))
    }
}

// ---------- cache.json: the last release found for each game ----------
static CACHE: OnceLock<Mutex<(PathBuf, indexmap_like::Ordered)>> = OnceLock::new();
mod indexmap_like {
    pub type Ordered = Vec<(String, super::Release)>;
}
pub mod release_cache {
    use super::*;
    pub fn load(path: &Path) {
        let mut items = vec![];
        if let Some(d) = json::read_file(path) {
            for (k, v) in d.iter() {
                if let Some(r) = v.as_object().and_then(Release::from_obj) {
                    items.push((k.clone(), r));
                }
            }
        }
        let _ = CACHE.set(Mutex::new((path.to_path_buf(), items)));
    }
    pub fn get(id: &str) -> Option<Release> {
        let c = CACHE.get()?.lock().ok()?;
        c.1.iter().find(|(k, _)| k == id).map(|(_, r)| r.clone())
    }
    pub fn put(id: &str, r: Release) {
        let Some(m) = CACHE.get() else { return };
        let mut c = m.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = c.1.iter_mut().find(|(k, _)| k == id) {
            x.1 = r;
        } else {
            c.1.push((id.to_string(), r));
        }
        let mut o = Obj::new();
        for (k, r) in &c.1 {
            o.insert(k.clone(), Value::Object(r.to_obj()));
        }
        let _ = json::write_file(&c.0, &o);
    }
}

// ---------- playtime.json: { "<id>": { "total": seconds, "last": "ISO time", "sessions": n } } ----------
pub struct PlaytimeData {
    pub path: PathBuf,
    read: Option<std::time::SystemTime>,
    data: Obj,
    /// when the file's time was last looked at (at most once a second: Home asks for every game each frame)
    checked: Option<std::time::Instant>,
    /// the "last" times already read from data
    last: HashMap<String, Option<DateTime<Local>>>,
}
static PLAYTIME: OnceLock<Mutex<PlaytimeData>> = OnceLock::new();
pub mod playtime {
    use super::*;
    fn cell() -> std::sync::MutexGuard<'static, PlaytimeData> {
        PLAYTIME
            .get_or_init(|| Mutex::new(PlaytimeData { path: paths().root.join("playtime.json"), read: None, data: Obj::new(), checked: None, last: HashMap::new() }))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
    fn refresh(p: &mut PlaytimeData) {
        if p.checked.map(|c| c.elapsed() < std::time::Duration::from_secs(1)).unwrap_or(false) {
            return;
        }
        p.checked = Some(std::time::Instant::now());
        let t = std::fs::metadata(&p.path).and_then(|m| m.modified()).ok();
        if t.is_some() && t == p.read {
            return;
        }
        p.read = t;
        p.data = json::read_file(&p.path).unwrap_or_default();
        p.last.clear();
    }
    pub fn use_path(path: PathBuf) {
        let mut p = cell();
        p.path = path;
        p.read = None;
        p.data = Obj::new();
        p.checked = None;
        p.last.clear();
    }
    pub fn path() -> PathBuf {
        cell().path.clone()
    }
    pub fn total(id: &str) -> f64 {
        let mut p = cell();
        refresh(&mut p);
        json::num(json::obj(Some(&p.data), id), "total")
    }
    /// how many times it was started
    pub fn times(id: &str) -> i64 {
        let mut p = cell();
        refresh(&mut p);
        json::num(json::obj(Some(&p.data), id), "sessions") as i64
    }
    pub fn last(id: &str) -> Option<DateTime<Local>> {
        let mut p = cell();
        refresh(&mut p);
        if let Some(v) = p.last.get(id) {
            return *v;
        }
        let v = json::str_(json::obj(Some(&p.data), id), "last").and_then(|s| parse_time(&s));
        p.last.insert(id.to_string(), v);
        v
    }
    pub fn format(secs: f64) -> String {
        let m = (secs / 60.0).round() as i64;
        if m < 1 {
            return "just started".into();
        }
        if m < 60 {
            return format!("{} min", m);
        }
        format!("{} h {} min", m / 60, m % 60)
    }
    pub fn when(d: Option<DateTime<Local>>) -> String {
        let Some(d) = d else { return String::new() };
        let today: NaiveDate = Local::now().date_naive();
        let days = (today - d.date_naive()).num_days();
        if days <= 0 {
            "today".into()
        } else if days == 1 {
            "yesterday".into()
        } else if days < 7 {
            format!("{} days ago", days)
        } else {
            d.format("%b %-d").to_string()
        }
    }
}

// ---------- roms.json: the game file or folder picked for each game ("_keys": prod.keys) ----------
pub mod roms {
    use super::*;
    fn path() -> PathBuf {
        paths().root.join("roms.json")
    }
    pub fn get(id: &str) -> Option<String> {
        json::str_(json::read_file(&path()).as_ref(), id)
    }
    pub fn set(id: &str, value: &str) {
        let mut d = json::read_file(&path()).unwrap_or_default();
        d.insert(id.into(), Value::String(value.into()));
        let _ = json::write_file(&path(), &d);
    }
}
