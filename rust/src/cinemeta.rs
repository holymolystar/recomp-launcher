// TV & Movies: Cinemeta (TvCinemeta.cs; v3-cinemeta.strem.io, the free film and series database Stremio uses; no key
// needed). For a film or series being looked at (the big preview, its page) it fills in what's missing: a wide
// background picture, the title's logo, the poster, cast and director, the IMDb rating, the length, genres and the
// story. Found by name and year; every answer (also "not found") is kept in cache\cinemeta.json, so it's asked once.
use crate::json::{self, Obj};
use crate::tv::{Item, It};
use regex::Regex;
use serde_json::{json, Value};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const BASE: &str = "https://v3-cinemeta.strem.io/";
struct Cache {
    map: Obj,
    dirty: bool,
    saved_at: Option<Instant>,
}
static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
fn file() -> std::path::PathBuf {
    crate::data::paths().root.join("cache").join("cinemeta.json")
}
fn cache() -> std::sync::MutexGuard<'static, Cache> {
    CACHE.get_or_init(|| Mutex::new(Cache { map: json::read_file(&file()).unwrap_or_default(), dirty: false, saved_at: None })).lock().unwrap_or_else(|e| e.into_inner())
}
fn save(c: &mut Cache) {
    let _ = std::fs::create_dir_all(file().parent().unwrap());
    let _ = json::write_file(&file(), &c.map);
    c.saved_at = Some(Instant::now());
    c.dirty = false;
}
fn maybe_save(c: &mut Cache) {
    c.dirty = true;
    if c.saved_at.map(|t| t.elapsed().as_secs() > 5).unwrap_or(true) {
        save(c);
    }
}
/// what's still to be written (answers are saved at most every 5 seconds)
pub fn flush() {
    let mut c = cache();
    if c.dirty {
        save(&mut c);
    }
}
/// how many answers it has (goes up as more are looked up)
pub fn count() -> usize {
    cache().map.len()
}
fn re(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}
/// a provider's title without its extras: "EN - The Matrix (1999) [4K]" -> "The Matrix", 1999
pub fn clean_title(t: &str) -> (String, Option<String>) {
    static Y: OnceLock<Regex> = OnceLock::new();
    static A: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    static C: OnceLock<Regex> = OnceLock::new();
    static D: OnceLock<Regex> = OnceLock::new();
    let year = re(&Y, r"[\(\[\s-](19[2-9]\d|20[0-4]\d)[\)\]\s]*$|\((19[2-9]\d|20[0-4]\d)\)").captures(t).and_then(|c| c.get(1).or(c.get(2)).map(|m| m.as_str().to_string()));
    let t = re(&A, r"^\s*(\|[^|]{1,8}\|\s*|[A-Z]{2,4}\s*[-:|]\s+|\[[^\]]{1,10}\]\s*)").replace(t, "");
    let t = re(&B, r"\s*[\(\[]\s*(19|20)\d\d\s*[\)\]]").replace_all(&t, "");
    let t = re(&C, r"(?i)\s*[\[\(]?\b(4K|UHD|FHD|HD|SD|1080p|720p|2160p|HEVC|x265|x264|MULTI|VOSTFR|DUBBED|SUBBED|NL|EN)\b[\]\)]?").replace_all(&t, "");
    let t = re(&D, r"\s+-\s*(19|20)\d\d\s*$").replace(&t, "");
    (t.trim_matches(|c| " -:|.".contains(c)).to_string(), year)
}
pub fn simple(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}
fn year_in(s: &str) -> Option<String> {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(19|20)\d\d").find(s).map(|m| m.as_str().to_string())
}
fn key_of(it: &Item) -> Option<(String, String, String, Option<String>)> {
    let kind = if it.kind == "series" { "series" } else { "movie" };
    let (title, year) = clean_title(&it.title);
    let year = year.or_else(|| year_in(&it.year));
    if title.chars().count() < 2 {
        return None;
    }
    Some((format!("{}|{}|{}", kind, simple(&title), year.clone().unwrap_or_default()), kind.into(), title, year))
}
/// what Cinemeta said before (None when nothing, or never asked): never asks
pub fn cached(it: &Item) -> Option<Obj> {
    let (k, ..) = key_of(it)?;
    cache().map.get(&k).and_then(|v| v.as_object()).filter(|o| !o.contains_key("none")).cloned()
}
/// whether Cinemeta was asked about it already (found or not)
pub fn asked(it: &Item) -> bool {
    match key_of(it) {
        Some((k, ..)) => cache().map.contains_key(&k),
        None => true,
    }
}
fn get(url: &str) -> Result<Value, String> {
    json::parse(&crate::tv_free::get(url, 15)?).ok_or_else(|| "not JSON".into())
}
/// the first trailer Cinemeta lists ("" when none)
fn trailer_in(meta: &Obj) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    for key in ["trailerStreams", "trailers"] {
        for o in json::arr(Some(meta), key) {
            let v = json::str_(Some(o), "ytId").or_else(|| json::str_(Some(o), "source")).unwrap_or_default();
            if re(&R, r"^[A-Za-z0-9_-]{11}$").is_match(&v) {
                return v;
            }
        }
    }
    String::new()
}
/// what Cinemeta knows (None when nothing): asks only once per film or series
pub fn find(it: &Item) -> Option<Obj> {
    let (key, kind, title, year) = key_of(it)?;
    // (answers kept before the country was kept are asked again once, for "original audio first")
    if let Some(hit) = cache().map.get(&key).and_then(|v| v.as_object()) {
        if hit.contains_key("none") {
            return None;
        }
        if hit.contains_key("country") {
            return Some(hit.clone());
        }
    }
    let mut meta: Option<Obj> = None;
    let res = get(&format!("{}catalog/{}/top/search={}.json", BASE, kind, urlencoding::encode(&title))).ok()?;
    let want = simple(&title);
    let pick = json::arr(res.as_object(), "metas").into_iter().take(10).find(|m| {
        if simple(&json::str_(Some(m), "name").unwrap_or_default()) != want {
            return false;
        }
        let Some(y) = &year else { return true };
        match year_in(&json::str_(Some(m), "releaseInfo").unwrap_or_default()) {
            Some(ry) => (ry.parse::<i32>().unwrap_or(0) - y.parse::<i32>().unwrap_or(0)).abs() <= 1,
            None => true,
        }
    });
    if let Some(p) = pick {
        let full = get(&format!("{}meta/{}/{}.json", BASE, kind, json::str_(Some(p), "id").unwrap_or_default())).ok()?;
        meta = json::obj(full.as_object(), "meta").cloned();
    }
    let keep: Obj = match &meta {
        None => json!({ "none": true }).as_object().unwrap().clone(),
        Some(m) => {
            let mo = Some(m);
            let s = |k: &str| json::str_(mo, k);
            json!({
                "id": s("id"), "poster": s("poster"), "background": s("background"), "logo": s("logo"), "rating": s("imdbRating"), "runtime": s("runtime"),
                "year": s("releaseInfo").or_else(|| s("year")), "description": s("description"),
                "genres": json::strings(mo, "genres").into_iter().take(3).collect::<Vec<_>>().join(", "),
                "cast": json::strings(mo, "cast").into_iter().take(6).collect::<Vec<_>>().join(", "),
                "director": json::strings(mo, "director").into_iter().take(2).collect::<Vec<_>>().join(", "),
                "trailer": trailer_in(m), "country": s("country").unwrap_or_default()
            })
            .as_object()
            .unwrap()
            .clone()
        }
    };
    let mut c = cache();
    c.map.insert(key, Value::Object(keep.clone()));
    maybe_save(&mut c);
    meta.map(|_| keep)
}
/// a film's or series' trailer on YouTube (its video id), or None when it has none; looked up once and kept
pub fn trailer(it: &Item) -> Option<String> {
    let m = find(it)?;
    if m.contains_key("trailer") {
        return json::str_(Some(&m), "trailer").filter(|t| !t.is_empty());
    }
    let id = json::str_(Some(&m), "id").filter(|x| !x.is_empty())?;
    let kind = if it.kind == "series" { "series" } else { "movie" };
    let meta = get(&format!("{}meta/{}/{}.json", BASE, kind, id)).ok()?;
    let yt = json::obj(meta.as_object(), "meta").map(trailer_in).unwrap_or_default();
    if let Some((k, ..)) = key_of(it) {
        let mut c = cache();
        if let Some(o) = c.map.get_mut(&k).and_then(|v| v.as_object_mut()) {
            o.insert("trailer".into(), yt.clone().into());
        }
        maybe_save(&mut c);
    }
    Some(yt).filter(|t| !t.is_empty())
}
/// fills in what the item is missing
pub fn enrich(it: &It) -> bool {
    let snap = it.r().clone();
    let Some(m) = find(&snap) else { return false };
    let s = |k: &str| json::str_(Some(&m), k).filter(|v| !v.trim().is_empty());
    let mut w = it.w();
    if w.backdrop.is_empty() {
        if let Some(v) = s("background") {
            w.backdrop = v;
        }
    }
    if w.image.is_empty() {
        if let Some(v) = s("poster") {
            w.image = v.replace("/poster/small/", "/poster/medium/");
        }
    }
    if w.logo.is_empty() {
        if let Some(v) = s("logo") {
            w.logo = v;
        }
    }
    if w.rating.is_empty() || w.rating == "0" {
        if let Some(v) = s("rating") {
            w.rating = v;
        }
    }
    if w.duration.is_empty() {
        if let Some(v) = s("runtime") {
            static R: OnceLock<Regex> = OnceLock::new();
            if let Some(c) = re(&R, r"(\d+)\s*min").captures(&v) {
                let n: i32 = c[1].parse().unwrap_or(0);
                w.duration = if n >= 60 { format!("{}h {}m", n / 60, n % 60) } else { format!("{}m", n) };
            }
        }
    }
    if w.year.is_empty() {
        if let Some(v) = s("year") {
            w.year = year_in(&v).unwrap_or_default();
        }
    }
    if w.genre.is_empty() {
        if let Some(v) = s("genres") {
            w.genre = v;
        }
    }
    if w.plot.is_empty() {
        if let Some(v) = s("description") {
            w.plot = v;
        }
    }
    if w.cast.is_empty() || w.cast.starts_with("Directed by") {
        if let Some(v) = s("cast") {
            w.cast = v;
        }
    }
    if let Some(v) = s("director") {
        w.director = v;
    }
    true
}
/// a film's or series' country, as Cinemeta says (for "original audio first")
pub fn country(it: &Item) -> Option<String> {
    cached(it).and_then(|m| json::str_(Some(&m), "country")).filter(|c| !c.is_empty())
}
