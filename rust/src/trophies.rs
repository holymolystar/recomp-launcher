// Achievements from three places:
//   Steam              the whole list, as Steam keeps it on this PC (appcache\stats: what there is to get, and what you
//                      have), so no key is needed; how rare each is comes from Steam's open statistics
//   RetroAchievements  the lists its community made for old console games, and what your account has of them (your own
//                      user name and web API key, Settings > Online). They unlock in emulators, not in a PC port.
//   Cove               a set of its own for every game, from its play time, the diary and your screenshots
use crate::app::{App, Msg};
use crate::data::{paths, playtime, settings, Game};
use crate::online::{board, get_json, Achievement};
use chrono::{DateTime, Local, NaiveDate, Timelike};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum From {
    Steam,
    Retro,
    Cove,
}
impl From {
    pub fn name(self) -> &'static str {
        match self {
            From::Steam => "Steam",
            From::Retro => "RetroAchievements",
            From::Cove => "Cove",
        }
    }
}
#[derive(Clone, Default)]
pub struct List {
    pub items: Vec<Achievement>,
    pub note: Option<String>,
    pub loading: bool,
}
impl List {
    pub fn got(&self) -> usize {
        self.items.iter().filter(|a| a.done).count()
    }
}
#[derive(Default)]
pub struct State {
    pub lists: HashMap<(String, From), (Instant, List)>,
    pub from: Option<From>,
}

// ---------- Steam's own files ----------
/// Valve's binary key-values
fn read_kv(b: &[u8]) -> Option<Value> {
    struct R<'a>(&'a [u8], usize);
    impl R<'_> {
        fn text(&mut self) -> Option<String> {
            let e = self.0.get(self.1..)?.iter().position(|c| *c == 0)? + self.1;
            let s = String::from_utf8_lossy(&self.0[self.1..e]).to_string();
            self.1 = e + 1;
            Some(s)
        }
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            let r = self.0.get(self.1..self.1 + N)?.try_into().ok()?;
            self.1 += N;
            Some(r)
        }
        fn object(&mut self, deep: usize) -> Option<Value> {
            let mut o = Map::new();
            while let Some(&t) = self.0.get(self.1) {
                self.1 += 1;
                if t == 8 || t == 11 || deep > 40 {
                    break;
                }
                let k = self.text()?;
                let v = match t {
                    0 => self.object(deep + 1)?,
                    1 => self.text()?.into(),
                    2 | 4 | 6 => i32::from_le_bytes(self.take()?).into(),
                    3 => (f32::from_le_bytes(self.take()?) as f64).into(),
                    7 | 10 => u64::from_le_bytes(self.take()?).into(),
                    _ => return None,
                };
                o.insert(k, v);
            }
            Some(Value::Object(o))
        }
    }
    R(b, 0).object(0)
}
fn number(v: Option<&Value>) -> i64 {
    v.and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)).or_else(|| x.as_str()?.trim().parse().ok())).unwrap_or(0)
}
/// the list out of the two files: what a game has, and what you have of it
fn read_steam(appid: &str, schema: &Value, mine: Option<&Value>) -> Vec<Achievement> {
    let mut l = vec![];
    let Some(stats) = schema.get(appid).and_then(|x| x.get("stats")).and_then(|x| x.as_object()) else { return l };
    for (n, s) in stats {
        let Some(bits) = s.get("bits").and_then(|x| x.as_object()) else { continue };
        let have = mine.and_then(|m| m.get("cache")?.get(n));
        let flags = number(have.and_then(|h| h.get("data"))) as i32 as u32;
        for (bit, a) in bits {
            let b = bit.parse::<u32>().unwrap_or(99);
            let d = a.get("display");
            let word = |k: &str| {
                let v = d.and_then(|d| d.get(k));
                v.and_then(|v| v.as_str()).or_else(|| v.and_then(|v| v.get("english")?.as_str())).unwrap_or("").trim().to_string()
            };
            let id = a.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if id.is_empty() || b > 31 {
                continue;
            }
            let done = flags >> b & 1 == 1;
            let icon = Some(word("icon")).filter(|i| !i.is_empty()).map(|i| format!("https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps/{}/{}", appid, i)).unwrap_or_default();
            let when = number(have.and_then(|h| h.get("AchievementTimes")?.get(bit)));
            l.push(Achievement {
                name: Some(word("name")).filter(|x| !x.is_empty()).unwrap_or_else(|| id.clone()),
                desc: word("desc"),
                icon,
                done,
                hidden: number(d.and_then(|d| d.get("hidden"))) != 0,
                when: if done && when > 0 { DateTime::from_timestamp(when, 0).map(|t| t.with_timezone(&Local)) } else { None },
                rare: -1.0,
                id,
            });
        }
    }
    l
}
fn steam_files(appid: &str) -> Option<Vec<Achievement>> {
    let dir = std::path::Path::new(&crate::stores::steam::root()).join("appcache").join("stats");
    let schema = read_kv(&std::fs::read(dir.join(format!("UserGameStatsSchema_{}.bin", appid))).ok()?)?;
    let user = crate::stores::steam::my_id()?.parse::<i64>().ok()? - 76561197960265728;
    let mine = std::fs::read(dir.join(format!("UserGameStats_{}_{}.bin", user, appid))).ok().and_then(|b| read_kv(&b));
    Some(read_steam(appid, &schema, mine.as_ref())).filter(|l| !l.is_empty())
}
/// everything Steam knows on this PC; the pieces its library shows when the whole list isn't there
fn steam_here(appid: &str) -> (Vec<Achievement>, bool) {
    let some = crate::online::achievements_local(appid).0;
    let Some(mut all) = steam_files(appid) else { return (some, false) };
    // its library may be a little ahead of the file
    for a in &mut all {
        if let Some(b) = some.iter().find(|b| b.id == a.id) {
            a.rare = b.rare;
            if b.done && !a.done {
                a.done = true;
                a.when = b.when;
            }
            if a.icon.is_empty() {
                a.icon = b.icon.clone();
            }
        }
    }
    (all, true)
}
fn rarity(appid: &str, l: &mut [Achievement]) {
    let Ok(v) = get_json(&format!("https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={}", appid)) else { return };
    for a in v.pointer("/achievementpercentages/achievements").and_then(|v| v.as_array()).into_iter().flatten() {
        let id = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let p = a.get("percent").and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        if let (Some(x), Some(p)) = (l.iter_mut().find(|y| y.id == id), p) {
            x.rare = p;
        }
    }
}

// ---------- RetroAchievements ----------
/// its number for a console
fn retro_console(platform: &str) -> Option<u32> {
    Some(match platform {
        "Genesis" => 1,
        "N64" => 2,
        "SNES" => 3,
        "Game Boy" => 4,
        "GBA" => 5,
        "GBC" => 6,
        "NES" => 7,
        "PS1" => 12,
        "GameCube" => 16,
        "NDS" => 18,
        "Wii" => 19,
        "PS2" => 21,
        "PSP" => 41,
        _ => return None,
    })
}
pub fn retro_set_up() -> bool {
    !settings::get("RetroUser").trim().is_empty() && !settings::get("RetroKey").trim().is_empty()
}
/// a title without what differs between lists: "Legend of Zelda, The: Majora's Mask" and "Majora's Mask" both end the same
fn plain_title(s: &str) -> String {
    let s = s.split(['(', '[']).next().unwrap_or(s).to_lowercase().replace('é', "e").replace('&', " and ");
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !matches!(*w, "the" | "version" | "s")).collect::<Vec<_>>().join(" ")
}
/// the game in a console's list: the same title, else the one title that ends with ours after a colon or a dash
fn retro_find(list: &[Value], name: &str) -> Option<i64> {
    let titles: Vec<(i64, &str)> = list.iter().filter_map(|x| Some((number(x.get("ID")), x.get("Title")?.as_str()?))).filter(|x| !x.1.starts_with('~')).collect();
    let want = plain_title(name);
    // one entry can have more names: "Pocket Monsters Red | Pokémon Red"
    let names = |t: &str| t.split('|').map(|x| x.trim().to_string()).collect::<Vec<_>>();
    if let Some(x) = titles.iter().find(|x| names(x.1).iter().any(|n| plain_title(n) == want)) {
        return Some(x.0);
    }
    let ends: Vec<i64> = titles.iter().filter(|x| names(x.1).iter().any(|n| n.split_once(": ").or_else(|| n.split_once(" - ")).map(|p| plain_title(p.1) == want).unwrap_or(false))).map(|x| x.0).collect();
    (ends.len() == 1).then(|| ends[0])
}
fn read_retro(v: &Value) -> Vec<Achievement> {
    let players = number(v.get("NumDistinctPlayers")) as f64;
    let mut l: Vec<(i64, Achievement)> = v
        .get("Achievements")
        .and_then(|a| a.as_object())
        .into_iter()
        .flatten()
        .map(|(id, a)| {
            let s = |k: &str| a.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let earned = Some(s("DateEarned")).filter(|d| !d.is_empty()).unwrap_or_else(|| s("DateEarnedHardcore"));
            let when = chrono::NaiveDateTime::parse_from_str(&earned, "%Y-%m-%d %H:%M:%S").ok().map(|d| d.and_utc().with_timezone(&Local));
            let rare = if players > 0.0 { 100.0 * number(a.get("NumAwarded")) as f64 / players } else { -1.0 };
            let icon = Some(s("BadgeName")).filter(|b| !b.is_empty() && b.chars().all(|c| c.is_alphanumeric())).map(|b| format!("https://media.retroachievements.org/Badge/{}.png", b)).unwrap_or_default();
            (number(a.get("DisplayOrder")), Achievement { id: id.clone(), name: s("Title"), desc: s("Description"), icon, done: !earned.is_empty(), hidden: false, when, rare })
        })
        .collect();
    l.sort_by_key(|x| x.0);
    l.into_iter().map(|x| x.1).collect()
}
fn retro(platform: &str, name: &str) -> Result<Vec<Achievement>, String> {
    let (user, key) = (settings::get("RetroUser").trim().to_string(), settings::get("RetroKey").trim().to_string());
    let con = retro_console(platform).ok_or("RetroAchievements hasn't got this console.")?;
    // the key is in the link, so a fault's own text (with the link in it) is never shown
    let ask = |what: &str, more: String| {
        get_json(&format!("https://retroachievements.org/API/{}.php?y={}&{}", what, urlencoding::encode(&key), more)).map_err(|e| {
            if e.contains("401") { "RetroAchievements didn't accept the key. Check it in Settings > Online.".to_string() } else { "RetroAchievements can't be reached right now.".to_string() }
        })
    };
    // a console's list is large and hardly changes: kept for two weeks
    let f = paths().root.join("cache").join("retro").join(format!("{}.json", con));
    let fresh = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|a| a.as_secs() < 14 * 86400).unwrap_or(false);
    let kept = if fresh { std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) } else { None };
    let list = match kept {
        Some(v) => v,
        None => {
            let v = ask("API_GetGameList", format!("i={}&f=1", con))?;
            if v.as_array().map(|a| !a.is_empty()).unwrap_or(false) {
                let _ = std::fs::create_dir_all(f.parent().unwrap());
                let _ = std::fs::write(&f, v.to_string());
            }
            v
        }
    };
    let id = retro_find(list.as_array().map(|a| a.as_slice()).unwrap_or(&[]), name).ok_or("RetroAchievements has no list for this game.")?;
    Ok(read_retro(&ask("API_GetGameInfoAndUserProgress", format!("g={}&u={}", id, urlencoding::encode(&user)))?))
}

// ---------- Cove's own ----------
/// what's counted for a game: (seconds in all, times played, its sessions in the diary, screenshots)
pub struct Told {
    pub secs: f64,
    pub times: i64,
    pub diary: Vec<(DateTime<Local>, f64)>,
    pub shots: usize,
}
pub fn own(t: &Told) -> Vec<Achievement> {
    let hours = t.secs / 3600.0;
    let long = t.diary.iter().filter(|x| x.1 >= 7200.0).map(|x| x.0).min();
    // the diary writes a session down when it ends
    let owl = t.diary.iter().filter(|x| x.0.hour() < 4 && x.1 >= 600.0).map(|x| x.0).min();
    let early = t.diary.iter().filter(|x| (5..8).contains(&(x.0 - chrono::Duration::seconds(x.1 as i64)).hour()) && x.1 >= 600.0).map(|x| x.0).min();
    let mut days: Vec<NaiveDate> = t.diary.iter().map(|x| x.0.date_naive()).collect();
    days.sort();
    days.dedup();
    let row = days.windows(3).find(|w| (w[2] - w[0]).num_days() == 2).map(|w| w[2]);
    let back = days.windows(2).find(|w| (w[1] - w[0]).num_days() >= 30).map(|w| w[1]);
    let noon = |d: Option<NaiveDate>| d.and_then(|d| d.and_hms_opt(12, 0, 0)).and_then(|d| d.and_local_timezone(Local).single());
    let mut l = vec![];
    let mut add = |id: &str, glyph: &str, name: &str, desc: String, done: bool, when: Option<DateTime<Local>>| {
        l.push(Achievement { id: id.into(), name: name.into(), desc, icon: format!("glyph:{}", glyph), done, hidden: false, when, rare: -1.0 })
    };
    add("start", "\u{E768}", "Press start", "Play it for the first time.".into(), t.secs > 0.0 || t.times > 0, None);
    for (h, name, glyph) in [(1, "Warming up", "\u{E916}"), (5, "Settled in", "\u{E80F}"), (10, "Hooked", "\u{EB51}"), (25, "Can't put it down", "\u{E945}"), (50, "Part of the furniture", "\u{E734}"), (100, "Living legend", "\u{E735}")] {
        let left = if hours > 0.0 && hours < h as f64 { format!(" You're at {}.", playtime::format(t.secs)) } else { String::new() };
        add(&format!("h{}", h), glyph, name, format!("Play for {} {}.{}", h, if h == 1 { "hour" } else { "hours" }, left), hours >= h as f64, None);
    }
    for (n, name) in [(10, "Regular"), (50, "Old friend")] {
        add(&format!("t{}", n), "\u{E77B}", name, format!("Start it {} times.{}", n, if t.times > 0 && t.times < n { format!(" So far: {}.", t.times) } else { String::new() }), t.times >= n, None);
    }
    add("long", "\u{E823}", "One more try", "Play for two hours in one go.".into(), long.is_some(), long);
    add("row", "\u{E787}", "Three in a row", "Play it on three days in a row.".into(), row.is_some(), noon(row));
    add("owl", "\u{E708}", "Night owl", "Still playing after midnight.".into(), owl.is_some(), owl);
    add("early", "\u{E706}", "Early bird", "Start it before eight in the morning.".into(), early.is_some(), early);
    add("back", "\u{E72C}", "I'm back!", "Come back after a month away.".into(), back.is_some(), noon(back));
    add("shot", "\u{E722}", "Say cheese", "Take a screenshot of it.".into(), t.shots > 0, None);
    add("shots", "\u{E8B9}", "Photographer", format!("Take 20 screenshots.{}", if (1..20).contains(&t.shots) { format!(" So far: {}.", t.shots) } else { String::new() }), t.shots >= 20, None);
    l
}

impl App {
    /// the places this game has achievements from, best first
    pub fn trophy_places(&self, i: usize) -> Vec<From> {
        let g = &self.games[i];
        let mut l = vec![];
        if g.steam.is_some() {
            l.push(From::Steam);
        }
        if g.steam.is_none() && g.platform.as_deref().and_then(retro_console).is_some() {
            l.push(From::Retro);
        }
        l.push(From::Cove);
        // without an account there's nothing to see there: Cove's own first
        if l[0] == From::Retro && !retro_set_up() {
            l.swap(0, 1);
        }
        l
    }
    fn told(&self, g: &Game) -> Told {
        let me = &self.profiles.cur().id;
        let diary: Vec<_> = board::all().into_iter().filter(|e| e.kind == "play" && e.game == g.id && &e.profile == me).map(|e| (e.when, e.secs)).collect();
        let times = playtime::times(&g.id);
        crate::album::know(&self.games);
        let name = crate::album::safe_name(&g.name);
        Told { secs: App::played_seconds(g), times: times.max(diary.len() as i64), diary, shots: crate::album::recent().iter().filter(|s| s.game == name).count() }
    }
    /// a game's list from one place; what takes a while comes in the background
    pub fn trophies(&mut self, i: usize, from: From) -> List {
        let g = self.games[i].clone();
        let key = (g.id.clone(), from);
        let keep = match from {
            From::Cove => Duration::from_secs(30),
            From::Steam => Duration::from_secs(60),
            From::Retro => Duration::from_secs(300),
        };
        let had = self.trophy.lists.get(&key);
        if let Some((t, l)) = had {
            if l.loading || t.elapsed() < keep {
                return l.clone();
            }
        }
        if from == From::Cove {
            let l = List { items: own(&self.told(&g)), ..Default::default() };
            self.trophy.lists.insert(key, (Instant::now(), l.clone()));
            return l;
        }
        // the old list stays on the page while the new one comes
        let now = List { items: had.map(|x| x.1.items.clone()).unwrap_or_default(), note: None, loading: true };
        self.trophy.lists.insert(key, (Instant::now(), now.clone()));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let send = |l: List| {
                let _ = tx.send(Msg::Trophies(g.id.clone(), from, l));
                ctx.request_repaint();
            };
            if from == From::Retro {
                return send(match retro(g.platform.as_deref().unwrap_or(""), &g.name) {
                    Ok(items) => List { items, ..Default::default() },
                    Err(e) => List { note: Some(e), ..Default::default() },
                });
            }
            let appid = g.steam.clone().unwrap_or_default();
            let (mut items, mut whole) = steam_here(&appid);
            if !items.is_empty() {
                send(List { items: items.clone(), note: None, loading: true });
            }
            // Steam hasn't kept the list (never installed here): with a key, its site has it
            let web = settings::get("SteamApiKey").trim().to_string();
            if !whole && !web.is_empty() {
                if let Ok(l) = crate::online::achievements_web(&appid, &web) {
                    if !l.is_empty() {
                        (items, whole) = (l, true);
                    }
                }
            }
            rarity(&appid, &mut items);
            let note = if items.is_empty() {
                Some("Steam has no achievements for this game on this PC. If it does have them, open its page in Steam once and they show up here.".to_string())
            } else if !whole {
                Some("These are the ones Steam shows for it. The whole list comes once the game has been installed here.".to_string())
            } else {
                None
            };
            send(List { items, note, loading: false });
        });
        now
    }
    /// how many you have and how many there are, for a game's card: Steam's count, else Cove's own
    pub fn trophy_count(&mut self, i: usize) -> (usize, usize) {
        if let Some(s) = crate::stores::steam::stats_of(&self.games[i]).filter(|s| s.ach_total > 0) {
            return (s.achieved.max(0) as usize, s.ach_total as usize);
        }
        let from = self.trophy_places(i)[0];
        if from == From::Retro {
            // only when it's been looked at: this is asked for every game
            if let Some((_, l)) = self.trophy.lists.get(&(self.games[i].id.clone(), from)).filter(|x| !x.1.items.is_empty()) {
                return (l.got(), l.items.len());
            }
        }
        let l = self.trophies(i, From::Cove);
        (l.got(), l.items.len())
    }
    /// Cove's own ones a game got with the session that just ended (`secs` long, `before` its time before it)
    pub fn trophies_won(&mut self, i: usize, secs: f64, before: f64) -> Vec<Achievement> {
        let g = self.games[i].clone();
        self.trophy.lists.remove(&(g.id.clone(), From::Cove));
        self.trophy.lists.remove(&(g.id.clone(), From::Steam));
        let now = self.told(&g);
        let last = if secs >= 60.0 { 1 } else { 0 };
        let was = Told { secs: before, times: (now.times - 1).max(0), diary: now.diary[..now.diary.len().saturating_sub(last)].to_vec(), shots: now.shots };
        let had: Vec<String> = own(&was).into_iter().filter(|a| a.done).map(|a| a.id).collect();
        own(&now).into_iter().filter(|a| a.done && !had.contains(&a.id)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn kv(out: &mut Vec<u8>, v: &Value) {
        for (k, x) in v.as_object().unwrap() {
            out.push(match x { Value::Object(_) => 0, Value::String(_) => 1, _ => 2 });
            out.extend(k.as_bytes());
            out.push(0);
            match x {
                Value::Object(_) => kv(out, x),
                Value::String(s) => { out.extend(s.as_bytes()); out.push(0) }
                n => out.extend((n.as_i64().unwrap() as i32).to_le_bytes()),
            }
        }
        out.push(8);
    }
    #[test]
    fn steam_list() {
        let schema = serde_json::json!({"7": {"stats": {"1": {"type": "INT", "name": "x"}, "5": {"bits": {
            "1": {"name": "WET", "display": {"name": {"english": "Wet feet", "german": "x"}, "desc": {"english": "Dive"}, "icon": "a.jpg", "hidden": "0"}},
            "31": {"name": "LAST", "display": {"name": "Plain", "desc": "", "hidden": 1}}}}}}});
        let mine = serde_json::json!({"cache": {"crc": -5, "5": {"data": i32::MIN + 2, "AchievementTimes": {"1": 1538174189}}}});
        let bytes = |v: &Value| { let mut b = vec![]; kv(&mut b, v); b };
        let l = read_steam("7", &read_kv(&bytes(&schema)).unwrap(), read_kv(&bytes(&mine)).as_ref());
        assert_eq!(l.len(), 2);
        assert!(l[0].done && l[0].name == "Wet feet" && l[0].when.is_some() && l[0].icon.ends_with("/7/a.jpg") && !l[0].hidden);
        assert!(l[1].done && l[1].name == "Plain" && l[1].hidden && l[1].when.is_none());
        assert!(read_kv(&[1, b'a']).is_none());
    }
    #[test]
    fn retro_titles() {
        let l: Vec<Value> = ["Legend of Zelda, The: Majora's Mask", "Super Mario 64", "~Hack~ Super Mario 64 Two", "Pocket Monsters: Red | Pokémon Snap", "Mario Golf"].iter().enumerate().map(|(i, t)| serde_json::json!({"ID": i + 1, "Title": t})).collect();
        assert_eq!(retro_find(&l, "Majora's Mask"), Some(1));
        assert_eq!(retro_find(&l, "Super Mario 64"), Some(2));
        assert_eq!(retro_find(&l, "Pokémon Snap"), Some(4));
        assert_eq!(retro_find(&l, "Mario"), None);
    }
    #[test]
    fn retro_list() {
        let v = serde_json::json!({"NumDistinctPlayers": 200, "Achievements": {
            "9": {"ID": 9, "NumAwarded": 100, "Title": "That Was Easy", "Description": "Act 1", "BadgeName": "250336", "DisplayOrder": 2, "DateEarned": "2016-03-12 17:47:29"},
            "10": {"ID": 10, "NumAwarded": 20, "Title": "First", "Description": "", "BadgeName": "1", "DisplayOrder": 1}}});
        let l = read_retro(&v);
        assert!(l[0].name == "First" && !l[0].done && (l[0].rare - 10.0).abs() < 0.01);
        assert!(l[1].done && l[1].when.is_some() && l[1].icon.ends_with("/250336.png"));
    }
    #[test]
    fn coves_own() {
        let day = |d: u32, h: u32| Local::now().date_naive().with_month0(0).unwrap().with_day0(d).unwrap().and_hms_opt(h, 0, 0).unwrap().and_local_timezone(Local).unwrap();
        let has = |t: &Told| own(t).into_iter().filter(|a| a.done).map(|a| a.id).collect::<Vec<_>>();
        use chrono::Datelike;
        assert!(has(&Told { secs: 0.0, times: 0, diary: vec![], shots: 0 }).is_empty());
        let got = has(&Told { secs: 6.0 * 3600.0, times: 12, diary: vec![(day(3, 14), 7300.0), (day(4, 1), 700.0), (day(5, 15), 700.0)], shots: 1 });
        assert_eq!(got, ["start", "h1", "h5", "t10", "long", "row", "owl", "shot"]);
    }
}
