// Profiles: several players, each with a picture, a name and their own saves. Kept in profiles\profiles.json, in
// Cove.exe's format (Profiles.cs). Before a game starts for another profile, its save folders are swapped, all or
// nothing: if anything fails, everything goes back as it was. A deleted profile only leaves the list.
use crate::data::{combine, expand, is_rooted, paths, playtime, settings, Game};
use crate::json::{self, Obj};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub avatar: String,
    pub frame: String,
    pub character: String,
    pub favs: Vec<String>,
    pub collections: Vec<(String, Vec<String>)>,
}

pub struct Profiles {
    pub all: Vec<Profile>,
    pub current: usize, // index in all; usize::MAX = Guest
    pub guest: Profile,
    last_real: Option<String>,
    original: String,
    live: Vec<(String, String)>,
}

pub const GUEST: usize = usize::MAX;

fn dir() -> PathBuf {
    paths().root.join("profiles")
}
fn file() -> PathBuf {
    dir().join("profiles.json")
}

impl Profiles {
    pub fn load() -> Profiles {
        let mut p = Profiles {
            all: vec![],
            current: 0,
            guest: Profile { id: "guest".into(), name: "Guest".into(), ..Default::default() },
            last_real: None,
            original: String::new(),
            live: vec![],
        };
        let mut cur_id = None;
        if let Some(d) = json::read_file(&file()) {
            let d = Some(&d);
            for o in json::arr(d, "Profiles") {
                let o = Some(o);
                let mut pp = Profile {
                    id: json::str_(o, "Id").unwrap_or_default(),
                    name: json::str_(o, "Name").unwrap_or_default(),
                    avatar: json::str_(o, "Avatar").unwrap_or_default(),
                    frame: json::str_(o, "Frame").unwrap_or_default(),
                    character: json::str_(o, "Character").unwrap_or_default(),
                    favs: json::strings(o, "Favs"),
                    collections: vec![],
                };
                for c in json::arr(o, "Collections") {
                    if let Some(n) = json::str_(Some(c), "Name") {
                        pp.collections.push((n, json::strings(Some(c), "Games")));
                    }
                }
                p.all.push(pp);
            }
            p.original = json::str_(d, "Original").unwrap_or_default();
            if let Some(l) = json::obj(d, "Live") {
                for (k, v) in l {
                    p.live.push((k.clone(), json::to_string(v).unwrap_or_default()));
                }
            }
            cur_id = json::str_(d, "Current");
        }
        if p.all.is_empty() {
            // the first time: one profile from the picture and name set before profiles existed; it owns the saves
            p.all.push(Profile {
                id: "p1".into(),
                name: settings::get("PlayerName"),
                avatar: settings::get("Avatar"),
                frame: settings::get("AvatarFrame"),
                character: settings::get("Character"),
                ..Default::default()
            });
            p.original = "p1".into();
        }
        if p.original.is_empty() {
            p.original = p.all[0].id.clone();
        }
        p.current = cur_id.and_then(|c| p.all.iter().position(|x| x.id == c)).unwrap_or(0);
        playtime::use_path(p.playtime_file(p.current));
        p.save();
        p
    }
    pub fn cur(&self) -> &Profile {
        if self.current == GUEST {
            &self.guest
        } else {
            &self.all[self.current]
        }
    }
    pub fn cur_mut(&mut self) -> &mut Profile {
        if self.current == GUEST {
            &mut self.guest
        } else {
            &mut self.all[self.current]
        }
    }
    pub fn is_guest(&self) -> bool {
        self.current == GUEST
    }
    /// the first profile keeps playtime.json (the time played before profiles); the others profiles\<id>\playtime.json
    pub fn playtime_file(&self, i: usize) -> PathBuf {
        if i == GUEST {
            return std::env::temp_dir().join("RecompLauncher-guest-playtime.json");
        }
        let p = &self.all[i];
        if p.id == self.original {
            return paths().root.join("playtime.json");
        }
        let d = dir().join(&p.id);
        let _ = fs::create_dir_all(&d);
        d.join("playtime.json")
    }
    pub fn is_fav(&self, id: &str) -> bool {
        self.cur().favs.iter().any(|x| x == id)
    }
    pub fn toggle_fav(&mut self, id: &str) {
        let c = self.cur_mut();
        if let Some(i) = c.favs.iter().position(|x| x == id) {
            c.favs.remove(i);
        } else {
            c.favs.push(id.into());
        }
        self.save();
    }
    pub fn collection_names(&self) -> Vec<String> {
        self.cur().collections.iter().map(|c| c.0.clone()).collect()
    }
    pub fn in_collection(&self, name: &str, id: &str) -> bool {
        self.cur().collections.iter().any(|c| c.0 == name && c.1.iter().any(|x| x == id))
    }
    /// puts a game in a collection or takes it out; a collection with no games left goes away
    pub fn set_in_collection(&mut self, name: &str, id: &str, on: bool) {
        let c = self.cur_mut();
        let i = match c.collections.iter().position(|x| x.0 == name) {
            Some(i) => i,
            None => {
                if !on {
                    return;
                }
                c.collections.push((name.into(), vec![]));
                c.collections.len() - 1
            }
        };
        let games = &mut c.collections[i].1;
        if on {
            if !games.iter().any(|x| x == id) {
                games.push(id.into());
            }
        } else {
            games.retain(|x| x != id);
        }
        if games.is_empty() {
            c.collections.remove(i);
        }
        self.save();
    }
    pub fn save(&self) {
        let _ = fs::create_dir_all(dir());
        let profiles: Vec<Value> = self
            .all
            .iter()
            .map(|p| {
                json!({ "Id": p.id, "Name": p.name, "Avatar": p.avatar, "Frame": p.frame, "Character": p.character,
                    "Favs": p.favs, "Collections": p.collections.iter().map(|c| json!({ "Name": c.0, "Games": c.1 })).collect::<Vec<_>>() })
            })
            .collect();
        let cur = if self.current == GUEST {
            self.last_real.clone().unwrap_or_else(|| self.all[0].id.clone())
        } else {
            self.all[self.current].id.clone()
        };
        let mut live = Obj::new();
        for (k, v) in &self.live {
            live.insert(k.clone(), Value::String(v.clone()));
        }
        let mut o = Obj::new();
        o.insert("Profiles".into(), Value::Array(profiles));
        o.insert("Current".into(), Value::String(cur));
        o.insert("Original".into(), Value::String(self.original.clone()));
        o.insert("Live".into(), Value::Object(live));
        let _ = json::write_file(&file(), &o);
    }
    pub fn display_name(&self, i: usize) -> String {
        if i == GUEST {
            return "Guest".into();
        }
        let p = &self.all[i];
        if p.name.is_empty() {
            format!("Player {}", i + 1)
        } else {
            p.name.clone()
        }
    }
    pub fn add(&mut self) -> usize {
        let mut n = 1;
        while self.all.iter().any(|p| p.id == format!("p{}", n)) || dir().join(format!("p{}", n)).exists() {
            n += 1;
        }
        // a new player starts with a character of its own (Profiles.Add)
        let seed = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(1) & 0x7fff_ffff) as i32;
        let character = crate::avatar::Def::random(seed).to_text();
        self.all.push(Profile { id: format!("p{}", n), avatar: "char".into(), character, ..Default::default() });
        self.save();
        self.all.len() - 1
    }
    pub fn remove(&mut self, i: usize) {
        if self.all.len() < 2 || i >= self.all.len() {
            return;
        }
        let cur_id = if self.current == GUEST { None } else { Some(self.all[self.current].id.clone()) };
        self.all.remove(i);
        self.current = match cur_id {
            None => GUEST,
            Some(id) => self.all.iter().position(|p| p.id == id).unwrap_or(0),
        };
        self.save();
    }
    pub fn switch(&mut self, i: usize) {
        if i == GUEST {
            self.guest.favs.clear();
            self.guest.collections.clear();
            let _ = fs::remove_file(self.playtime_file(GUEST));
        } else {
            self.last_real = Some(self.all[i].id.clone());
        }
        self.current = i;
        playtime::use_path(self.playtime_file(i));
        self.save();
    }
    pub fn rename(&mut self, name: &str) {
        self.cur_mut().name = name.into();
        self.save();
    }

    // ---------- saves ----------
    fn save_dirs(g: &Game) -> Vec<(String, String)> {
        let mut r = vec![];
        let Some(saves) = g.saves.as_deref() else { return r };
        if g.dir.is_empty() {
            return r;
        }
        for e in saves.split(';').map(str::trim).filter(|x| !x.is_empty()) {
            let mut full = expand(e);
            if !is_rooted(&full) {
                full = combine(&g.dir, &full);
            }
            // folders are saves; files (.ini, .json...) are the game's settings and stay shared
            let p = Path::new(&full);
            let is_dir = p.is_dir() || (!p.is_file() && p.extension().is_none());
            if is_dir {
                r.push((e.to_string(), full));
            }
        }
        r
    }
    pub fn separate(g: &Game) -> bool {
        !Self::save_dirs(g).is_empty()
    }
    fn store(profile: &str, g: &Game, entry: &str) -> PathBuf {
        let bad = ['<', '>', ':', '"', '/', '\\', '|', '?', '*', '%'];
        let safe: String = entry.chars().map(|c| if bad.contains(&c) || (c as u32) < 32 { '_' } else { c }).collect();
        dir().join(profile).join("saves").join(&g.id).join(safe)
    }
    /// puts the current profile's saves in place for a game; an error leaves everything as it was
    pub fn prepare_saves(&mut self, g: &Game) -> Result<(), String> {
        let owner = self.live.iter().find(|x| x.0 == g.id).map(|x| x.1.clone()).unwrap_or_else(|| self.original.clone());
        let me = self.cur().id.clone();
        if owner == me {
            return Ok(());
        }
        let dirs = Self::save_dirs(g);
        if dirs.is_empty() {
            return Ok(());
        }
        let err = |e: std::io::Error| e.to_string();
        // 1. the live saves go to their owner's store
        for (entry, full) in &dirs {
            if !Path::new(full).is_dir() {
                continue;
            }
            let store = Self::store(&owner, g, entry);
            let fresh = PathBuf::from(format!("{}.new", store.display()));
            let old = PathBuf::from(format!("{}.old", store.display()));
            if fresh.exists() {
                fs::remove_dir_all(&fresh).map_err(err)?;
            }
            copy_dir(Path::new(full), &fresh).map_err(err)?;
            if old.exists() {
                fs::remove_dir_all(&old).map_err(err)?;
            }
            if store.exists() {
                fs::rename(&store, &old).map_err(err)?;
            }
            fs::rename(&fresh, &store).map_err(err)?;
            if old.exists() {
                let _ = fs::remove_dir_all(&old);
            }
        }
        // 2. the player's own saves go in their place: every folder is moved aside first, and they all come back if
        // any copy fails
        let mut moved: Vec<(String, String)> = vec![];
        let result = (|| -> std::io::Result<()> {
            for (_, full) in &dirs {
                let aside = format!("{}.recomp-swap", full);
                if Path::new(&aside).exists() {
                    fs::remove_dir_all(&aside)?;
                }
                if Path::new(full).is_dir() {
                    fs::rename(full, &aside)?;
                    moved.push((full.clone(), aside));
                }
            }
            for (entry, full) in &dirs {
                let mine = Self::store(&me, g, entry);
                if mine.is_dir() {
                    copy_dir(&mine, Path::new(full))?;
                } else {
                    fs::create_dir_all(full)?;
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            for (_, full) in &dirs {
                let _ = fs::remove_dir_all(full);
            }
            for (orig, aside) in &moved {
                if !Path::new(orig).exists() {
                    let _ = fs::rename(aside, orig);
                }
            }
            return Err(e.to_string());
        }
        for (_, aside) in &moved {
            let _ = fs::remove_dir_all(aside);
        }
        if let Some(x) = self.live.iter_mut().find(|x| x.0 == g.id) {
            x.1 = me;
        } else {
            self.live.push((g.id.clone(), me));
        }
        self.save();
        Ok(())
    }
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()))?;
        } else {
            fs::copy(&p, to.join(e.file_name()))?;
        }
    }
    Ok(())
}
