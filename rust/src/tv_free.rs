// TV & Movies: free films and series, and the TV guide (TvFree.cs).
//   Films   the Internet Archive's public-domain feature films, the most watched first, each matched to its Wikipedia
//           page for a poster, the story and its genres (films without a match, and adult ones, are left out).
//   Series  public-domain TV series and cartoons on the Internet Archive, named below; their episodes are looked up
//           when a series is opened. They play straight from archive.org.
//   Guide   what's on: open-epg.com's Dutch listings for the free channels, a provider's own XMLTV (xmltv.php) for an
//           IPTV profile. Both are kept for a few hours in cache\.
// The catalogue is kept in cache\tvfree.json for a week.
use crate::json::{self, Obj};
use crate::tv::{self, Acc, It, Item};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

const AGENT: &str = "Cove/2.6 (Windows desktop app)";
pub fn cache_dir() -> PathBuf {
    let d = crate::data::paths().root.join("cache");
    let _ = std::fs::create_dir_all(&d);
    d
}
pub fn get(url: &str, timeout_s: u64) -> Result<String, String> {
    ureq::AgentBuilder::new().user_agent(AGENT).timeout(Duration::from_secs(timeout_s)).build().get(url).set("Accept", "*/*").call().map_err(|e| e.to_string()).and_then(crate::tv::read_text)
}
pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
    let r = ureq::AgentBuilder::new().user_agent(AGENT).timeout(Duration::from_secs(120)).build().get(url).call().map_err(|e| e.to_string())?;
    let mut v = vec![];
    std::io::Read::read_to_end(&mut r.into_reader(), &mut v).map_err(|e| e.to_string())?;
    Ok(v)
}
fn re(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).unwrap())
}
fn search(q: &str, fields: &str, rows: usize, sort: &str) -> String {
    format!(
        "https://archive.org/advancedsearch.php?q={}{}&sort%5B%5D={}&rows={}&output=json",
        urlencoding::encode(q),
        fields.split(',').map(|f| format!("&fl%5B%5D={}", f)).collect::<String>(),
        urlencoding::encode(sort),
        rows
    )
}
fn adult() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?i)\b(sex\w*|nud\w*|erotic\w*|strip\w*|porn\w*|burlesque|exploitation|lingerie|topless|adult|xxx|playboy|bikini|naked|stag|peep\w*|fetish|bondage|seduc\w*|lust\w*)\b")
}
fn docs(v: &Value) -> Vec<Obj> {
    json::arr(json::obj(v.as_object(), "response"), "docs").into_iter().cloned().collect()
}

// ---------- the catalogue ----------
pub struct Catalogue {
    pub films: Vec<It>,
    pub shows: Vec<It>,
    pub loaded: bool,
}
static CAT: OnceLock<Mutex<Catalogue>> = OnceLock::new();
pub fn catalogue() -> std::sync::MutexGuard<'static, Catalogue> {
    CAT.get_or_init(|| Mutex::new(Catalogue { films: vec![], shows: vec![], loaded: false })).lock().unwrap_or_else(|e| e.into_inner())
}
static LOADING: Mutex<()> = Mutex::new(());
fn to_json(i: &It) -> Value {
    let i = i.r();
    json!({ "Kind": i.kind, "Id": i.id, "Title": i.title, "Year": i.year, "Plot": i.plot, "Image": i.image, "Backdrop": i.backdrop, "Genre": i.genre, "Duration": i.duration,
        "Url": i.url, "Cast": i.cast, "Group": i.group, "Ext": i.ext, "EpgId": i.epg_id, "Logo": i.logo, "Director": i.director, "Rating": i.rating })
}
fn from_json(o: &Obj) -> It {
    let s = |k: &str| json::str_(Some(o), k).unwrap_or_default();
    It::new(Item {
        kind: s("Kind"),
        id: json::str_(Some(o), "Id"),
        title: s("Title"),
        year: s("Year"),
        plot: s("Plot"),
        image: s("Image"),
        backdrop: s("Backdrop"),
        genre: s("Genre"),
        duration: s("Duration"),
        url: s("Url"),
        cast: s("Cast"),
        group: s("Group"),
        ext: s("Ext"),
        epg_id: s("EpgId"),
        logo: s("Logo"),
        director: s("Director"),
        rating: s("Rating"),
        ..Default::default()
    })
}
fn write_cat(films: &[It], shows: &[It]) {
    let mut o = Obj::new();
    o.insert("Version".into(), 5.into());
    o.insert("When".into(), Local::now().to_rfc3339().into());
    o.insert("Films".into(), Value::Array(films.iter().map(to_json).collect()));
    o.insert("Shows".into(), Value::Array(shows.iter().map(to_json).collect()));
    let _ = json::write_file(&cache_dir().join("tvfree.json"), &o);
}
pub fn load(say: &dyn Fn(&str)) {
    let _g = LOADING.lock();
    if catalogue().loaded {
        return;
    }
    let file = cache_dir().join("tvfree.json");
    if let Some(d) = json::read_file(&file) {
        let when = json::str_(Some(&d), "When").and_then(|w| DateTime::parse_from_rfc3339(&w).ok()).map(|w| w.with_timezone(&Local));
        if let Some(when) = when {
            let age = Local::now() - when;
            if age.num_days() < 7 && json::num(Some(&d), "Version") >= 5.0 {
                let films: Vec<It> = json::arr(Some(&d), "Films").into_iter().map(from_json).collect();
                let mut shows: Vec<It> = json::arr(Some(&d), "Shows").into_iter().map(from_json).collect();
                if !films.is_empty() {
                    // the series' pictures didn't come last time (Wikipedia was busy): only those again, an hour later
                    if shows.iter().all(|s| s.r().epg_id.is_empty()) || (shows.iter().all(|s| s.r().ext == "lowres") && age.num_hours() > 1) {
                        let again = fetch_shows();
                        if again.iter().any(|s| s.r().ext != "lowres") {
                            shows = again;
                            write_cat(&films, &shows);
                        }
                    }
                    let mut c = catalogue();
                    c.films = films;
                    c.shows = shows;
                    c.loaded = true;
                    return;
                }
            }
        }
    }
    say("Getting the free films and series (the first time takes about a minute)...");
    let shows = fetch_shows();
    let films = fetch_films();
    write_cat(&films, &shows);
    let mut c = catalogue();
    c.films = films;
    c.shows = shows;
    c.loaded = true;
}
fn clean(t: &str) -> String {
    static A: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    let t = re(&A, r"\s*[\(\[]\s*(19|20)\d\d\s*[\)\]]\s*$").replace(t, "");
    let t = re(&B, r"(?i)\s+(HD|720p|1080p|DVD|VHS)$").replace(&t, "");
    t.trim_matches(|c| " '\"-.".contains(c)).to_string()
}
fn runtime(r: &str) -> String {
    static A: OnceLock<Regex> = OnceLock::new();
    static B: OnceLock<Regex> = OnceLock::new();
    static C: OnceLock<Regex> = OnceLock::new();
    if r.is_empty() {
        return String::new();
    }
    let min: i32 = if let Some(m) = re(&A, r"^(\d+):(\d\d):(\d\d)$").captures(r) {
        m[1].parse::<i32>().unwrap_or(0) * 60 + m[2].parse::<i32>().unwrap_or(0)
    } else if let Some(n) = re(&B, r"(\d+)\s*(min|m)\b").captures(r) {
        n[1].parse().unwrap_or(0)
    } else if let Some(hm) = re(&C, r"^(\d+):(\d\d)$").captures(r) {
        hm[1].parse().unwrap_or(0)
    } else {
        return String::new();
    };
    if !(20..=400).contains(&min) {
        return String::new();
    }
    if min >= 60 {
        format!("{}h {}m", min / 60, min % 60)
    } else {
        format!("{}m", min)
    }
}
/// Cinemeta's genres in the launcher's own names (silent films by their year)
fn cinemeta_genres(gen: &str, year: &str) -> String {
    let map = |g: &str| -> Option<&'static str> {
        Some(match g.to_lowercase().as_str() {
            "sci-fi" | "science fiction" | "fantasy" => "Sci-Fi",
            "film-noir" | "film noir" => "Film noir",
            "music" | "musical" => "Musical",
            "comedy" => "Comedy",
            "horror" => "Horror",
            "western" => "Western",
            "crime" => "Crime",
            "mystery" => "Mystery",
            "thriller" => "Thriller",
            "adventure" | "action" | "family" => "Adventure",
            "romance" => "Romance",
            "war" => "War",
            "drama" => "Drama",
            "animation" => "Animation",
            "documentary" => "Documentary",
            _ => return None,
        })
    };
    let mut l: Vec<&str> = vec![];
    for g in gen.split(',').map(|g| g.trim()) {
        if let Some(m) = map(g) {
            if !l.contains(&m) {
                l.push(m);
            }
        }
    }
    if year.parse::<i32>().map(|y| y < 1929).unwrap_or(false) {
        l.insert(0, "Silent");
    }
    if l.is_empty() {
        "Drama".into()
    } else {
        l.into_iter().take(3).collect::<Vec<_>>().join(", ")
    }
}
const GENRE_WORDS: [(&str, &str); 19] = [
    ("animated", "Animation"),
    ("cartoon", "Animation"),
    ("science fiction", "Sci-Fi"),
    ("sci-fi", "Sci-Fi"),
    ("horror", "Horror"),
    ("western", "Western"),
    ("noir", "Film noir"),
    ("comedy", "Comedy"),
    ("musical", "Musical"),
    ("war film", "War"),
    ("thriller", "Thriller"),
    ("crime", "Crime"),
    ("mystery", "Mystery"),
    ("adventure", "Adventure"),
    ("romantic", "Romance"),
    ("romance", "Romance"),
    ("documentary", "Documentary"),
    ("silent", "Silent"),
    ("drama", "Drama"),
];
fn genres(text: &str) -> String {
    // the first two sentences
    let mut first = String::new();
    let mut n = 0;
    for part in text.split_inclusive(". ") {
        first.push(' ');
        first.push_str(part);
        n += 1;
        if n == 2 {
            break;
        }
    }
    let first = first.to_lowercase();
    let mut g: Vec<&str> = vec![];
    for (w, name) in GENRE_WORDS {
        if first.contains(w) && !g.contains(&name) {
            g.push(name);
        }
    }
    g.truncate(2);
    if g.is_empty() {
        "Drama".into()
    } else {
        g.join(", ")
    }
}
fn log(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(cache_dir().join("tvfree-log.txt")) {
        let _ = writeln!(f, "{}  {}", Local::now().format("%Y-%m-%dT%H:%M:%S"), s);
    }
}
/// Wikipedia, twenty titles a time: the asked title -> its page (poster, short description, first sentences)
fn wiki(titles: &[String]) -> HashMap<String, Obj> {
    let mut r = HashMap::new();
    let mut all: Vec<String> = vec![];
    for t in titles {
        if !all.contains(t) {
            all.push(t.clone());
        }
    }
    for chunk in all.chunks(20) {
        let url = format!(
            "https://en.wikipedia.org/w/api.php?action=query&format=json&redirects=1&prop=pageimages%7Cdescription%7Cextracts&exintro=1&explaintext=1&exsentences=3&exlimit=20&piprop=thumbnail&pithumbsize=600&pilimit=20&pilicense=any&titles={}",
            urlencoding::encode(&chunk.join("|"))
        );
        // Wikipedia slows down quick askers: a pause between asks, and a few tries
        let mut text = None;
        for tries in 0..4 {
            std::thread::sleep(Duration::from_millis(if tries == 0 { 500 } else { 6000 * tries }));
            match get(&url, 30) {
                Ok(t) => {
                    text = Some(t);
                    break;
                }
                Err(e) => log(&format!("wiki: {}", e)),
            }
        }
        let Some(text) = text else { continue };
        let Some(v) = json::parse(&text) else { continue };
        let Some(q) = json::obj(v.as_object(), "query") else { continue };
        let mut map: HashMap<String, String> = HashMap::new();
        for key in ["normalized", "redirects"] {
            for n in json::arr(Some(q), key) {
                map.insert(json::str_(Some(n), "from").unwrap_or_default(), json::str_(Some(n), "to").unwrap_or_default());
            }
        }
        let Some(pages) = json::obj(Some(q), "pages") else { continue };
        let mut by_title: HashMap<String, Obj> = HashMap::new();
        for p in pages.values().filter_map(|p| p.as_object()) {
            if !p.contains_key("missing") {
                by_title.entry(json::str_(Some(p), "title").unwrap_or_default()).or_insert_with(|| p.clone());
            }
        }
        for t in chunk {
            let mut f = t.clone();
            for _ in 0..3 {
                match map.get(&f) {
                    Some(x) => f = x.clone(),
                    None => break,
                }
            }
            if let Some(p) = by_title.get(&f) {
                r.insert(t.clone(), p.clone());
            }
        }
    }
    r
}
fn fetch_films() -> Vec<It> {
    let Ok(text) = get(&search("collection:feature_films AND mediatype:movies", "identifier,title,year,subject,runtime,downloads", 450, "downloads desc"), 30) else { return vec![] };
    let Some(res) = json::parse(&text) else { return vec![] };
    let mut cands: Vec<It> = vec![];
    let mut seen = HashSet::new();
    static Y: OnceLock<Regex> = OnceLock::new();
    for x in docs(&res) {
        let title = clean(&json::str_(Some(&x), "title").unwrap_or_default());
        let subj = json::strings(Some(&x), "subject").join(" ");
        if title.is_empty() || adult().is_match(&title) || adult().is_match(&subj) {
            continue;
        }
        if !seen.insert(crate::cinemeta::simple(&title)) {
            continue;
        }
        let year = re(&Y, r"\d{4}").find(&json::str_(Some(&x), "year").unwrap_or_default()).map(|m| m.as_str().to_string()).unwrap_or_default();
        let id = json::str_(Some(&x), "identifier").unwrap_or_default();
        cands.push(It::new(Item { kind: "movie".into(), url: format!("ia:{}", id), id: Some(id), title, year, duration: runtime(&json::str_(Some(&x), "runtime").unwrap_or_default()), ..Default::default() }));
    }
    // Cinemeta first (the poster, a wide background, the title's logo, cast, director, rating, length, genres), six at a time
    let queue = Mutex::new(cands.clone());
    std::thread::scope(|sc| {
        for _ in 0..6 {
            sc.spawn(|| loop {
                let Some(c) = queue.lock().ok().and_then(|mut q| q.pop()) else { break };
                let snap = c.r().clone();
                let Some(m) = crate::cinemeta::find(&snap) else { continue };
                let desc = json::str_(Some(&m), "description").unwrap_or_default();
                let gen = json::str_(Some(&m), "genres").unwrap_or_default();
                if adult().is_match(&desc) || gen.to_lowercase().contains("adult") || json::str_(Some(&m), "poster").unwrap_or_default().is_empty() {
                    continue;
                }
                crate::cinemeta::enrich(&c);
                let mut w = c.w();
                if !desc.is_empty() {
                    w.plot = desc;
                }
                w.genre = cinemeta_genres(&gen, &snap.year);
                w.ext = "ok".into();
            });
        }
    });
    // Wikipedia for the ones Cinemeta doesn't know: "Title (1940 film)", then "Title (film)", then "Title"
    static FILM: OnceLock<Regex> = OnceLock::new();
    static NOT: OnceLock<Regex> = OnceLock::new();
    static FW: OnceLock<Regex> = OnceLock::new();
    static XXX: OnceLock<Regex> = OnceLock::new();
    static YR: OnceLock<Regex> = OnceLock::new();
    static BY: OnceLock<Regex> = OnceLock::new();
    for pass in 0..3 {
        let left: Vec<It> = cands.iter().filter(|c| c.r().ext != "ok").cloned().collect();
        let ask: Vec<(It, String)> = left
            .iter()
            .filter_map(|c| {
                let r = c.r();
                let t = match pass {
                    0 if !r.year.is_empty() => format!("{} ({} film)", r.title, r.year),
                    0 => return None,
                    1 => format!("{} (film)", r.title),
                    _ => r.title.clone(),
                };
                Some((c.clone(), t))
            })
            .collect();
        let got = wiki(&ask.iter().map(|a| a.1.clone()).collect::<Vec<_>>());
        for (c, t) in ask {
            let Some(p) = got.get(&t) else { continue };
            let desc = json::str_(Some(p), "description").unwrap_or_default();
            let ext = json::str_(Some(p), "extract").unwrap_or_default();
            let first = ext.split('.').next().unwrap_or("");
            if !re(&FILM, r"(?i)\bfilm\b|\bmovie\b|\bserial\b").is_match(&format!("{} {}", desc, first)) {
                continue;
            }
            if re(&NOT, r"(?i)\b(series|franchise|novel|character|disambiguation)\b").is_match(&desc) && !re(&FW, r"(?i)\bfilm\b").is_match(&desc) {
                continue;
            }
            let year = c.r().year.clone();
            if let Ok(y) = year.parse::<i32>() {
                let both = format!("{} {}", desc, ext);
                if ![y - 1, y, y + 1].iter().any(|yy| Regex::new(&format!(r"\b{}\b", yy)).map(|r| r.is_match(&both)).unwrap_or(false)) {
                    continue;
                }
            }
            if adult().is_match(&desc) || re(&XXX, r"(?i)\b(sexploitation|pornograph\w*|nudist|nudie)\b").is_match(&ext) {
                continue;
            }
            let Some(img) = json::obj(Some(p), "thumbnail") else { continue };
            let mut w = c.w();
            w.image = json::str_(Some(img), "source").unwrap_or_default();
            w.plot = ext.trim().to_string();
            if w.year.is_empty() {
                w.year = re(&YR, r"\b(19|20)\d\d\b").find(&desc).map(|m| m.as_str().to_string()).unwrap_or_default();
            }
            if let Some(b) = re(&BY, r"\bby (.+)$").captures(&desc) {
                w.cast = format!("Directed by {}", &b[1]);
            }
            w.genre = genres(&format!("{}. {}", desc, ext));
            w.ext = "ok".into();
        }
    }
    cands.into_iter().filter(|c| c.r().ext == "ok").collect()
}

// ---------- series: public-domain TV and cartoons ----------
/// name, its Wikipedia page, what to look for on the Internet Archive, the genre, its number on TVmaze
const SERIES: [[&str; 5]; 14] = [
    ["The Beverly Hillbillies", "The Beverly Hillbillies", "Beverly Hillbillies", "Comedy", "2139"],
    ["The Dick Van Dyke Show", "The Dick Van Dyke Show", "Dick Van Dyke Show", "Comedy", "3327"],
    ["Bonanza", "Bonanza", "Bonanza", "Western", "4378"],
    ["The Lone Ranger", "The Lone Ranger (TV series)", "Lone Ranger", "Western", "2146"],
    ["One Step Beyond", "Alcoa Presents: One Step Beyond", "One Step Beyond", "Mystery", "18552"],
    ["Petticoat Junction", "Petticoat Junction", "Petticoat Junction", "Comedy", "2134"],
    ["The Adventures of Sherlock Holmes", "Sherlock Holmes (1954 TV series)", "Sherlock Holmes 1954", "Mystery", "22618"],
    ["Flash Gordon", "Flash Gordon (1954 TV series)", "Space Adventures of Flash Gordon", "Sci-Fi", "34934"],
    ["The Andy Griffith Show", "The Andy Griffith Show", "Andy Griffith Show", "Comedy", "3853"],
    ["The Lucy Show", "The Lucy Show", "Lucy Show", "Comedy", "14377"],
    ["Make Room for Daddy", "The Danny Thomas Show", "Make Room for Daddy", "Comedy", "12740"],
    ["Superman", "Superman (1940s cartoons)", "Superman Fleischer", "Animation", "0"],
    ["Popeye the Sailor", "Popeye the Sailor (film series)", "Popeye", "Animation", "6496"],
    ["Betty Boop", "Betty Boop", "Betty Boop", "Animation", "34953"],
];
pub fn html(s: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let s = re(&R, "<[^>]+>").replace_all(s, "");
    s.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").trim().to_string()
}
fn fetch_shows() -> Vec<It> {
    let pages = wiki(&SERIES.iter().map(|s| s[1].to_string()).collect::<Vec<_>>());
    let mut r = vec![];
    static Y4: OnceLock<Regex> = OnceLock::new();
    static YR: OnceLock<Regex> = OnceLock::new();
    for s in SERIES {
        let mut it = Item { kind: "series".into(), id: Some(format!("ia-series:{}", s[2])), title: s[0].into(), genre: s[3].into(), group: if s[3] == "Animation" { "Cartoons" } else { "Classic TV" }.into(), ..Default::default() };
        if s[4] != "0" {
            std::thread::sleep(Duration::from_millis(300));
            match get(&format!("https://api.tvmaze.com/shows/{}", s[4]), 30).map(|t| json::parse(&t)) {
                Ok(Some(m)) => {
                    let m = m.as_object();
                    if let Some(img) = json::obj(m, "image") {
                        it.image = json::str_(Some(img), "original").or_else(|| json::str_(Some(img), "medium")).unwrap_or_default();
                    }
                    it.plot = html(&json::str_(m, "summary").unwrap_or_default());
                    if let Some(y) = re(&Y4, r"^\d{4}").find(&json::str_(m, "premiered").unwrap_or_default()) {
                        it.year = y.as_str().into();
                    }
                    it.epg_id = format!("tvmaze:{}", s[4]);
                    if !it.image.is_empty() {
                        let x = It::new(it);
                        crate::cinemeta::enrich(&x);
                        r.push(x);
                        continue;
                    }
                }
                Err(e) => log(&format!("tvmaze: {}", e)),
                _ => {}
            }
        }
        match pages.get(s[1]) {
            Some(p) => {
                it.plot = json::str_(Some(p), "extract").unwrap_or_default().trim().to_string();
                if let Some(img) = json::obj(Some(p), "thumbnail") {
                    it.image = json::str_(Some(img), "source").unwrap_or_default();
                }
                if let Some(y) = re(&YR, r"\b(19|20)\d\d\b").find(&json::str_(Some(p), "description").unwrap_or_default()) {
                    it.year = y.as_str().into();
                }
            }
            None => log(&format!("no Wikipedia page for {} ({} found)", s[1], pages.len())),
        }
        // a picture from the archive when Wikipedia has no free one
        if it.image.is_empty() {
            if let Ok(Some(res)) = get(&search(&format!("title:({}) AND mediatype:movies", s[2]), "identifier", 1, "downloads desc"), 30).map(|t| json::parse(&t)) {
                if let Some(d) = docs(&res).first() {
                    it.image = format!("https://archive.org/services/img/{}", json::str_(Some(d), "identifier").unwrap_or_default());
                    it.ext = "lowres".into();
                }
            }
        }
        r.push(It::new(it));
    }
    r
}
fn key_alnum(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}
fn episode_name(t: &str, series: &str, q: &str) -> String {
    let mut names = vec![series.to_string(), series.strip_prefix("The ").unwrap_or(series).to_string(), q.to_string()];
    names.sort_by_key(|x| std::cmp::Reverse(x.len()));
    let mut r = t.to_string();
    for n in names {
        if let Ok(rx) = Regex::new(&format!(r"(?i)^\W*{}\W*", regex::escape(&n))) {
            r = rx.replace(&r, "").to_string();
        }
    }
    static Y: OnceLock<Regex> = OnceLock::new();
    r = re(&Y, r"^(\(?\s*(19|20)\d\d\s*\)?\s*[-:]?\s*)").replace(&r, "").to_string();
    r.trim_matches(|c| " -:\"'–|".contains(c)).to_string()
}
/// the video files in an archive item, the best copy of each
fn videos(id: &str) -> Vec<String> {
    let Ok(Some(d)) = get(&format!("https://archive.org/metadata/{}", id), 30).map(|t| json::parse(&t)) else { return vec![] };
    static V: OnceLock<Regex> = OnceLock::new();
    static N: OnceLock<Regex> = OnceLock::new();
    let files = json::arr(d.as_object(), "files");
    let vids: Vec<&Obj> = files
        .into_iter()
        .filter(|f| {
            let n = json::str_(Some(f), "name").unwrap_or_default();
            re(&V, r"(?i)\.(mp4|m4v|mkv|avi|ogv|mpg|mpeg)$").is_match(&n) && !n.contains('/')
        })
        .collect();
    // one per episode: the same name in several formats -> the mp4 (the "h.264" one when there are two), else the biggest
    let mut groups: Vec<(String, Vec<&Obj>)> = vec![];
    for f in vids {
        let n = json::str_(Some(f), "name").unwrap_or_default();
        let stem = std::path::Path::new(&n).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let k = re(&N, r"(?i)(\.ia|_512kb|\.h264)$").replace(&stem, "").to_string();
        match groups.iter_mut().find(|g| g.0 == k) {
            Some(g) => g.1.push(f),
            None => groups.push((k, vec![f])),
        }
    }
    let mut out: Vec<String> = groups
        .into_iter()
        .filter_map(|(_, mut l)| {
            l.sort_by(|a, b| {
                let k = |f: &Obj| {
                    let n = json::str_(Some(f), "name").unwrap_or_default().to_lowercase();
                    let fm = json::str_(Some(f), "format").unwrap_or_default().to_lowercase();
                    ((!n.ends_with(".mp4")) as i32, (!fm.contains("h.264")) as i32)
                };
                k(a).cmp(&k(b)).then(json::num(Some(b), "size").partial_cmp(&json::num(Some(a), "size")).unwrap_or(std::cmp::Ordering::Equal))
            });
            json::str_(Some(l[0]), "name")
        })
        .collect();
    out.sort();
    out.truncate(80);
    out
}
/// a series' episodes: single episodes as they are, and bundles (a whole season in one item) opened up
pub fn episodes(se: &It) {
    let (title, id, epg) = {
        let r = se.r();
        (r.title.clone(), r.id.clone().unwrap_or_default(), r.epg_id.clone())
    };
    se.w().episodes = Some(vec![]);
    let q = id.trim_start_matches("ia-series:").to_string();
    let Ok(Some(res)) = get(&search(&format!("title:({}) AND mediatype:movies", q), "identifier,title", 90, "downloads desc"), 30).map(|t| json::parse(&t)) else { return };
    static JUNK: OnceLock<Regex> = OnceLock::new();
    static BUNDLE: OnceLock<Regex> = OnceLock::new();
    static US: OnceLock<Regex> = OnceLock::new();
    let junk = re(&JUNK, r"(?i)\b(promo|trailer|dvd|vcd|3d|subtitled|commercial|intro|opening|theme song|bloopers?|outtakes?|radio|extras?|bonus|featurette|interview|reunion)\b");
    let bundle_re = re(&BUNDLE, r"(?i)\b(episodes|complete|collection|tv show|tv-show|series|season \d+$|pd)\b");
    let mut eps: Vec<Item> = vec![];
    let mut seen = HashSet::new();
    let mut bundles = 0;
    let name_key = key_alnum(&title.to_lowercase().replace("the ", ""));
    for d in docs(&res) {
        let did = json::str_(Some(&d), "identifier").unwrap_or_default();
        let t = clean(&json::str_(Some(&d), "title").unwrap_or_default());
        if junk.is_match(&t) {
            continue;
        }
        let rest = episode_name(&t, &title, &q);
        let bundle = bundle_re.is_match(&t) || key_alnum(&rest.to_lowercase().replace("the ", "")) == name_key || rest.is_empty();
        let img = format!("https://archive.org/services/img/{}", did);
        if bundle {
            if bundles >= 3 {
                continue;
            }
            bundles += 1;
            for f in videos(&did) {
                let stem = std::path::Path::new(&f).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                let n = episode_name(&clean(&re(&US, r"[_\.]+").replace_all(&stem, " ")), &title, &q);
                let k = key_alnum(&n);
                if k.is_empty() || !seen.insert(k) {
                    continue;
                }
                let u = format!("ia:{}/{}", did, f);
                eps.push(Item { kind: "episode".into(), id: Some(u.clone()), url: u, title: n, group: title.clone(), image: img.clone(), ..Default::default() });
            }
        } else {
            let k = key_alnum(&rest);
            if k.is_empty() || !seen.insert(k) {
                continue;
            }
            let u = format!("ia:{}", did);
            eps.push(Item { kind: "episode".into(), id: Some(u.clone()), url: u, title: rest, group: title.clone(), image: img, ..Default::default() });
        }
    }
    // numbered where the names say so ("Ep01", "#31", "S3 E23", "Season 2, Episode 17"), in that order
    static SX: OnceLock<Regex> = OnceLock::new();
    static SXR: OnceLock<Regex> = OnceLock::new();
    static SE: OnceLock<Regex> = OnceLock::new();
    static EP: OnceLock<Regex> = OnceLock::new();
    static SER: OnceLock<Regex> = OnceLock::new();
    let trim = |s: &str| s.trim_matches(|c| " -:\"'".contains(c)).to_string();
    for e in eps.iter_mut() {
        // "1x27" first: season 1, episode 27
        if let Some(sx) = re(&SX, r"\b(\d{1,2})x(\d{1,3})\b").captures(&e.title) {
            e.season = sx[1].parse().unwrap_or(1);
            e.episode = sx[2].parse().unwrap_or(0);
            e.title = trim(&re(&SXR, r"(?i)\s*[-–:,]?\s*(Ep(isode)?\.?\s*)?\d{1,2}x\d{1,3}\s*[-–:,]?\s*").replace_all(&e.title, " "));
            if e.title.is_empty() {
                e.title = format!("Episode {}", e.episode);
            }
            continue;
        }
        let se_m = re(&SE, r"(?i)S(?:eason)?\s*(\d+)\s*[,:]?\s*E(?:p(?:isode)?)?\.?\s*(\d+)").captures(&e.title);
        let ep_m = re(&EP, r"(?i)(?:\bEp(?:isode)?\.?\s*|#)(\d+)").captures(&e.title);
        e.season = se_m.as_ref().map(|m| m[1].parse().unwrap_or(1)).unwrap_or(1);
        e.episode = se_m.as_ref().map(|m| m[2].parse().unwrap_or(0)).or(ep_m.as_ref().map(|m| m[1].parse().unwrap_or(0))).unwrap_or(0);
        e.title = trim(&re(&SER, r"(?i)^\s*(S(?:eason)?\s*\d+\s*[,:]?\s*E(?:p(?:isode)?)?\.?\s*\d+|(?:Ep(?:isode)?\.?\s*|#)\d+)\s*[:\-–,]?\s*").replace(&e.title, ""));
        if e.title.is_empty() {
            e.title = format!("Episode {}", e.episode);
        }
    }
    // TVmaze knows every episode: by its name (or its number) it gets its proper name, number, summary and still
    if let Some(tm) = epg.strip_prefix("tvmaze:") {
        match get(&format!("https://api.tvmaze.com/shows/{}/episodes", tm), 30).map(|t| json::parse(&t)) {
            Ok(Some(Value::Array(list))) => {
                let list: Vec<Obj> = list.into_iter().filter_map(|x| x.as_object().cloned()).collect();
                let key = |x: &str| key_alnum(&x.to_lowercase().replace('&', "and"));
                let mut by_name: HashMap<String, &Obj> = HashMap::new();
                let mut by_num: HashMap<String, &Obj> = HashMap::new();
                for x in &list {
                    let k = key(&json::str_(Some(x), "name").unwrap_or_default());
                    if k.len() >= 4 {
                        by_name.entry(k).or_insert(x);
                    }
                    by_num.entry(format!("{}x{}", json::num(Some(x), "season") as i32, json::num(Some(x), "number") as i32)).or_insert(x);
                }
                static K: OnceLock<Regex> = OnceLock::new();
                static AD: OnceLock<Regex> = OnceLock::new();
                for e in eps.iter_mut() {
                    let k = key(&re(&K, r"\s*\(\d\)$|\bS\d+\s*E\d+\b").replace_all(&e.title, ""));
                    let mut hit: Option<&Obj> = None;
                    if k.len() >= 4 {
                        hit = by_name.get(&k).copied().or_else(|| by_name.iter().find(|(kk, _)| k.contains(kk.as_str()) || kk.contains(&k)).map(|(_, v)| *v));
                    }
                    if hit.is_none() && e.episode > 0 {
                        hit = by_num.get(&format!("{}x{}", e.season, e.episode)).copied();
                    }
                    let Some(h) = hit else { continue };
                    let h = Some(h);
                    if let Some(n) = json::str_(h, "name") {
                        e.title = n;
                    }
                    e.season = json::num(h, "season") as i32;
                    e.episode = json::num(h, "number") as i32;
                    if let Some(sm) = json::str_(h, "summary") {
                        e.plot = html(&sm);
                    }
                    if let Some(im) = json::obj(h, "image") {
                        e.image = json::str_(Some(im), "original").or_else(|| json::str_(Some(im), "medium")).unwrap_or_default();
                    }
                    let rt = json::num(h, "runtime");
                    if rt > 0.0 {
                        e.duration = format!("{}m", rt as i32);
                    }
                    if let Some(y) = re(&AD, r"^\d{4}").find(&json::str_(h, "airdate").unwrap_or_default()) {
                        e.year = y.as_str().into();
                    }
                }
            }
            Err(x) => log(&format!("tvmaze episodes: {}", x)),
            _ => {}
        }
    }
    // the same episode twice (a copy with ".ia" on its name, the same number twice), and names that are only a number: once / out
    static IA: OnceLock<Regex> = OnceLock::new();
    for e in eps.iter_mut() {
        e.title = re(&IA, r"(?i)(\s+|_)ia$").replace(&e.title, "").trim().to_string();
    }
    eps.retain(|e| !e.title.chars().all(|c| c.is_ascii_digit()) || e.title.is_empty());
    let mut keep: Vec<Item> = vec![];
    let mut seen_num = HashSet::new();
    let mut seen_name = HashSet::new();
    for mut e in eps {
        let nk = key_alnum(&e.title);
        if !nk.is_empty() && !seen_name.insert(nk) {
            continue;
        }
        if e.episode > 0 && !seen_num.insert(format!("{}x{}", e.season, e.episode)) {
            e.episode = 0;
        }
        keep.push(e);
    }
    keep.sort_by(|a, b| (a.season, (a.episode == 0) as i32, a.episode, a.title.clone()).cmp(&(b.season, (b.episode == 0) as i32, b.episode, b.title.clone())));
    // the ones without a number get the first free numbers of their season
    let seasons: Vec<i32> = {
        let mut v: Vec<i32> = keep.iter().map(|e| e.season).collect();
        v.dedup();
        v
    };
    for s in seasons {
        let mut used: HashSet<i32> = keep.iter().filter(|e| e.season == s && e.episode > 0).map(|e| e.episode).collect();
        let mut n = 0;
        for e in keep.iter_mut().filter(|e| e.season == s && e.episode == 0) {
            loop {
                n += 1;
                if !used.contains(&n) {
                    break;
                }
            }
            e.episode = n;
            used.insert(n);
        }
    }
    keep.sort_by_key(|e| (e.season, e.episode));
    se.w().episodes = Some(keep.into_iter().map(It::new).collect());
}
/// "ia:identifier" or "ia:identifier/file" -> a link mpv can play
pub fn resolve(url: &str) -> Result<String, String> {
    let Some(rest) = url.strip_prefix("ia:") else { return Ok(url.to_string()) };
    let (id, file) = match rest.find('/') {
        None => (rest.to_string(), videos(rest).into_iter().next()),
        Some(i) => (rest[..i].to_string(), Some(rest[i + 1..].to_string())),
    };
    let file = file.ok_or("this one has no video to play")?;
    Ok(format!("https://archive.org/download/{}/{}", id, file.split('/').map(|p| urlencoding::encode(p).to_string()).collect::<Vec<_>>().join("/")))
}

// ---------- the TV guide ----------
#[derive(Clone, Debug)]
pub struct Prog {
    pub start: DateTime<Local>,
    pub stop: DateTime<Local>,
    pub title: String,
    pub desc: String,
    pub raw_start: String,
}
pub type Guide = HashMap<String, std::sync::Arc<Vec<Prog>>>;
struct Guides {
    map: HashMap<String, (std::sync::Arc<Guide>, std::time::Instant)>,
    /// the guide's channels by id, with their names (for matching a channel by hand)
    channels: HashMap<String, HashMap<String, String>>,
}
static GUIDES: OnceLock<Mutex<Guides>> = OnceLock::new();
fn guides() -> std::sync::MutexGuard<'static, Guides> {
    GUIDES.get_or_init(|| Mutex::new(Guides { map: HashMap::new(), channels: HashMap::new() })).lock().unwrap_or_else(|e| e.into_inner())
}
pub fn name_key(n: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let n = re(&R, r"\.(nl|be)$|\b(hd|fhd|sd|uhd|4k|h265)\b|\(.*?\)|\[.*?\]").replace_all(&n.to_lowercase(), "").to_string();
    key_alnum(&n)
}
fn stable_hash(s: &str) -> u32 {
    // a short, steady name for a custom guide link (FNV-1a)
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h & 0xffffff
}
fn base_key(a: Option<&Acc>) -> String {
    match a {
        None => "free-nl".into(),
        Some(a) => format!("acc-{}", a.id()),
    }
}
/// channel key (its guide id and its name, simplified) -> what's on, from a few hours ago to tomorrow
pub fn guide_key(a: Option<&Acc>) -> String {
    let prof = tv::profile_id(a);
    let m = tv::mine();
    let custom = m.epg_urls.get(&prof).cloned().unwrap_or_default();
    format!("{}{}|{}", base_key(a), if custom.is_empty() { String::new() } else { format!("-{:x}", stable_hash(&custom)) }, m.shift_of(&prof))
}
/// a profile's guide fetched again on the next look
pub fn forget_guide(a: Option<&Acc>) {
    let b = base_key(a);
    guides().map.retain(|k, _| !k.starts_with(&b));
    if let Ok(rd) = std::fs::read_dir(cache_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with(&format!("epg-{}", b)) && n.ends_with(".xml") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
pub fn guide_channels(key: &str) -> HashMap<String, String> {
    guides().channels.get(key).cloned().unwrap_or_default()
}
/// a guide that's already here (never fetches)
pub fn guide_cached(a: Option<&Acc>) -> Option<std::sync::Arc<Guide>> {
    guides().map.get(&guide_key(a)).map(|x| x.0.clone())
}
pub fn guide(a: Option<&Acc>) -> Result<std::sync::Arc<Guide>, String> {
    let prof = tv::profile_id(a);
    let (custom, shift, hours) = {
        let m = tv::mine();
        (m.epg_urls.get(&prof).cloned().unwrap_or_default(), m.shift_of(&prof), m.hours_of(&prof))
    };
    let key = guide_key(a);
    if let Some((g, when)) = guides().map.get(&key) {
        if when.elapsed().as_secs_f64() / 3600.0 < (hours.min(3)) as f64 {
            return Ok(g.clone());
        }
    }
    let file = cache_dir().join(format!("epg-{}.xml", key.split('|').next().unwrap_or("")));
    let stale = std::fs::metadata(&file).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs_f64() / 3600.0 > hours as f64).unwrap_or(true)).unwrap_or(true);
    if stale {
        let url = if !custom.is_empty() {
            custom
        } else {
            match a {
                None => "https://www.open-epg.com/files/netherlands1.xml".to_string(),
                Some(acc) => {
                    let r = acc.r();
                    if r.kind != "xtream" {
                        return Ok(std::sync::Arc::new(Guide::new()));
                    }
                    format!("{}/xmltv.php?username={}&password={}", r.base(), urlencoding::encode(&r.user), urlencoding::encode(&r.pass))
                }
            }
        };
        let mut bytes = get_bytes(&url)?;
        if bytes.len() > 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
            let mut out = vec![];
            std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&bytes[..]), &mut out).map_err(|e| e.to_string())?;
            bytes = out;
        }
        std::fs::write(&file, &bytes).map_err(|e| e.to_string())?;
    }
    let (mut r, names) = read_xmltv(&file)?;
    // a time shift: every programme moved by the same hours
    if shift != 0 {
        let d = chrono::Duration::hours(shift as i64);
        let mut done: HashMap<usize, std::sync::Arc<Vec<Prog>>> = HashMap::new();
        for v in r.values_mut() {
            let p = std::sync::Arc::as_ptr(v) as usize;
            let new = done
                .entry(p)
                .or_insert_with(|| {
                    std::sync::Arc::new(v.iter().map(|x| Prog { start: x.start + d, stop: x.stop + d, ..x.clone() }).collect())
                })
                .clone();
            *v = new;
        }
    }
    let g = std::sync::Arc::new(r);
    let mut gs = guides();
    gs.map.insert(key.clone(), (g.clone(), std::time::Instant::now()));
    gs.channels.insert(key, names);
    Ok(g)
}
fn xml_time(s: &str) -> Option<DateTime<Local>> {
    if s.len() < 14 {
        return None;
    }
    let t = NaiveDateTime::parse_from_str(&s[..14], "%Y%m%d%H%M%S").ok()?;
    static R: OnceLock<Regex> = OnceLock::new();
    if let Some(m) = re(&R, r"([+-])(\d\d)(\d\d)").captures(&s[14..]) {
        let off = chrono::Duration::hours(m[2].parse().unwrap_or(0)) + chrono::Duration::minutes(m[3].parse().unwrap_or(0));
        let utc = if &m[1] == "+" { t - off } else { t + off };
        return Some(chrono::Utc.from_utc_datetime(&utc).with_timezone(&Local));
    }
    Local.from_local_datetime(&t).single()
}
fn read_xmltv(file: &std::path::Path) -> Result<(Guide, HashMap<String, String>), String> {
    use quick_xml::events::Event;
    let mut rd = quick_xml::Reader::from_file(file).map_err(|e| e.to_string())?;
    rd.config_mut().trim_text(true);
    let mut buf = vec![];
    let (from, to) = (Local::now() - chrono::Duration::hours(4), Local::now() + chrono::Duration::hours(26));
    let mut by_id: HashMap<String, Vec<Prog>> = HashMap::new();
    let mut names: HashMap<String, String> = HashMap::new();
    // where it is: in a channel (its id), in a programme (its channel and what it has so far), in which text
    let mut chan: Option<String> = None;
    let mut prog: Option<(String, Prog)> = None;
    let mut field: Option<&'static str> = None;
    let attr = |e: &quick_xml::events::BytesStart, k: &[u8]| -> Option<String> { e.attributes().flatten().find(|a| a.key.as_ref() == k).and_then(|a| a.unescape_value().ok().map(|v| v.to_string())) };
    loop {
        match rd.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"channel" => chan = attr(&e, b"id"),
                b"display-name" if chan.is_some() => field = Some("name"),
                b"programme" => {
                    let ch = attr(&e, b"channel");
                    let raw = attr(&e, b"start").unwrap_or_default();
                    let st = xml_time(&raw);
                    let sp = xml_time(&attr(&e, b"stop").unwrap_or_default());
                    match (ch, st, sp) {
                        (Some(ch), Some(st), Some(sp)) if sp >= from && st <= to => {
                            prog = Some((ch, Prog { start: st, stop: sp, title: String::new(), desc: String::new(), raw_start: if raw.len() >= 12 { raw[..12].to_string() } else { String::new() } }));
                        }
                        _ => {
                            let end = e.to_end().into_owned();
                            let _ = rd.read_to_end_into(end.name(), &mut vec![]);
                        }
                    }
                }
                b"title" if prog.is_some() => field = Some("title"),
                b"desc" if prog.is_some() => field = Some("desc"),
                _ => {}
            },
            Ok(Event::Text(t)) => {
                let Some(f) = field else { continue };
                let raw = t.decode().map(|x| x.to_string()).unwrap_or_default();
                let v = quick_xml::escape::unescape(&raw).map(|x| x.to_string()).unwrap_or(raw);
                match f {
                    "name" => {
                        if let Some(c) = &chan {
                            names.entry(c.clone()).or_insert(v);
                        }
                    }
                    "title" => {
                        if let Some((_, p)) = &mut prog {
                            if p.title.is_empty() {
                                p.title = v;
                            }
                        }
                    }
                    _ => {
                        if let Some((_, p)) = &mut prog {
                            if p.desc.is_empty() {
                                p.desc = v;
                            }
                        }
                    }
                }
            }
            Ok(Event::End(e)) => match e.name().as_ref() {
                b"channel" => chan = None,
                b"programme" => {
                    if let Some((ch, p)) = prog.take() {
                        by_id.entry(ch).or_default().push(p);
                    }
                }
                b"display-name" | b"title" | b"desc" => field = None,
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
        buf.clear();
    }
    let lower_names: HashMap<String, String> = names.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect();
    let channel_names: HashMap<String, String> = by_id.keys().map(|k| (k.to_lowercase(), lower_names.get(&k.to_lowercase()).cloned().unwrap_or_else(|| k.clone()))).collect();
    let mut r: Guide = HashMap::new();
    for (k, mut l) in by_id {
        l.sort_by_key(|p| p.start);
        let l = std::sync::Arc::new(l);
        let low = k.to_lowercase();
        if let Some(n) = lower_names.get(&low) {
            let nk = name_key(n);
            if !nk.is_empty() {
                r.entry(format!("n:{}", nk)).or_insert_with(|| l.clone());
            }
        }
        let k2 = name_key(&k);
        if !k2.is_empty() {
            r.entry(format!("n:{}", k2)).or_insert_with(|| l.clone());
        }
        r.insert(low, l);
    }
    Ok((r, channel_names))
}
/// a channel's programmes: by its guide id, else by its name
pub fn for_channel(g: &Guide, ch: &Item) -> Option<std::sync::Arc<Vec<Prog>>> {
    // matched by hand
    if let Some(mapped) = tv::mine().epg_map.get(&ch.key()).cloned() {
        return if mapped.is_empty() { None } else { g.get(&mapped).cloned() };
    }
    static AT: OnceLock<Regex> = OnceLock::new();
    if !ch.epg_id.is_empty() {
        let id = ch.epg_id.to_lowercase();
        if let Some(l) = g.get(&id) {
            return Some(l.clone());
        }
        let bare = re(&AT, "@.*$").replace(&id, "").to_string();
        if let Some(l) = g.get(&bare) {
            return Some(l.clone());
        }
        if let Some(l) = g.get(&format!("n:{}", name_key(&re(&AT, "@.*$").replace(&ch.epg_id, "")))) {
            return Some(l.clone());
        }
    }
    g.get(&format!("n:{}", name_key(&ch.title))).cloned()
}
/// what's on now, and next
pub fn now_and_next(l: &[Prog]) -> (Option<&Prog>, Option<&Prog>) {
    let now = Local::now();
    let i = l.iter().position(|p| p.start <= now && p.stop > now);
    match i {
        Some(i) => (l.get(i), l.get(i + 1)),
        None => (None, l.iter().find(|p| p.start > now)),
    }
}
