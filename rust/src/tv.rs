// TV & Movies (TvData.cs, TvTidy.cs, TvMine.cs): where its lists come from, and what you make your own.
// Kept in tv.json next to the launcher (never in git):
//   your IPTV logins: an Xtream Codes login (server, username, password: live TV, movies and series with
//     categories, posters and episodes) or a playlist link (M3U). Passwords and links are encrypted with your Windows
//     account (DPAPI), so they only open on this PC, for you, and only ever go to that provider's server
//   free live TV: the public iptv-org lists of free-to-air channels (the Netherlands, and world news)
//   free to watch: legal free services (NPO Start, KIJK, Plex...) that open in the browser
//   your library: the video files in your own folders (Settings: TvFolders, default your Videos folder); series
//     are found by their S01E02 names
//   what you were watching (to resume) and your favourites
// And in tv-prefs.json (TvMine): already watched, tags, your categories' order / names / hidden ones / sorting, hidden
// channels, the channels watched last, start pages, the guide's settings, languages, your own details, reminders.
use crate::data::{paths, settings};
use crate::json::{self, Obj};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

// ---------- accounts and items ----------
#[derive(Default)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// xtream or m3u
    pub kind: String,
    pub server: String,
    pub user: String,
    pub pass: String,
    pub url: String,
    /// its profile picture: "a3" (one of the built-in ones) or a picture file
    pub avatar: String,
    /// the stream formats the provider allows (m3u8, ts)
    pub formats: Vec<String>,
    /// what the last sign-in said
    pub status: String,
    pub live: Option<Vec<It>>,
    pub movies: Option<Vec<It>>,
    pub series: Option<Vec<It>>,
    pub live_cats: HashMap<String, String>,
    pub movie_cats: HashMap<String, String>,
    pub series_cats: HashMap<String, String>,
    pub loaded: bool,
    pub loading: bool,
}
impl Account {
    pub fn base(&self) -> String {
        self.server.trim_end_matches('/').to_string()
    }
    pub fn all(&self) -> Vec<It> {
        let mut v = vec![];
        for l in [&self.live, &self.movies, &self.series].into_iter().flatten() {
            v.extend(l.iter().cloned());
        }
        v
    }
}
#[derive(Clone)]
pub struct Acc(pub Arc<RwLock<Account>>);
impl Acc {
    pub fn r(&self) -> RwLockReadGuard<'_, Account> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn w(&self) -> RwLockWriteGuard<'_, Account> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
    pub fn id(&self) -> String {
        self.r().id.clone()
    }
    pub fn same(&self, o: &Acc) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}

#[derive(Default, Clone)]
pub struct Item {
    /// live, movie, series, episode, service, file
    pub kind: String,
    pub id: Option<String>,
    pub title: String,
    pub group: String,
    pub image: String,
    pub backdrop: String,
    pub plot: String,
    pub year: String,
    pub rating: String,
    pub duration: String,
    pub url: String,
    pub ext: String,
    pub epg_id: String,
    pub genre: String,
    pub cast: String,
    pub season: i32,
    pub episode: i32,
    /// from Cinemeta: the title's logo, who directed it
    pub logo: String,
    pub director: String,
    /// a provider's language tag (NL, EN, PL...), read from the name
    pub lang: Option<String>,
    /// when the provider added it (a film) or last added to it (a series), Unix seconds: the New badges
    pub added: i64,
    /// a provider's channel that keeps past programmes (TV Archive), this many days
    pub archive_days: i32,
    /// None: free, or your library
    pub account: Option<Acc>,
    /// a series: its episodes (None until they're looked up)
    pub episodes: Option<Vec<It>>,
    /// its genres as the rows sort them (TvGenres)
    pub genre_list: Option<Vec<String>>,
    pub genre_seen: i32,
    /// for sorting while the lists are read: a time, or the plot's place
    pub sort_key: String,
}
#[derive(Clone)]
pub struct It(pub Arc<RwLock<Item>>);
impl It {
    pub fn new(i: Item) -> It {
        It(Arc::new(RwLock::new(i)))
    }
    pub fn r(&self) -> RwLockReadGuard<'_, Item> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn w(&self) -> RwLockWriteGuard<'_, Item> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
    pub fn key(&self) -> String {
        self.r().key()
    }
    pub fn same(&self, o: &It) -> bool {
        Arc::ptr_eq(&self.0, &o.0)
    }
}
impl Item {
    pub fn key(&self) -> String {
        let who = match &self.account {
            Some(a) => a.id(),
            None if self.kind == "file" => "lib".into(),
            None => "free".into(),
        };
        let what = self.id.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| if self.url.is_empty() { self.title.clone() } else { self.url.clone() });
        format!("{}:{}:{}", who, self.kind, what)
    }
    pub fn acc_id(&self) -> String {
        self.account.as_ref().map(|a| a.id()).unwrap_or_default()
    }
}

// ---------- DPAPI: the passwords and links, only for you, on this PC ----------
const ENTROPY: &[u8] = b"RecompLauncher.TV";
fn protect(s: &str) -> String {
    use base64::Engine;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};
    if s.is_empty() {
        return String::new();
    }
    unsafe {
        let mut data = s.as_bytes().to_vec();
        let mut ent = ENTROPY.to_vec();
        let inp = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_mut_ptr() };
        let e = CRYPT_INTEGER_BLOB { cbData: ent.len() as u32, pbData: ent.as_mut_ptr() };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        if CryptProtectData(&inp, std::ptr::null(), &e, std::ptr::null(), std::ptr::null(), 0, &mut out) == 0 {
            return String::new();
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        windows_sys::Win32::Foundation::LocalFree(out.pbData as _);
        base64::engine::general_purpose::STANDARD.encode(v)
    }
}
fn unprotect(s: &str) -> String {
    use base64::Engine;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    if s.is_empty() {
        return String::new();
    }
    let Ok(mut data) = base64::engine::general_purpose::STANDARD.decode(s) else { return String::new() };
    unsafe {
        let mut ent = ENTROPY.to_vec();
        let inp = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_mut_ptr() };
        let e = CRYPT_INTEGER_BLOB { cbData: ent.len() as u32, pbData: ent.as_mut_ptr() };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        if CryptUnprotectData(&inp, std::ptr::null_mut(), &e, std::ptr::null(), std::ptr::null(), 0, &mut out) == 0 {
            return String::new();
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        windows_sys::Win32::Foundation::LocalFree(out.pbData as _);
        String::from_utf8_lossy(&v).to_string()
    }
}

// ---------- tv.json ----------
pub struct Store {
    pub accounts: Vec<Acc>,
    /// key -> position and length in seconds, and when (to resume, and for Continue watching)
    pub progress: Obj,
    pub favs: Vec<String>,
    /// the free profile, always there: its name and picture
    pub free_name: String,
    pub free_avatar: String,
    /// counts the saves: what's made ahead from this is made again (TvReady)
    pub version: u64,
}
static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
fn store_path() -> PathBuf {
    paths().root.join("tv.json")
}
pub fn store() -> MutexGuard<'static, Store> {
    STORE
        .get_or_init(|| {
            let mut s = Store { accounts: vec![], progress: Obj::new(), favs: vec![], free_name: "Free TV".into(), free_avatar: "a0".into(), version: 0 };
            if let Some(d) = json::read_file(&store_path()) {
                for o in json::arr(Some(&d), "Accounts") {
                    let o = Some(o);
                    s.accounts.push(Acc(Arc::new(RwLock::new(Account {
                        id: json::str_(o, "Id").unwrap_or_default(),
                        name: json::str_(o, "Name").unwrap_or_default(),
                        kind: json::str_(o, "Type").unwrap_or_else(|| "xtream".into()),
                        server: json::str_(o, "Server").unwrap_or_default(),
                        user: json::str_(o, "User").unwrap_or_default(),
                        pass: unprotect(&json::str_(o, "Pass").unwrap_or_default()),
                        url: unprotect(&json::str_(o, "Url").unwrap_or_default()),
                        formats: json::strings(o, "Formats"),
                        avatar: json::str_(o, "Avatar").unwrap_or_default(),
                        ..Default::default()
                    }))));
                }
                if let Some(n) = json::str_(Some(&d), "FreeName") {
                    s.free_name = n;
                }
                if let Some(n) = json::str_(Some(&d), "FreeAvatar") {
                    s.free_avatar = n;
                }
                if let Some(p) = json::obj(Some(&d), "Progress") {
                    s.progress = p.clone();
                }
                s.favs = json::strings(Some(&d), "Favs");
                if let Ok(mut f) = FAVS.lock() {
                    *f = s.favs.clone();
                }
            }
            Mutex::new(s)
        })
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
impl Store {
    pub fn save(&mut self) {
        self.version += 1;
        if let Ok(mut f) = FAVS.lock() {
            *f = self.favs.clone();
        }
        // only the newest 200 things watched are kept
        let mut list: Vec<(&String, &Value)> = self.progress.iter().collect();
        list.sort_by(|a, b| json::str_(b.1.as_object(), "When").cmp(&json::str_(a.1.as_object(), "When")));
        let keep: Obj = list.into_iter().take(200).map(|(k, v)| (k.clone(), v.clone())).collect();
        let accounts: Vec<Value> = self
            .accounts
            .iter()
            .map(|a| {
                let a = a.r();
                json!({ "Id": a.id, "Name": a.name, "Type": a.kind, "Server": a.server, "User": a.user, "Pass": protect(&a.pass), "Url": protect(&a.url), "Formats": a.formats, "Avatar": a.avatar })
            })
            .collect();
        let mut o = Obj::new();
        o.insert("Accounts".into(), Value::Array(accounts));
        o.insert("FreeName".into(), self.free_name.clone().into());
        o.insert("FreeAvatar".into(), self.free_avatar.clone().into());
        o.insert("Progress".into(), Value::Object(keep));
        o.insert("Favs".into(), json!(self.favs));
        let _ = json::write_file(&store_path(), &o);
    }
    pub fn account(&self, id: &str) -> Option<Acc> {
        if id.is_empty() {
            return None;
        }
        self.accounts.iter().find(|a| a.r().id == id).cloned()
    }
    pub fn set_progress(&mut self, it: &Item, pos: f64, dur: f64) {
        if it.kind == "live" || it.kind == "service" {
            return;
        }
        self.progress.insert(
            it.key(),
            json!({ "Pos": pos.round(), "Dur": dur.round(), "When": chrono::Local::now().to_rfc3339(), "Title": it.title, "Image": it.image, "Kind": it.kind,
                "Url": it.url, "Ext": it.ext, "Account": it.acc_id(), "Group": it.group }),
        );
    }
    pub fn resume_at(&self, it: &Item) -> f64 {
        let Some(p) = self.progress.get(&it.key()).and_then(|v| v.as_object()) else { return 0.0 };
        let (pos, dur) = (json::num(Some(p), "Pos"), json::num(Some(p), "Dur"));
        // from the start again once it's (almost) watched
        if pos > 30.0 && (dur <= 0.0 || pos < dur - 60.0) {
            pos
        } else {
            0.0
        }
    }
    /// Continue watching: what was started and not finished, newest first (each profile its own when filtered)
    pub fn continue_list(&self, only: Option<&Acc>, filter: bool) -> Vec<It> {
        let watched = mine().watched.clone();
        let mut list: Vec<(&String, &Obj)> = self.progress.iter().filter_map(|(k, v)| Some((k, v.as_object()?))).collect();
        list.sort_by(|a, b| json::str_(Some(b.1), "When").cmp(&json::str_(Some(a.1), "When")));
        let mut r = vec![];
        for (k, p) in list {
            let p = Some(p);
            let (pos, dur) = (json::num(p, "Pos"), json::num(p, "Dur"));
            let acc = json::str_(p, "Account").unwrap_or_default();
            if filter && acc != only.map(|a| a.id()).unwrap_or_default() {
                continue;
            }
            if watched.contains(k) || pos < 30.0 || (dur > 0.0 && pos > dur - 60.0) {
                continue;
            }
            let parts: Vec<&str> = k.splitn(3, ':').collect();
            r.push(It::new(Item {
                kind: json::str_(p, "Kind").unwrap_or_default(),
                id: if parts.len() == 3 { Some(parts[2].to_string()) } else { None },
                title: json::str_(p, "Title").unwrap_or_default(),
                image: json::str_(p, "Image").unwrap_or_default(),
                url: json::str_(p, "Url").unwrap_or_default(),
                ext: json::str_(p, "Ext").unwrap_or_default(),
                account: self.account(&acc),
                group: json::str_(p, "Group").unwrap_or_default(),
                ..Default::default()
            }));
            if r.len() >= 20 {
                break;
            }
        }
        r
    }
    pub fn is_fav(&self, key: &str) -> bool {
        self.favs.iter().any(|f| f == key)
    }
}
pub fn toggle_fav(it: &It) {
    let key = it.key();
    {
        let mut s = store();
        if let Some(i) = s.favs.iter().position(|f| *f == key) {
            s.favs.remove(i);
        } else {
            s.favs.insert(0, key);
            mine().remember(&it.r());
        }
        s.save();
    }
    mine().save();
}

// ---------- reading the lists ----------
pub const BROWSER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";
/// what the launcher calls itself to a provider: your own user agent when one is set, else an ordinary browser's
pub fn agent_name() -> String {
    let u = settings::get("TvUserAgent");
    if u.trim().is_empty() {
        BROWSER_AGENT.into()
    } else {
        u
    }
}
/// big playlists (tens of thousands of lines) take a while: up to 3 minutes
pub fn fetch(url: &str) -> Result<String, String> {
    let a = ureq::AgentBuilder::new().user_agent(&agent_name()).timeout(std::time::Duration::from_secs(180)).redirects(8).build();
    read_text(a.get(url).set("Accept", "*/*").call().map_err(|e| e.to_string())?)
}
/// a reply as text, however big (ureq's own into_string stops at 10 MB, less than a big provider's channel list or
/// guide); up to 1 GB, and bytes that aren't UTF-8 are kept as best they can be
pub fn read_text(r: ureq::Response) -> Result<String, String> {
    use std::io::Read;
    let mut v = Vec::new();
    r.into_reader().take(1 << 30).read_to_end(&mut v).map_err(|e| e.to_string())?;
    Ok(match String::from_utf8(v) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}
fn esc(s: &str) -> String {
    urlencoding::encode(s).to_string()
}
fn api(a: &Account, action: Option<&str>, extra: &str) -> String {
    format!("{}/player_api.php?username={}&password={}{}{}", a.base(), esc(&a.user), esc(&a.pass), action.map(|x| format!("&action={}", x)).unwrap_or_default(), extra)
}
fn list(v: Option<&Value>) -> Vec<Obj> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_object().cloned()).collect(),
        _ => vec![],
    }
}
fn fetch_json(url: &str) -> Result<Value, String> {
    json::parse(&fetch(url)?).ok_or_else(|| "not JSON".to_string())
}

// ---------- a copy of each provider list on disk (cache\tv): TV & Movies opens from it at once ----------
// Downloading a big provider's lists takes many seconds (about 15 for the films and series of a large one), so the
// lists are kept: opening uses the copy, and a fresh one is fetched in the background for next time (and when Cove
// starts, once the copy is 6 hours old).
const XTREAM_LISTS: [&str; 6] = ["get_live_categories", "get_vod_categories", "get_series_categories", "get_live_streams", "get_vod_streams", "get_series"];
fn copy_path(acc_id: &str, action: &str) -> PathBuf {
    let safe: String = acc_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    paths().root.join("cache").join("tv").join(format!("{}-{}.json", safe, action))
}
fn copy_age(acc_id: &str, action: &str) -> Option<std::time::Duration> {
    std::fs::metadata(copy_path(acc_id, action)).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok())
}
/// downloads a list and keeps the copy (written whole, then put in place, so a half-written copy is never read)
fn fetch_keep(acc_id: &str, action: &str, url: &str) -> Result<Value, String> {
    let text = fetch(url)?;
    let v = json::parse(&text).ok_or_else(|| "not JSON".to_string())?;
    let f = copy_path(acc_id, action);
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let tmp = f.with_extension("part");
    if std::fs::write(&tmp, text.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &f);
    }
    Ok(v)
}
/// the copy when there is one, else a download
fn list_json(acc_id: &str, action: &str, url: &str) -> Result<Value, String> {
    if let Some(v) = std::fs::read_to_string(copy_path(acc_id, action)).ok().and_then(|t| json::parse(&t)) {
        return Ok(v);
    }
    fetch_keep(acc_id, action, url)
}
/// fresh copies of an account's lists, all at once (in the background: what's open keeps its lists until next time)
pub fn refresh_copies(acc: &Acc, older_than: std::time::Duration) {
    let (kind, id) = (acc.r().kind.clone(), acc.id());
    if kind == "m3u" {
        return;
    }
    let snap = {
        let a = acc.r();
        Account { server: a.server.clone(), user: a.user.clone(), pass: a.pass.clone(), formats: a.formats.clone(), ..Default::default() }
    };
    std::thread::scope(|sc| {
        for action in XTREAM_LISTS {
            if copy_age(&id, action).map(|a| a < older_than).unwrap_or(false) {
                continue;
            }
            let (id, snap) = (&id, &snap);
            sc.spawn(move || {
                let _ = fetch_keep(id, action, &api(snap, Some(action), ""));
            });
        }
    });
}
/// when Cove starts: lists more than 6 hours old are fetched again, quietly, so TV & Movies opens at once
pub fn prefetch() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(8));
        let accs: Vec<Acc> = store().accounts.clone();
        for a in accs {
            refresh_copies(&a, std::time::Duration::from_secs(6 * 3600));
        }
    });
}
fn s(o: &Obj, k: &str) -> String {
    json::str_(Some(o), k).unwrap_or_default()
}
fn first_of(o: &Obj, k: &str) -> String {
    json::strings(Some(o), k).into_iter().find(|x| !x.is_empty()).unwrap_or_default()
}
fn year_of(s: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\b(19[3-9]\d|20[0-4]\d)\b").unwrap()).captures(s).map(|c| c[1].to_string()).unwrap_or_default()
}
/// signs in: true when the provider says the login is active
pub fn sign_in(acc: &Acc) -> (bool, String) {
    let a = acc.r();
    if a.kind == "m3u" {
        return match fetch(&a.url) {
            Ok(t) => {
                let n = parse_m3u(&t, Some(acc)).len();
                (n > 0, format!("{} channels and videos in the playlist.", n))
            }
            Err(e) => (false, format!("Couldn't reach the server: {}", e)),
        };
    }
    let (d, why) = match fetch_json(&api(&a, None, "")) {
        Ok(v) => (v, None),
        Err(e) => (Value::Null, Some(e)),
    };
    let ui = json::obj(d.as_object(), "user_info");
    if ui.is_none() || json::num(ui, "auth") != 1.0 {
        // the login route is off (or turned away): the playlist link it came from still works for many providers
        if !a.url.is_empty() {
            if let Ok(t) = fetch(&a.url) {
                let n = parse_m3u(&t, Some(acc)).len();
                if n > 0 {
                    drop(a);
                    acc.w().kind = "m3u".into();
                    return (true, format!("{} channels and videos, from the playlist link (your provider's login route didn't answer, so TV Archive and its guide aren't available).", n));
                }
            }
        }
        return (false, why.map(|w| format!("Couldn't reach the server: {}", w)).unwrap_or_else(|| "The server didn't accept this login.".into()));
    }
    let formats = json::strings(ui, "allowed_output_formats");
    let status = json::str_(ui, "status").unwrap_or_default();
    let exp = json::num(ui, "exp_date");
    let max = json::num(ui, "max_connections");
    let mut msg = if status.is_empty() { "Signed in".to_string() } else { status.clone() };
    if exp > 0.0 {
        if let Some(t) = chrono::DateTime::from_timestamp(exp as i64, 0) {
            msg += &format!(", until {}", t.with_timezone(&chrono::Local).format("%-d %B %Y"));
        }
    }
    if max > 0.0 {
        msg += &format!("  •  {} screens", max);
    }
    drop(a);
    acc.w().formats = formats;
    (status.is_empty() || status.eq_ignore_ascii_case("active"), msg)
}
fn cats_of(items: &[It]) -> HashMap<String, String> {
    items.iter().map(|i| i.r().group.clone()).map(|g| if g.is_empty() { "Other".to_string() } else { g }).map(|g| (g.clone(), g)).collect()
}
fn cat_name(cats: &HashMap<String, String>, id: &str) -> String {
    cats.get(id).cloned().unwrap_or_else(|| "Other".into())
}
/// everything an account has (one request per kind)
/// how long each step of loading an account took, in logs\tv-load.txt (names and times only)
pub fn lap(what: &str, t: &mut std::time::Instant) {
    let ms = t.elapsed().as_millis();
    *t = std::time::Instant::now();
    let line = format!("{}  {} ms  {}\r\n", chrono::Local::now().format("%H:%M:%S"), ms, what);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(paths().logs.join("tv-load.txt")) {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    }
}
pub fn load_account(acc: &Acc) -> Result<(), String> {
    let mut t = std::time::Instant::now();
    let name = acc.r().name.clone();
    lap(&format!("--- loading {}", name), &mut t);
    let (kind, url) = {
        let a = acc.r();
        (a.kind.clone(), a.url.clone())
    };
    if kind == "m3u" {
        let items = parse_m3u(&fetch(&url)?, Some(acc));
        let live: Vec<It> = items.iter().filter(|i| i.r().kind == "live").cloned().collect();
        let movies: Vec<It> = items.iter().filter(|i| i.r().kind == "movie").cloned().collect();
        // a playlist's episodes, gathered into series by their names
        let mut groups: Vec<(String, Vec<It>)> = vec![];
        for e in items.iter().filter(|i| i.r().kind == "episode") {
            let k = {
                let r = e.r();
                format!("{}|{}", r.group, series_name(&r.title))
            };
            match groups.iter_mut().find(|g| g.0 == k) {
                Some(g) => g.1.push(e.clone()),
                None => groups.push((k, vec![e.clone()])),
            }
        }
        let series: Vec<It> = groups
            .into_iter()
            .map(|(k, mut eps)| {
                eps.sort_by_key(|e| {
                    let r = e.r();
                    (r.season, r.episode)
                });
                let f = eps[0].r().clone();
                It::new(Item { kind: "series".into(), id: Some(format!("m3u-{}", k)), title: series_name(&f.title), group: f.group, image: f.image, account: Some(acc.clone()), episodes: Some(eps), ..Default::default() })
            })
            .collect();
        let mut a = acc.w();
        a.live_cats = cats_of(&live);
        a.movie_cats = cats_of(&movies);
        a.series_cats = cats_of(&series);
        a.live = Some(live);
        a.movies = Some(movies);
        a.series = Some(series);
        drop(a);
        tidy_account(acc);
        acc.w().loaded = true;
        return Ok(());
    }
    let snap = {
        let a = acc.r();
        Account { server: a.server.clone(), user: a.user.clone(), pass: a.pass.clone(), formats: a.formats.clone(), ..Default::default() }
    };
    // all six lists at once (from the copies on disk when there are some)
    let id = acc.id();
    let mut got: HashMap<&str, Result<Value, String>> = HashMap::new();
    let had_copies = XTREAM_LISTS.iter().all(|a| copy_age(&id, a).is_some());
    std::thread::scope(|sc| {
        let hs: Vec<_> = XTREAM_LISTS.iter().map(|action| (*action, sc.spawn(|| list_json(&id, action, &api(&snap, Some(action), ""))))).collect();
        for (a, h) in hs {
            got.insert(a, h.join().unwrap_or_else(|_| Err("stopped".into())));
        }
    });
    lap(if had_copies { "all six lists, from the copies on disk" } else { "all six lists, downloaded together" }, &mut t);
    let mut take = |a: &str| got.remove(a).unwrap_or_else(|| Err("missing".into()));
    let cats = |v: Result<Value, String>| -> Result<HashMap<String, String>, String> {
        let mut m = HashMap::new();
        for c in list(Some(&v?)) {
            m.entry(s(&c, "category_id")).or_insert_with(|| json::str_(Some(&c), "category_name").unwrap_or_else(|| "Other".into()));
        }
        Ok(m)
    };
    let live_cats = cats(take("get_live_categories"))?;
    let movie_cats = cats(take("get_vod_categories"))?;
    let series_cats = cats(take("get_series_categories"))?;
    let (live_json, movies_json, series_json) = (take("get_live_streams")?, take("get_vod_streams")?, take("get_series")?);
    // the copies were used: fresh ones for next time, in the background (at most every 30 minutes)
    if had_copies {
        let a2 = acc.clone();
        std::thread::spawn(move || refresh_copies(&a2, std::time::Duration::from_secs(1800)));
    }
    let live_ext = if snap.formats.iter().any(|f| f == "m3u8") || snap.formats.is_empty() { "m3u8" } else { "ts" };
    let base = snap.base();
    let live: Vec<It> = list(Some(&live_json))
        .into_iter()
        .map(|x| {
            let id = s(&x, "stream_id");
            It::new(Item {
                kind: "live".into(),
                account: Some(acc.clone()),
                title: s(&x, "name"),
                image: s(&x, "stream_icon"),
                group: cat_name(&live_cats, &s(&x, "category_id")),
                epg_id: s(&x, "epg_channel_id"),
                ext: live_ext.into(),
                archive_days: if json::num(Some(&x), "tv_archive") > 0.0 { (json::num(Some(&x), "tv_archive_duration") as i32).max(1) } else { 0 },
                url: format!("{}/live/{}/{}/{}.{}", base, snap.user, snap.pass, id, live_ext),
                id: Some(id),
                ..Default::default()
            })
        })
        .collect();
    lap("live channels: made", &mut t);
    let mut movies: Vec<It> = list(Some(&movies_json))
        .into_iter()
        .map(|x| {
            let id = s(&x, "stream_id");
            let ext = json::str_(Some(&x), "container_extension").filter(|e| !e.is_empty()).unwrap_or_else(|| "mp4".into());
            It::new(Item {
                kind: "movie".into(),
                account: Some(acc.clone()),
                title: s(&x, "name"),
                image: s(&x, "stream_icon"),
                group: cat_name(&movie_cats, &s(&x, "category_id")),
                rating: s(&x, "rating"),
                year: year_of(&s(&x, "name")),
                sort_key: s(&x, "added"),
                added: json::num(Some(&x), "added") as i64,
                url: format!("{}/movie/{}/{}/{}.{}", base, snap.user, snap.pass, id, ext),
                ext,
                id: Some(id),
                ..Default::default()
            })
        })
        .collect();
    // newest added first ("added" is a time)
    movies.sort_by(|a, b| b.r().sort_key.cmp(&a.r().sort_key));
    lap("films: made", &mut t);
    let series: Vec<It> = list(Some(&series_json))
        .into_iter()
        .map(|x| {
            let rel = s(&x, "releaseDate");
            It::new(Item {
                kind: "series".into(),
                account: Some(acc.clone()),
                id: Some(s(&x, "series_id")),
                title: s(&x, "name"),
                image: s(&x, "cover"),
                group: cat_name(&series_cats, &s(&x, "category_id")),
                plot: s(&x, "plot"),
                rating: s(&x, "rating"),
                year: if rel.len() >= 4 { rel[..4].to_string() } else { year_of(&s(&x, "name")) },
                genre: s(&x, "genre"),
                cast: s(&x, "cast"),
                backdrop: first_of(&x, "backdrop_path"),
                added: json::num(Some(&x), "last_modified") as i64,
                ..Default::default()
            })
        })
        .collect();
    {
        let mut a = acc.w();
        a.live_cats = live_cats;
        a.movie_cats = movie_cats;
        a.series_cats = series_cats;
        a.live = Some(live);
        a.movies = Some(movies);
        a.series = Some(series);
    }
    lap("series: made", &mut t);
    tidy_account(acc);
    lap("tidied (names, languages)", &mut t);
    acc.w().loaded = true;
    Ok(())
}
/// a movie's details (plot, backdrop, length), asked for when its page opens
pub fn movie_info(m: &It) {
    let (acc, id) = {
        let r = m.r();
        (r.account.clone(), r.id.clone().unwrap_or_default())
    };
    let Some(acc) = acc else { return };
    let url = {
        let a = acc.r();
        if a.kind != "xtream" {
            return;
        }
        api(&a, Some("get_vod_info"), &format!("&vod_id={}", id))
    };
    let Ok(d) = fetch_json(&url) else { return };
    let Some(i) = json::obj(d.as_object(), "info") else { return };
    let mut w = m.w();
    let plot = json::str_(Some(i), "plot").or_else(|| json::str_(Some(i), "description"));
    if let Some(p) = plot {
        w.plot = p;
    }
    w.genre = s(i, "genre");
    w.cast = s(i, "cast");
    w.duration = s(i, "duration");
    if let Some(r) = json::str_(Some(i), "rating") {
        w.rating = r;
    }
    let bd = first_of(i, "backdrop_path");
    if !bd.is_empty() {
        w.backdrop = bd;
    }
    if w.image.is_empty() {
        w.image = s(i, "movie_image");
    }
    let rel = s(i, "releasedate");
    if rel.len() >= 4 {
        w.year = rel[..4].to_string();
    }
}
/// a series' seasons and episodes
pub fn series_info(se: &It) {
    let (acc, id, title, lang) = {
        let r = se.r();
        if r.episodes.is_some() {
            return;
        }
        (r.account.clone(), r.id.clone().unwrap_or_default(), r.title.clone(), r.lang.clone())
    };
    if acc.is_none() && id.starts_with("ia-series:") {
        crate::tv_free::episodes(se);
        return;
    }
    se.w().episodes = Some(vec![]);
    let Some(acc) = acc else { return };
    let (url, base, user, pass) = {
        let a = acc.r();
        if a.kind != "xtream" {
            return;
        }
        (api(&a, Some("get_series_info"), &format!("&series_id={}", id)), a.base(), a.user.clone(), a.pass.clone())
    };
    let Ok(d) = fetch_json(&url) else { return };
    let d = d.as_object();
    if let Some(info) = json::obj(d, "info") {
        let mut w = se.w();
        if let Some(p) = json::str_(Some(info), "plot") {
            w.plot = p;
        }
        let bd = first_of(info, "backdrop_path");
        if !bd.is_empty() {
            w.backdrop = bd;
        }
        if let Some(g) = json::str_(Some(info), "genre") {
            w.genre = g;
        }
    }
    let Some(eps) = json::obj(d, "episodes") else { return };
    let mut out = vec![];
    for (_, season) in eps {
        for e in list(Some(season)) {
            let ei = json::obj(Some(&e), "info");
            let ext = json::str_(Some(&e), "container_extension").filter(|x| !x.is_empty()).unwrap_or_else(|| "mp4".into());
            let eid = s(&e, "id");
            out.push(It::new(Item {
                kind: "episode".into(),
                account: Some(acc.clone()),
                title: clean(&s(&e, "title")),
                lang: lang.clone(),
                group: title.clone(),
                season: json::num(Some(&e), "season") as i32,
                episode: json::num(Some(&e), "episode_num") as i32,
                plot: json::str_(ei, "plot").unwrap_or_default(),
                image: json::str_(ei, "movie_image").unwrap_or_default(),
                duration: json::str_(ei, "duration").unwrap_or_default(),
                url: format!("{}/series/{}/{}/{}.{}", base, user, pass, eid, ext),
                ext,
                id: Some(eid),
                ..Default::default()
            }));
        }
    }
    out.sort_by_key(|e| {
        let r = e.r();
        (r.season, r.episode)
    });
    se.w().episodes = Some(out);
}
/// now and next on a live channel (Xtream's short guide; the titles come base64-encoded)
pub fn now_next(ch: &It) -> Option<Vec<String>> {
    use base64::Engine;
    let (acc, id) = {
        let r = ch.r();
        (r.account.clone()?, r.id.clone().unwrap_or_default())
    };
    let url = {
        let a = acc.r();
        if a.kind != "xtream" {
            return None;
        }
        api(&a, Some("get_short_epg"), &format!("&stream_id={}&limit=2", id))
    };
    let d = fetch_json(&url).ok()?;
    let l = list(d.as_object().and_then(|d| d.get("epg_listings")));
    Some(
        l.iter()
            .map(|x| {
                let mut t = s(x, "title");
                if let Ok(b) = base64::engine::general_purpose::STANDARD.decode(t.as_bytes()) {
                    t = String::from_utf8_lossy(&b).to_string();
                }
                let when = chrono::NaiveDateTime::parse_from_str(&s(x, "start"), "%Y-%m-%d %H:%M:%S").map(|t| format!("{}  ", t.format("%H:%M"))).unwrap_or_default();
                when + &t
            })
            .collect(),
    )
}

// ---------- M3U playlists ----------
fn quote_aware_comma(line: &str) -> Option<usize> {
    let mut q = false;
    for (i, c) in line.char_indices() {
        if c == '"' {
            q = !q;
        } else if c == ',' && !q {
            return Some(i);
        }
    }
    None
}
pub fn series_name(title: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)^(.*?)[\s._-]*S\d{1,2}\s*E\d{1,3}").unwrap());
    let t = re.captures(title).map(|c| c[1].to_string()).unwrap_or_else(|| title.to_string());
    t.trim_matches(|c| c == ' ' || c == '-' || c == '.').to_string()
}
pub fn parse_m3u(text: &str, acc: Option<&Acc>) -> Vec<It> {
    static ATTR: OnceLock<Regex> = OnceLock::new();
    static NOTES: OnceLock<Regex> = OnceLock::new();
    static SE: OnceLock<Regex> = OnceLock::new();
    let attr = ATTR.get_or_init(|| Regex::new("([a-zA-Z-]+)=\"([^\"]*)\"").unwrap());
    let notes = NOTES.get_or_init(|| Regex::new(r"\s*\((\d{3,4}[pi])\)|\s*\[[^\]]*\]").unwrap());
    let se = SE.get_or_init(|| Regex::new(r"(?i)S(\d{1,2})\s*E(\d{1,3})").unwrap());
    let mut r = vec![];
    let mut cur: Option<Item> = None;
    for raw in text.split('\n') {
        let line = raw.trim();
        if line.len() >= 7 && line[..7].eq_ignore_ascii_case("#EXTINF") {
            let mut c = Item { account: acc.cloned(), ..Default::default() };
            for m in attr.captures_iter(line) {
                let (k, v) = (m[1].to_lowercase(), m[2].to_string());
                match k.as_str() {
                    "tvg-logo" => c.image = v,
                    "group-title" => c.group = v,
                    "tvg-id" => c.epg_id = v,
                    _ => {}
                }
            }
            c.title = match quote_aware_comma(line) {
                Some(i) => line[i + 1..].trim().to_string(),
                None => "Channel".into(),
            };
            // the free lists' notes in the names ("(1080p)", "[Geo-blocked]") go
            if acc.is_none() {
                c.title = notes.replace_all(&c.title, "").trim().to_string();
            }
            cur = Some(c);
        } else if !line.is_empty() && !line.starts_with('#') {
            let Some(mut c) = cur.take() else { continue };
            c.url = line.to_string();
            c.id = Some(line.to_string());
            let path = line.to_lowercase();
            let bare = path.split('?').next().unwrap_or("");
            c.ext = std::path::Path::new(bare).extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
            let m = se.captures(&c.title);
            c.kind = if path.contains("/series/") || m.is_some() {
                "episode"
            } else if path.contains("/movie/") || ["mkv", "mp4", "avi"].contains(&c.ext.as_str()) {
                "movie"
            } else {
                "live"
            }
            .into();
            if let Some(m) = m {
                c.season = m[1].parse().unwrap_or(0);
                c.episode = m[2].parse().unwrap_or(0);
            }
            if c.group.is_empty() {
                c.group = "Channels".into();
            }
            if c.kind == "live" && c.ext.is_empty() {
                c.ext = "m3u8".into();
            }
            r.push(It::new(c));
        }
    }
    r
}

// ---------- free live TV: iptv-org's public lists of free-to-air channels ----------
pub const FREE_LISTS: [(&str, &str); 5] = [
    ("Nederland", "https://iptv-org.github.io/iptv/countries/nl.m3u"),
    ("België", "https://iptv-org.github.io/iptv/countries/be.m3u"),
    ("Nieuws (wereld)", "https://iptv-org.github.io/iptv/categories/news.m3u"),
    ("Muziek", "https://iptv-org.github.io/iptv/categories/music.m3u"),
    ("Kids", "https://iptv-org.github.io/iptv/categories/kids.m3u"),
];
fn plain_name(t: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s*\(.*?\)|\s*\[.*?\]").unwrap()).replace_all(t, "").trim().to_lowercase()
}
fn first_per_name(items: Vec<It>, take: usize) -> Vec<It> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|i| seen.insert(plain_name(&i.r().title))).take(take).collect()
}
pub fn free_channels(url: &str, group: &str) -> Result<Vec<It>, String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\s*\((\d{3,4}[pi])\)|\s*\[(Geo-blocked|Not 24/7)\]").unwrap());
    let items: Vec<It> = parse_m3u(&fetch(url)?, None).into_iter().filter(|i| i.r().kind == "live").collect();
    for i in &items {
        let mut w = i.w();
        w.genre = w.group.clone();
        w.group = group.into();
        w.title = re.replace_all(&w.title, "").trim().to_string();
    }
    // the same channel in several qualities: the first one
    Ok(first_per_name(items, 300))
}
/// every channel in iptv-org's worldwide list (about 11,000), sorted into rows by category. Pay channels and
/// channels marked as geo-blocked (they won't play from here) are left out; each row keeps its first 250.
pub const WORLD_LIST: &str = "https://iptv-org.github.io/iptv/index.m3u";
pub fn world_channels() -> Result<Vec<(String, Vec<It>)>, String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\s*\((\d{3,4}[pi])\)|\s*\[(Not 24/7)\]").unwrap());
    // the geo-blocked note is read before the playlist reader takes the notes off
    let text = fetch(WORLD_LIST)?;
    let mut blocked = HashSet::new();
    let mut last_blocked = false;
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with("#EXTINF") {
            last_blocked = l.contains("[Geo-blocked]");
        } else if !l.is_empty() && !l.starts_with('#') && last_blocked {
            blocked.insert(l.to_string());
        }
    }
    let items: Vec<It> = parse_m3u(&text, None).into_iter().filter(|i| i.r().kind == "live" && !blocked.contains(&i.r().url)).collect();
    for i in &items {
        let mut w = i.w();
        let cat = w.group.split(';').map(|c| c.trim()).find(|c| !c.is_empty() && *c != "Undefined").unwrap_or("Other").to_string();
        w.genre = cat.clone();
        w.group = cat;
        w.title = re.replace_all(&w.title, "").trim().to_string();
    }
    let mut groups: Vec<(String, Vec<It>)> = vec![];
    for i in items.into_iter().filter(|i| !PAY_TV.iter().any(|p| i.r().title.to_lowercase().starts_with(p))) {
        let g = i.r().group.clone();
        match groups.iter_mut().find(|x| x.0 == g) {
            Some(x) => x.1.push(i),
            None => groups.push((g, vec![i])),
        }
    }
    let mut out: Vec<(String, Vec<It>)> = groups.into_iter().map(|(g, l)| (g, first_per_name(l, 250))).collect();
    out.sort_by(|a, b| ((a.0 == "Other") as i32, std::cmp::Reverse(a.1.len())).cmp(&((b.0 == "Other") as i32, std::cmp::Reverse(b.1.len()))));
    Ok(out)
}
/// pay channels that turn up in the free lists (sports, film and kids' channels): they're not free-to-air
const PAY_TV: [&str; 13] = ["espn", "discovery", "disney", "nickelodeon", "national geographic", "history", "star channel", "canal+", "film1", "filmbox", "bbc nl", "sbs6", "veronica"];
const REGIONAL: [&str; 17] = [
    "omroep brabant", "omroep gelderland", "omroep zeeland", "omroep west", "omrop fryslan", "omroep flevoland", "nh", "rtv utrecht", "rtv rijnmond", "rtv oost", "rtv drenthe", "rtv noord", "l1 tv", "at5",
    "omroep brabant radio", "rtv rijnmond extra", "rtv noord extra",
];
/// the Dutch list sorted into rows: NPO, the regional broadcasters, music, parliament, local TV
pub fn dutch_group(i: &Item) -> Option<&'static str> {
    let (t, g) = (i.title.to_lowercase(), i.genre.to_lowercase());
    if PAY_TV.iter().any(|p| t.starts_with(p)) {
        return None;
    }
    if t.starts_with("npo") || t.starts_with("bvn") {
        return Some("NPO");
    }
    if REGIONAL.iter().any(|r| t == *r || t.starts_with(&format!("{} ", r))) {
        return Some("Regional");
    }
    if t.starts_with("tweede kamer") {
        return Some("Parliament");
    }
    if g.contains("music") || t.contains("radio") || t.starts_with("xite") || t == "tmf" || t == "qmusic" {
        return Some("Music");
    }
    Some("Local TV")
}
pub fn dutch_order(g: &str) -> i32 {
    ["NPO", "Regional", "Music", "Local TV", "Parliament"].iter().position(|x| *x == g).map(|x| x as i32).unwrap_or(-1)
}

// ---------- free to watch (legal, free, for the Netherlands): open in the browser ----------
/// group, name, address, colour, colour, line
pub const SERVICES: [[&str; 6]; 8] = [
    ["Nederlandse omroepen", "NPO Start", "https://npo.nl/start", "#ff6d00", "#ffa040", "Series, documentaries and films from the NPO: free"],
    ["Nederlandse omroepen", "NPO Live", "https://npo.nl/start/live", "#ff6d00", "#e53935", "NPO 1, 2 and 3 and more, live"],
    ["Nederlandse omroepen", "KIJK", "https://www.kijk.nl", "#2d1b69", "#7a3cff", "SBS6, Net5, Veronica and more: free with ads"],
    ["Gratis films en series", "Plex", "https://watch.plex.tv", "#1f1f1f", "#e5a00d", "Free movies, series and live channels, with ads"],
    ["Gratis films en series", "Rakuten TV", "https://www.rakuten.tv/nl", "#bf0000", "#ff4d4d", "Free movies with ads (and films to rent)"],
    ["Gratis films en series", "Pluto TV", "https://pluto.tv", "#1b1b1b", "#fff200", "Free channels and on-demand, where it's offered"],
    ["Gratis films en series", "YouTube", "https://www.youtube.com", "#c4302b", "#ff5a4f", "Free films and series with ads, and everything else"],
    ["Gratis films en series", "Internet Archive", "https://archive.org/details/feature_films", "#2b2b2b", "#8a8a8a", "Classic public-domain films"],
];

// ---------- your library: the video files in your folders ----------
const VIDEO_EXT: [&str; 10] = ["mp4", "mkv", "avi", "m4v", "mov", "webm", "ts", "wmv", "mpg", "mpeg"];
pub fn library_folders() -> Vec<PathBuf> {
    let v = settings::get("TvFolders");
    if v.trim().is_empty() {
        return vec![crate::album::known_folder(&windows_sys::Win32::UI::Shell::FOLDERID_Videos).unwrap_or_else(|| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Videos"))];
    }
    v.split(';').map(|x| x.trim()).filter(|x| !x.is_empty()).map(PathBuf::from).collect()
}
fn lib_clean(s: &str) -> String {
    static A: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    static C: OnceLock<Regex> = OnceLock::new();
    let s = A.get_or_init(|| Regex::new(r"[._]").unwrap()).replace_all(s, " ");
    let s = B.get_or_init(|| Regex::new(r"(?i)\b(1080p|720p|2160p|4k|x264|x265|h264|h265|hevc|bluray|web-?dl|webrip|hdtv|aac|dts)\b.*$").unwrap()).replace_all(&s, "");
    C.get_or_init(|| Regex::new(r"\s+").unwrap()).replace_all(&s, " ").trim_matches(|c| c == ' ' || c == '-').to_string()
}
/// the year and what follows it go ("Film.Name.2019.1080p"), unless the name starts with it (a recording's date)
fn strip_year(name: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[\s._(\[-]+(19[3-9]\d|20[0-4]\d)\b").unwrap());
    for m in re.find_iter(name) {
        // (?<=\w.{2,}): a word character and at least two more before it
        let before = &name[..m.start()];
        if before.chars().count() >= 3 && before.chars().next().map(|c| c.is_alphanumeric() || c == '_').unwrap_or(false) {
            return before.to_string();
        }
    }
    name.to_string()
}
pub fn scan_library() -> (Vec<It>, Vec<It>) {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)^(.*?)[\s._-]*(?:S(\d{1,2})[\s._-]*E(\d{1,3})|(\d{1,2})x(\d{2}))").unwrap());
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = vec![];
    fn walk(dir: &std::path::Path, out: &mut Vec<(PathBuf, std::time::SystemTime)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            if out.len() >= 5000 {
                return;
            }
            let p = e.path();
            let Ok(md) = e.metadata() else { continue };
            if md.is_dir() {
                walk(&p, out);
            } else if md.len() > 20 * 1024 * 1024 && p.extension().map(|x| VIDEO_EXT.contains(&x.to_string_lossy().to_lowercase().as_str())).unwrap_or(false) {
                out.push((p, md.modified().unwrap_or(std::time::UNIX_EPOCH)));
            }
        }
    }
    for d in library_folders() {
        walk(&d, &mut files);
    }
    let mut eps = vec![];
    let mut movies: Vec<(std::time::SystemTime, It)> = vec![];
    for (f, when) in files {
        let name = f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let full = f.to_string_lossy().to_string();
        let mut it = Item { kind: "file".into(), url: full.clone(), id: Some(full), ext: f.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default(), ..Default::default() };
        match re.captures(&name) {
            Some(m) if !m[1].trim().is_empty() => {
                it.group = lib_clean(&m[1]);
                it.season = m.get(2).or(m.get(4)).map(|x| x.as_str().parse().unwrap_or(0)).unwrap_or(0);
                it.episode = m.get(3).or(m.get(5)).map(|x| x.as_str().parse().unwrap_or(0)).unwrap_or(0);
                it.title = format!("S{:02}E{:02}  {}", it.season, it.episode, lib_clean(&name[m[0].len()..]));
                eps.push(it);
            }
            _ => {
                it.title = lib_clean(&strip_year(&name));
                if it.title.chars().count() < 3 {
                    it.title = lib_clean(&name);
                }
                it.year = year_of(&name);
                movies.push((when, It::new(it)));
            }
        }
    }
    movies.sort_by(|a, b| b.0.cmp(&a.0));
    let mut groups: Vec<(String, Vec<Item>)> = vec![];
    for e in eps {
        let k = e.group.to_lowercase();
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(e),
            None => groups.push((k, vec![e])),
        }
    }
    let mut series: Vec<It> = groups
        .into_iter()
        .map(|(k, mut l)| {
            l.sort_by_key(|e| (e.season, e.episode));
            let title = l[0].group.clone();
            It::new(Item { kind: "series".into(), id: Some(format!("lib-{}", k)), title, group: "Your series".into(), episodes: Some(l.into_iter().map(It::new).collect()), ..Default::default() })
        })
        .collect();
    series.sort_by(|a, b| a.r().title.cmp(&b.r().title));
    (movies.into_iter().map(|m| m.1).collect(), series)
}

// ---------- TvTidy: a provider's lists, tidied ----------
const CODES: &str = "TA TAM TE TEL HI HIN ML MAL KN KAN BN BEN NL NLD BE EN ENG UK US USA GB CA AU IE PL POL DE GER AT CH FR FRA ES SPA IT ITA PT BR TR TUR AR ARA RU RUS UA RO BG HR RS BA AL GR SE NO DK FI HU CZ SK IN PK AF IR KU LAT EX MX KR JP CN TH ASIA";
fn is_code(c: &str) -> bool {
    CODES.split(' ').any(|x| x == c)
}
fn is_symbol(c: char) -> bool {
    // \p{So} and \p{Sm}, near enough: the symbols providers decorate names with
    !c.is_alphanumeric() && !c.is_whitespace() && !c.is_ascii_punctuation() && !c.is_control() || "+<=>|~".contains(c)
}
/// the language tag at the start of a name: its code and where the name proper starts
fn prefix(s: &str) -> Option<(String, usize)> {
    // the tag and a separator ("NL ◉ ", "|PL| ", "EN - "), or the tag and spaces before a symbol ("NL ★Videoland")
    static SEP: OnceLock<Regex> = OnceLock::new();
    static SP: OnceLock<Regex> = OnceLock::new();
    let sep = SEP.get_or_init(|| Regex::new(r"^\W*?\|?\s*([A-Z0-9]{2,4})\s*\|?\s*[|:\-–★☆◉●•►▶»#*~❖✦✪]+\s*").unwrap());
    if let Some(m) = sep.captures(s) {
        return Some((m[1].to_string(), m.get(0)?.end()));
    }
    let sp = SP.get_or_init(|| Regex::new(r"^\W*?\|?\s*([A-Z0-9]{2,4})\s*\|?\s+").unwrap());
    let m = sp.captures(s)?;
    let end = m.get(0)?.end();
    // (?=[\p{So}\p{Sm}]): only spaces before a symbol count
    if !s[end..].chars().next().map(is_symbol).unwrap_or(false) {
        return None;
    }
    Some((m[1].to_string(), end))
}
const WORDS: [(&str, &str); 25] = [
    ("NL", r"\b(dutch|nederlands|nederland|holland|vlaams|flemish)\b"),
    ("EN", r"\b(english|british|american)\b"),
    ("PL", r"\b(polish|polska|polskie|polski)\b"),
    ("FR", r"\b(french|france|fran[cç]ais|francais|vf|vostfr)\b"),
    ("DE", r"\b(german|germany|deutsch|deutschland)\b"),
    ("TR", r"\b(turk\w*|t[uü]rk\w*)\b"),
    ("AR", r"\b(arab\w*|arabic|osn|mbc)\b"),
    ("ES", r"\b(spain|spanish|espa[nñ]\w*|latino|latin|castellano)\b"),
    ("IT", r"\b(italia\w*|italian)\b"),
    ("PT", r"\b(portug\w*|brasil|brazil\w*)\b"),
    ("RU", r"\b(russia\w*|russian)\b"),
    ("IN", r"\b(india\w*|hindi|tamil|telugu|malayalam|punjabi|bollywood|bangla\w*)\b"),
    ("PK", r"\b(pakistan\w*|urdu)\b"),
    ("AF", r"\b(africa\w*|nigeria\w*)\b"),
    ("KU", r"\b(kurd\w*)\b"),
    ("AL", r"\b(albania\w*|shqip\w*)\b"),
    ("EX", r"\b(ex[- ]?yu|balkan\w*|serbia\w*|croatia\w*|bosnia\w*|slovenia\w*)\b"),
    ("RO", r"\b(romania\w*)\b"),
    ("BG", r"\b(bulgaria\w*)\b"),
    ("GR", r"\b(greek|greece)\b"),
    ("SE", r"\b(swed\w*|nordic|scandi\w*|norw\w*|danish|denmark|finnish|finland)\b"),
    ("HU", r"\b(hungar\w*)\b"),
    ("CZ", r"\b(czech\w*|slovak\w*)\b"),
    ("IR", r"\b(persian|iran\w*|farsi)\b"),
    ("AS", r"\b(asia\w*|chinese|china|japan\w*|korea\w*|thai|filipino|pinoy|vietnam\w*|anime|[kcj]-?drama\w*|dorama|donghua|manhwa)\b"),
];
fn words() -> &'static Vec<(&'static str, Regex)> {
    static W: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    W.get_or_init(|| WORDS.iter().map(|(c, r)| (*c, Regex::new(&format!("(?i){}", r)).unwrap())).collect())
}
/// a writing system that isn't Latin tells the language too
fn script_of(s: &str) -> Option<String> {
    let has = |lo: u32, hi: u32| s.chars().any(|c| (lo..=hi).contains(&(c as u32)));
    if has(0x600, 0x6FF) {
        return Some("AR".into());
    }
    if has(0x400, 0x4FF) {
        return Some("RU".into());
    }
    if has(0x370, 0x3FF) {
        return Some("GR".into());
    }
    if has(0x590, 0x5FF) {
        return Some("HE".into());
    }
    if has(0x900, 0xDFF) {
        return Some("IN".into());
    }
    if has(0xE00, 0xE7F) || has(0x3040, 0x30FF) || has(0x4E00, 0x9FFF) || has(0xAC00, 0xD7AF) {
        return Some("AS".into());
    }
    None
}
fn norm(c: &str) -> String {
    match c {
        "UK" | "US" | "USA" | "GB" | "CA" | "AU" | "IE" | "ENG" => "EN",
        // Indian languages: one choice in Languages, so their dubs can be hidden
        "TA" | "TAM" | "TE" | "TEL" | "HI" | "HIN" | "ML" | "MAL" | "KN" | "KAN" | "BN" | "BEN" => "IN",
        "NLD" => "NL",
        "POL" => "PL",
        "GER" => "DE",
        "FRA" => "FR",
        "SPA" => "ES",
        "ITA" => "IT",
        "TUR" => "TR",
        "ARA" => "AR",
        "RUS" => "RU",
        "LAT" | "MX" => "ES",
        "BR" => "PT",
        "KR" | "JP" | "CN" | "TH" | "ASIA" => "AS",
        x => x,
    }
    .to_string()
}
/// the language tag at the start of a name, as one code per language (EN for UK/US/GB...)
pub fn lang_of(s: &str) -> Option<String> {
    let (c, _) = prefix(s)?;
    if !is_code(&c) {
        return None;
    }
    Some(norm(&c))
}
/// a category's language: its tag at the start or the end, a language word in it, or its script
pub fn lang_of_group(s: &str) -> Option<String> {
    if let Some(l) = lang_of(s) {
        return Some(l);
    }
    static SUF: OnceLock<Regex> = OnceLock::new();
    let suf = SUF.get_or_init(|| Regex::new(r"(?:[\(\[|]\s*([A-Z]{2,3})\s*[\)\]|]|[-–|:]\s*([A-Z]{2,3}))\s*$").unwrap());
    if let Some(m) = suf.captures(s) {
        let c = m.get(1).or(m.get(2)).map(|x| x.as_str().to_string()).unwrap_or_default();
        if is_code(&c) {
            return Some(norm(&c));
        }
    }
    for (c, re) in words() {
        if re.is_match(s) {
            return Some(c.to_string());
        }
    }
    script_of(s)
}
/// a title's language: only its tag or its script
pub fn lang_of_title(s: &str) -> Option<String> {
    lang_of(s).or_else(|| script_of(s))
}
pub fn name_of_lang(code: &str) -> String {
    match code {
        "NL" => "Dutch",
        "EN" => "English",
        "PL" => "Polish",
        "BE" => "Belgian",
        "DE" => "German",
        "FR" => "French",
        "ES" => "Spanish",
        "IT" => "Italian",
        "PT" => "Portuguese",
        "TR" => "Turkish",
        "AR" => "Arabic",
        "RU" => "Russian",
        "IN" => "Indian",
        "PK" => "Pakistani",
        "AF" => "African",
        "KU" => "Kurdish",
        "AL" => "Albanian",
        "EX" => "Balkan (Ex-Yu)",
        "RO" => "Romanian",
        "BG" => "Bulgarian",
        "GR" => "Greek",
        "SE" => "Scandinavian",
        "HU" => "Hungarian",
        "CZ" => "Czech / Slovak",
        "IR" => "Persian",
        "AS" => "Asian (K-drama, anime, Chinese drama)",
        "HE" => "Hebrew",
        "UA" => "Ukrainian",
        "HR" => "Croatian",
        "RS" => "Serbian",
        x => return x.to_string(),
    }
    .to_string()
}
fn title_case(w: &str) -> String {
    let low = w.to_lowercase();
    let mut c = low.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
/// the name without its tag and symbols, written normally
pub fn clean(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut t = s;
    if let Some((_, at)) = prefix(t) {
        t = &t[at..];
    }
    let t = t.trim_start_matches(|c: char| c.is_whitespace() || is_symbol(c) || "|:-–•*#~".contains(c)).trim();
    if t.is_empty() {
        return s.trim().to_string();
    }
    // SHOUTING written normally; short words stay as they are (TVP, NPO, HD, BBC)
    if t.chars().count() > 3 && t.chars().any(|c| c.is_alphabetic()) && !t.chars().any(|c| c.is_lowercase()) {
        static RE: OnceLock<Regex> = OnceLock::new();
        return RE.get_or_init(|| Regex::new(r"\p{L}{4,}").unwrap()).replace_all(t, |c: &regex::Captures| title_case(&c[0])).to_string();
    }
    t.to_string()
}
/// a whole provider tidied once its lists are in
pub fn tidy_account(acc: &Acc) {
    let all = acc.r().all();
    let mut raw_groups: Vec<String> = vec![];
    for x in &all {
        let g = x.r().group.clone();
        if !g.is_empty() && !raw_groups.contains(&g) {
            raw_groups.push(g);
        }
    }
    for x in &all {
        let mut w = x.w();
        w.lang = lang_of_title(&w.title).or_else(|| lang_of_group(&w.group));
        w.title = clean(&w.title);
        let (lang, title) = (w.lang.clone(), w.title.clone());
        if let Some(eps) = &w.episodes {
            for e in eps {
                let mut e = e.w();
                e.lang = lang.clone();
                e.title = clean(&e.title);
                e.group = title.clone();
            }
        }
    }
    // categories: clean names; the same name in two languages gets its language after it
    let cleaned: HashMap<String, String> = raw_groups.iter().map(|r| (r.clone(), clean(r))).collect();
    let mut by_name: HashMap<String, Vec<&String>> = HashMap::new();
    for (raw, c) in &cleaned {
        by_name.entry(c.to_lowercase()).or_default().push(raw);
    }
    let mut twice = HashSet::new();
    for l in by_name.values() {
        let langs: HashSet<Option<String>> = l.iter().map(|r| lang_of_group(r)).collect();
        if langs.len() > 1 {
            twice.extend(l.iter().map(|r| (*r).clone()));
        }
    }
    let fin: HashMap<String, String> = raw_groups
        .iter()
        .map(|r| {
            let lg = lang_of_group(r);
            (r.clone(), cleaned[r].clone() + &if twice.contains(r) && lg.is_some() { format!("  ·  {}", lg.unwrap()) } else { String::new() })
        })
        .collect();
    for x in &all {
        let mut w = x.w();
        if let Some(f) = fin.get(&w.group) {
            w.group = f.clone();
        }
    }
    let mut guard = acc.w();
    let a = &mut *guard;
    for cats in [&mut a.live_cats, &mut a.movie_cats, &mut a.series_cats] {
        for v in cats.values_mut() {
            *v = fin.get(v.as_str()).cloned().unwrap_or_else(|| clean(v));
        }
    }
}
/// the languages a provider has, with how much of each
pub fn langs(acc: &Acc) -> Vec<(String, usize)> {
    let mut m: HashMap<String, usize> = HashMap::new();
    for x in acc.r().all() {
        if let Some(l) = &x.r().lang {
            *m.entry(l.clone()).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}

// ---------- TvMine: what you make your own (tv-prefs.json) ----------
#[derive(Default)]
pub struct Mine {
    pub watched: HashSet<String>,
    /// item key -> its tags
    pub tags: HashMap<String, Vec<String>>,
    pub tag_names: Vec<String>,
    pub snaps: Obj,
    pub cat_order: HashMap<String, Vec<String>>,
    pub renames: HashMap<String, String>,
    pub hidden_cats: HashSet<String>,
    pub hidden_items: HashSet<String>,
    pub sorts: HashMap<String, String>,
    pub start_pages: HashMap<String, String>,
    pub themes: HashMap<String, String>,
    /// the profile picked last ("free" for Free TV): loaded ahead when the launcher starts
    pub last_profile: String,
    pub last_live: HashMap<String, Vec<String>>,
    pub epg_urls: HashMap<String, String>,
    pub epg_map: HashMap<String, String>,
    pub epg_shifts: HashMap<String, i32>,
    pub epg_hours: HashMap<String, i32>,
    pub preview_ms: i32,
    /// per provider profile: the languages to show (empty: all)
    pub langs: HashMap<String, Vec<String>>,
    pub lang_strict: HashSet<String>,
    pub lang_asked: HashSet<String>,
    /// your own details for an item (Title, Image, Plot)
    pub meta: Obj,
    /// reminders: Key (the channel), Title, Channel, Start (ISO), Account
    pub reminders: Vec<Obj>,
    pub version: u64,
    /// what the rest of the original tv-prefs.json had that this doesn't know: kept as it was
    pub extra: Obj,
}
static MINE: OnceLock<Mutex<Mine>> = OnceLock::new();
fn mine_path() -> PathBuf {
    paths().root.join("tv-prefs.json")
}
fn map_of(d: Option<&Obj>, k: &str) -> HashMap<String, String> {
    json::obj(d, k).map(|o| o.iter().map(|(k, v)| (k.clone(), json::to_string(v).unwrap_or_default())).collect()).unwrap_or_default()
}
fn lists_of(d: Option<&Obj>, k: &str) -> HashMap<String, Vec<String>> {
    json::obj(d, k).map(|o| o.keys().map(|kk| (kk.clone(), json::strings(Some(o), kk))).collect()).unwrap_or_default()
}
fn ints_of(d: Option<&Obj>, k: &str) -> HashMap<String, i32> {
    json::obj(d, k).map(|o| o.keys().map(|kk| (kk.clone(), json::num(Some(o), kk) as i32)).collect()).unwrap_or_default()
}
pub fn mine() -> MutexGuard<'static, Mine> {
    MINE.get_or_init(|| {
        let mut m = Mine { preview_ms: 900, ..Default::default() };
        if let Some(d) = json::read_file(&mine_path()) {
            let o = Some(&d);
            m.watched = json::strings(o, "Watched").into_iter().collect();
            m.tag_names = json::strings(o, "TagNames");
            m.tags = lists_of(o, "Tags");
            m.snaps = json::obj(o, "Snaps").cloned().unwrap_or_default();
            m.cat_order = lists_of(o, "CatOrder");
            m.renames = map_of(o, "Renames");
            m.hidden_cats = json::strings(o, "HiddenCats").into_iter().collect();
            m.hidden_items = json::strings(o, "HiddenItems").into_iter().collect();
            m.sorts = map_of(o, "Sorts");
            m.start_pages = map_of(o, "StartPages");
            m.themes = map_of(o, "Themes");
            m.last_profile = json::str_(o, "LastProfile").unwrap_or_default();
            m.last_live = lists_of(o, "LastLive");
            m.epg_urls = map_of(o, "EpgUrls");
            m.epg_map = map_of(o, "EpgMap");
            m.epg_shifts = ints_of(o, "EpgShifts");
            m.epg_hours = ints_of(o, "EpgHours");
            if d.contains_key("PreviewMs") {
                m.preview_ms = json::num(o, "PreviewMs") as i32;
            }
            m.langs = lists_of(o, "Langs");
            m.lang_strict = json::strings(o, "LangStrict").into_iter().collect();
            m.lang_asked = json::strings(o, "LangAsked").into_iter().collect();
            m.meta = json::obj(o, "Meta").cloned().unwrap_or_default();
            m.reminders = json::arr(o, "Reminders").into_iter().cloned().collect();
            const KNOWN: [&str; 23] = [
                "Watched", "TagNames", "Tags", "Snaps", "CatOrder", "Renames", "HiddenCats", "HiddenItems", "Sorts", "StartPages", "Themes", "LastProfile", "LastLive", "EpgUrls", "EpgMap", "EpgShifts", "EpgHours", "PreviewMs",
                "Langs", "LangStrict", "LangAsked", "Meta", "Reminders",
            ];
            m.extra = d.into_iter().filter(|(k, _)| !KNOWN.contains(&k.as_str())).collect();
        }
        Mutex::new(m)
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}
fn vec_set(s: &HashSet<String>) -> Value {
    let mut v: Vec<&String> = s.iter().collect();
    v.sort();
    json!(v)
}
impl Mine {
    pub fn save(&mut self) {
        self.version += 1;
        // only what's still used is kept: the snapshots of My list, the tags, Last watched and the hidden channels
        let favs = store_favs();
        let mut used: HashSet<String> = favs.into_iter().collect();
        used.extend(self.tags.keys().cloned());
        used.extend(self.last_live.values().flatten().cloned());
        used.extend(self.hidden_items.iter().cloned());
        used.extend(self.reminders.iter().filter_map(|r| json::str_(Some(r), "Key")));
        self.snaps.retain(|k, _| used.contains(k));
        let mut o = self.extra.clone();
        o.insert("Watched".into(), vec_set(&self.watched));
        o.insert("TagNames".into(), json!(self.tag_names));
        o.insert("Tags".into(), json!(self.tags.iter().filter(|(_, v)| !v.is_empty()).collect::<HashMap<_, _>>()));
        o.insert("Snaps".into(), Value::Object(self.snaps.clone()));
        o.insert("CatOrder".into(), json!(self.cat_order));
        o.insert("Renames".into(), json!(self.renames));
        o.insert("HiddenCats".into(), vec_set(&self.hidden_cats));
        o.insert("HiddenItems".into(), vec_set(&self.hidden_items));
        o.insert("Sorts".into(), json!(self.sorts));
        o.insert("StartPages".into(), json!(self.start_pages));
        o.insert("Themes".into(), json!(self.themes));
        o.insert("LastProfile".into(), json!(self.last_profile));
        o.insert("LastLive".into(), json!(self.last_live));
        o.insert("EpgUrls".into(), json!(self.epg_urls));
        o.insert("EpgMap".into(), json!(self.epg_map));
        o.insert("EpgShifts".into(), json!(self.epg_shifts));
        o.insert("EpgHours".into(), json!(self.epg_hours));
        o.insert("PreviewMs".into(), json!(self.preview_ms));
        o.insert("Langs".into(), json!(self.langs));
        o.insert("LangStrict".into(), vec_set(&self.lang_strict));
        o.insert("LangAsked".into(), vec_set(&self.lang_asked));
        o.insert("Reminders".into(), Value::Array(self.reminders.iter().cloned().map(Value::Object).collect()));
        o.insert("Meta".into(), Value::Object(self.meta.iter().filter(|(_, v)| v.as_object().map(|x| !x.is_empty()).unwrap_or(false)).map(|(k, v)| (k.clone(), v.clone())).collect()));
        let _ = json::write_file(&mine_path(), &o);
    }
    /// an item, remembered with its name and picture, so its rows show straight away
    pub fn remember(&mut self, it: &Item) {
        self.snaps.insert(
            it.key(),
            json!({ "Kind": it.kind, "Id": it.id, "Title": it.title, "Image": it.image, "Backdrop": it.backdrop, "Url": it.url, "Ext": it.ext, "Group": it.group, "Genre": it.genre,
                "Year": it.year, "Plot": it.plot, "EpgId": it.epg_id, "Rating": it.rating, "Account": it.acc_id(), "Season": it.season, "Episode": it.episode, "Lang": it.lang }),
        );
    }
    pub fn recall(&self, key: &str, accounts: &[Acc]) -> Option<It> {
        let p = self.snaps.get(key)?.as_object();
        let st = |k: &str| json::str_(p, k).unwrap_or_default();
        let acc_id = st("Account");
        let title = st("Title");
        let group = st("Group");
        let lang = json::str_(p, "Lang").or_else(|| lang_of_title(&title)).or_else(|| lang_of_group(&group));
        Some(It::new(Item {
            kind: st("Kind"),
            id: json::str_(p, "Id"),
            image: st("Image"),
            backdrop: st("Backdrop"),
            url: st("Url"),
            ext: st("Ext"),
            genre: st("Genre"),
            year: st("Year"),
            plot: st("Plot"),
            epg_id: st("EpgId"),
            rating: st("Rating"),
            account: accounts.iter().find(|a| !acc_id.is_empty() && a.r().id == acc_id).cloned(),
            season: json::num(p, "Season") as i32,
            episode: json::num(p, "Episode") as i32,
            lang,
            title,
            group,
            ..Default::default()
        }))
    }
    /// the remembered items for some keys, of this profile only
    pub fn items<'a>(&self, keys: impl Iterator<Item = &'a String>, profile: Option<&Acc>, accounts: &[Acc]) -> Vec<It> {
        let pre = profile.map(|a| format!("{}:", a.id()));
        let ids: Vec<String> = accounts.iter().map(|a| format!("{}:", a.id())).collect();
        keys.filter(|k| match &pre {
            Some(p) => k.starts_with(p.as_str()),
            None => !ids.iter().any(|i| k.starts_with(i.as_str())),
        })
        .filter_map(|k| self.recall(k, accounts))
        .collect()
    }
    pub fn is_watched(&self, key: &str) -> bool {
        self.watched.contains(key)
    }
    pub fn tags_of(&self, key: &str) -> Vec<String> {
        self.tags.get(key).cloned().unwrap_or_default()
    }
    pub fn toggle_tag(&mut self, it: &Item, tag: &str) {
        let l = self.tags.entry(it.key()).or_default();
        if let Some(i) = l.iter().position(|t| t == tag) {
            l.remove(i);
        } else {
            l.push(tag.into());
            self.remember(it);
            if !self.tag_names.iter().any(|t| t == tag) {
                self.tag_names.push(tag.into());
            }
        }
        self.save();
    }
    pub fn tagged(&self, tag: &str, profile: Option<&Acc>, accounts: &[Acc]) -> Vec<It> {
        let keys: Vec<String> = self.tags.iter().filter(|(_, v)| v.iter().any(|t| t == tag)).map(|(k, _)| k.clone()).collect();
        self.items(keys.iter(), profile, accounts)
    }
    pub fn add_last_live(&mut self, ch: &Item, profile: Option<&Acc>) {
        if ch.kind != "live" {
            return;
        }
        let l = self.last_live.entry(profile_id(profile)).or_default();
        let k = ch.key();
        l.retain(|x| *x != k);
        l.insert(0, k);
        l.truncate(20);
        self.remember(ch);
        self.save();
    }
    pub fn last_live_of(&self, profile: Option<&Acc>, accounts: &[Acc]) -> Vec<It> {
        self.last_live.get(&profile_id(profile)).map(|l| l.iter().filter_map(|k| self.recall(k, accounts)).collect()).unwrap_or_default()
    }
    pub fn name_of(&self, scope: &str, cat: &str) -> String {
        self.renames.get(&format!("{}|{}", scope, cat)).cloned().unwrap_or_else(|| cat.to_string())
    }
    pub fn cat_hidden(&self, scope: &str, cat: &str) -> bool {
        self.hidden_cats.contains(&format!("{}|{}", scope, cat))
    }
    pub fn sort_of(&self, scope: &str) -> String {
        self.sorts.get(scope).cloned().unwrap_or_else(|| "default".into())
    }
    pub fn order(&self, scope: &str, natural: Vec<String>) -> Vec<String> {
        let Some(o) = self.cat_order.get(scope) else { return natural };
        let mut v: Vec<(usize, String)> = natural.iter().enumerate().map(|(i, n)| (o.iter().position(|x| x == n).unwrap_or(100000 + i), n.clone())).collect();
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    }
    /// by i32::MIN: to the top
    pub fn move_cat(&mut self, scope: &str, current: &[String], cat: &str, by: i32) {
        let mut l = current.to_vec();
        let Some(i) = l.iter().position(|x| x == cat) else { return };
        let j = if by == i32::MIN { 0 } else { (i as i32 + by).clamp(0, l.len() as i32 - 1) as usize };
        let c = l.remove(i);
        l.insert(j, c);
        self.cat_order.insert(scope.into(), l);
        self.save();
    }
    pub fn reset_scope(&mut self, scope: &str) {
        self.cat_order.remove(scope);
        self.sorts.remove(scope);
        let p = format!("{}|", scope);
        self.renames.retain(|k, _| !k.starts_with(&p));
        self.hidden_cats.retain(|k| !k.starts_with(&p));
        self.save();
    }
    pub fn shift_of(&self, profile: &str) -> i32 {
        self.epg_shifts.get(profile).copied().unwrap_or(0)
    }
    pub fn hours_of(&self, profile: &str) -> i32 {
        self.epg_hours.get(profile).copied().filter(|v| *v > 0).unwrap_or(6)
    }
    pub fn has_reminder(&self, key: &str, start: &str) -> bool {
        self.reminders.iter().any(|r| json::str_(Some(r), "Key").as_deref() == Some(key) && json::str_(Some(r), "Start").as_deref() == Some(start))
    }
    pub fn toggle_reminder(&mut self, ch: &Item, title: &str, start: &str) {
        let key = ch.key();
        if let Some(i) = self.reminders.iter().position(|r| json::str_(Some(r), "Key").as_deref() == Some(key.as_str()) && json::str_(Some(r), "Start").as_deref() == Some(start)) {
            self.reminders.remove(i);
        } else {
            let mut o = Obj::new();
            o.insert("Key".into(), key.into());
            o.insert("Title".into(), title.into());
            o.insert("Channel".into(), ch.title.clone().into());
            o.insert("Start".into(), start.into());
            o.insert("Account".into(), ch.acc_id().into());
            self.reminders.push(o);
            self.remember(ch);
        }
        self.save();
    }
}
/// My list's keys as last saved, for Mine::save (which mustn't wait on the store's lock)
static FAVS: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn store_favs() -> Vec<String> {
    if STORE.get().is_none() {
        drop(store());
    }
    FAVS.lock().map(|f| f.clone()).unwrap_or_default()
}
pub fn profile_id(a: Option<&Acc>) -> String {
    a.map(|a| a.id()).unwrap_or_else(|| "free".into())
}
pub fn scope(a: Option<&Acc>, mode: &str) -> String {
    format!("{}|{}", profile_id(a), mode)
}
pub fn set_watched(it: &Item, on: bool) {
    let k = it.key();
    {
        let mut m = mine();
        if on {
            m.watched.insert(k.clone());
        } else {
            m.watched.remove(&k);
        }
    }
    {
        let mut s = store();
        if on {
            s.progress.remove(&k);
        }
        s.save();
    }
    mine().save();
}
pub fn sorted(mut l: Vec<It>, sort: &str) -> Vec<It> {
    match sort {
        "az" => l.sort_by_key(|x| x.r().title.to_lowercase()),
        "new" => l.sort_by(|a, b| b.r().year.cmp(&a.r().year)),
        "rating" => l.sort_by(|a, b| {
            let r = |x: &It| x.r().rating.parse::<f64>().unwrap_or(0.0);
            r(b).partial_cmp(&r(a)).unwrap_or(std::cmp::Ordering::Equal)
        }),
        _ => {}
    }
    l
}
pub fn sort_name(s: &str) -> &'static str {
    match s {
        "az" => "A to Z",
        "new" => "Newest first",
        "rating" => "Best rated first",
        _ => "As the provider gives it",
    }
}
pub fn next_sort(s: &str) -> &'static str {
    match s {
        "default" => "az",
        "az" => "new",
        "new" => "rating",
        _ => "default",
    }
}
/// which languages a profile shows
pub fn lang_ok(x: &Item) -> bool {
    let Some(a) = &x.account else { return true };
    let id = a.id();
    let m = mine();
    let Some(l) = m.langs.get(&id).filter(|l| !l.is_empty()) else { return true };
    match &x.lang {
        None => !m.lang_strict.contains(&id),
        Some(lg) => l.contains(lg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tidy() {
        assert_eq!(lang_of("NL ◉ VIDEOLAND").as_deref(), Some("NL"));
        assert_eq!(lang_of("|PL| TVP 1").as_deref(), Some("PL"));
        assert_eq!(lang_of("EN - BBC One").as_deref(), Some("EN"));
        assert_eq!(lang_of("UK: Sky News").as_deref(), Some("EN"));
        assert_eq!(lang_of("The Godfather"), None);
        assert_eq!(clean("NL ◉ VIDEOLAND"), "Videoland");
        assert_eq!(clean("UK: Sky News"), "Sky News");
        assert_eq!(lang_of_group("FRENCH FILMS").as_deref(), Some("FR"));
        assert_eq!(series_name("Show Name S01E02"), "Show Name");
        assert_eq!(strip_year("Film.Name.2019.1080p"), "Film.Name");
        assert_eq!(strip_year("2019 recording"), "2019 recording");
        let p = parse_m3u("#EXTM3U\n#EXTINF:-1 tvg-logo=\"x.png\" group-title=\"News\",NPO 1 (1080p)\nhttp://a/b.m3u8\n", None);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].r().title, "NPO 1");
        assert_eq!(p[0].r().kind, "live");
    }
}
