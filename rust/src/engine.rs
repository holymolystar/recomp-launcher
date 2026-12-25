// What a game is (installed version), where its releases are (GitHub, a Gitea/Forgejo site, or SMO's GitLab
// project), and starting things: the game, its first-run setup, and the PowerShell workers that install, update,
// convert and uninstall (Engine.cs).
use crate::data::{self, combine, expand, is_rooted, paths, settings, Game, Installed, Release};
use crate::json::{self, Obj};
use crate::{stores, versions, win};
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, Command};
use std::os::windows::process::CommandExt;

fn exists(p: &str) -> bool {
    Path::new(p).is_file()
}
fn dir_exists(p: &str) -> bool {
    Path::new(p).is_dir()
}
fn has_wild(p: &str) -> bool {
    p.contains('*') || p.contains('?')
}
fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()
}

/// a Windows wildcard (* and ?) as a case-insensitive regex
pub fn like(name: &str, pattern: &str) -> bool {
    if pattern.is_empty() {
        return true;
    }
    let re = format!("(?i)^{}$", regex::escape(pattern).replace(r"\*", ".*").replace(r"\?", "."));
    Regex::new(&re).map(|r| r.is_match(name)).unwrap_or(false)
}
fn list(dir: &str, pattern: &str, files: bool) -> Vec<String> {
    let mut r = vec![];
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let ft = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if (files && ft.is_file()) || (!files && ft.is_dir()) {
                let n = e.file_name().to_string_lossy().to_string();
                if like(&n, pattern) {
                    r.push(combine(dir, &n));
                }
            }
        }
    }
    r
}

/// every file a path with wildcards in any part matches ("C:\x\*\hookshot.exe")
pub fn glob_all(p: &str) -> Vec<String> {
    if !has_wild(p) {
        return if exists(p) { vec![p.to_string()] } else { vec![] };
    }
    let parts: Vec<&str> = p.split('\\').collect();
    let mut dirs = vec![format!("{}\\", parts[0])];
    for i in 1..parts.len() {
        let last = i == parts.len() - 1;
        let mut next = vec![];
        for d in &dirs {
            if !dir_exists(d) {
                continue;
            }
            if !has_wild(parts[i]) {
                let c = combine(d, parts[i]);
                if if last { exists(&c) } else { dir_exists(&c) } {
                    next.push(c);
                }
            } else {
                next.extend(list(d, parts[i], last));
            }
        }
        dirs = next;
        if dirs.is_empty() {
            return vec![];
        }
    }
    dirs.into_iter().filter(|d| exists(d)).collect()
}
pub fn glob(p: &str) -> Option<String> {
    glob_all(p).into_iter().next()
}

pub fn file_version(p: &str) -> Option<String> {
    win::file_versions(p).0
}
pub fn product_version(p: &str) -> Option<String> {
    win::file_versions(p).1
}

// ---------- installed version ----------
/// the game's program; a pattern means the newest match
pub fn resolve_exe(g: &Game) -> String {
    let p = combine(&g.dir, &g.exe);
    if !exists(&p) && !has_wild(&g.exe) {
        if let Some(launch) = &g.launch {
            for c in launch.split(';') {
                let q = expand(c.trim());
                if is_rooted(&q) && file_name(&q).eq_ignore_ascii_case(&file_name(&g.exe)) && exists(&q) {
                    return q;
                }
            }
        }
    }
    if !has_wild(&g.exe) {
        return p;
    }
    if !dir_exists(&g.dir) {
        return p;
    }
    let mut hits: Vec<(versions::Ver, std::time::SystemTime, String)> = list(&g.dir, &g.exe, true)
        .into_iter()
        .map(|f| {
            let v = product_version(&f).and_then(|x| versions::parse(&x)).unwrap_or([0, 0, -1, -1]);
            let t = fs::metadata(&f).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            (v, t, f)
        })
        .collect();
    hits.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    hits.into_iter().next().map(|x| x.2).unwrap_or(p)
}
pub fn marker(g: &Game) -> Option<Obj> {
    json::read_file(Path::new(&combine(&g.dir, "recomp-launcher.json")))
}
pub fn save_marker(g: &Game, m: &Obj) {
    let _ = json::write_file(Path::new(&combine(&g.dir, "recomp-launcher.json")), m);
}

pub fn get_installed(g: &mut Game) -> Option<Installed> {
    if g.by_store() {
        return stores::detect(g);
    }
    detect(g)
}

fn strip_v(t: &str) -> String {
    Regex::new("^v").unwrap().replace(t, "").to_string()
}

fn detect(g: &Game) -> Option<Installed> {
    if g.dir.is_empty() {
        return None;
    }
    let exe = resolve_exe(g);
    let mk = marker(g);
    let mk_tag = json::str_(mk.as_ref(), "tag");
    let when = json::str_(mk.as_ref(), "installed").and_then(|s| data::parse_time(&s));
    let mut r = Installed { tag: mk_tag.clone(), when, ..Default::default() };
    let tag_ver = mk_tag.as_deref().map(strip_v);
    let plus = Regex::new(r"\+.*$").unwrap();
    match g.id.as_str() {
        "totk" | "dkb" => {
            let inst = json::read_file(Path::new(&combine(&g.dir, &format!("{}-install.json", g.id))))?;
            let i = Some(&inst);
            r.version = plus.replace(&json::str_(i, "release").unwrap_or_else(|| "?".into()), "").to_string();
            let (gv, lang) = (json::str_(i, "version"), json::str_(i, "lang"));
            r.sub = if g.id == "totk" {
                format!("Game {}  \u{2022}  {}", gv.unwrap_or_default(), lang.unwrap_or_default())
            } else {
                format!(
                    "{}{}",
                    gv.map(|v| format!("Game {}", v)).unwrap_or_default(),
                    lang.map(|l| format!("  \u{2022}  {}", l)).unwrap_or_default()
                )
            };
            Some(r)
        }
        "smo" => {
            if !exists(&exe) {
                return None;
            }
            r.version = file_version(&exe).or(tag_ver).unwrap_or_else(|| "?".into());
            r.sub = if dir_exists(&combine(&g.dir, "extracted")) { "Game 1.0.0".into() } else { "Game files not set up yet".into() };
            Some(r)
        }
        "wwhd" => {
            if !exists(&exe) {
                return None;
            }
            let vt = combine(&g.dir, "VERSION.txt");
            let v = fs::read_to_string(&vt)
                .ok()
                .and_then(|t| Regex::new(r"v(\d+\.\d+(\.\d+)?)").unwrap().captures(&t).map(|c| c[1].to_string()));
            r.version = v.or(tag_ver).unwrap_or_else(|| "?".into());
            r.sub = if dir_exists(&combine(&g.dir, r"data\game")) { "Game set up".into() } else { "Game not set up yet".into() };
            Some(r)
        }
        "tod" | "mp6" => {
            if !exists(&exe) {
                return None;
            }
            r.version = tag_ver.or_else(|| file_version(&exe)).unwrap_or_else(|| "?".into());
            r.sub = if g.id == "tod" {
                if exists(&combine(&g.dir, r"elf\EBOOT.ELF")) { "Disc installed".into() } else { "Disc not installed yet".into() }
            } else if dir_exists(&combine(&g.dir, "content")) {
                "Disc set up".into()
            } else {
                "Disc not set up yet".into()
            };
            Some(r)
        }
        _ => {
            if !exists(&exe) {
                return None;
            }
            if g.builds.is_some() && g.build_version.is_some() {
                return Some(built_version(g, &exe, r));
            }
            r.version = mk_tag.as_deref().map(|t| Regex::new(r"^[^\d]*").unwrap().replace(t, "").to_string()).unwrap_or_default();
            if r.version.is_empty() {
                r.version = mk_tag.clone().unwrap_or_default();
            }
            if r.version.is_empty() {
                r.version = product_version(&exe).unwrap_or_default();
            }
            if r.version.is_empty() {
                r.version = "?".into();
            }
            Some(r)
        }
    }
}

/// A game its builder makes (games.json "Builds"): the version is the game's, read from what the builder leaves
/// behind ("file|regex" pairs in "BuildVersion", best first).
fn built_version(g: &Game, exe: &str, mut r: Installed) -> Installed {
    let mut lv = product_version(exe).unwrap_or_default();
    if !lv.is_empty() {
        lv = Regex::new(r"[+-].*$").unwrap().replace(&lv, "").to_string();
        lv = Regex::new(r"\.0$").unwrap().replace(&lv, "").to_string();
    }
    let tool = Path::new(exe).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    if !lv.is_empty() {
        r.tool_version = Some(lv.clone());
        r.sub = format!("{} v{}", tool, lv);
    } else {
        r.sub = String::new();
    }
    let mut best: Option<(versions::Ver, String, Option<chrono::DateTime<chrono::Local>>)> = None;
    for part in g.build_version.as_deref().unwrap_or("").split(';') {
        let Some(bar) = part.find('|') else { continue };
        let mut pat = expand(part[..bar].trim());
        let re = &part[bar + 1..];
        if !is_rooted(&pat) {
            pat = combine(&g.dir, &pat);
        }
        let (by_path, re) = match re.strip_prefix("path:") {
            Some(x) => (true, x),
            None => (false, re),
        };
        let Ok(rx) = Regex::new(re) else { continue };
        for file in glob_all(&pat) {
            let text = if by_path { file.clone() } else { fs::read_to_string(&file).unwrap_or_default() };
            for c in rx.captures_iter(&text) {
                let tag = c.get(1).or_else(|| c.get(0)).map(|m| m.as_str().to_string()).unwrap_or_default();
                if let Some(v) = versions::parse(&tag) {
                    if best.as_ref().map(|b| v > b.0).unwrap_or(true) {
                        let when = fs::metadata(&file).and_then(|m| m.modified()).ok().map(chrono::DateTime::<chrono::Local>::from);
                        best = Some((v, tag, when));
                    }
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    match best {
        None => {
            r.version = "?".into();
            r.sub = format!("Not built yet{}", if r.sub.is_empty() { String::new() } else { format!("  \u{2022}  {}", r.sub) });
        }
        Some((_, tag, when)) => {
            r.version = strip_v(&tag);
            r.tag = Some(tag);
            r.when = when;
        }
    }
    r
}

// ---------- releases ----------
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("Cove").build()
}
fn get_json(url: &str, token: &mut Option<String>, timeout_ms: u64) -> Result<Value, String> {
    for attempt in 0..2 {
        let mut req = agent().get(url).set("Accept", "application/json").timeout(std::time::Duration::from_millis(timeout_ms));
        if let Some(t) = token.as_deref().filter(|t| !t.is_empty()) {
            req = req.set("Authorization", &format!("Bearer {}", t));
        }
        match req.call() {
            Ok(resp) => {
                let text = resp.into_string().map_err(|e| e.to_string())?;
                return json::parse(&text).ok_or_else(|| "the release page sent something unreadable".into());
            }
            Err(ureq::Error::Status(code, _)) => {
                // a wrong or expired token makes GitHub refuse everything (401): ask again without it
                if code == 401 && token.as_deref().map(|t| !t.is_empty()).unwrap_or(false) && attempt == 0 {
                    *token = None;
                    continue;
                }
                if code == 403 || code == 429 {
                    return Err("GitHub's limit of 60 checks an hour is used up (add a token in Settings)".into());
                }
                if code == 404 {
                    return Err("this project has no releases".into());
                }
                return Err(format!("the release page answered {}", code));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("refused".into())
}
fn get_text(url: &str) -> Option<String> {
    agent().get(url).timeout(std::time::Duration::from_secs(20)).call().ok()?.into_string().ok()
}

fn assets(rel: &Obj) -> Vec<&Obj> {
    json::arr(Some(rel), "assets")
}
/// the asset for a release: Asset can list several patterns ("A.exe;A*.zip"), first wins
fn pick_asset<'a>(rel: &'a Obj, asset_pat: Option<&str>, not_asset: Option<&str>) -> Option<&'a Obj> {
    let list = assets(rel);
    for pat in asset_pat.unwrap_or("*").split(';') {
        let hit = list.iter().find(|a| {
            let n = json::str_(Some(a), "name").unwrap_or_default();
            like(&n, pat.trim()) && not_asset.map(|na| !like(&n, na)).unwrap_or(true)
        });
        if let Some(h) = hit {
            return Some(h);
        }
    }
    None
}
pub fn test_versions(g: &Game) -> bool {
    settings::get(&format!("TestVersions:{}", g.id)) == "on"
}

pub fn fetch_latest(g: &Game, token: Option<String>) -> Result<Release, String> {
    if g.by_store() {
        return Ok(stores::note(g));
    }
    if let (Some(repo), Some(builds)) = (&g.repo, &g.builds) {
        let tool = fetch_repo(g, repo, g.asset.as_deref(), token.clone())?;
        let Ok(mut game) = fetch_repo(g, builds, None, token) else { return Ok(tool) };
        game.url = tool.url;
        game.sha = tool.sha;
        game.size = tool.size;
        game.problem = tool.problem;
        game.tool_tag = Some(tool.tag);
        return Ok(game);
    }
    if let Some(repo) = &g.repo {
        return fetch_repo(g, repo, g.asset.as_deref(), token);
    }
    fetch_smo()
}

fn list_url(repo: &str, n: u32, token: &mut Option<String>) -> (String, u64) {
    let own = Regex::new(r"^(https?://[^/]+)/([^/]+/[^/]+?)/?$").unwrap();
    if let Some(c) = own.captures(repo) {
        *token = None; // the GitHub token only ever goes to GitHub
        (format!("{}/api/v1/repos/{}/releases?limit={}", &c[1], &c[2], n), 60000)
    } else {
        (format!("https://api.github.com/repos/{}/releases?per_page={}", repo, n), 20000)
    }
}

fn fetch_repo(g: &Game, repo: &str, asset_pat: Option<&str>, token: Option<String>) -> Result<Release, String> {
    let pre = g.pre || test_versions(g);
    let mut token = token;
    let (url, to) = list_url(repo, 30, &mut token);
    let v = get_json(&url, &mut token, to)?;
    let mut all: Vec<&Obj> = v
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_object()).collect())
        .unwrap_or_default();
    all.retain(|x| !json::bool_(Some(x), "draft") && (pre || !json::bool_(Some(x), "prerelease")));
    all.sort_by(|a, b| json::str_(Some(b), "published_at").cmp(&json::str_(Some(a), "published_at")));
    let rel_idx = if pre {
        all.iter().position(|x| pick_asset(x, asset_pat, g.not_asset.as_deref()).is_some())
    } else if all.is_empty() {
        None
    } else {
        Some(0)
    };
    let Some(ri) = rel_idx else {
        return Err(if pre { "no release with a Windows download".into() } else { "this project has no releases".into() });
    };
    let rel = all[ri];
    let s = |o: &Obj, k: &str| json::str_(Some(o), k);
    let mut r = Release { tag: s(rel, "tag_name").unwrap_or_default(), notes: s(rel, "body"), date: s(rel, "published_at"), ..Default::default() };
    for o in all.iter().skip(ri + 1).take(25) {
        r.older.push(Release { tag: s(o, "tag_name").unwrap_or_default(), notes: s(o, "body"), date: s(o, "published_at"), ..Default::default() });
    }
    let sha_re = Regex::new("^sha256:([0-9a-f]{64})$").unwrap();
    if let Some(asset) = pick_asset(rel, asset_pat, g.not_asset.as_deref()) {
        r.url = s(asset, "browser_download_url");
        r.size = json::num(Some(asset), "size");
        if let Some(c) = sha_re.captures(&s(asset, "digest").unwrap_or_default()) {
            r.sha = Some(c[1].to_string());
        } else {
            // a "<name>.sha256" beside the download, or a SHA256SUMS list for the whole release
            let an = s(asset, "name").unwrap_or_default();
            let ra = assets(rel);
            let sha_file = ra.iter().find(|a| s(a, "name").unwrap_or_default().eq_ignore_ascii_case(&format!("{}.sha256", an)));
            let sums_re = Regex::new(r"^(SHA256SUMS|sha256sums)(\.txt)?$").unwrap();
            let sums = if sha_file.is_none() { ra.iter().find(|a| sums_re.is_match(&s(a, "name").unwrap_or_default())) } else { None };
            if let Some(f) = sha_file.or(sums) {
                if let Some(text) = s(f, "browser_download_url").and_then(|u| get_text(&u)) {
                    if sha_file.is_some() {
                        if let Some(m) = Regex::new("[0-9a-fA-F]{64}").unwrap().find(&text) {
                            r.sha = Some(m.as_str().to_lowercase());
                        }
                    } else {
                        let lr = Regex::new(r"^([0-9a-fA-F]{64})\s+\*?(.+)$").unwrap();
                        for line in text.split('\n') {
                            if let Some(c) = lr.captures(line.trim()) {
                                if c[2].trim().eq_ignore_ascii_case(&an) {
                                    r.sha = Some(c[1].to_lowercase());
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
    } else {
        r.problem = Some("No Windows download in this release".into());
    }
    Ok(r)
}

/// every release of a game that has its download, newest first (for going back to an older version)
pub fn fetch_versions(g: &Game, token: Option<String>) -> Result<Vec<Release>, String> {
    let pre = g.pre || test_versions(g);
    let mut token = token;
    let Some(repo) = &g.repo else { return Ok(vec![]) };
    let (url, to) = list_url(repo, 50, &mut token);
    let v = get_json(&url, &mut token, to)?;
    let sha_re = Regex::new("^sha256:([0-9a-f]{64})$").unwrap();
    let mut l = vec![];
    for x in v.as_array().into_iter().flatten().filter_map(|x| x.as_object()) {
        if json::bool_(Some(x), "draft") || (!pre && json::bool_(Some(x), "prerelease")) {
            continue;
        }
        let Some(a) = pick_asset(x, g.asset.as_deref(), g.not_asset.as_deref()) else { continue };
        let mut r = Release {
            tag: json::str_(Some(x), "tag_name").unwrap_or_default(),
            notes: json::str_(Some(x), "body"),
            date: json::str_(Some(x), "published_at"),
            url: json::str_(Some(a), "browser_download_url"),
            size: json::num(Some(a), "size"),
            ..Default::default()
        };
        if let Some(c) = sha_re.captures(&json::str_(Some(a), "digest").unwrap_or_default()) {
            r.sha = Some(c[1].to_string());
        }
        l.push(r);
    }
    l.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(l)
}

/// Super Mario Odyssey: GitLab; the zip is linked from the notes, its SHA-256 written next to it
fn fetch_smo() -> Result<Release, String> {
    let mut none = None;
    let v = get_json("https://gitlab.com/api/v4/projects/88379810/releases?per_page=20", &mut none, 20000)?;
    let gl: Vec<&Obj> = v.as_array().map(|a| a.iter().filter_map(|x| x.as_object()).collect()).unwrap_or_default();
    let rels = *gl.first().ok_or("this project has no releases")?;
    let body = json::str_(Some(rels), "description").unwrap_or_default();
    let clean = |b: &str| {
        let first = Regex::new(r"\*\*Downloads\*\*").unwrap().split(b).next().unwrap_or("").to_string();
        Regex::new(r"\\([>\-\*_#\[\]\(\)!.+`])").unwrap().replace_all(&first, "$1").to_string()
    };
    let mut res = Release {
        tag: json::str_(Some(rels), "tag_name").unwrap_or_default(),
        date: json::str_(Some(rels), "released_at"),
        notes: Some(clean(&body)),
        ..Default::default()
    };
    for o in gl.iter().skip(1) {
        res.older.push(Release {
            tag: json::str_(Some(o), "tag_name").unwrap_or_default(),
            date: json::str_(Some(o), "released_at"),
            notes: Some(clean(&json::str_(Some(o), "description").unwrap_or_default())),
            ..Default::default()
        });
    }
    if let Some(c) = Regex::new(r"\(/uploads/([0-9a-f]{32})/([^)\s]*windows[^)\s]*\.zip)\)").unwrap().captures(&body) {
        res.url = Some(format!("https://gitlab.com/-/project/88379810/uploads/{}/{}", &c[1], &c[2]));
    } else {
        let links = json::arr(json::obj(Some(rels), "assets"), "links");
        if let Some(l) = links.iter().find(|l| like(&json::str_(Some(l), "url").unwrap_or_default(), "*windows*.zip")) {
            res.url = json::str_(Some(l), "url");
        }
    }
    let hash = Regex::new(r"(^|[^0-9a-fA-F])([0-9a-fA-F]{64})([^0-9a-fA-F]|$)").unwrap();
    let zip = Regex::new(r"windows[^\s]*\.zip").unwrap();
    for line in Regex::new(r"\r?\n").unwrap().split(&body) {
        if zip.is_match(line) {
            if let Some(c) = hash.captures(line) {
                res.sha = Some(c[2].to_lowercase());
                break;
            }
        }
    }
    if res.url.is_none() {
        res.problem = Some("No Windows download in this release".into());
    } else if res.sha.is_none() {
        res.problem = Some("No SHA-256 in the notes to check the download".into());
    }
    Ok(res)
}

/// "limit|remaining" for a GitHub token, or None when GitHub refuses it
pub fn token_limit(token: &str) -> Result<Option<String>, String> {
    let mut t = Some(token.to_string());
    let d = get_json("https://api.github.com/rate_limit", &mut t, 20000)?;
    if t.is_none() {
        return Ok(None);
    }
    let core = d.get("resources").and_then(|r| r.get("core")).and_then(|c| c.as_object());
    Ok(Some(format!("{}|{}", json::num(core, "limit"), json::num(core, "remaining"))))
}

// ---------- starting things ----------
pub fn start(file: &str, args: Option<&str>, dir: &str, hidden: bool) -> Result<(), String> {
    win::shell_execute(file, args, Some(dir), hidden)
}
pub fn q(s: &str) -> String {
    format!("\"{}\"", s.trim_end_matches('\\'))
}
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub fn run_worker(script: &str, args: &str) -> std::io::Result<Child> {
    let ps = format!(r"{}\System32\WindowsPowerShell\v1.0\powershell.exe", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    Command::new(ps)
        .raw_arg(format!("-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File {} {}", q(script), args))
        .current_dir(&paths().root)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
}

/// What Play starts: the builder (Rebuild) after an update that needs it, else the first Launch choice that exists,
/// else Exe. Returns (file, args).
pub fn play_file(g: &Game, consume: bool) -> (String, Option<String>) {
    let mut mk = marker(g);
    let needs_setup = json::bool_(mk.as_ref(), "needsSetup");
    if let Some(rb) = &g.rebuild {
        let p = combine(&g.dir, rb);
        if exists(&p) && (needs_setup || versions::is_newer(g.latest.as_ref(), g.inst.as_ref())) {
            if consume && needs_setup {
                if let Some(m) = mk.as_mut() {
                    m.insert("needsSetup".into(), Value::Bool(false));
                    save_marker(g, m);
                }
            }
            return (p, None);
        }
    }
    if let Some(launch) = &g.launch {
        for c in launch.split(';') {
            let mut p = expand(c.trim());
            if !is_rooted(&p) {
                p = combine(&g.dir, &p);
            }
            if let Some(hit) = glob(&p) {
                return finish(g, hit, mk, needs_setup, consume);
            }
        }
    }
    finish(g, resolve_exe(g), mk, needs_setup, consume)
}
fn finish(g: &Game, file: String, mut mk: Option<Obj>, needs_setup: bool, consume: bool) -> (String, Option<String>) {
    let mut args = None;
    if g.setup_arg.is_some() && needs_setup {
        args = g.setup_arg.clone();
        if consume {
            if let Some(m) = mk.as_mut() {
                m.insert("needsSetup".into(), Value::Bool(false));
                save_marker(g, m);
            }
        }
    } else if let (Some(pa), Some(pi)) = (&g.play_args, &g.play_if) {
        let newer_build = g.builds.is_some() && versions::is_newer(g.latest.as_ref(), g.inst.as_ref());
        if !g.dir.is_empty()
            && !newer_build
            && pi.split(';').any(|c| {
                let mut p = expand(c.trim());
                if !is_rooted(&p) {
                    p = combine(&g.dir, &p);
                }
                glob(&p).is_some()
            })
        {
            args = Some(pa.clone());
        }
    }
    if let Some(a) = crate::melon::args(g) {
        args = Some(a);
    }
    (file, args)
}

// ---------- processes ----------
pub struct Procs {
    sys: sysinfo::System,
}
impl Procs {
    pub fn now() -> Procs {
        let mut sys = sysinfo::System::new();
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing().with_exe(sysinfo::UpdateKind::Always),
        );
        Procs { sys }
    }
    fn stem(name: &std::ffi::OsStr) -> String {
        let n = name.to_string_lossy().to_string();
        n.strip_suffix(".exe").or_else(|| n.strip_suffix(".EXE")).unwrap_or(&n).to_string()
    }
    pub fn any_named(&self, name: &str) -> bool {
        self.sys.processes().values().any(|p| Self::stem(p.name()).eq_ignore_ascii_case(name))
    }
    pub fn pids_named(&self, name: &str) -> Vec<u32> {
        self.sys.processes().iter().filter(|(_, p)| Self::stem(p.name()).eq_ignore_ascii_case(name)).map(|(pid, _)| pid.as_u32()).collect()
    }
    pub fn any_prefix(&self, pre: &str) -> bool {
        let pre = pre.to_lowercase();
        self.sys.processes().values().any(|p| Self::stem(p.name()).to_lowercase().starts_with(&pre))
    }
    pub fn runs_from(&self, dir: &str) -> bool {
        self.sys.processes().values().any(|p| p.exe().map(|e| data::under(&e.to_string_lossy(), dir)).unwrap_or(false))
    }
}

pub fn is_running(g: &Game, procs: &Procs) -> bool {
    let proc_ = g.proc_.as_deref().unwrap_or("");
    if proc_.is_empty() && g.steam.is_some() {
        return stores::steam::running_app() == g.steam.clone().unwrap_or_default();
    }
    if proc_.is_empty() && g.by_store() {
        return !g.dir.is_empty() && procs.runs_from(&g.dir);
    }
    if proc_.is_empty() {
        return false;
    }
    if proc_.contains('*') {
        return procs.any_prefix(&proc_.replace('*', ""));
    }
    procs.any_named(proc_)
}
/// the processes of a game (Engine.Processes): by its process name, or what runs from its folder
pub fn game_pids(g: &Game, procs: &Procs) -> std::collections::HashSet<u32> {
    let proc_ = g.proc_.as_deref().unwrap_or("");
    let mut s = std::collections::HashSet::new();
    for (pid, p) in procs.sys.processes() {
        let name = Procs::stem(p.name()).to_lowercase();
        let hit = if proc_.is_empty() {
            !g.dir.is_empty() && p.exe().map(|e| data::under(&e.to_string_lossy(), &g.dir)).unwrap_or(false)
        } else if proc_.contains('*') {
            name.starts_with(&proc_.replace('*', "").to_lowercase())
        } else {
            name == proc_.to_lowercase()
        };
        if hit {
            s.insert(pid.as_u32());
        }
    }
    s
}

pub fn start_playtime(g: &Game, play_dir: &str) {
    let tracker = paths().root.join("playtime-worker.ps1");
    if tracker.exists() {
        let _ = run_worker(
            &tracker.to_string_lossy(),
            &format!("-Id {} -Dir {} -Store {}", g.id, q(play_dir), q(&data::playtime::path().to_string_lossy())),
        );
    }
}
pub fn trim_logs() {
    let logs = &paths().logs;
    let _ = fs::create_dir_all(logs);
    let mut l: Vec<(std::time::SystemTime, std::path::PathBuf)> = fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "log").unwrap_or(false))
        .map(|e| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), e.path()))
        .collect();
    l.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in l.into_iter().skip(10) {
        let _ = fs::remove_file(p);
    }
}

/// One worker process and its log: every line is a JSON event (stage, text, step, progress, done)
pub struct WorkerRun {
    pub proc_: Option<Child>,
    pub log_path: String,
    pos: u64,
    partial: String,
    pub finished: bool,
}
pub enum Ev {
    Json(Obj),
    Text(String),
}
impl WorkerRun {
    pub fn new(log: String) -> WorkerRun {
        WorkerRun { proc_: None, log_path: log, pos: 0, partial: String::new(), finished: false }
    }
    pub fn read_events(&mut self) -> Vec<Ev> {
        let mut out = vec![];
        let Ok(mut f) = fs::File::open(&self.log_path) else { return out };
        if f.seek(SeekFrom::Start(self.pos)).is_err() {
            return out;
        }
        let mut buf = vec![];
        if f.read_to_end(&mut buf).is_err() || buf.is_empty() {
            return out;
        }
        self.pos += buf.len() as u64;
        let chunk = String::from_utf8_lossy(&buf).to_string();
        let all = format!("{}{}", self.partial, chunk);
        let lines: Vec<&str> = all.split('\n').collect();
        self.partial = lines.last().unwrap_or(&"").to_string();
        for l in &lines[..lines.len() - 1] {
            let l = l.trim().trim_start_matches('\u{feff}');
            if l.is_empty() {
                continue;
            }
            match json::parse(l) {
                Some(Value::Object(o)) => out.push(Ev::Json(o)),
                _ => out.push(Ev::Text(l.to_string())),
            }
        }
        out
    }
    pub fn exited(&mut self) -> bool {
        match self.proc_.as_mut() {
            None => true,
            Some(c) => !matches!(c.try_wait(), Ok(None)),
        }
    }
}
