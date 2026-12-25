// TV & Movies: what goes in the rows (TvApp.TvShowPage's row makers, TvBrowse, TvGenres, TvDiscover, TvExtras'
// collections and New this week, TvLive's category pages). The free profile: the free films and series (tv_free) and
// the free channels; an IPTV profile: the provider's films, series and channels, laid out like a streaming service.
// All of it runs off the window's thread; the page shows the rows when they're made.
use crate::cinemeta;
use crate::json;
use crate::tv::{self, Acc, It, Item};
use crate::tv_free;
use chrono::Datelike;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

#[derive(Clone)]
pub struct Row {
    pub title: String,
    pub items: Vec<It>,
    pub wide: bool,
    pub top10: bool,
}
pub fn row(title: impl Into<String>, items: Vec<It>, wide: bool) -> Row {
    Row { title: title.into(), items, wide, top10: false }
}
fn mk(kind: &str, title: &str, group: &str, plot: &str, url: &str) -> It {
    It::new(Item { kind: kind.into(), title: title.into(), group: group.into(), plot: plot.into(), url: url.into(), ..Default::default() })
}
pub fn category_row(mode: &str, names: impl IntoIterator<Item = String>, title: &str) -> Row {
    let mut seen = HashSet::new();
    let items = names.into_iter().filter(|n| !n.is_empty() && seen.insert(n.clone())).map(|n| mk("category", &n, mode, "", "")).collect();
    row(title, items, true)
}

// ---------- helpers ----------
fn today_seed(extra: u64) -> u64 {
    let t = chrono::Local::now();
    t.ordinal() as u64 * 31 + t.year() as u64 * 7 + extra
}
/// a shuffle that stays the same all day (System.Random's numbers aren't copied: only that it changes daily)
pub fn day_shuffle(l: &[It], seed: u64) -> Vec<It> {
    let mut s = today_seed(seed).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let mut v: Vec<(u64, It)> = l
        .iter()
        .map(|x| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s, x.clone())
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
/// a film to show big, a different one each day (the ones with a wide background first)
pub fn pick_featured(pool: &[It]) -> Option<It> {
    let mut l: Vec<It> = pool.iter().filter(|x| !x.r().backdrop.is_empty() && !x.r().image.is_empty()).take(30).cloned().collect();
    if l.is_empty() {
        l = pool.iter().filter(|x| !x.r().image.is_empty()).take(30).cloned().collect();
    }
    if l.is_empty() {
        return None;
    }
    let i = (today_seed(0) as usize * 2654435761usize) % l.len();
    Some(l[i].clone())
}
pub fn decade(x: &Item) -> Option<String> {
    static Y: OnceLock<Regex> = OnceLock::new();
    static T: OnceLock<Regex> = OnceLock::new();
    let y = Y.get_or_init(|| Regex::new(r"(19|20)\d\d").unwrap());
    let t = T.get_or_init(|| Regex::new(r"\b(19[2-9]\d|20[0-4]\d)\b").unwrap());
    let m = y.find(&x.year).or_else(|| t.find(&x.title))?;
    let n: i32 = m.as_str().parse().ok()?;
    Some(format!("{}s", n / 10 * 10))
}
pub fn decade_groups(all: &[It]) -> Vec<(String, Vec<It>)> {
    let mut by: HashMap<String, Vec<It>> = HashMap::new();
    for x in all {
        if let Some(d) = decade(&x.r()) {
            by.entry(d).or_default().push(x.clone());
        }
    }
    let mut v: Vec<(String, Vec<It>)> = by.into_iter().filter(|g| g.1.len() >= 3).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v
}
fn accounts() -> Vec<Acc> {
    tv::store().accounts.clone()
}
fn is_fav(x: &It) -> bool {
    let k = x.key();
    tv::store().is_fav(&k)
}

// ---------- the free channels, loaded once ----------
static FREE: OnceLock<Mutex<Vec<(String, Vec<It>)>>> = OnceLock::new();
pub fn free_sources() -> Vec<(String, Vec<It>)> {
    let m = FREE.get_or_init(|| Mutex::new(vec![]));
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_empty() {
        for (name, url) in tv::FREE_LISTS {
            let Ok(items) = tv::free_channels(url, name) else { continue };
            if name == "Nederland" {
                let mut groups: Vec<(&'static str, Vec<It>)> = vec![];
                for x in items {
                    let Some(k) = tv::dutch_group(&x.r()) else { continue };
                    match groups.iter_mut().find(|g| g.0 == k) {
                        Some(g) => g.1.push(x.clone()),
                        None => groups.push((k, vec![x.clone()])),
                    }
                }
                groups.sort_by_key(|g| tv::dutch_order(g.0));
                for (k, mut l) in groups {
                    l.sort_by(|a, b| {
                        let (a, b) = (a.r(), b.r());
                        let npo = |t: &str| if t.starts_with("NPO") { 0 } else { 1 };
                        npo(&a.title)
                            .cmp(&npo(&b.title))
                            .then(a.title.replace(" HD", "").cmp(&b.title.replace(" HD", "")))
                            .then((!a.title.contains(" HD")).cmp(&!b.title.contains(" HD")))
                    });
                    g.push((k.to_string(), l));
                }
            } else {
                g.push((name.to_string(), items));
            }
        }
    }
    g.clone()
}
pub fn live_name(k: &str) -> String {
    match k {
        "België" => "Belgium",
        "Nieuws (wereld)" => "News",
        "Muziek" => "Music (world)",
        other => other,
    }
    .to_string()
}
static WORLD: OnceLock<Mutex<Option<Vec<(String, Vec<It>)>>>> = OnceLock::new();
pub fn world() -> Result<Vec<(String, Vec<It>)>, String> {
    let m = WORLD.get_or_init(|| Mutex::new(None));
    if let Some(w) = m.lock().unwrap().clone() {
        return Ok(w);
    }
    let w = tv::world_channels()?;
    *m.lock().unwrap() = Some(w.clone());
    Ok(w)
}

// ---------- genres (TvGenres) ----------
pub const GENRE_DEFS: [[&str; 3]; 18] = [
    ["action", "Action films", "Action series"],
    ["comedy", "Comedies", "Comedy series"],
    ["thriller", "Thrillers", "Thriller series"],
    ["scifi", "Sci-fi & fantasy", "Sci-fi & fantasy series"],
    ["horror", "Horror films", "Horror series"],
    ["drama", "Dramas", "Drama series"],
    ["crime", "Crime films", "Crime series"],
    ["romance", "Romantic films", "Romantic series"],
    ["animation", "Animated films", "Animated series"],
    ["family", "Family films", "Kids & family"],
    ["adventure", "Adventures", "Adventure series"],
    ["documentary", "Documentaries", "Docuseries"],
    ["mystery", "Mysteries", "Mystery series"],
    ["reality", "Reality films", "Reality TV"],
    ["war", "War films", "War series"],
    ["history", "History films", "History series"],
    ["western", "Westerns", "Western series"],
    ["music", "Music films", "Music series"],
];
fn canon(g: &str) -> Vec<&'static str> {
    static WAR: OnceLock<Regex> = OnceLock::new();
    let g = g.trim().to_lowercase();
    let mut r = vec![];
    if g.is_empty() {
        return r;
    }
    let has = |s: &str| g.contains(s);
    if has("action") {
        r.push("action");
    }
    if has("adventure") || has("avontuur") {
        r.push("adventure");
    }
    if has("comed") || has("komedie") || has("sitcom") {
        r.push("comedy");
    }
    if has("thrill") {
        r.push("thriller");
    }
    if has("sci") || has("fantas") {
        r.push("scifi");
    }
    if has("horror") {
        r.push("horror");
    }
    if has("drama") {
        r.push("drama");
    }
    if has("crime") || has("misdaad") {
        r.push("crime");
    }
    if has("romanc") || has("romant") {
        r.push("romance");
    }
    if has("anim") || has("cartoon") || has("tekenfilm") {
        r.push("animation");
    }
    if has("family") || has("famil") || has("kids") || has("kinder") || has("children") || has("disney") {
        r.push("family");
    }
    if has("docu") {
        r.push("documentary");
    }
    if has("myster") {
        r.push("mystery");
    }
    if has("reality") {
        r.push("reality");
    }
    if WAR.get_or_init(|| Regex::new(r"\bwar\b").unwrap()).is_match(&g) || has("oorlog") {
        r.push("war");
    }
    if has("histor") || has("biograph") {
        r.push("history");
    }
    if has("western") {
        r.push("western");
    }
    if has("music") || has("muziek") {
        r.push("music");
    }
    r
}
/// a title's genres (worked out once, and again only when Cinemeta has learned something new)
pub fn genres_of(x: &It) -> Vec<String> {
    let n = cinemeta::count() as i32;
    {
        let i = x.r();
        if let Some(l) = &i.genre_list {
            if !l.is_empty() || i.genre_seen == n {
                return l.clone();
            }
        }
    }
    let mut from = x.r().genre.clone();
    if from.is_empty() && matches!(x.r().kind.as_str(), "movie" | "series") {
        // let go of the read lock before x.w(): inside an `if let` it's held to the end, and hangs
        let known = cinemeta::cached(&x.r());
        if let Some(m) = known {
            if let Some(g) = json::str_(Some(&m), "genres").filter(|g| !g.is_empty()) {
                x.w().genre = g.clone();
                from = g;
            }
        }
    }
    let mut l: Vec<String> = vec![];
    for part in from.split([',', '/', ';', '|', '&']) {
        for c in canon(part) {
            if !l.iter().any(|y| y == c) {
                l.push(c.to_string());
            }
        }
    }
    if l.is_empty() && x.r().account.is_some() {
        let g = x.r().group.clone();
        for c in canon(&g) {
            if !l.iter().any(|y| y == c) {
                l.push(c.to_string());
            }
        }
    }
    let mut w = x.w();
    w.genre_seen = n;
    w.genre_list = Some(l.clone());
    l
}
/// the same film or series, however the provider names it
pub fn same_title(x: &Item) -> String {
    let (t, _) = cinemeta::clean_title(&x.title);
    t.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}
pub fn genre_rows_for(list: &[It], series: bool) -> Vec<Row> {
    let mut by: HashMap<String, Vec<It>> = HashMap::new();
    let mut seen = HashSet::new();
    for x in list {
        let st = same_title(&x.r());
        for g in genres_of(x) {
            let l = by.entry(g.clone()).or_default();
            if l.len() < 60 && seen.insert(format!("{}|{}", g, st)) {
                l.push(x.clone());
            }
        }
    }
    GENRE_DEFS
        .iter()
        .filter_map(|d| by.get(d[0]).filter(|l| l.len() >= 8).map(|l| row(if series { d[2] } else { d[1] }, l.clone(), false)))
        .collect()
}
fn people(v: &str) -> Vec<String> {
    v.split(',').map(|x| x.trim().to_lowercase()).filter(|x| x.len() > 2).collect()
}
/// "Because you watched ...": for what you watched last (and then what's in My list), titles like it
pub fn because_rows(pool: &[It], kind_ok: &dyn Fn(&Item) -> bool, max: usize) -> Vec<Row> {
    let mut rows = vec![];
    let mut by_key: HashMap<String, It> = HashMap::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, x) in pool.iter().enumerate() {
        let k = x.key();
        by_key.entry(k.clone()).or_insert_with(|| x.clone());
        index.entry(k).or_insert(i);
    }
    let (mut watched_keys, favs): (Vec<(String, String)>, Vec<String>) = {
        let s = tv::store();
        (s.progress.iter().map(|(k, v)| (k.clone(), json::str_(v.as_object(), "When").unwrap_or_default())).collect(), s.favs.clone())
    };
    watched_keys.sort_by(|a, b| b.1.cmp(&a.1));
    let mut wk: Vec<String> = watched_keys.into_iter().map(|x| x.0).collect();
    wk.extend(tv::mine().watched.iter().cloned());
    let seeds: Vec<(String, bool)> = wk.iter().map(|k| (k.clone(), true)).chain(favs.iter().map(|k| (k.clone(), false))).collect();
    let skip: HashSet<String> = wk.iter().chain(favs.iter()).cloned().collect();
    let mut used: HashSet<String> = HashSet::new();
    for (key, watched) in seeds {
        if rows.len() >= max {
            break;
        }
        let Some(seed) = by_key.get(&key).cloned() else { continue };
        if !kind_ok(&seed.r()) || !used.insert(key.clone()) {
            continue;
        }
        let mut sg = genres_of(&seed);
        if sg.is_empty() && cinemeta::enrich(&seed) {
            seed.w().genre_list = None;
            sg = genres_of(&seed);
        }
        let (dec, s_dir, s_cast, s_group, s_same) = {
            let s = seed.r();
            (decade(&s), people(&s.director), people(&s.cast).into_iter().take(4).collect::<Vec<_>>(), s.group.clone(), same_title(&s))
        };
        let mut like: Vec<(i32, usize, It)> = vec![];
        for x in pool {
            let xk = x.key();
            if !kind_ok(&x.r()) || skip.contains(&xk) || used.contains(&xk) || xk == key {
                continue;
            }
            let xg = genres_of(x);
            let shared = if sg.is_empty() { 0 } else { xg.iter().filter(|g| sg.contains(g)).count() as i32 };
            let xr = x.r();
            let group = !xr.group.is_empty() && xr.group == s_group;
            let dirs = people(&xr.director);
            let cast = people(&xr.cast);
            let ppl = (if !s_dir.is_empty() && dirs.iter().any(|d| s_dir.contains(d)) { 3 } else { 0 }) + (cast.iter().filter(|c| s_cast.contains(c)).count() as i32).min(2);
            let score = shared * 3 + ppl * 2 + group as i32 + (dec.is_some() && decade(&xr) == dec) as i32;
            let ok = if !sg.is_empty() { shared > 0 || score >= 6 } else { score > 0 };
            if ok {
                like.push((score, index.get(&xk).copied().unwrap_or(0), x.clone()));
            }
        }
        like.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut titles = HashSet::new();
        let picked: Vec<It> = like
            .into_iter()
            .map(|z| z.2)
            .filter(|x| {
                let t = same_title(&x.r());
                t != s_same && titles.insert(t)
            })
            .take(20)
            .collect();
        if picked.len() < 6 {
            continue;
        }
        for x in &picked {
            used.insert(x.key());
        }
        let (name, _) = cinemeta::clean_title(&seed.r().title);
        rows.push(row(format!("{}{}", if watched { "Because you watched " } else { "More like " }, name), picked, false));
    }
    rows
}
fn traits(x: &Item) -> Vec<String> {
    let mut v: Vec<String> = x.genre.split([',', '/', ';', '|']).filter(|g| !g.trim().is_empty()).map(|g| format!("g:{}", g.trim().to_lowercase())).collect();
    if x.account.is_some() && !x.group.is_empty() {
        v.push(format!("c:{}", x.group));
    }
    if let Some(d) = decade(x) {
        v.push(format!("d:{}", d));
    }
    v
}
/// recommended: what shares the most with what you watched, liked and are watching
pub fn recommended(pool: &[It], acc: Option<&Acc>) -> Vec<It> {
    let (favs, prog): (Vec<String>, Vec<String>) = {
        let s = tv::store();
        (s.favs.clone(), s.progress.keys().cloned().collect())
    };
    let accs = accounts();
    let (seen, mut signal) = {
        let m = tv::mine();
        let keys: Vec<String> = favs.iter().chain(m.watched.iter()).chain(prog.iter()).cloned().collect();
        (m.watched.clone(), m.items(keys.iter(), acc, &accs))
    };
    signal.retain(|x| matches!(x.r().kind.as_str(), "movie" | "series" | "file"));
    let keys: HashSet<String> = favs.iter().chain(seen.iter()).chain(prog.iter()).cloned().collect();
    signal.extend(pool.iter().filter(|x| keys.contains(&x.key())).cloned());
    if signal.is_empty() {
        return vec![];
    }
    let mut weight: HashMap<String, i32> = HashMap::new();
    for s in &signal {
        for g in traits(&s.r()) {
            *weight.entry(g).or_default() += 1;
        }
    }
    let mut l: Vec<(i32, String, It)> = pool
        .iter()
        .filter(|x| {
            let k = x.key();
            !keys.contains(&k) && !seen.contains(&k)
        })
        .map(|x| (traits(&x.r()).iter().map(|g| weight.get(g).copied().unwrap_or(0)).sum::<i32>(), x.r().title.clone(), x.clone()))
        .filter(|z| z.0 > 0)
        .collect();
    l.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    l.into_iter().take(30).map(|z| z.2).collect()
}
/// trending this week: the Internet Archive's most watched feature films, matched to the free films
pub fn trending() -> Vec<It> {
    static IDS: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();
    let m = IDS.get_or_init(|| Mutex::new(None));
    let ids = {
        let mut g = m.lock().unwrap();
        if g.is_none() {
            let file = tv_free::cache_dir().join("tvtrend.json");
            let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e.as_secs() < 86400).unwrap_or(false)).unwrap_or(false);
            let ids: Vec<String> = if fresh {
                json::read_file(&file).map(|o| json::strings(Some(&o), "Ids")).unwrap_or_default()
            } else {
                let url = format!(
                    "https://archive.org/advancedsearch.php?q={}&fl%5B%5D=identifier&sort%5B%5D=week+desc&rows=400&output=json",
                    urlencoding::encode("collection:feature_films AND mediatype:movies")
                );
                let v: Vec<String> = tv_free::get(&url, 30)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .map(|v| json::arr(json::obj(v.as_object(), "response"), "docs").iter().filter_map(|d| json::str_(Some(*d), "identifier")).collect())
                    .unwrap_or_default();
                let mut o = json::Obj::new();
                o.insert("Ids".into(), serde_json::Value::Array(v.iter().map(|s| s.clone().into()).collect()));
                let _ = std::fs::create_dir_all(tv_free::cache_dir());
                let _ = json::write_file(&file, &o);
                v
            };
            *g = Some(ids);
        }
        g.clone().unwrap_or_default()
    };
    let films = tv_free::catalogue().films.clone();
    let by: HashMap<String, It> = films.iter().filter_map(|f| f.r().id.clone().map(|i| (i, f.clone()))).collect();
    ids.iter().filter_map(|i| by.get(i).cloned()).take(30).collect()
}
pub fn new_this_week(l: &[It]) -> Vec<It> {
    let since = chrono::Utc::now().timestamp() - 7 * 86400;
    let mut v: Vec<It> = l.iter().filter(|x| x.r().added > since).cloned().collect();
    v.sort_by(|a, b| b.r().added.cmp(&a.r().added));
    v.truncate(40);
    v
}
/// film series as one tile: "Alien", "Aliens", "Alien 3" ... (TvExtras.TvCollections)
pub fn collections(films: &[It], max: usize) -> Vec<It> {
    static SEQ: OnceLock<Regex> = OnceLock::new();
    let seq = SEQ.get_or_init(|| Regex::new(r"(?i)^(.+?)\s*(?:[:\-–]\s*|\s+)(?:part\s+)?(?:\d{1,2}|ii|iii|iv|v|vi|chapter\s+\w+)\b.*$").unwrap());
    let mut groups: Vec<(String, String, Vec<It>, bool)> = vec![];
    let mut at: HashMap<String, usize> = HashMap::new();
    for f in films {
        let (kind, title) = {
            let r = f.r();
            (r.kind.clone(), r.title.clone())
        };
        if kind != "movie" || title.is_empty() {
            continue;
        }
        let (clean, _) = cinemeta::clean_title(&title);
        let (base, sequel) = match seq.captures(&clean) {
            Some(c) => (c[1].trim().to_string(), true),
            None => (clean.split(':').next().unwrap_or("").trim().to_string(), clean.contains(':')),
        };
        let k: String = base.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if k.len() < 3 {
            continue;
        }
        match at.get(&k) {
            Some(&i) => {
                groups[i].2.push(f.clone());
                groups[i].3 |= sequel;
            }
            None => {
                at.insert(k.clone(), groups.len());
                groups.push((k, base, vec![f.clone()], sequel));
            }
        }
    }
    groups
        .into_iter()
        .filter(|g| g.2.len() >= 2 && g.3)
        .take(max)
        .map(|(_, name, mut l, _)| {
            l.sort_by(|a, b| a.r().year.cmp(&b.r().year));
            let first = l[0].r().clone();
            It::new(Item {
                kind: "collection".into(),
                title: format!("{} collection", name),
                image: first.image.clone(),
                backdrop: first.backdrop.clone(),
                plot: format!("{} films", l.len()),
                account: first.account.clone(),
                episodes: Some(l),
                ..Default::default()
            })
        })
        .collect()
}

// ---------- the pages ----------
/// Continue watching, My list, the channels watched last, a row per tag
fn my_rows(rows: &mut Vec<Row>, a: Option<&Acc>) {
    let accs = accounts();
    let (cont, favs) = {
        let s = tv::store();
        (s.continue_list(a, true), s.favs.clone())
    };
    if !cont.is_empty() {
        rows.push(row("Continue watching", cont, false));
    }
    let (mine, last, tags): (Vec<It>, Vec<It>, Vec<(String, Vec<It>)>) = {
        let m = tv::mine();
        let tags = m.tag_names.iter().map(|t| (t.clone(), m.tagged(t, a, &accs))).collect();
        (m.items(favs.iter(), a, &accs), m.last_live_of(a, &accs), tags)
    };
    if !mine.is_empty() {
        let wide = mine.iter().all(|x| x.r().kind == "live");
        rows.push(row("My list", mine.into_iter().take(60).collect(), wide));
    }
    if !last.is_empty() {
        rows.push(row("Last watched channels", last, true));
    }
    for (t, l) in tags {
        if !l.is_empty() {
            let wide = l.iter().all(|x| x.r().kind == "live");
            rows.push(row(format!("★ {}", t), l, wide));
        }
    }
}
pub const GENRE_ROWS: [&str; 14] = ["Comedy", "Horror", "Sci-Fi", "Film noir", "Crime", "Mystery", "Thriller", "Western", "Adventure", "Romance", "Musical", "War", "Drama", "Silent"];
pub fn genre_title(g: &str) -> String {
    match g {
        "Sci-Fi" => "Sci-fi classics",
        "Silent" => "Silent films",
        "Drama" => "Dramas",
        "Musical" => "Musicals",
        "War" => "War films",
        "Western" => "Westerns",
        "Comedy" => "Comedies",
        "Thriller" => "Thrillers",
        "Mystery" => "Mysteries",
        "Horror" | "Romance" | "Film noir" => g,
        _ => return format!("{} films", g),
    }
    .to_string()
}
fn has_genre(f: &It, g: &str) -> bool {
    f.r().genre.contains(g)
}
pub fn free_home(say: &dyn Fn(&str)) -> (Vec<Row>, Option<It>) {
    tv_free::load(say);
    let (films, shows) = {
        let c = tv_free::catalogue();
        (c.films.clone(), c.shows.clone())
    };
    let mut rows = vec![];
    my_rows(&mut rows, None);
    if films.len() >= 10 {
        rows.push(Row { title: "Top 10 films today".into(), items: films[..10].to_vec(), wide: false, top10: true });
    }
    let rec = recommended(&films, None);
    if !rec.is_empty() {
        rows.push(row("Recommended for you", rec, false));
    }
    rows.extend(because_rows(&films, &|_| true, 2));
    let tr = trending();
    if !tr.is_empty() {
        rows.push(row("Trending this week", tr, false));
    }
    let decs = decade_groups(&films);
    if !decs.is_empty() {
        rows.push(category_row("movies", decs.iter().map(|d| d.0.clone()), "Explore by decade"));
    }
    if films.len() > 10 {
        rows.push(row("More popular films", day_shuffle(&films[10..films.len().min(70)], 1).into_iter().take(30).collect(), false));
    }
    let classic: Vec<It> = shows.iter().filter(|s| s.r().group == "Classic TV").cloned().collect();
    if !classic.is_empty() {
        rows.push(row("Classic TV series", classic, false));
    }
    let free = free_sources();
    if let Some((_, nl)) = free.iter().find(|g| g.0 == "NPO") {
        rows.push(row("Live on NPO", nl.clone(), true));
    }
    let mut n = 0;
    for g in GENRE_ROWS {
        let l: Vec<It> = films.iter().filter(|f| has_genre(f, g)).cloned().collect();
        if l.len() < 5 {
            continue;
        }
        rows.push(row(genre_title(g), day_shuffle(&l, n + 3), false));
        n += 1;
        if n == 3 {
            let cart: Vec<It> = shows.iter().filter(|s| s.r().group == "Cartoons").cloned().collect();
            if !cart.is_empty() {
                rows.push(row("Cartoons", cart, false));
            }
        }
    }
    if let Some((_, l)) = free.iter().find(|g| g.0 == "Regional") {
        rows.push(row("Regional TV, live", l.iter().take(30).cloned().collect(), true));
    }
    (rows, pick_featured(&films))
}
pub fn free_movies(say: &dyn Fn(&str)) -> (Vec<Row>, Option<It>) {
    tv_free::load(say);
    let films = tv_free::catalogue().films.clone();
    let mut rows = vec![];
    let mut cats = vec!["Popular".to_string()];
    cats.extend(GENRE_ROWS.iter().filter(|g| films.iter().any(|f| has_genre(f, g))).map(|g| genre_title(g)));
    cats.push("All films".into());
    rows.push(category_row("movies", cats, "Categories"));
    let accs = accounts();
    let favs = tv::store().favs.clone();
    let mine: Vec<It> = tv::mine().items(favs.iter(), None, &accs).into_iter().filter(|x| x.r().kind == "movie").collect();
    if !mine.is_empty() {
        rows.push(row("My list", mine, false));
    }
    if films.len() >= 10 {
        rows.push(Row { title: "Top 10 films today".into(), items: films[..10].to_vec(), wide: false, top10: true });
    }
    let rec = recommended(&films, None);
    if !rec.is_empty() {
        rows.push(row("Recommended for you", rec, false));
    }
    rows.extend(because_rows(&films, &|_| true, 2));
    let tr = trending();
    if !tr.is_empty() {
        rows.push(row("Trending this week", tr, false));
    }
    let decs = decade_groups(&films);
    if !decs.is_empty() {
        rows.push(category_row("movies", decs.iter().map(|d| d.0.clone()), "Explore by decade"));
    }
    if films.len() > 10 {
        rows.push(row("Popular", films[10..films.len().min(50)].to_vec(), false));
    }
    let cols = collections(&films, 20);
    if cols.len() >= 2 {
        rows.push(row("Collections", cols, false));
    }
    for (k, g) in GENRE_ROWS.iter().enumerate() {
        let l: Vec<It> = films.iter().filter(|f| has_genre(f, g)).cloned().collect();
        if l.len() >= 4 {
            rows.push(row(genre_title(g), day_shuffle(&l, k as u64), false));
        }
    }
    let mut all = films.clone();
    all.sort_by_key(|f| f.r().title.clone());
    rows.push(row("All free films", all, false));
    (rows, pick_featured(&day_shuffle(&films, 9)))
}
fn show_groups(shows: &[It]) -> Vec<(String, Vec<It>)> {
    let mut v = vec![];
    for g in ["Comedy", "Western", "Mystery", "Sci-Fi"] {
        let l: Vec<It> = shows.iter().filter(|s| s.r().genre == g).cloned().collect();
        let name = match g {
            "Comedy" => "Sitcoms",
            "Western" => "Westerns",
            "Mystery" => "Mystery and suspense",
            _ => "Sci-fi",
        };
        v.push((name.to_string(), l));
    }
    v
}
pub fn free_shows(say: &dyn Fn(&str)) -> (Vec<Row>, Option<It>) {
    tv_free::load(say);
    let shows = tv_free::catalogue().shows.clone();
    let mut rows = vec![];
    rows.push(category_row("series", ["Classic TV", "Cartoons", "Sitcoms", "Westerns", "Mystery", "Sci-fi", "All series"].iter().map(|s| s.to_string()), "Categories"));
    let accs = accounts();
    let favs = tv::store().favs.clone();
    let mine: Vec<It> = tv::mine().items(favs.iter(), None, &accs).into_iter().filter(|x| x.r().kind == "series").collect();
    if !mine.is_empty() {
        rows.push(row("My list", mine, false));
    }
    rows.push(row("Classic TV series", shows.iter().filter(|s| s.r().group == "Classic TV").cloned().collect(), false));
    rows.push(row("Cartoons", shows.iter().filter(|s| s.r().group == "Cartoons").cloned().collect(), false));
    for (name, l) in show_groups(&shows) {
        if l.len() >= 2 {
            rows.push(row(name, l, false));
        }
    }
    let featured = shows.iter().find(|s| s.r().ext != "lowres" && !s.r().image.is_empty()).or(shows.first()).cloned();
    (rows, featured)
}
pub fn free_live() -> Vec<Row> {
    free_sources().into_iter().map(|(k, v)| row(live_name(&k), v, true)).collect()
}
fn list_of(a: &Acc, which: &str) -> Vec<It> {
    let r = a.r();
    match which {
        "live" => r.live.clone(),
        "movies" => r.movies.clone(),
        _ => r.series.clone(),
    }
    .unwrap_or_default()
}
fn ensure_loaded(a: &Acc) -> Result<(), String> {
    if !a.r().loaded {
        tv::load_account(a)?;
    }
    Ok(())
}
fn groups_by_size(l: &[It], take: usize) -> Vec<(String, Vec<It>)> {
    let mut order: Vec<String> = vec![];
    let mut by: HashMap<String, Vec<It>> = HashMap::new();
    for x in l {
        let g = Some(x.r().group.clone()).filter(|g| !g.is_empty()).unwrap_or_else(|| "Other".into());
        if !by.contains_key(&g) {
            order.push(g.clone());
        }
        by.entry(g).or_default().push(x.clone());
    }
    let mut v: Vec<(String, Vec<It>)> = order.into_iter().map(|g| {
        let l = by.remove(&g).unwrap_or_default();
        (g, l)
    }).collect();
    if take > 0 {
        v.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
        v.truncate(take);
    }
    v
}
pub fn provider_home(a: &Acc) -> Result<(Vec<Row>, Option<It>), String> {
    let mut t = std::time::Instant::now();
    ensure_loaded(a)?;
    tv::lap("home: loaded", &mut t);
    let (movies, series, live, name) = (list_of(a, "movies"), list_of(a, "series"), list_of(a, "live"), a.r().name.clone());
    let mut rows = vec![];
    my_rows(&mut rows, Some(a));
    if movies.len() >= 10 {
        rows.push(Row { title: "Top 10 new films".into(), items: movies[..10].to_vec(), wide: false, top10: true });
    }
    let both: Vec<It> = movies.iter().chain(series.iter()).cloned().collect();
    let nw = new_this_week(&both);
    if nw.len() >= 3 {
        rows.push(row("New this week", nw, false));
    }
    if movies.len() > 10 {
        rows.push(row(format!("New on {}", name), movies[10..movies.len().min(50)].to_vec(), false));
    }
    tv::lap("home: new rows", &mut t);
    let rec = recommended(&both, Some(a));
    if !rec.is_empty() {
        rows.push(row("Recommended for you", rec, false));
    }
    tv::lap("home: recommended", &mut t);
    rows.extend(because_rows(&both, &|x| x.kind == "movie" || x.kind == "series", 2));
    tv::lap("home: because you watched", &mut t);
    let cols = collections(&movies, 20);
    if cols.len() >= 2 {
        rows.push(row("Collections", cols, false));
    }
    tv::lap("home: collections", &mut t);
    let decs = decade_groups(&movies);
    if !decs.is_empty() {
        rows.push(category_row("movies", decs.iter().map(|d| d.0.clone()), "Explore by decade"));
    }
    tv::lap("home: decades", &mut t);
    if !series.is_empty() {
        rows.push(row("Series", series.iter().take(40).cloned().collect(), false));
    }
    if !live.is_empty() {
        rows.push(row("Live TV", live.iter().take(30).cloned().collect(), true));
    }
    tv::lap("home: series and live", &mut t);
    for (g, l) in groups_by_size(&movies, 6) {
        rows.push(row(g, l.into_iter().take(60).collect(), false));
    }
    for (g, l) in groups_by_size(&series, 3) {
        rows.push(row(g, l.into_iter().take(60).collect(), false));
    }
    tv::lap("home: category rows", &mut t);
    Ok((rows, pick_featured(&movies[..movies.len().min(60)])))
}
pub fn iptv_rows(a: &Acc, id: &str) -> Result<(Vec<Row>, Option<It>), String> {
    let mut t = std::time::Instant::now();
    ensure_loaded(a)?;
    let which = match id {
        "iptv-live" => "live",
        "iptv-movies" => "movies",
        _ => "series",
    };
    let list = list_of(a, which);
    let (films, shows, wide) = (which == "movies", which == "series", which == "live");
    let mut rows = vec![];
    if films || shows {
        let cont: Vec<It> = tv::store().continue_list(Some(a), true).into_iter().filter(|x| {
            let k = x.r().kind.clone();
            if films {
                k == "movie"
            } else {
                k == "episode" || k == "series"
            }
        }).collect();
        if !cont.is_empty() {
            rows.push(row("Continue watching", cont, false));
        }
    }
    tv::lap("page: continue watching", &mut t);
    let favs: Vec<It> = list.iter().filter(|x| is_fav(x)).cloned().collect();
    if !favs.is_empty() {
        rows.push(row("My list", favs, wide));
    }
    if !wide && !list.is_empty() {
        rows.push(category_row(if films { "movies" } else { "series" }, list.iter().map(|x| Some(x.r().group.clone()).filter(|g| !g.is_empty()).unwrap_or_else(|| "Other".into())), "Categories"));
    }
    tv::lap("page: my list, categories", &mut t);
    if (films || shows) && list.len() >= 10 {
        rows.push(Row { title: if films { "Top 10 new films" } else { "Top 10 new series" }.into(), items: list[..10].to_vec(), wide: false, top10: true });
    }
    if films || shows {
        let nw = new_this_week(&list);
        if nw.len() >= 3 {
            rows.push(row(if films { "New this week" } else { "New episodes this week" }, nw, false));
        }
        let k = if films { "movie" } else { "series" };
        rows.extend(because_rows(&list, &|x| x.kind == k, 2));
    }
    tv::lap("page: new, because you watched", &mut t);
    if films {
        let cols = collections(&list, 30);
        if cols.len() >= 2 {
            rows.push(row("Collections", cols, false));
        }
    }
    tv::lap("page: collections", &mut t);
    if (films || shows) && list.len() > 10 {
        rows.push(row(if films { "Recently added" } else { "New series" }, list[10..list.len().min(50)].to_vec(), false));
    }
    tv::lap("page: recently added", &mut t);
    if films || shows {
        rows.extend(genre_rows_for(&list, shows));
    }
    tv::lap("page: genres", &mut t);
    for (g, l) in groups_by_size(&list, 0) {
        rows.push(row(g, l, wide));
    }
    tv::lap("page: category rows", &mut t);
    let featured = if wide { None } else { pick_featured(&list[..list.len().min(60)]) };
    Ok((rows, featured))
}
static LIB: OnceLock<Mutex<Option<(Vec<It>, Vec<It>)>>> = OnceLock::new();
pub fn library_rows() -> Vec<Row> {
    let m = LIB.get_or_init(|| Mutex::new(None));
    let (movies, series) = {
        let mut g = m.lock().unwrap();
        if g.is_none() {
            *g = Some(tv::scan_library());
        }
        g.clone().unwrap()
    };
    let mut rows = vec![];
    if !movies.is_empty() {
        rows.push(row("Films", movies, false));
    }
    if !series.is_empty() {
        rows.push(row("Series", series, false));
    }
    let mut folders: Vec<It> = tv::library_folders()
        .iter()
        .map(|f| {
            let s = f.to_string_lossy().to_string();
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| s.clone());
            mk("folder", &name, "", &format!("{}  •  pick to stop looking here", s), &s)
        })
        .collect();
    folders.push(mk("addfolder", "Add a folder", "", "A folder with your own films and series (series are found by their S01E02 names).", ""));
    rows.push(row("Where your library looks", folders, true));
    rows
}
/// the library is looked through again next time (a folder was added or taken away)
pub fn forget_library() {
    if let Some(m) = LIB.get() {
        *m.lock().unwrap() = None;
    }
}

// ---------- browsing by category (TvLive.TvBrowseCompute) ----------
pub struct Browse {
    pub groups: Vec<(String, Vec<It>)>,
    pub scope: String,
    /// the provider's own categories are groups[real_from..real_to] (the ones you can rename, hide and move)
    pub real_from: usize,
    pub real_to: usize,
}
pub fn has_person(x: &Item, who: &str) -> bool {
    let w = who.to_lowercase();
    x.cast.to_lowercase().contains(&w) || x.plot.to_lowercase().contains(&w)
}
pub fn browse(acc: Option<&Acc>, mode: &str, person: &str, show_hidden: bool) -> Result<Browse, String> {
    let scope = tv::scope(acc, mode);
    let mut groups: Vec<(String, Vec<It>)> = vec![];
    let all: Vec<It>;
    if mode == "people" {
        let (films, series) = match acc {
            Some(a) => {
                ensure_loaded(a)?;
                (list_of(a, "movies"), list_of(a, "series"))
            }
            None => {
                tv_free::load(&|_| {});
                let c = tv_free::catalogue();
                (c.films.clone(), c.shows.clone())
            }
        };
        let f: Vec<It> = films.into_iter().filter(|x| has_person(&x.r(), person)).collect();
        let s: Vec<It> = series.into_iter().filter(|x| has_person(&x.r(), person)).collect();
        if !f.is_empty() {
            groups.push((format!("Films with {}", person), f));
        }
        if !s.is_empty() {
            groups.push((format!("Series with {}", person), s));
        }
        if groups.is_empty() {
            groups.push((person.to_string(), vec![]));
        }
        return Ok(Browse { groups, scope, real_from: 0, real_to: 0 });
    } else if mode == "world" {
        let w = world()?;
        all = w.iter().flat_map(|g| g.1.iter().cloned()).collect();
        groups = w;
    } else if mode == "movies" || mode == "series" {
        let films = mode == "movies";
        match acc {
            Some(a) => {
                ensure_loaded(a)?;
                all = list_of(a, mode);
                let cats: Vec<String> = {
                    let r = a.r();
                    let c = if films { &r.movie_cats } else { &r.series_cats };
                    let mut v: Vec<(String, String)> = c.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    v.sort_by_key(|x| x.0.parse::<i64>().unwrap_or(i64::MAX));
                    v.into_iter().map(|x| x.1).collect()
                };
                let mut order: Vec<String> = vec![];
                for c in cats {
                    if !order.contains(&c) {
                        order.push(c);
                    }
                }
                let by = groups_by_size(&all, 0);
                for (g, _) in &by {
                    if !order.contains(g) {
                        order.push(g.clone());
                    }
                }
                if films && !all.is_empty() {
                    groups.push(("New".into(), all.iter().take(60).cloned().collect()));
                }
                for name in order {
                    if let Some((_, l)) = by.iter().find(|g| g.0 == name) {
                        if !l.is_empty() {
                            groups.push((name, l.clone()));
                        }
                    }
                }
            }
            None => {
                tv_free::load(&|_| {});
                let c = tv_free::catalogue();
                all = if films { c.films.clone() } else { c.shows.clone() };
                drop(c);
                if films {
                    groups.push(("Popular".into(), all.iter().take(30).cloned().collect()));
                    for g in GENRE_ROWS {
                        let l: Vec<It> = all.iter().filter(|f| has_genre(f, g)).cloned().collect();
                        if !l.is_empty() {
                            groups.push((genre_title(g), l));
                        }
                    }
                } else {
                    groups.push(("Classic TV".into(), all.iter().filter(|s| s.r().group == "Classic TV").cloned().collect()));
                    groups.push(("Cartoons".into(), all.iter().filter(|s| s.r().group == "Cartoons").cloned().collect()));
                    groups.extend(show_groups(&all));
                }
            }
        }
        if films {
            groups.extend(decade_groups(&all));
        }
    } else if let Some(a) = acc {
        ensure_loaded(a)?;
        all = list_of(a, "live");
        let cats: Vec<String> = {
            let r = a.r();
            let mut v: Vec<(String, String)> = r.live_cats.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            v.sort_by_key(|x| x.0.parse::<i64>().unwrap_or(i64::MAX));
            v.into_iter().map(|x| x.1).collect()
        };
        let by = groups_by_size(&all, 0);
        let mut order: Vec<String> = vec![];
        for c in cats.into_iter().chain(by.iter().map(|g| g.0.clone())) {
            if !order.contains(&c) {
                order.push(c);
            }
        }
        for name in order {
            if let Some((_, l)) = by.iter().find(|g| g.0 == name) {
                groups.push((name, l.clone()));
            }
        }
    } else {
        let free = free_sources();
        let mut seen = HashSet::new();
        all = free.iter().flat_map(|g| g.1.iter().cloned()).filter(|x| seen.insert(x.r().url.clone())).collect();
        groups = free.into_iter().map(|(k, v)| (live_name(&k), v)).collect();
    }
    let kind_ok = |x: &Item| -> bool {
        (match mode {
            "movies" => x.kind == "movie" || x.kind == "file",
            "series" => x.kind == "series",
            _ => x.kind == "live",
        }) && allowed(x)
    };
    let accs = accounts();
    let favs = tv::store().favs.clone();
    let m = tv::mine();
    // your order, your names, what you hid, how it's sorted
    let mut natural: Vec<String> = vec![];
    for g in &groups {
        if !natural.contains(&g.0) {
            natural.push(g.0.clone());
        }
    }
    let sort = m.sort_of(&scope);
    let mut mine_groups: Vec<(String, Vec<It>)> = vec![];
    for name in m.order(&scope, natural) {
        if (m.cat_hidden(&scope, &name) && !show_hidden) || !allowed_name(&name) {
            continue;
        }
        let Some((_, l)) = groups.iter().find(|g| g.0 == name) else { continue };
        let l: Vec<It> = l.iter().filter(|x| !m.hidden_items.contains(&x.key()) && allowed(&x.r())).cloned().collect();
        mine_groups.push((name, tv::sorted(l, &sort)));
    }
    let mut special: Vec<(String, Vec<It>)> = vec![];
    let mut fl: Vec<It> = m.items(favs.iter(), acc, &accs);
    fl.extend(all.iter().filter(|x| {
        let k = x.key();
        favs.contains(&k) && !m.snaps.contains_key(&k)
    }).cloned());
    fl.retain(|x| kind_ok(&x.r()));
    if !fl.is_empty() {
        special.push(("My list".into(), fl));
    }
    if mode == "live" {
        let last: Vec<It> = m.last_live_of(acc, &accs).into_iter().filter(|x| allowed(&x.r())).collect();
        if !last.is_empty() {
            special.push(("Last watched".into(), last));
        }
    }
    for t in m.tag_names.clone() {
        let l: Vec<It> = m.tagged(&t, acc, &accs).into_iter().filter(|x| kind_ok(&x.r())).collect();
        if !l.is_empty() {
            special.push((format!("★ {}", t), l));
        }
    }
    let shown: Vec<It> = all.iter().filter(|x| !m.hidden_items.contains(&x.key()) && allowed(&x.r())).cloned().collect();
    let mut tail = vec![];
    let everything = if mode == "movies" || mode == "series" {
        let mut s = shown;
        s.sort_by_key(|x| x.r().title.clone());
        tv::sorted(s, if sort == "default" { "az" } else { &sort })
    } else {
        shown
    };
    tail.push((match mode {
        "movies" => "All films",
        "series" => "All series",
        _ => "All channels",
    }
    .to_string(), everything));
    if mode == "live" || mode == "world" {
        let hid: Vec<It> = m.items(m.hidden_items.iter(), acc, &accs).into_iter().filter(|x| x.r().kind == "live").collect();
        if !hid.is_empty() {
            tail.push(("Hidden channels".into(), hid));
        }
    }
    drop(m);
    mine_groups.retain(|g| !g.1.is_empty());
    let (rf, rt) = (special.len(), special.len() + mine_groups.len());
    let mut out = special;
    out.extend(mine_groups);
    out.extend(tail);
    // My list's channels first in each (TvFavsFirst)
    let favset: HashSet<String> = favs.into_iter().collect();
    for g in out.iter_mut() {
        let (a, b): (Vec<It>, Vec<It>) = std::mem::take(&mut g.1).into_iter().partition(|x| favset.contains(&x.key()));
        g.1 = a.into_iter().chain(b).collect();
    }
    Ok(Browse { groups: out, scope, real_from: rf, real_to: rt })
}

// ---------- kids-safe and languages (TvSafe.TvAllowed) ----------
fn adult() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)\b(xxx|adult|18\+|porn\w*|erotic\w*|sex\w*|playboy|hustler|brazzers|private)\b").unwrap())
}
pub fn kids_on() -> bool {
    KIDS.load(std::sync::atomic::Ordering::Relaxed)
}
pub static KIDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn allowed(x: &Item) -> bool {
    tv::lang_ok(x) && (!kids_on() || !(adult().is_match(&x.title) || adult().is_match(&x.group) || adult().is_match(&x.genre)))
}
pub fn allowed_name(cat: &str) -> bool {
    !kids_on() || !adult().is_match(cat)
}

// ---------- search ----------
pub fn search(acc: Option<&Acc>, q: &str) -> Vec<Row> {
    let ql = q.to_lowercase();
    let hit = |l: &[It]| -> Vec<It> { l.iter().filter(|i| i.r().title.to_lowercase().contains(&ql)).take(60).cloned().collect() };
    let mut rows = vec![];
    let mut pool: Vec<It> = vec![];
    if let Some(a) = acc {
        if ensure_loaded(a).is_ok() {
            let (m, s, l) = (list_of(a, "movies"), list_of(a, "series"), list_of(a, "live"));
            for (t, list, wide) in [("Films", &m, false), ("Series", &s, false), ("Live", &l, true)] {
                let h = hit(list);
                if !h.is_empty() {
                    rows.push(row(t, h, wide));
                }
            }
            pool = m.into_iter().chain(s).collect();
        }
    }
    let (films, shows) = {
        let c = tv_free::catalogue();
        (c.films.clone(), c.shows.clone())
    };
    let free: Vec<It> = films.into_iter().chain(shows).collect();
    let ff = hit(&free);
    if !ff.is_empty() {
        rows.push(row("Free films and series", ff, false));
    }
    if acc.is_none() {
        pool = free;
    }
    if ql.chars().count() >= 4 {
        let ppl: Vec<It> = pool.iter().filter(|x| has_person(&x.r(), q)).take(40).cloned().collect();
        if !ppl.is_empty() {
            rows.push(row(format!("With \"{}\" in it", q), ppl, false));
        }
    }
    let chans: Vec<It> = free_sources().into_iter().flat_map(|g| g.1).collect();
    let fc = hit(&chans);
    if !fc.is_empty() {
        rows.push(row("Free channels", fc, true));
    }
    for r in rows.iter_mut() {
        r.items.retain(|x| allowed(&x.r()));
    }
    rows.retain(|r| !r.items.is_empty());
    rows
}

/// "More like this" on a film's page
pub fn similar(it: &It) -> Vec<It> {
    let (acc, genre, group, key, tlen) = {
        let r = it.r();
        (r.account.clone(), r.genre.clone(), r.group.clone(), r.key(), r.title.len())
    };
    let pool = match &acc {
        Some(a) => a.r().movies.clone().unwrap_or_default(),
        None => tv_free::catalogue().films.clone(),
    };
    let g = genre.split(',').map(|x| x.trim().to_string()).find(|x| !x.is_empty());
    let same: Vec<It> = pool
        .iter()
        .filter(|x| {
            let r = x.r();
            r.key() != key && ((g.as_ref().map(|g| r.genre.contains(g.as_str())).unwrap_or(false)) || (acc.is_some() && r.group == group))
        })
        .cloned()
        .collect();
    let mut l: Vec<It> = day_shuffle(&same, tlen as u64).into_iter().take(14).collect();
    if l.len() < 6 {
        for x in pool.iter() {
            if l.len() >= 14 {
                break;
            }
            if x.key() != key && !l.iter().any(|y| y.same(x)) {
                l.push(x.clone());
            }
        }
    }
    l
}
/// the cast: the provider's list, or the names after "starring" in the story
pub fn cast_of(it: &Item) -> Vec<String> {
    static ST: OnceLock<Regex> = OnceLock::new();
    static NM: OnceLock<Regex> = OnceLock::new();
    static SP: OnceLock<Regex> = OnceLock::new();
    let mut r: Vec<String> = vec![];
    if !it.cast.is_empty() && !it.cast.starts_with("Directed by") {
        r.extend(it.cast.split(',').map(|x| x.trim().to_string()).filter(|x| x.len() > 1));
    }
    let st = ST.get_or_init(|| Regex::new(r"(?i)\b(?:starring|stars|starred|featuring)\s+([^.;]+)").unwrap());
    if let Some(c) = st.captures(&it.plot) {
        // up to " as ", " with ", " in the/a/his/her" (the lookahead of the original, by hand)
        let mut s = c[1].to_string();
        for cut in [" as ", " with ", " in the ", " in a ", " in his ", " in her "] {
            if let Some(i) = s.find(cut) {
                s.truncate(i);
            }
        }
        let nm = NM.get_or_init(|| Regex::new(r"^[A-Z][\w'.-]+(\s+[A-Z][\w'.-]+){1,3}$").unwrap());
        let sp = SP.get_or_init(|| Regex::new(r",\s*|\s+and\s+").unwrap());
        for n in sp.split(&s) {
            let t = n.trim();
            if nm.is_match(t) && !r.iter().any(|x| x == t) {
                r.push(t.to_string());
            }
        }
    }
    r.truncate(8);
    r
}
