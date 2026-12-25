// The console each game was first made for (games.json "Platform"; store games are PC): a console filter in All games,
// and, as an option (Settings > General > Home folders), Home's row in folders, one per console, sorted by themselves.
// The favourites stay on their own at the start of the row, before the folders. A folder is a tile: A opens it, and
// the row then holds that console's games, after a Back tile. (Folders.cs)
use crate::app::App;
use crate::data::{playtime, settings, Game};

/// newest first, the handhelds after the home consoles of each maker
pub const PLATFORM_ORDER: [&str; 25] = [
    "Switch 2", "Switch", "Wii U", "Wii", "GameCube", "N64", "SNES", "NES", "3DS", "NDS", "GBA", "GBC", "Game Boy", "PS5", "PS4", "PS3", "PS2", "PS1", "PSP",
    "Xbox Series", "Xbox 360", "Xbox", "Genesis", "Arcade", "PC",
];

pub fn platform_of(g: &Game) -> Option<String> {
    match g.platform.as_deref() {
        Some(p) if !p.is_empty() => Some(p.to_string()),
        _ if g.by_store() => Some("PC".into()),
        _ => None,
    }
}
pub fn rank(p: &str) -> usize {
    PLATFORM_ORDER.iter().position(|x| *x == p).unwrap_or(98)
}
/// the folder's own colours (our own picks, one pair per console)
pub fn colours(p: &str) -> (&'static str, &'static str) {
    match p {
        "Switch 2" => ("#e8453c", "#3a3f47"),
        "Switch" => ("#e60012", "#00a3e0"),
        "Wii U" => ("#1aa0d8", "#5fd0f0"),
        "Wii" => ("#8fa4b8", "#d6e2ec"),
        "GameCube" => ("#5a4fa0", "#8f84d6"),
        "N64" => ("#2f8f4e", "#f2c230"),
        "SNES" => ("#6b5fb0", "#b4abd8"),
        "NES" => ("#b23a3a", "#6e6e6e"),
        "3DS" | "NDS" => ("#4a5a6a", "#9fb0c0"),
        "GBA" => ("#4b3fa8", "#8a7fe0"),
        "GBC" => ("#d8a020", "#7fc04a"),
        "Game Boy" => ("#7f8a3a", "#c3cc7a"),
        "PS5" | "PS4" | "PS3" | "PS2" | "PS1" | "PSP" => ("#1f3f8f", "#4f7fd6"),
        "Xbox Series" | "Xbox 360" | "Xbox" => ("#2f8f2f", "#7fcf5f"),
        _ => ("#3a4a5a", "#7a8a9a"),
    }
}

impl App {
    /// Home in folders: the setting, in the two styles that lay the row out as tiles of their own
    pub fn folders_on(&self) -> bool {
        settings::get("HomeFolders") == "on" && !matches!(self.style, "channels" | "cinema")
    }
    /// the games a folder holds on Home: the installed ones (and one being installed) of that console, last played first
    pub fn folder_games(&self, p: &str) -> Vec<usize> {
        let mut l: Vec<usize> = (0..self.games.len())
            .filter(|&i| {
                let g = &self.games[i];
                !g.hidden && (g.inst.is_some() || g.is_busy()) && platform_of(g).as_deref() == Some(p)
            })
            .collect();
        l.sort_by_cached_key(|&i| (std::cmp::Reverse(playtime::last(&self.games[i].id)), self.games[i].rank));
        l
    }
    /// the folders with games in them, in console order (closed folder only)
    pub fn folder_tiles(&self) -> Vec<String> {
        if !self.folders_on() || self.home_folder.is_some() {
            return vec![];
        }
        self.consoles()
    }
    /// the consoles with installed games, in console order
    pub fn consoles(&self) -> Vec<String> {
        // one pass over the games, not one per console
        let mut has = [false; PLATFORM_ORDER.len()];
        for g in self.games.iter().filter(|g| !g.hidden && (g.inst.is_some() || g.is_busy())) {
            if let Some(k) = platform_of(g).and_then(|p| PLATFORM_ORDER.iter().position(|x| *x == p)) {
                has[k] = true;
            }
        }
        PLATFORM_ORDER.iter().zip(has).filter(|(_, h)| *h).map(|(p, _)| p.to_string()).collect()
    }
    /// whether a game shows on Home's row while the folders are on
    pub fn shown_in_folders(&self, i: usize) -> bool {
        let g = &self.games[i];
        match &self.home_folder {
            None => self.profiles.is_fav(&g.id) || self.playing.as_ref().map(|p| p.g == i).unwrap_or(false),
            Some(p) => platform_of(g).as_deref() == Some(p.as_str()),
        }
    }
    pub fn open_folder(&mut self, p: &str) {
        crate::sound::play(crate::sound::Sfx::Open);
        self.home_folder = Some(p.to_string());
        let row = self.home_row();
        if let Some(&f) = row.first() {
            self.sel = f;
            self.nav.focus = Some(format!("tile:{}", self.games[f].id));
        } else {
            self.nav.focus = Some("folder-back".into());
        }
    }
    /// Back: out of the folder, the folder picked again
    pub fn close_folder(&mut self) -> bool {
        let Some(was) = self.home_folder.take() else { return false };
        crate::sound::play(crate::sound::Sfx::Back);
        self.nav.focus = Some(format!("folder:{}", was));
        true
    }
}
