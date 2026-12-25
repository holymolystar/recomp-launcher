// What the launcher keeps and fetches about you and your games (Mail.cs, Board.cs, FriendList.cs, Discord.cs,
// Weather.cs, Achievements.cs, News.cs, Music.cs, PortWatch.cs, SelfUpdate.cs). The same files as Cove.exe:
// mail.json, board.json, portwatch.json; the same friends server and settings keys.
use crate::data::{paths, settings};
use crate::json::{self, Obj};
use chrono::{DateTime, Local, TimeZone};
use serde_json::{json, Value};
use std::sync::Mutex;

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().user_agent("Cove").timeout(std::time::Duration::from_secs(20)).build()
}
pub fn get_json(url: &str) -> Result<Value, String> {
    let r = agent().get(url).call().map_err(|e| e.to_string())?;
    let s = crate::tv::read_text(r)?;
    serde_json::from_str(&s).map_err(|e| e.to_string())
}
pub fn get_text(url: &str) -> Result<String, String> {
    agent().get(url).set("Accept", if url.contains("raw.githubusercontent") { "*/*" } else { "application/vnd.github+json" }).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())
}
fn parse_time(s: &str) -> Option<DateTime<Local>> {
    DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Local))
        .ok()
        .or_else(|| chrono::NaiveDateTime::parse_from_str(&s[..s.len().min(19)], "%Y-%m-%dT%H:%M:%S").ok().and_then(|n| Local.from_local_datetime(&n).single()))
}
fn now_o() -> String {
    crate::data::iso7(&Local::now())
}

// ---------- Mail ----------
#[derive(Clone)]
pub struct Letter {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub game: String,
    pub when: Option<DateTime<Local>>,
    pub read: bool,
}
pub mod mail {
    use super::*;
    static ALL: Mutex<Option<Vec<Letter>>> = Mutex::new(None);
    fn file() -> std::path::PathBuf {
        paths().root.join("mail.json")
    }
    fn with<R>(f: impl FnOnce(&mut Vec<Letter>) -> R) -> R {
        let mut g = ALL.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            let d = json::read_file(&file());
            let l = json::arr(d.as_ref(), "Mail")
                .into_iter()
                .map(|o| Letter {
                    key: json::str_(Some(o), "Key").unwrap_or_default(),
                    kind: json::str_(Some(o), "Kind").unwrap_or_default(),
                    title: json::str_(Some(o), "Title").unwrap_or_default(),
                    text: json::str_(Some(o), "Text").unwrap_or_default(),
                    game: json::str_(Some(o), "Game").unwrap_or_default(),
                    when: json::str_(Some(o), "When").and_then(|s| parse_time(&s)),
                    read: json::bool_(Some(o), "Read"),
                })
                .collect();
            *g = Some(l);
        }
        f(g.as_mut().unwrap())
    }
    fn save(l: &[Letter]) {
        let list: Vec<Value> = l
            .iter()
            .take(100)
            .map(|x| json!({"Key": x.key, "Kind": x.kind, "Title": x.title, "Text": x.text, "Game": x.game, "When": x.when.map(|w| crate::data::iso7(&w)).unwrap_or_default(), "Read": x.read}))
            .collect();
        let mut o = Obj::new();
        o.insert("Mail".into(), Value::Array(list));
        let _ = json::write_file(&file(), &o);
    }
    pub fn all() -> Vec<Letter> {
        with(|l| l.clone())
    }
    /// a letter, once: the same key never comes twice
    pub fn add(key: &str, kind: &str, title: &str, text: &str, game: &str) {
        with(|l| {
            if l.iter().any(|x| x.key == key) {
                return;
            }
            l.insert(0, Letter { key: key.into(), kind: kind.into(), title: title.into(), text: text.into(), game: game.into(), when: Some(Local::now()), read: false });
            save(l);
        })
    }
    pub fn has(key: &str) -> bool {
        with(|l| l.iter().any(|x| x.key == key))
    }
    pub fn unread() -> usize {
        with(|l| l.iter().filter(|x| !x.read).count())
    }
    pub fn mark_read(key: &str) {
        with(|l| {
            if let Some(x) = l.iter_mut().find(|x| x.key == key && !x.read) {
                x.read = true;
                save(l);
            }
        })
    }
    pub fn mark_all_read() {
        with(|l| {
            l.iter_mut().for_each(|x| x.read = true);
            save(l);
        })
    }
    pub fn delete(key: &str) {
        with(|l| {
            l.retain(|x| x.key != key);
            save(l);
        })
    }
}
pub const MILESTONES: [i32; 8] = [1, 5, 10, 25, 50, 100, 250, 500];

/// For a game with "Watch" in games.json: once a day, from its GitHub page, whether it's playable yet, its changes in
/// the last day and whether a release has a Windows download. (kind, title, text)
pub fn watch_letter(name: &str, repo: &str) -> Result<[String; 3], String> {
    let api = format!("https://api.github.com/repos/{}", repo);
    let info: Value = serde_json::from_str(&get_text(&api)?).map_err(|e| e.to_string())?;
    let branch = info.get("default_branch").and_then(|v| v.as_str()).unwrap_or("main").to_string();
    let mut playable = None;
    if let Ok(readme) = get_text(&format!("https://raw.githubusercontent.com/{}/{}/README.md", repo, branch)) {
        let re = regex::Regex::new(r"(?i)\b(boot\w*|playable)\b").unwrap();
        for line in readme.lines() {
            if !line.trim_start().starts_with('|') || !re.is_match(line) {
                continue;
            }
            if line.contains('\u{2705}') {
                playable = Some("yes");
                break;
            }
            if line.contains('\u{274C}') {
                playable = Some("no");
                break;
            }
            if line.contains('\u{26A0}') || line.contains('\u{1F536}') {
                playable = Some("partly");
                break;
            }
        }
    }
    let (mut changes, mut newest) = (0usize, None::<String>);
    let since = (chrono::Utc::now() - chrono::Duration::days(1)).format("%Y-%m-%dT%H:%M:%SZ");
    if let Ok(t) = get_text(&format!("{}/commits?per_page=100&since={}", api, since)) {
        if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&t) {
            changes = list.len();
            for x in &list {
                let m = x.pointer("/commit/message").and_then(|v| v.as_str()).unwrap_or("").lines().next().unwrap_or("").trim().to_string();
                if !m.is_empty() && !m.starts_with("Merge ") {
                    newest = Some(m);
                    break;
                }
            }
        }
    }
    let mut download = None;
    if let Ok(t) = get_text(&format!("{}/releases?per_page=5", api)) {
        let win = regex::Regex::new(r"(?i)win|\.exe$|x64").unwrap();
        if let Ok(Value::Array(rels)) = serde_json::from_str::<Value>(&t) {
            for rel in &rels {
                let any = rel.get("assets").and_then(|a| a.as_array()).map(|a| a.iter().any(|x| win.is_match(x.get("name").and_then(|n| n.as_str()).unwrap_or("")))).unwrap_or(false);
                if any {
                    download = rel.get("tag_name").and_then(|v| v.as_str()).map(String::from);
                    break;
                }
            }
        }
    }
    let short = repo.split('/').nth(1).unwrap_or(repo);
    let n = format!("{} ({})", name, short);
    let title = match (&download, playable) {
        (Some(d), _) => format!("{}: a Windows download is out ({})", n, d),
        (None, Some("yes")) => format!("{} is playable!", n),
        (None, Some("partly")) => format!("{}: partly working, not done yet", n),
        _ => format!("{}: not done yet", n),
    };
    let mut text = String::new();
    text += match playable {
        Some("yes") => "Its status says it's playable. ",
        Some("no") => "Its status says it can't be played yet. ",
        Some("partly") => "Its status says parts work, but it isn't playable start to finish yet. ",
        _ => "",
    };
    text += if download.is_some() { "There's a release with a Windows download: open the game page to install it. " } else { "No Windows download yet. " };
    if changes == 0 {
        text += "No changes in the last day.";
    } else {
        let nw = newest.map(|m| if m.chars().count() > 120 { format!("{}...", m.chars().take(117).collect::<String>()) } else { m }).unwrap_or_default();
        text += &format!("{}{} in the last day; the newest: \"{}\".", changes, if changes >= 100 { "+ changes" } else if changes == 1 { " change" } else { " changes" }, nw);
    }
    let stars = info.get("stargazers_count").and_then(|v| v.as_f64()).unwrap_or(0.0);
    if stars > 0.0 {
        text += &format!(" {} people follow it.", thousands(stars as u64));
    }
    Ok([if download.is_some() || playable == Some("yes") { "update".into() } else { "system".into() }, title, text])
}
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ---------- the message board: a diary the launcher keeps, and notes ----------
#[derive(Clone)]
pub struct Entry {
    pub when: DateTime<Local>,
    pub profile: String,
    pub kind: String,
    pub game: String,
    pub text: String,
    pub secs: f64,
}
pub mod board {
    use super::*;
    static ALL: Mutex<Option<Vec<Entry>>> = Mutex::new(None);
    fn file() -> std::path::PathBuf {
        paths().root.join("board.json")
    }
    fn with<R>(f: impl FnOnce(&mut Vec<Entry>) -> R) -> R {
        let mut g = ALL.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            let text = std::fs::read_to_string(file()).unwrap_or_else(|_| "[]".into());
            let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or(Value::Array(vec![]));
            let l = v
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|o| o.as_object())
                        .filter_map(|o| {
                            Some(Entry {
                                when: parse_time(&json::str_(Some(o), "when")?)?,
                                profile: json::str_(Some(o), "profile").unwrap_or_default(),
                                kind: json::str_(Some(o), "kind").unwrap_or_default(),
                                game: json::str_(Some(o), "game").unwrap_or_default(),
                                text: json::str_(Some(o), "text").unwrap_or_default(),
                                secs: json::num(Some(o), "secs"),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            *g = Some(l);
        }
        f(g.as_mut().unwrap())
    }
    pub fn all() -> Vec<Entry> {
        with(|l| l.clone())
    }
    pub fn add(kind: &str, profile: &str, game: &str, text: &str, secs: f64) {
        with(|l| {
            l.push(Entry { when: Local::now(), profile: profile.into(), kind: kind.into(), game: game.into(), text: text.into(), secs });
            while l.len() > 2000 {
                l.remove(0);
            }
            let list: Vec<Value> = l.iter().map(|e| json!({"when": crate::data::iso7(&e.when), "profile": e.profile, "kind": e.kind, "game": e.game, "text": e.text, "secs": e.secs})).collect();
            let _ = std::fs::write(file(), serde_json::to_string(&Value::Array(list)).unwrap_or_default());
        })
    }
    /// a profile's play time on each of the last 7 days (oldest first)
    pub fn week(profile: &str) -> [f64; 7] {
        let mut r = [0.0; 7];
        let today = Local::now().date_naive();
        for e in all().iter().filter(|x| x.kind == "play" && x.profile == profile) {
            let ago = (today - e.when.date_naive()).num_days();
            if (0..7).contains(&ago) {
                r[6 - ago as usize] += e.secs;
            }
        }
        r
    }
}
pub fn _now() -> String {
    now_o()
}

// ---------- Friends: the launcher's own, through its small server ----------
#[derive(Clone, Default)]
pub struct Friend {
    pub id: String,
    pub code: String,
    pub name: String,
    pub look: String,
    pub playing: Option<String>,
    pub online: bool,
    pub since: Option<DateTime<Local>>,
    pub seen: Option<DateTime<Local>>,
}
pub struct Me {
    pub profile: String,
    pub name: String,
    pub look: String,
}
pub mod friends {
    use super::*;
    /// the friends server's address: friends-server.txt next to games.json (the installer brings it; the source doesn't)
    fn server() -> Option<String> {
        let s = std::fs::read_to_string(crate::data::paths().root.join("friends-server.txt")).ok()?;
        let s = s.trim_start_matches('\u{feff}').trim().trim_end_matches('/').to_string();
        s.starts_with("https://").then_some(s)
    }
    fn key(what: &str, profile: &str) -> String {
        format!("Friend{}:{}", what, profile)
    }
    pub fn my_code(profile: &str) -> Option<String> {
        Some(settings::get(&key("Code", profile))).filter(|s| !s.is_empty())
    }
    fn post(path: &str, body: Value, auth: Option<&str>) -> Result<Obj, String> {
        let server = server().ok_or("There's no friends server: put its address in friends-server.txt, next to Cove.")?;
        let mut r = agent().post(&format!("{}{}", server, path)).set("Content-Type", "application/json");
        if let Some(a) = auth {
            r = r.set("Authorization", &format!("Bearer {}", a));
        }
        let text = match r.send_string(&body.to_string()) {
            Ok(x) => x.into_string().map_err(|e| e.to_string())?,
            // the server's own message ("No one has that code.") when it sent one
            Err(ureq::Error::Status(_, resp)) => resp.into_string().map_err(|e| e.to_string())?,
            Err(e) => return Err(e.to_string()),
        };
        serde_json::from_str::<Value>(&text).ok().and_then(|v| v.as_object().cloned()).ok_or_else(|| "The friends server didn't answer.".to_string())
    }
    fn auth(profile: &str) -> String {
        format!("{}:{}", settings::get(&key("Id", profile)), settings::get(&key("Secret", profile)))
    }
    /// this profile's code, made the first time (on the server)
    pub fn ensure(me: &Me) -> Result<(), String> {
        if my_code(&me.profile).is_some() && !settings::get(&key("Secret", &me.profile)).is_empty() {
            return Ok(());
        }
        let r = post("/register", json!({"name": me.name, "look": me.look}), None)?;
        let code = json::str_(Some(&r), "code").ok_or("The friends server didn't answer.")?;
        settings::set(&key("Id", &me.profile), &json::str_(Some(&r), "id").unwrap_or_default());
        settings::set(&key("Secret", &me.profile), &json::str_(Some(&r), "secret").unwrap_or_default());
        settings::set(&key("Code", &me.profile), &code);
        settings::save();
        Ok(())
    }
    pub fn presence(me: &Me, playing: Option<&str>) -> Result<(), String> {
        ensure(me)?;
        let share = settings::get("FriendsShare") != "off";
        post("/me", json!({"name": me.name, "look": me.look, "playing": if share { playing } else { None }, "share": share}), Some(&auth(&me.profile)))?;
        Ok(())
    }
    fn from_ms(ms: f64) -> Option<DateTime<Local>> {
        (ms > 0.0).then(|| Local.timestamp_millis_opt(ms as i64).single()).flatten()
    }
    pub fn list(me: &Me) -> Result<(Vec<Friend>, Vec<Friend>, Vec<Friend>), String> {
        ensure(me)?;
        let r = post("/list", json!({}), Some(&auth(&me.profile)))?;
        let read = |k: &str| -> Vec<Friend> {
            json::arr(Some(&r), k)
                .into_iter()
                .map(|d| Friend {
                    id: json::str_(Some(d), "id").unwrap_or_default(),
                    code: json::str_(Some(d), "code").unwrap_or_default(),
                    name: json::str_(Some(d), "name").unwrap_or_default(),
                    look: json::str_(Some(d), "look").unwrap_or_default(),
                    playing: json::str_(Some(d), "playing").filter(|s| !s.is_empty()),
                    online: json::bool_(Some(d), "online"),
                    since: from_ms(json::num(Some(d), "since")),
                    seen: from_ms(json::num(Some(d), "seen")),
                })
                .collect()
        };
        Ok((read("friends"), read("incoming"), read("outgoing")))
    }
    /// (state, name), or the server's message
    pub fn add(me: &Me, code: &str) -> Result<(String, String), String> {
        ensure(me)?;
        let r = post("/add", json!({"code": code}), Some(&auth(&me.profile)))?;
        if let Some(e) = json::str_(Some(&r), "error") {
            return Err(e);
        }
        Ok((json::str_(Some(&r), "state").unwrap_or_default(), json::str_(Some(&r), "name").unwrap_or_default()))
    }
    pub fn accept(me: &Me, id: &str) -> Result<(), String> {
        post("/accept", json!({"id": id}), Some(&auth(&me.profile))).map(|_| ())
    }
    pub fn remove(me: &Me, id: &str) -> Result<(), String> {
        post("/remove", json!({"id": id}), Some(&auth(&me.profile))).map(|_| ())
    }
}

// ---------- Discord status: over Discord's local pipe, from an application of your own ----------
pub mod discord {
    use super::*;
    use std::io::{Read, Write};
    static PIPE: Mutex<Option<std::fs::File>> = Mutex::new(None);
    fn send(p: &mut std::fs::File, op: u32, payload: &Value) -> std::io::Result<()> {
        let body = payload.to_string().into_bytes();
        let mut f = Vec::with_capacity(8 + body.len());
        f.extend_from_slice(&op.to_le_bytes());
        f.extend_from_slice(&(body.len() as u32).to_le_bytes());
        f.extend_from_slice(&body);
        p.write_all(&f)?;
        p.flush()
    }
    fn receive(p: &mut std::fs::File) -> Option<String> {
        let mut head = [0u8; 8];
        p.read_exact(&mut head).ok()?;
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        if len > 1 << 20 {
            return None;
        }
        let mut b = vec![0u8; len];
        p.read_exact(&mut b).ok()?;
        String::from_utf8(b).ok()
    }
    fn connect(app: &str, g: &mut Option<std::fs::File>) -> bool {
        if g.is_some() {
            return true;
        }
        for i in 0..10 {
            if let Ok(mut p) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{}", i)) {
                if send(&mut p, 0, &json!({"v": 1, "client_id": app})).is_ok() && receive(&mut p).map(|h| h.contains("READY")).unwrap_or(false) {
                    *g = Some(p);
                    return true;
                }
            }
        }
        false
    }
    fn nonce() -> String {
        format!("{:x}{:x}", std::process::id(), Local::now().timestamp_nanos_opt().unwrap_or(0))
    }
    pub fn playing(name: String, image: Option<String>, from: String, since_unix: i64) {
        let app = settings::get("DiscordAppId").trim().to_string();
        if app.is_empty() {
            return;
        }
        std::thread::spawn(move || {
            let mut g = PIPE.lock().unwrap_or_else(|e| e.into_inner());
            if !connect(&app, &mut g) {
                return;
            }
            let mut assets = json!({"large_text": name});
            if let Some(i) = image {
                assets["large_image"] = Value::String(i);
            }
            let activity = json!({"details": name, "state": from, "timestamps": {"start": since_unix}, "assets": assets});
            let p = g.as_mut().unwrap();
            let ok = send(p, 1, &json!({"cmd": "SET_ACTIVITY", "nonce": nonce(), "args": {"pid": std::process::id(), "activity": activity}})).is_ok() && receive(p).is_some();
            if !ok {
                *g = None;
            }
        });
    }
    pub fn clear() {
        std::thread::spawn(|| {
            let mut g = PIPE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p) = g.as_mut() {
                let _ = send(p, 1, &json!({"cmd": "SET_ACTIVITY", "nonce": nonce(), "args": {"pid": std::process::id()}}));
                let _ = receive(p);
            }
            *g = None;
        });
    }
}

// ---------- Weather by the clock: Open-Meteo, no account ----------
pub fn weather_sign(code: i32) -> &'static str {
    match code {
        0 => "\u{2600}",
        1 | 2 => "\u{26C5}",
        3 => "\u{2601}",
        45 | 48 => "\u{1F32B}",
        c if c >= 95 => "\u{26C8}",
        c if (71..=77).contains(&c) || c == 85 || c == 86 => "\u{2744}",
        _ => "\u{1F327}",
    }
}
pub fn weather_words(code: i32) -> &'static str {
    match code {
        0 => "Clear",
        1 | 2 => "Partly cloudy",
        3 => "Cloudy",
        45 | 48 => "Fog",
        c if c >= 95 => "Thunderstorms",
        c if (71..=77).contains(&c) || c == 85 || c == 86 => "Snow",
        c if c >= 80 => "Showers",
        _ => "Rain",
    }
}
/// (the text by the clock, the words when you point at it)
pub fn weather(town: &str, fahrenheit: bool) -> Option<(String, String)> {
    let enc = |s: &str| s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{:02X}", b) }).collect::<String>();
    let geo = get_json(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&name={}", enc(town))).ok()?;
    let place = geo.get("results")?.as_array()?.first()?.clone();
    let (lat, lon) = (place.get("latitude")?.as_f64()?, place.get("longitude")?.as_f64()?);
    let w = get_json(&format!(
        "https://api.open-meteo.com/v1/forecast?current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto{}&latitude={}&longitude={}",
        if fahrenheit { "&temperature_unit=fahrenheit" } else { "" },
        lat,
        lon
    ))
    .ok()?;
    let cur = w.get("current")?;
    let code = cur.get("weather_code")?.as_f64()? as i32;
    let t = cur.get("temperature_2m")?.as_f64()?.round();
    let text = format!("{}  {}\u{b0}", weather_sign(code), t);
    let hi = w.pointer("/daily/temperature_2m_max/0").and_then(|v| v.as_f64());
    let lo = w.pointer("/daily/temperature_2m_min/0").and_then(|v| v.as_f64());
    let name = place.get("name").and_then(|v| v.as_str()).unwrap_or(town);
    let tip = match (hi, lo) {
        (Some(h), Some(l)) => format!("{}: {}, today {}\u{b0} to {}\u{b0}", name, weather_words(code), l.round(), h.round()),
        _ => format!("{}: {}", name, weather_words(code)),
    };
    Some((text, tip))
}

// ---------- a Steam game's achievements ----------
#[derive(Clone, Default)]
pub struct Achievement {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub icon: String,
    pub done: bool,
    pub hidden: bool,
    pub when: Option<DateTime<Local>>,
    pub rare: f64,
}
fn from_unix(t: f64) -> Option<DateTime<Local>> {
    (t > 0.0).then(|| Local.timestamp_opt(t as i64, 0).single()).flatten()
}
/// what Steam keeps on this PC: part of the list, and (total, unlocked)
pub fn achievements_local(appid: &str) -> (Vec<Achievement>, i32, i32) {
    let mut l: Vec<Achievement> = vec![];
    let (mut total, mut done) = (0, 0);
    let Some(dir) = crate::stores::steam::user_config_dir() else { return (l, 0, 0) };
    let Ok(text) = std::fs::read_to_string(dir.join("librarycache").join(format!("{}.json", appid))) else { return (l, 0, 0) };
    let Ok(Value::Array(root)) = serde_json::from_str::<Value>(&text) else { return (l, 0, 0) };
    for pair in root.iter().filter_map(|p| p.as_array()) {
        if pair.len() < 2 || pair[0].as_str() != Some("achievements") {
            continue;
        }
        let Some(data) = pair[1].get("data") else { continue };
        total = data.get("nTotal").and_then(|v| v.as_f64()).unwrap_or(0.0) as i32;
        done = data.get("nAchieved").and_then(|v| v.as_f64()).unwrap_or(0.0) as i32;
        for key in ["vecHighlight", "vecAchievedHidden", "vecUnachieved"] {
            for a in data.get(key).and_then(|v| v.as_array()).into_iter().flatten() {
                let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let x = Achievement {
                    id: s("strID"),
                    name: s("strName"),
                    desc: s("strDescription"),
                    icon: s("strImage"),
                    done: a.get("bAchieved").and_then(|v| v.as_bool()).unwrap_or(false),
                    hidden: a.get("bHidden").and_then(|v| v.as_bool()).unwrap_or(false),
                    when: from_unix(a.get("rtUnlocked").and_then(|v| v.as_f64()).unwrap_or(0.0)),
                    rare: a.get("flAchieved").and_then(|v| v.as_f64()).unwrap_or(-1.0),
                };
                if !l.iter().any(|y| y.id == x.id) {
                    l.push(x);
                }
            }
        }
    }
    (l, total, done)
}
/// all of them, from Steam's Web API (needs the key)
pub fn achievements_web(appid: &str, key: &str) -> Result<Vec<Achievement>, String> {
    let me = crate::stores::steam::my_id().ok_or("Steam isn't set up on this PC.")?;
    let schema = get_json(&format!("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2/?l=english&key={}&appid={}", key, appid))?;
    let mut list: Vec<Achievement> = schema
        .pointer("/game/availableGameStats/achievements")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|a| {
            let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            Achievement { id: s("name"), name: s("displayName"), desc: s("description"), icon: s("icon"), hidden: a.get("hidden").and_then(|v| v.as_f64()).unwrap_or(0.0) > 0.0, rare: -1.0, ..Default::default() }
        })
        .collect();
    let mine = get_json(&format!("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/?key={}&steamid={}&appid={}", key, me, appid))?;
    for a in mine.pointer("/playerstats/achievements").and_then(|v| v.as_array()).into_iter().flatten() {
        let id = a.get("apiname").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(x) = list.iter_mut().find(|y| y.id == id) {
            x.done = a.get("achieved").and_then(|v| v.as_f64()).unwrap_or(0.0) > 0.0;
            x.when = from_unix(a.get("unlocktime").and_then(|v| v.as_f64()).unwrap_or(0.0));
        }
    }
    if let Ok(rare) = get_json(&format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={}", appid)) {
        for a in rare.pointer("/achievementpercentages/achievements").and_then(|v| v.as_array()).into_iter().flatten() {
            let id = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let p = a.get("percent").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
            if let (Some(x), Some(p)) = (list.iter_mut().find(|y| y.id == id), p) {
                x.rare = p;
            }
        }
    }
    Ok(list)
}

// ---------- News: a Steam game's own news ----------
#[derive(Clone)]
pub struct NewsItem {
    pub game: usize,
    pub when: Option<DateTime<Local>>,
    pub title: String,
    pub text: String,
    pub url: String,
}
pub fn plain(s: &str, max: usize) -> String {
    let a = regex::Regex::new(r"\[/?[a-z0-9]+[^\]]*\]|<[^>]+>|[#*_`>]+").unwrap().replace_all(s, " ");
    let b = regex::Regex::new(r"\s+").unwrap().replace_all(&a, " ").trim().to_string();
    if b.chars().count() > max { format!("{}\u{2026}", b.chars().take(max - 1).collect::<String>().trim_end()) } else { b }
}
pub fn steam_news(game: usize, appid: &str) -> Vec<NewsItem> {
    let Ok(d) = get_json(&format!("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?count=3&maxlength=400&format=json&appid={}", appid)) else { return vec![] };
    d.pointer("/appnews/newsitems")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .map(|n| NewsItem {
            game,
            title: n.get("title").and_then(|v| v.as_str()).unwrap_or("").into(),
            text: plain(n.get("contents").and_then(|v| v.as_str()).unwrap_or(""), 220),
            url: n.get("url").and_then(|v| v.as_str()).unwrap_or("").into(),
            when: from_unix(n.get("date").and_then(|v| v.as_f64()).unwrap_or(0.0)),
        })
        .collect()
}

// ---------- the music playing: Spotify's window title, and the media keys ----------
pub mod music {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    /// (song, artist, paused) while Spotify runs
    pub fn spotify() -> Option<(String, String, bool)> {
        let pids: std::collections::HashSet<u32> = {
            let mut s = sysinfo::System::new();
            s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            s.processes().iter().filter(|(_, p)| p.name().to_string_lossy().eq_ignore_ascii_case("Spotify.exe")).map(|(pid, _)| pid.as_u32()).collect()
        };
        if pids.is_empty() {
            return None;
        }
        struct Find {
            pids: std::collections::HashSet<u32>,
            title: Option<String>,
        }
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            let f = &mut *(l as *mut Find);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if f.pids.contains(&pid) {
                let mut buf = [0u16; 512];
                let n = GetWindowTextW(h, buf.as_mut_ptr(), 512);
                if n > 0 {
                    let t = String::from_utf16_lossy(&buf[..n as usize]);
                    if t.contains(" - ") || t.starts_with("Spotify") {
                        f.title = Some(t);
                        return 0;
                    }
                }
            }
            1
        }
        let mut f = Find { pids, title: None };
        unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
        let t = f.title?;
        match t.split_once(" - ") {
            Some((artist, song)) => Some((song.to_string(), artist.to_string(), false)),
            None => Some((String::new(), String::new(), true)),
        }
    }
    /// the windows' titles of the programs named (lower-case exe names), as (exe, title)
    fn titles(exes: &[&str]) -> Vec<(String, String)> {
        let pids: std::collections::HashMap<u32, String> = {
            let mut s = sysinfo::System::new();
            s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            s.processes()
                .iter()
                .filter_map(|(pid, p)| {
                    let n = p.name().to_string_lossy().to_lowercase();
                    exes.contains(&n.as_str()).then(|| (pid.as_u32(), n))
                })
                .collect()
        };
        if pids.is_empty() {
            return vec![];
        }
        struct Find {
            pids: std::collections::HashMap<u32, String>,
            found: Vec<(String, String)>,
        }
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
            let f = &mut *(l as *mut Find);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if let Some(n) = f.pids.get(&pid) {
                if IsWindowVisible(h) != 0 {
                    let mut buf = [0u16; 512];
                    let k = GetWindowTextW(h, buf.as_mut_ptr(), 512);
                    if k > 0 {
                        f.found.push((n.clone(), String::from_utf16_lossy(&buf[..k as usize])));
                    }
                }
            }
            1
        }
        let mut f = Find { pids, found: vec![] };
        unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
        f.found
    }
    /// the song playing now in a music app this knows (Spotify first): (app, song, artist, paused), None when none is
    /// open. Each shows the song in its window title ("Artist - Song" before its own name); only its name: stopped.
    pub fn now_playing() -> Option<(String, String, String, bool)> {
        if let Some((song, artist, paused)) = spotify() {
            return Some(("Spotify".into(), song, artist, paused));
        }
        // process, what follows the song in its title, the app's name
        const OTHERS: [(&str, &str, &str); 8] = [
            ("vlc.exe", " - VLC media player", "VLC"),
            ("foobar2000.exe", "[foobar2000]", "foobar2000"),
            ("musicbee.exe", " - MusicBee", "MusicBee"),
            ("aimp.exe", "", "AIMP"),
            ("itunes.exe", "", "iTunes"),
            ("applemusic.exe", "", "Apple Music"),
            ("deezer.exe", "", "Deezer"),
            ("tidal.exe", "", "TIDAL"),
        ];
        let found = titles(&OTHERS.iter().map(|o| o.0).collect::<Vec<_>>());
        for (exe, tail, app) in OTHERS {
            let Some((_, t)) = found.iter().find(|(n, _)| n == exe) else { continue };
            let t = t.trim_end();
            if tail.is_empty() || !t.to_lowercase().ends_with(&tail.trim().to_lowercase()) {
                return Some((app.into(), String::new(), String::new(), false));
            }
            let t = t[..t.len() - tail.trim().len()].trim_end_matches([' ', '-']);
            return Some(match t.split_once(" - ") {
                Some((a, s)) => (app.into(), s.to_string(), a.to_string(), false),
                None => (app.into(), t.to_string(), String::new(), false),
            });
        }
        None
    }
    /// what's playing, looked up at most once a second in the background (the menu reads it each frame)
    pub fn cached() -> Option<(String, String, String, bool)> {
        use std::sync::Mutex;
        static NOW: Mutex<(Option<std::time::Instant>, Option<(String, String, String, bool)>, bool)> = Mutex::new((None, None, false));
        let mut n = NOW.lock().unwrap_or_else(|e| e.into_inner());
        if !n.2 && n.0.map(|t| t.elapsed().as_millis() > 1000).unwrap_or(true) {
            n.2 = true;
            std::thread::spawn(|| {
                let v = now_playing();
                let mut n = NOW.lock().unwrap_or_else(|e| e.into_inner());
                *n = (Some(std::time::Instant::now()), v, false);
            });
        }
        n.1.clone()
    }
    fn key(vk: u16) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
        unsafe {
            let mut i: [INPUT; 2] = std::mem::zeroed();
            i[0].r#type = INPUT_KEYBOARD;
            i[0].Anonymous.ki.wVk = vk;
            i[0].Anonymous.ki.dwFlags = KEYEVENTF_EXTENDEDKEY;
            i[1] = i[0];
            i[1].Anonymous.ki.dwFlags = KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP;
            SendInput(2, i.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }
    pub fn toggle() {
        key(0xB3);
    }
    pub fn next() {
        key(0xB0);
    }
    pub fn prev() {
        key(0xB1);
    }
}

// ---------- what the window keeps of all this ----------
pub type FriendLists = (Vec<Friend>, Vec<Friend>, Vec<Friend>);
#[derive(Default)]
pub struct State {
    pub friends: Option<FriendLists>,
    pub friends_note: Option<String>,
    pub news: std::collections::HashMap<String, Vec<NewsItem>>,
    pub news_loading: bool,
    /// when the friend list was last asked for, and whether the last note was good news
    pub friends_at: Option<std::time::Instant>,
    pub friends_ok: bool,
    /// the code being typed on the Friends page
    pub friend_code: String,
    pub weather: Option<(String, String)>,
    pub weather_for: String,
    pub weather_at: Option<std::time::Instant>,
    pub presence_at: Option<std::time::Instant>,
    pub mail_at: Option<std::time::Instant>,
    pub remote_at: Option<std::time::Instant>,
    pub remote_err: Option<String>,
    pub watch_day: String,
    pub watch_busy: bool,
    /// text boxes in Settings > Online
    pub edits: std::collections::HashMap<&'static str, String>,
    pub qr: Option<(String, eframe::egui::TextureHandle)>,
}

// ---------- the launcher's own updates (SelfUpdate.cs) ----------
pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LAUNCHER_REPO: &str = "holymolystar/recomp-launcher";
/// the newest release: tag, notes, page, and its installer
pub type Newest = (String, String, String, Option<crate::selfupdate::Setup>);
pub fn launcher_latest() -> Option<Newest> {
    let mut r = agent().get(&format!("https://api.github.com/repos/{}/releases/latest", LAUNCHER_REPO)).set("Accept", "application/vnd.github+json");
    let tok = settings::get("GitHubToken");
    if !tok.is_empty() {
        r = r.set("Authorization", &format!("Bearer {}", tok));
    }
    let v: Value = serde_json::from_str(&r.call().ok()?.into_string().ok()?).ok()?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some((s("tag_name"), s("body"), s("html_url"), crate::selfupdate::Setup::of(&v))).filter(|x| !x.0.is_empty())
}
pub fn launcher_newer(tag: &str) -> bool {
    match (crate::versions::parse(tag), crate::versions::parse(LAUNCHER_VERSION)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}
pub fn plain_notes(md: &str) -> String {
    let h = regex::Regex::new(r"^#+\s*").unwrap();
    let b = regex::Regex::new(r"^\s*[-*]\s+").unwrap();
    md.replace('\r', "")
        .lines()
        .map(|l| b.replace(&h.replace(l, "").replace("**", "").replace('`', ""), "\u{2022}  ").to_string())
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
