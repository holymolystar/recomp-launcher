// The launcher window (Shell.cs): its state, start-up, the controller and keyboard, and the frame loop. The pages
// are drawn in ui.rs; checks, installs, updates and Play are in jobs.rs.
use crate::data::{self, paths, playtime, settings, Catalog, Game, Release, State};
use crate::engine::{self, WorkerRun};
use crate::profiles::Profiles;
use crate::theme::{self, Palette};
use crate::{icons, stores};
use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Args {
    pub select: Option<String>,
    pub search: Option<String>,
    pub full: bool,
    pub open_settings: bool,
    pub open_notes: bool,
    pub drawn_icons: bool,
    pub restart: bool,
    pub theme: Option<String>,
    pub root: Option<String>,
    pub season: Option<String>,
    pub style: Option<String>,
    /// writes a picture of the window to this file after `snapshot_delay` ms, then closes it
    pub snapshot: Option<String>,
    pub snapshot_delay: Option<u64>,
    /// what's picked in that picture ("folder:PC", "hb:tv")
    pub focus: Option<String>,
}
impl Args {
    pub fn parse(a: &[String]) -> Args {
        let mut r = Args::default();
        let mut i = 0;
        while i < a.len() {
            let k = a[i].trim_start_matches(['-', '/']).to_lowercase();
            let mut next = || {
                i += 1;
                a.get(i).cloned()
            };
            match k.as_str() {
                "select" => r.select = next(),
                "search" => r.search = next(),
                "theme" => r.theme = next(),
                "root" => r.root = next(),
                "season" => r.season = next(),
                "style" => r.style = next(),
                "snapshot" => r.snapshot = next(),
                "snapshotdelay" => r.snapshot_delay = next().and_then(|v| v.parse().ok()),
                "focus" => r.focus = next(),
                "full" | "startup" => r.full = true,
                "restart" => r.restart = true,
                "opensettings" => r.open_settings = true,
                "opennotes" => r.open_notes = true,
                "drawnicons" => r.drawn_icons = true,
                _ => {}
            }
            i += 1;
        }
        settings::READ_ONLY.store(r.snapshot.is_some(), std::sync::atomic::Ordering::Relaxed);
        r
    }
}

/// a game's logo and its soft shadow (icons::logo)
#[derive(Clone)]
pub struct Logo {
    pub tex: TextureHandle,
    pub shadow: TextureHandle,
    pub bright: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    /// Glow's wheel of consoles (ui_consoles.rs)
    Consoles,
    All,
    Game,
    Settings,
    Notes,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// a message from a background thread
pub enum Msg {
    Lookup { gen: u64, idx: usize, result: Result<Release, String>, purpose: Purpose },
    Versions { idx: usize, result: Result<Vec<Release>, String> },
    Face { id: String, face: icons::Face },
    Hero { id: String, face: Option<icons::Face> },
    Logo { id: String, face: Option<icons::Face> },
    Refresh,
    Show,
    Size { id: String, bytes: u64, files: u64 },
    Token(Result<Option<String>, String>),
    /// the game being followed was seen running, or has closed
    GameSeen(u64),
    GameClosed(u64),
    /// the in-game menu button: open (and whether the game was in exclusive full screen) or close
    Overlay(bool, bool),
    /// the tray icon was used to open the launcher
    TrayOpen,
    /// a game window was moved to the launcher's screen
    Note(String),
    SaverPicture(Option<icons::Face>, String),
    AlbumPicture(std::path::PathBuf, Option<icons::Face>),
    // the online parts (social.rs)
    Friends(Result<crate::online::FriendLists, String>),
    FriendNote(String, bool),
    News(String, Vec<crate::online::NewsItem>),
    NewsDone,
    Trophies(String, crate::trophies::From, crate::trophies::List),
    About(String, Option<crate::about::About>),
    Weather(String, Option<(String, String)>),
    RemoteStart(String),
    Watch(String, Vec<(String, [String; 3])>, bool),
    // the disc tool (disc.rs)
    DiscSay(String),
    DiscLog(String),
    DiscDone(usize, Result<Option<String>, String>),
    /// the newest launcher release (tag, notes, page), or None when GitHub couldn't be reached
    Launcher(Option<crate::online::Newest>),
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Check,
    Install,
    Notes,
}

pub struct Job {
    pub g: usize,
    pub kind: String, // install, update, setup, uninstall, convert
    pub keep_saves: bool,
    pub nsp: Option<NspJob>,
}
#[derive(Clone, Default)]
pub struct NspJob {
    pub base: String,
    pub update: String,
    pub keys: String,
    pub out: String,
    pub title_keys: String,
}

pub struct Issue {
    pub stops: bool,
    pub title: String,
    pub text: String,
    pub fix: Option<Fix>,
}
#[derive(Clone)]
pub enum Fix {
    PickFiles,
    VcRedist,
    Storage,
}

pub enum Dialog {
    Rom { g: usize, path: String, nsp_open: bool, nsp: NspJob },
    Uninstall { g: usize, keep: bool },
    Checks { g: usize, issues: Vec<Issue> },
    /// Who's playing? (Players.cs): the card picked (profiles, Guest, New), Delete asked once; a game to start after
    Players { then: Option<usize>, card: usize, confirm: bool, note: String },
    Collections { g: usize, new_name: String },
    Message { title: String, text: String },
    Versions { g: usize, list: Option<Result<Vec<Release>, String>> },
    Rename { name: String },
    /// Power on Home: close, sleep, restart, shut down (the last three ask twice)
    Power { armed: Option<usize> },
    /// the Album: screenshots, game by game
    Album { game: Option<String>, big: Option<usize> },
    /// Channels' Menu
    Menu,
    /// Mail: the list, or one letter (its key)
    Mail { open: Option<String> },
    /// the message board: a day (0 today ... 13), and a note being written
    Board { day: i64, note: Option<String> },
    /// the friend list: a friend asked about removing
    Friends { remove_ask: Option<String> },
    News,
    Achievements { g: usize },
    /// the current profile's picture, frame and name
    Personalise,
    /// the list of flip books
    FlipBooks,
    Controllers,
    /// System (SystemPage.cs) and its Storage page (a game asked about moving) and Streaming to a TV
    System,
    Storage { ask: Option<String> },
    Streaming,
    /// the Browser card (browser.rs): the shortcut picked
    Browser { idx: usize },
    /// Online play through Tailscale for a game (tailscale.rs)
    Online { g: usize },
    /// a line typed in (ui_system.rs)
    Ask { what: Ask, value: String },
    /// Discover's dropdowns: 0 Show, 1 console, 2 sort, under the pill at
    Drop { which: usize, at: eframe::egui::Pos2 },
}
pub enum Ask {
    SunUser,
    SunPass(String),
    Pin,
    /// a Browser shortcut's name, then its address
    PickName(usize),
    PickUrl(usize, String),
}

pub struct Playing {
    pub g: usize,
    pub since: Instant,
    pub seen: bool,
    /// which start this is (the watch thread says which game it means)
    pub run: u64,
    /// stops the watch thread
    pub stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub before: f64,
}

/// the screensaver (Extras.cs, SaverShow.cs)
#[derive(Default)]
pub struct Saver {
    pub on: bool,
    pub since: Option<Instant>,
    pub shots: Vec<crate::album::Shot>,
    pub at: usize,
    pub front: Option<(TextureHandle, Instant, String)>,
    pub back: Option<TextureHandle>,
    pub next: Option<Instant>,
    pub loading: bool,
}

/// focus for the controller and arrow keys: every control that can be picked says where it is each frame
#[derive(Default)]
pub struct Nav {
    pub focus: Option<String>,
    pub stops: Vec<(String, Rect)>,
    pub prev_stops: Vec<(String, Rect)>,
    pub activate: Option<String>,
    pub scroll_to: bool,
    pub pad_used: bool,
}
impl Nav {
    pub fn add(&mut self, key: &str, r: Rect) {
        self.stops.push((key.to_string(), r));
    }
    pub fn is(&self, key: &str) -> bool {
        self.pad_used && self.focus.as_deref() == Some(key)
    }
    pub fn hit(&mut self, key: &str) -> bool {
        if self.activate.as_deref() == Some(key) {
            self.activate = None;
            true
        } else {
            false
        }
    }
    /// the nearest control in a direction (by where they were drawn last frame)
    pub fn moved(&mut self, d: Dir) -> bool {
        let stops = &self.prev_stops;
        if stops.is_empty() {
            return false;
        }
        let cur = self.focus.as_ref().and_then(|f| stops.iter().find(|s| &s.0 == f));
        let Some((_, cr)) = cur else {
            self.focus = Some(stops[0].0.clone());
            self.scroll_to = true;
            return true;
        };
        let c = cr.center();
        let mut best: Option<(f32, &String)> = None;
        for (k, r) in stops {
            let p = r.center();
            let v = p - c;
            let (along, across) = match d {
                Dir::Up => (-v.y, v.x.abs()),
                Dir::Down => (v.y, v.x.abs()),
                Dir::Left => (-v.x, v.y.abs()),
                Dir::Right => (v.x, v.y.abs()),
            };
            if along <= 4.0 {
                continue;
            }
            let score = along + across * 2.2;
            if best.map(|b| score < b.0).unwrap_or(true) {
                best = Some((score, k));
            }
        }
        if let Some((_, k)) = best {
            self.focus = Some(k.clone());
            self.scroll_to = true;
            true
        } else {
            false
        }
    }
    pub fn rect_of(&self, key: &str) -> Option<Rect> {
        self.prev_stops.iter().find(|s| s.0 == key).map(|s| s.1)
    }
}

pub struct App {
    pub args: Args,
    pub games: Vec<Game>,
    pub series_rank: HashMap<String, i32>,
    pub profiles: Profiles,
    pub pal: Palette,
    pub theme_id: String,
    pub page: Page,
    pub game_back: Page,
    pub sel: usize,
    /// Home in folders: the console whose folder is open (folders.rs)
    pub home_folder: Option<String>,
    /// the console picked on the carousel, and how many games it shows side by side
    pub con: String,
    pub con_cols: usize,
    /// the moments in motion (ui_fx.rs)
    pub fx: crate::ui::fx_ui::Fx,
    pub prof: crate::hang::Prof,
    /// when the next steady frame is due
    pub frame_due: Option<Instant>,
    /// what was true last frame, for logs\\flicker-log.txt: focused, the dialog, when
    pub flick: (bool, Option<String>, Option<Instant>),
    pub filter: String,
    /// Discover's console filter: a console, "PC:steam" for one store's PC games, or "all"
    pub console_filter: String,
    pub sort: String,
    pub search: String,
    pub notes_tab: &'static str,
    pub settings_tab: &'static str,
    pub nav: Nav,
    pub dialog: Option<Dialog>,

    // status line
    pub step: String,
    pub step_color: Color32,
    pub detail: String,
    pub progress: Option<f32>,
    pub indeterminate: bool,
    pub activity: Vec<(String, Color32)>,
    pub last_check: Option<chrono::DateTime<chrono::Local>>,

    // background work
    pub tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pub check_gen: u64,
    pub checks_left: usize,
    pub checking: bool,
    pub used_old: bool,
    pub next_auto: Instant,
    pub queue: VecDeque<Job>,
    pub current: Option<Job>,
    pub worker: Option<WorkerRun>,
    pub results: Vec<(usize, bool, String)>,
    pub running: bool,
    pub reopen_rom: Option<usize>,
    pub setup_watch: Vec<(usize, Instant)>,
    pub store_watch: Vec<(usize, bool, Instant)>,
    pub store_hide_until: Option<Instant>,
    pub playing: Option<Playing>,
    pub next_watch: Instant,
    pub check_passed: Option<String>,
    pub ask_skip: bool,
    pub sizes: HashMap<String, (u64, u64)>,
    pub token_info: Option<Result<Option<String>, String>>,
    pub token_edit: String,
    pub size_asked: HashSet<String>,

    // pictures
    pub faces: HashMap<String, TextureHandle>,
    /// the pictures whole, without rounded corners (only games with artwork)
    pub arts: HashMap<String, TextureHandle>,
    /// a few blurred pixels of each game's picture, and of its wide one when it has that
    pub blurs: HashMap<String, TextureHandle>,
    /// -snapshot: when the picture of the window is due
    pub snap: Option<Instant>,
    pub face_queue: Vec<Game>,
    pub faces_loading: bool,
    pub heroes: HashMap<String, Option<TextureHandle>>,
    /// the games' logos (None: there's none, or it's being loaded)
    pub logos: HashMap<String, Option<Logo>>,
    pub logo: Option<TextureHandle>,

    // window
    pub fullscreen: bool,
    pub quit: bool,
    pub gilrs: Option<gilrs::Gilrs>,
    pub pad_dir: Option<(Dir, Instant, bool)>,
    pub pad_name: Option<String>,
    pub first_frame: bool,
    pub needs_seen: HashMap<String, (Instant, bool)>,

    // the extras: tray, screensaver, music, sounds
    pub in_tray: bool,
    pub play_runs: u64,
    pub saver: Saver,
    pub last_input: Instant,
    pub music_next: Instant,
    pub focused_win: bool,
    pub minimised: bool,
    pub style: &'static str,
    pub ctx: egui::Context,
    pub album_pics: HashMap<std::path::PathBuf, Option<TextureHandle>>,
    /// LB / RB pressed while a dialog is open (the dialog takes it)
    pub shoulder: Option<&'static str>,
    pub online: crate::online::State,
    pub disc_ready: std::collections::HashSet<usize>,
    pub boot: Option<crate::boot::Boot>,
    /// the character creator, while it's open
    pub creator: Option<crate::creator::Creator>,
    /// the right stick and LT / RT, for turning a character (-1 to 1)
    pub pad_turn: f32,
    /// the plaza (the characters on their square), and coming back to it from the creator
    pub plaza: Option<crate::plaza::Plaza>,
    pub plaza_return: bool,
    /// achievements, and what games are about
    pub trophy: crate::trophies::State,
    pub abouts: HashMap<String, Option<crate::about::About>>,
    /// pictures from the internet outside TV & Movies (achievements)
    pub web_pics: Option<crate::webimg::Images>,
    /// Pixel art, drawing a game's icon
    pub pixel: Option<crate::ui::pixel_ui::Pixel>,
    /// Flip book
    pub flip: Option<crate::ui::flip_ui::Flip>,
    /// TV & Movies, while it's open
    pub tv: Option<crate::ui::tv_ui::Tv>,
    /// profile pictures made so far (characters, pictures from the avatars folder)
    pub avatar_pics: HashMap<String, Option<TextureHandle>>,
    pub launcher: Option<crate::online::Newest>,
    pub launcher_checking: bool,
    /// that check was asked for, so say it when it fails
    pub launcher_loud: bool,
    pub launcher_notes: bool,
    /// Channels: the channel page open
    pub chan_prev: Option<usize>,
    /// the in-game menu, open over the game
    pub ov: Option<crate::overlay::Overlay>,
    pub ov_tick: Instant,
}

// what the music thread needs to know of a game: its colour and platform
static LOOKS: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (String, Option<String>)>>> = std::sync::OnceLock::new();
pub fn game_look(id: &str) -> Option<(String, Option<String>)> {
    LOOKS.get()?.lock().ok()?.get(id).cloned()
}

impl App {
    pub fn new(cc: &eframe::CreationContext, args: Args) -> App {
        crate::ui::setup_fonts(&cc.egui_ctx);
        let root = paths().root.clone();
        let (tx, rx) = channel();
        let mut cat = match Catalog::load(&root.join("games.json")) {
            Ok(c) => c,
            Err(e) => {
                crate::win::message_box(&format!("Cove couldn't start: {}", e), "Cove");
                std::process::exit(1);
            }
        };
        settings::load(&root.join("settings.json"), &cat.games);
        stores::add_libraries(&mut cat);
        data::release_cache::load(&root.join("cache.json"));
        let profiles = Profiles::load();
        let theme_id = args.theme.clone().unwrap_or_else(|| settings::get("Theme"));
        let (pal, def) = Palette::of(&theme_id);
        theme::activate(&pal);
        let theme_id = def.id.to_string();
        // the style is its own setting (Glow is the standard); -style tries one
        crate::styles::set_current(&args.style.clone().unwrap_or_else(|| settings::get("LauncherStyle")));
        let sort = settings::get("SortMode");
        let sort = if ["default", "installed", "recent", "played", "name"].contains(&sort.as_str()) { sort } else { "default".into() };
        let mut app = App {
            args: args.clone(),
            games: cat.games,
            series_rank: cat.series_rank,
            profiles,
            pal,
            theme_id,
            page: Page::Home,
            game_back: Page::Home,
            sel: 0,
            filter: "all".into(),
            console_filter: "all".into(),
            sort,
            search: args.search.clone().unwrap_or_default(),
            notes_tab: "notes",
            settings_tab: "general",
            nav: Nav::default(),
            dialog: None,
            step: String::new(),
            step_color: pal.muted(),
            detail: String::new(),
            progress: None,
            indeterminate: false,
            activity: vec![],
            last_check: None,
            tx: tx.clone(),
            rx,
            check_gen: 0,
            checks_left: 0,
            checking: false,
            used_old: false,
            next_auto: Instant::now() + Duration::from_secs(3 * 3600),
            queue: VecDeque::new(),
            current: None,
            worker: None,
            results: vec![],
            running: false,
            reopen_rom: None,
            setup_watch: vec![],
            store_watch: vec![],
            store_hide_until: None,
            playing: None,
            next_watch: Instant::now(),
            check_passed: None,
            ask_skip: false,
            sizes: HashMap::new(),
            token_info: None,
            token_edit: String::new(),
            size_asked: HashSet::new(),
            faces: HashMap::new(),
            arts: HashMap::new(),
            blurs: HashMap::new(),
            snap: None,
            face_queue: vec![],
            faces_loading: false,
            heroes: HashMap::new(),
            logos: HashMap::new(),
            logo: None,
            fullscreen: false,
            quit: false,
            gilrs: gilrs::Gilrs::new().ok(),
            pad_dir: None,
            pad_name: None,
            first_frame: true,
            needs_seen: HashMap::new(),
            in_tray: false,
            play_runs: 0,
            saver: Saver::default(),
            last_input: Instant::now(),
            music_next: Instant::now(),
            focused_win: true,
            minimised: false,
            style: crate::styles::current_id(),
            ctx: cc.egui_ctx.clone(),
            album_pics: HashMap::new(),
            shoulder: None,
            online: Default::default(),
            disc_ready: Default::default(),
            boot: None,
            creator: None,
            pad_turn: 0.0,
            plaza: None,
            plaza_return: false,
            trophy: Default::default(),
            abouts: HashMap::new(),
            web_pics: None,
            pixel: None,
            flip: None,
            tv: None,
            avatar_pics: HashMap::new(),
            launcher: None,
            launcher_checking: false,
            launcher_loud: false,
            launcher_notes: false,
            chan_prev: None,
            home_folder: None,
            con: String::new(),
            con_cols: 1,
            fx: Default::default(),
            prof: crate::hang::Prof::new(),
            frame_due: None,
            flick: (true, None, None),
            ov: None,
            ov_tick: Instant::now(),
        };
        // the window, the tray icon and the sounds
        {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            if let Ok(h) = cc.window_handle() {
                if let RawWindowHandle::Win32(w) = h.as_raw() {
                    crate::desk::set_main(w.hwnd.get());
                }
            }
        }
        let (t3, c3) = (tx.clone(), cc.egui_ctx.clone());
        crate::desk::start(move |c| match c {
            crate::desk::TrayCmd::Open => {
                crate::desk::show_main();
                let _ = t3.send(Msg::TrayOpen);
                c3.request_repaint();
            }
            crate::desk::TrayCmd::Quit => crate::desk::close_main(),
        });
        crate::sound::load_volume();
        crate::overlay::start_watch(tx.clone(), cc.egui_ctx.clone());
        if let Some(s) = &args.season {
            crate::season::set_test(s);
        }
        let _ = LOOKS.set(std::sync::Mutex::new(app.games.iter().map(|g| (g.id.clone(), (g.accent.clone(), g.platform.clone()))).collect()));
        app.apply_settings();
        app.load_hidden();
        for i in 0..app.games.len() {
            let mut g = std::mem::take(&mut app.games[i]);
            g.inst = engine::get_installed(&mut g);
            g.state = Some(if g.inst.is_some() { State::Checking } else { State::Missing });
            g.latest = data::release_cache::get(&g.id);
            app.games[i] = g;
        }
        if let Ok(b) = std::fs::read(root.join("logo.png")) {
            if let Ok(img) = image::load_from_memory(&b) {
                let img = img.to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
                app.logo = Some(cc.egui_ctx.load_texture("logo", ci, egui::TextureOptions::LINEAR));
            }
        }
        let first = args
            .select
            .clone()
            .or_else(|| Some(settings::get("LastGame")))
            .and_then(|id| app.games.iter().position(|g| g.id == id))
            .unwrap_or(0);
        app.sel = first;
        // it always opens on Home (Cove.exe came back to All games when that was the last page: not wanted here);
        // only a game picked from outside that isn't installed opens All games, to install it
        if args.select.is_some() && app.games[first].inst.is_none() {
            app.page = Page::All;
        }
        if args.open_settings {
            app.page = Page::Settings;
        }
        if args.open_notes {
            app.page = Page::Notes;
        }
        if args.snapshot.is_none() && (args.full || settings::get("Fullscreen") == "True") {
            app.fullscreen = true;
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        // another start of the launcher brings this one forward
        let key = crate::win::instance_key(&root.to_string_lossy());
        let (t2, c2) = (tx.clone(), cc.egui_ctx.clone());
        crate::win::listen_show(&key, move || {
            let _ = t2.send(Msg::Show);
            c2.request_repaint();
        });
        engine::trim_logs();
        app.face_queue = app.games.clone();
        app.check_all(false);
        if app.args.snapshot.is_none() && crate::boot::wanted() {
            app.boot = Some(crate::boot::new(&cc.egui_ctx));
        }
        app.check_launcher(false);
        // Who's playing? once at start, when that's the setting (Shell.cs)
        if app.args.snapshot.is_none() && app.profiles.all.len() > 1 && settings::get("AskWho") == "start" {
            app.open_players(None);
        }
        app
    }

    /// where each game is: settings.json "<Name>Dir", or wherever its store put it
    pub fn apply_settings(&mut self) {
        let root = paths().root.clone();
        for g in self.games.iter_mut() {
            g.dir = if g.steam.is_some() {
                stores::steam::install_dir(g).unwrap_or_default()
            } else if g.store.is_some() {
                g.dir.clone()
            } else {
                data::expand(&g.settings_key.as_deref().map(settings::get).unwrap_or_default())
            };
            g.worker = root.join("recomp-worker.ps1").to_string_lossy().to_string();
            g.backups = paths().backups.join(&g.id).to_string_lossy().to_string();
        }
        if let Some(t) = self.games.iter_mut().find(|g| g.id == "totk") {
            // the TotK Updater's own folder, or the copy of its worker that comes with Cove
            let mut dir = settings::get("TotkUpdaterDir");
            let own = root.join("totk-updater");
            if !std::path::Path::new(&dir).join("update-worker.ps1").is_file() && own.join("update-worker.ps1").is_file() {
                dir = own.to_string_lossy().to_string();
            }
            t.worker = data::combine(&dir, "update-worker.ps1");
            t.backups = data::combine(&dir, "backups");
        }
    }

    // ---------- hidden games (Library.cs) ----------
    fn auto_hide_stores() -> bool {
        settings::get("StoreAutoHide") != "show"
    }
    pub fn load_hidden(&mut self) {
        let auto = Self::auto_hide_stores();
        for g in self.games.iter_mut() {
            g.hidden = if g.from_library && auto { !settings::in_list("ShownStore", &g.id) } else { settings::in_list("Hidden", &g.id) };
        }
    }
    pub fn save_hidden(&self) {
        let auto = Self::auto_hide_stores();
        let hidden: Vec<&str> = self.games.iter().filter(|x| x.hidden && !(x.from_library && auto)).map(|x| x.id.as_str()).collect();
        let shown: Vec<&str> = self.games.iter().filter(|x| x.from_library && !x.hidden).map(|x| x.id.as_str()).collect();
        settings::set("Hidden", &hidden.join(","));
        settings::set("ShownStore", &shown.join(","));
        settings::save();
    }

    // ---------- status ----------
    pub fn set_step(&mut self, text: impl Into<String>, color: Color32) {
        self.step = text.into();
        self.step_color = color;
        self.detail.clear();
    }
    pub fn log(&mut self, text: impl Into<String>, color: Color32) {
        self.activity.push((format!("{}  {}", chrono::Local::now().format("%H:%M"), text.into()), color));
        if self.activity.len() > 600 {
            self.activity.drain(0..100);
        }
    }

    // ---------- the library ----------
    pub fn series_of(&self, g: &Game) -> i32 {
        *self.series_rank.get(&g.series).unwrap_or(&50)
    }
    pub fn last_played_any(g: &Game) -> Option<chrono::DateTime<chrono::Local>> {
        let a = playtime::last(&g.id);
        if g.steam.is_some() {
            if let Some(s) = stores::steam::stats_of(g).and_then(|s| s.last) {
                if a.map(|a| s > a).unwrap_or(true) {
                    return Some(s);
                }
            }
        }
        a
    }
    pub fn played_seconds(g: &Game) -> f64 {
        let own = playtime::total(&g.id);
        if g.steam.is_some() {
            if let Some(s) = stores::steam::stats_of(g) {
                return own.max(s.minutes as f64 * 60.0);
            }
        }
        own
    }
    pub fn sorted(&self) -> Vec<usize> {
        let mut l: Vec<usize> = (0..self.games.len()).collect();
        let g = &self.games;
        match self.sort.as_str() {
            "installed" => l.sort_by_key(|&i| (self.series_of(&g[i]), g[i].inst.is_none(), g[i].rank)),
            "name" => {
                let re = regex::Regex::new("^The ").unwrap();
                l.sort_by_key(|&i| re.replace(&g[i].name, "").to_lowercase())
            }
            "played" => {
                let secs: Vec<f64> = g.iter().map(Self::played_seconds).collect();
                l.sort_by(|&a, &b| secs[b].partial_cmp(&secs[a]).unwrap().then(self.series_of(&g[a]).cmp(&self.series_of(&g[b]))).then(g[a].rank.cmp(&g[b].rank)))
            }
            "recent" => {
                let last: Vec<_> = g.iter().map(|x| playtime::last(&x.id)).collect();
                l.sort_by(|&a, &b| last[b].cmp(&last[a]).then(self.series_of(&g[a]).cmp(&self.series_of(&g[b]))).then(g[a].rank.cmp(&g[b].rank)))
            }
            _ => l.sort_by_key(|&i| (self.series_of(&g[i]), g[i].rank)),
        }
        l
    }
    /// the home row: the game being played, favourites, then the games played most recently, then the rest
    pub fn home_row(&self) -> Vec<usize> {
        let playing = self.playing.as_ref().map(|p| p.g);
        let folders = self.folders_on();
        let mut l: Vec<usize> = (0..self.games.len())
            .filter(|&i| !self.games[i].hidden && (self.games[i].inst.is_some() || self.games[i].is_busy()) && (!folders || self.shown_in_folders(i)))
            .collect();
        let last: std::collections::HashMap<usize, _> = l.iter().map(|&i| (i, playtime::last(&self.games[i].id))).collect();
        let last = |i: usize| last.get(&i).copied().flatten();
        l.sort_by(|&a, &b| {
            (Some(b) == playing)
                .cmp(&(Some(a) == playing))
                .then(self.profiles.is_fav(&self.games[b].id).cmp(&self.profiles.is_fav(&self.games[a].id)))
                .then(last(b).cmp(&last(a)))
                .then(self.series_of(&self.games[a]).cmp(&self.series_of(&self.games[b])))
                .then(self.games[a].rank.cmp(&self.games[b].rank))
        });
        l
    }
    pub fn store_of(g: &Game) -> &str {
        if g.steam.is_some() {
            "steam"
        } else {
            g.store.as_deref().unwrap_or("recomp")
        }
    }
    pub fn in_filter(&self, g: &Game, f: &str) -> bool {
        match f {
            "installed" => g.inst.is_some(),
            "updates" => matches!(g.state(), State::Update | State::Updating),
            "new" => g.inst.is_none(),
            "free" => g.free,
            "fav" => self.profiles.is_fav(&g.id),
            "store:recomp" | "store:steam" | "store:epic" | "store:gog" => Self::store_of(g) == &f[6..],
            _ => match (f.strip_prefix("col:"), f.strip_prefix("plat:")) {
                (Some(c), _) => self.profiles.in_collection(c, &g.id),
                (_, Some(p)) => crate::folders::platform_of(g).as_deref() == Some(p),
                _ => true,
            },
        }
    }
    pub fn shown_all(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        self.sorted()
            .into_iter()
            .filter(|&i| {
                let g = &self.games[i];
                !g.hidden && (q.is_empty() || format!("{} {}", g.name, g.short).to_lowercase().contains(&q)) && self.in_filter(g, &self.filter) && self.in_console(g)
            })
            .collect()
    }
    pub fn filters(&self) -> Vec<(String, String)> {
        let mut l: Vec<(String, String)> = [
            ("all", "All"),
            ("installed", "Installed"),
            ("updates", "Updates"),
            ("new", "Not installed"),
            ("free", "Free games"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        if !self.profiles.cur().favs.is_empty() {
            l.push(("fav".into(), "\u{2605} Favourites".into()));
        }
        for c in self.profiles.collection_names() {
            l.push((format!("col:{}", c), c));
        }
        l
    }
    // ---------- Discover's console filter (Discover.cs) ----------
    pub fn in_console(&self, g: &Game) -> bool {
        let f = self.console_filter.as_str();
        if f == "all" {
            return true;
        }
        let p = crate::folders::platform_of(g);
        match f.split_once(':') {
            Some((pl, st)) => p.as_deref() == Some(pl) && Self::store_of(g) == st,
            None => p.as_deref() == Some(f),
        }
    }
    /// id, label, count, and whether it's a store under PC
    pub fn console_choices(&self) -> Vec<(String, String, usize, bool)> {
        let listed: Vec<&Game> = self.games.iter().filter(|g| !g.hidden).collect();
        let mut l = vec![("all".to_string(), "All consoles".to_string(), listed.len(), false)];
        let mut plats: Vec<String> = listed.iter().filter_map(|g| crate::folders::platform_of(g)).collect();
        plats.sort_by_key(|p| (crate::folders::rank(p), p.clone()));
        plats.dedup();
        for p in plats {
            let n = listed.iter().filter(|g| crate::folders::platform_of(g).as_deref() == Some(p.as_str())).count();
            l.push((p.clone(), p.clone(), n, false));
            if p != "PC" {
                continue;
            }
            let st: Vec<(&str, &str, usize)> = [("recomp", "Recomps and ports"), ("steam", "Steam"), ("epic", "Epic Games"), ("gog", "GOG")]
                .iter()
                .map(|(id, label)| (*id, *label, listed.iter().filter(|g| crate::folders::platform_of(g).as_deref() == Some("PC") && Self::store_of(g) == *id).count()))
                .filter(|x| x.2 > 0)
                .collect();
            if st.len() > 1 {
                for (id, label, n) in st {
                    l.push((format!("PC:{}", id), label.to_string(), n, true));
                }
            }
        }
        l
    }
    pub fn step_filter(&mut self, d: i32) {
        let f = self.filters();
        let i = f.iter().position(|x| x.0 == self.filter).unwrap_or(0) as i32;
        self.filter = f[((i + d).rem_euclid(f.len() as i32)) as usize].0.clone();
        crate::sound::play(crate::sound::Sfx::Move);
    }
    pub fn step_console(&mut self, d: i32) {
        let f = self.console_choices();
        let i = f.iter().position(|x| x.0 == self.console_filter).unwrap_or(0) as i32;
        self.console_filter = f[((i + d).rem_euclid(f.len() as i32)) as usize].0.clone();
        crate::sound::play(crate::sound::Sfx::Move);
    }
    pub fn updates(&self) -> Vec<usize> {
        (0..self.games.len()).filter(|&i| !self.games[i].hidden && self.games[i].state() == State::Update).collect()
    }

    /// an installed game that still lacks what only the player can give it (NeedsFiles.cs)
    pub fn needs_files(&mut self, i: usize) -> bool {
        let g = &self.games[i];
        if g.by_store() || g.inst.is_none() || g.is_busy() || g.dir.is_empty() {
            return false;
        }
        if let Some((t, v)) = self.needs_seen.get(&g.id) {
            if t.elapsed() < Duration::from_secs(5) {
                return *v;
            }
        }
        let mut want: Vec<String> = vec![];
        if let Some(r) = g.ready.as_deref().filter(|r| !r.is_empty()) {
            want.extend(r.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()));
        } else if let Some(c) = g.rom.copy_as.clone().filter(|c| !c.is_empty()) {
            want.push(c);
        } else if let Some(c) = g.rom.copy_in.first() {
            want.push(c.clone());
        }
        let needs = !want.is_empty() && !want.iter().any(|w| found(&g.dir, w));
        let id = g.id.clone();
        self.needs_seen.insert(id, (Instant::now(), needs));
        needs
    }

    pub fn show_game(&mut self, i: usize) {
        if i < self.games.len() {
            self.sel = i;
            if self.games[i].inst.is_some() {
                settings::set("LastGame", &self.games[i].id.clone());
            }
        }
    }
    pub fn open_game_page(&mut self, i: usize) {
        self.show_game(i);
        if self.page != Page::Game {
            self.game_back = self.page;
        }
        self.page = Page::Game;
        self.nav.focus = Some("g:start".into());
        self.load_hero(i);
        self.ask_size(i);
    }
    pub fn go(&mut self, p: Page) {
        if p == Page::All || p == Page::Home {
            settings::set("LastPage", if p == Page::All { "all" } else { "home" });
            settings::save();
        }
        self.page = p;
        self.nav.focus = None;
    }
    pub fn back(&mut self) {
        if self.ov.is_some() {
            self.overlay_back();
            return;
        }
        if self.dialog.is_some() {
            // one step back inside a page first: a letter to Mail, a note or a code being typed to its list
            self.dialog = match self.dialog.take() {
                Some(Dialog::Mail { open: Some(_) }) => Some(Dialog::Mail { open: None }),
                Some(Dialog::Board { day, note: Some(_) }) => Some(Dialog::Board { day, note: None }),
                _ => None,
            };
            return;
        }
        if self.chan_prev.is_some() && self.page == Page::Home {
            self.close_channel();
            return;
        }
        if self.page == Page::Home && self.close_folder() {
            return;
        }
        match self.page {
            Page::Game => self.page = self.game_back,
            Page::Home => {}
            _ => self.page = Page::Home,
        }
        self.nav.focus = None;
    }

    // ---------- pictures ----------
    fn pump_faces(&mut self, ctx: &egui::Context) {
        if self.faces_loading || self.face_queue.is_empty() {
            return;
        }
        self.faces_loading = true;
        let list = std::mem::take(&mut self.face_queue);
        let (tx, c, drawn) = (self.tx.clone(), ctx.clone(), self.args.drawn_icons);
        std::thread::spawn(move || {
            for g in list {
                let (t2, c2) = (tx.clone(), c.clone());
                let mut face = icons::load(&g, drawn, move || {
                    let _ = t2.send(Msg::Refresh);
                    c2.request_repaint();
                });
                face.blur = icons::blurred(&face.rgba, face.w, face.h);
                if tx.send(Msg::Face { id: g.id.clone(), face }).is_err() {
                    return;
                }
                c.request_repaint();
            }
            let _ = tx.send(Msg::Refresh);
        });
    }
    pub fn reload_face(&mut self, i: usize) {
        self.face_queue.push(self.games[i].clone());
    }
    pub fn load_hero(&mut self, i: usize) {
        let g = self.games[i].clone();
        if self.heroes.contains_key(&g.id) || self.args.drawn_icons || !g.by_store() {
            return;
        }
        self.heroes.insert(g.id.clone(), None);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let t2 = tx.clone();
            let g2 = g.clone();
            let file = stores::hero_file(&g, move || {
                if let Some(f) = stores::hero_file(&g2, || {}) {
                    let _ = t2.send(Msg::Hero { id: g2.id.clone(), face: icons::hero(&f) });
                }
            });
            if let Some(f) = file {
                let _ = tx.send(Msg::Hero { id: g.id.clone(), face: icons::hero(&f) });
            }
        });
    }
    /// the game's logo, looked for in the background the first time
    pub fn load_logo(&mut self, i: usize) {
        if self.args.drawn_icons || self.logos.contains_key(&self.games[i].id) {
            return;
        }
        let g = self.games[i].clone();
        self.logos.insert(g.id.clone(), None);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let (t2, c2, g2) = (tx.clone(), ctx.clone(), g.clone());
            let file = stores::logo_file(&g, move || {
                if let Some(f) = stores::logo_file(&g2, || {}) {
                    let _ = t2.send(Msg::Logo { id: g2.id.clone(), face: icons::logo(&f) });
                    c2.request_repaint();
                }
            });
            if let Some(f) = file {
                let _ = tx.send(Msg::Logo { id: g.id.clone(), face: icons::logo(&f) });
                ctx.request_repaint();
            }
        });
    }
    /// the logo button on a game's page: choose a picture, or take your own away again
    pub fn choose_logo(&mut self, i: usize) {
        let g = self.games[i].clone();
        let own = stores::own_logo(&g);
        if own.is_file() {
            let _ = std::fs::remove_file(&own);
            self.set_step(format!("{}: your logo is gone, the usual one is back.", g.name), self.pal.accent);
        } else {
            let Some(f) = rfd::FileDialog::new().set_title("Choose a logo (a PNG with a see-through background looks best)").add_filter("Pictures", &["png"]).pick_file() else { return };
            if icons::logo(&f).is_none() {
                self.set_step("That picture couldn't be used as a logo.", self.pal.red());
                return;
            }
            let _ = std::fs::create_dir_all(own.parent().unwrap_or(&own));
            if let Err(e) = std::fs::copy(&f, &own) {
                self.set_step(format!("The logo couldn't be saved: {}", e), self.pal.red());
                return;
            }
            self.set_step(format!("{} has a new logo on Home.", g.name), self.pal.accent);
        }
        self.logos.remove(&g.id);
    }
    /// your screenshots of a game, newest first
    pub fn shots_of(&self, i: usize) -> Vec<crate::album::Shot> {
        crate::album::know(&self.games);
        let name = crate::album::safe_name(&self.games[i].name);
        crate::album::recent().iter().filter(|s| s.game == name).cloned().collect()
    }
    /// a wide picture of a game: the store's, else your newest screenshot of it
    pub fn wide_art(&mut self, i: usize) -> Option<TextureHandle> {
        self.load_hero(i);
        if let Some(t) = self.heroes.get(&self.games[i].id).cloned().flatten() {
            return Some(t);
        }
        let s = self.shots_of(i).into_iter().next()?;
        self.album_picture(&s.file, 1600)
    }
    pub fn ask_size(&mut self, i: usize) {
        let g = self.games[i].clone();
        if g.inst.is_none() || g.dir.is_empty() || !self.size_asked.insert(g.id.clone()) {
            return;
        }
        let known = stores::known_size(&g);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if known > 0 {
                let _ = tx.send(Msg::Size { id: g.id, bytes: known, files: 0 });
                return;
            }
            let (mut bytes, mut files) = (0u64, 0u64);
            fn walk(p: &std::path::Path, b: &mut u64, f: &mut u64) {
                for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                    let Ok(ft) = e.file_type() else { continue };
                    if ft.is_dir() {
                        walk(&e.path(), b, f);
                    } else if let Ok(m) = e.metadata() {
                        *b += m.len();
                        *f += 1;
                    }
                }
            }
            walk(std::path::Path::new(&g.dir), &mut bytes, &mut files);
            let _ = tx.send(Msg::Size { id: g.id, bytes, files });
        });
    }

    fn handle_msgs(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Face { id, face } => {
                    let ci = egui::ColorImage::from_rgba_unmultiplied([face.w, face.h], &face.rgba);
                    let opt = if face.pixel { egui::TextureOptions::NEAREST } else { egui::TextureOptions::LINEAR };
                    self.faces.insert(id.clone(), ctx.load_texture(format!("face-{}", id), ci, opt));
                    match face.full {
                        Some((px, side)) => {
                            let ci = egui::ColorImage::from_rgba_unmultiplied([side, side], &px);
                            self.arts.insert(id.clone(), ctx.load_texture(format!("art-{}", id), ci, opt));
                        }
                        None => {
                            self.arts.remove(&id);
                        }
                    }
                    if let (Some((px, w, h)), false) = (face.blur, self.heroes.get(&id).map(|h| h.is_some()).unwrap_or(false)) {
                        self.blurs.insert(id.clone(), ctx.load_texture(format!("blur-{}", id), egui::ColorImage::from_rgba_premultiplied([w, h], &px), egui::TextureOptions::LINEAR));
                    }
                }
                Msg::Hero { id, mut face } => {
                    if let Some((px, w, h)) = face.as_mut().and_then(|f| f.blur.take()) {
                        self.blurs.insert(id.clone(), ctx.load_texture(format!("blur-{}", id), egui::ColorImage::from_rgba_premultiplied([w, h], &px), egui::TextureOptions::LINEAR));
                    }
                    let t = face.map(|f| ctx.load_texture(format!("hero-{}", id), egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba), egui::TextureOptions::LINEAR));
                    self.heroes.insert(id, t);
                }
                Msg::Logo { id, face } => {
                    let logo = face.and_then(|mut f| {
                        let (px, w, h) = f.blur.take()?;
                        let o = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
                        Some(Logo {
                            tex: ctx.load_texture(format!("logo-{}", id), egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba), o),
                            shadow: ctx.load_texture(format!("logo-shadow-{}", id), egui::ColorImage::from_rgba_premultiplied([w, h], &px), egui::TextureOptions::LINEAR),
                            bright: f.is_art,
                        })
                    });
                    self.logos.insert(id, logo);
                }
                Msg::Refresh => {
                    self.faces_loading = false;
                    // store artwork that has finished downloading since
                    let missing: Vec<Game> = self.games.iter().filter(|g| g.by_store() && g.store.is_some()).filter(|g| {
                        stores::art_file(g, || {}).is_some() && self.faces.get(&g.id).map(|_| false).unwrap_or(true)
                    }).cloned().collect();
                    self.face_queue.extend(missing);
                }
                Msg::Show => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    self.fullscreen = true;
                }
                Msg::Size { id, bytes, files } => {
                    self.sizes.insert(id, (bytes, files));
                }
                Msg::Token(r) => self.token_info = Some(r),
                Msg::GameSeen(run) => {
                    if let Some(p) = self.playing.as_mut().filter(|p| p.run == run) {
                        p.seen = true;
                    }
                }
                Msg::GameClosed(run) => {
                    if self.playing.as_ref().map(|p| p.run == run).unwrap_or(false) {
                        self.game_closed(ctx);
                    }
                }
                Msg::TrayOpen => self.come_back(None, ctx),
                Msg::Overlay(open, exclusive) => self.on_overlay(open, exclusive),
                Msg::Note(s) => self.set_step(s, self.pal.teal()),
                Msg::SaverPicture(f, game) => self.saver_loaded(f, game, ctx),
                Msg::AlbumPicture(file, face) => {
                    let tex = face.map(|f| ctx.load_texture(file.to_string_lossy(), egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba), egui::TextureOptions::LINEAR));
                    self.album_pics.insert(file, tex);
                }
                Msg::Lookup { gen, idx, result, purpose } => self.on_lookup(gen, idx, result, purpose),
                Msg::DiscSay(s) => self.set_step(s, self.pal.teal()),
                Msg::DiscLog(s) => self.log(s, self.pal.muted()),
                Msg::DiscDone(i, r) => self.disc_done(i, r),
                Msg::Launcher(r) => {
                    self.launcher_checking = false;
                    if let Some(x) = r {
                        if crate::online::launcher_newer(&x.0) && self.launcher.as_ref().map(|l| l.0 != x.0).unwrap_or(true) {
                            self.log(format!("Cove {} is out (this is {}).", x.0, crate::online::LAUNCHER_VERSION), self.pal.gold());
                        }
                        self.launcher = Some(x);
                    } else if self.launcher_loud {
                        self.set_step("Couldn't reach GitHub to check for a newer launcher.", self.pal.muted());
                    }
                }
                other @ (Msg::Friends(_) | Msg::FriendNote(..) | Msg::News(..) | Msg::NewsDone | Msg::Trophies(..) | Msg::About(..) | Msg::Weather(..) | Msg::RemoteStart(_) | Msg::Watch(..)) => self.online_msg(other),
                Msg::Versions { idx, result } => {
                    if let Some(Dialog::Versions { g, list }) = &mut self.dialog {
                        if *g == idx {
                            *list = Some(result);
                        }
                    }
                }
            }
        }
    }

    // ---------- input: keyboard and controller ----------
    fn input(&mut self, ctx: &egui::Context) {
        let typing = ctx.memory(|m| m.focused().is_some());
        let mut moves = vec![];
        let mut acts: Vec<&'static str> = vec![];
        ctx.input(|i| {
            if !typing {
                for (k, d) in [(egui::Key::ArrowUp, Dir::Up), (egui::Key::ArrowDown, Dir::Down), (egui::Key::ArrowLeft, Dir::Left), (egui::Key::ArrowRight, Dir::Right)] {
                    if i.key_pressed(k) {
                        moves.push(d);
                    }
                }
                if i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space) {
                    acts.push("a");
                }
                if i.key_pressed(egui::Key::Backspace) {
                    acts.push("b");
                }
            }
            if i.key_pressed(egui::Key::Escape) {
                acts.push("b");
            }
            if i.key_pressed(egui::Key::F11) {
                acts.push("full");
            }
            if i.key_pressed(egui::Key::F5) {
                acts.push("check");
            }
        });
        if !moves.is_empty() || !acts.is_empty() {
            self.nav.pad_used = true;
        }
        if ctx.input(|i| i.pointer.delta().length() > 2.0) {
            self.nav.pad_used = false;
        }
        // the controller (XInput and others Windows knows: Xbox, PlayStation, Switch Pro)
        if let Some(gil) = self.gilrs.as_mut() {
            use gilrs::{Axis, Button, EventType};
            while let Some(ev) = gil.next_event() {
                if let EventType::ButtonPressed(b, _) = ev.event {
                    self.nav.pad_used = true;
                    match b {
                        Button::South => acts.push("a"),
                        Button::East => acts.push("b"),
                        Button::North => acts.push("y"),
                        Button::West => acts.push("x"),
                        Button::Start => acts.push("menu"),
                        Button::Select => acts.push("view"),
                        Button::RightTrigger => acts.push("rb"),
                        Button::LeftTrigger => acts.push("lb"),
                        Button::RightThumb => acts.push("rs"),
                        Button::LeftTrigger2 => acts.push("lt"),
                        Button::RightTrigger2 => acts.push("rt"),
                        Button::LeftThumb => acts.push("ls"),
                        _ => {}
                    }
                }
            }
            let mut held = None;
            self.pad_name = None;
            self.pad_turn = 0.0;
            for (_, gp) in gil.gamepads() {
                self.pad_name = Some(gp.name().to_string());
                let pull = |b| gp.button_data(b).map(|d| d.value()).unwrap_or(0.0);
                let t = gp.value(Axis::RightStickX) + pull(Button::RightTrigger2) - pull(Button::LeftTrigger2);
                if t.abs() > self.pad_turn.abs() {
                    self.pad_turn = t.clamp(-1.0, 1.0);
                }
                let (x, y) = (gp.value(Axis::LeftStickX), gp.value(Axis::LeftStickY));
                let d = if gp.is_pressed(Button::DPadUp) || y > 0.6 {
                    Some(Dir::Up)
                } else if gp.is_pressed(Button::DPadDown) || y < -0.6 {
                    Some(Dir::Down)
                } else if gp.is_pressed(Button::DPadLeft) || x < -0.6 {
                    Some(Dir::Left)
                } else if gp.is_pressed(Button::DPadRight) || x > 0.6 {
                    Some(Dir::Right)
                } else {
                    None
                };
                if d.is_some() {
                    held = d;
                    break;
                }
            }
            let rate = match settings::get("PadRepeat").as_str() {
                "slow" => 180,
                "fast" => 70,
                _ => 110,
            };
            match (held, self.pad_dir) {
                (Some(d), Some((pd, t, rep))) if d == pd => {
                    let wait = if rep { rate } else { 380 };
                    if t.elapsed() > Duration::from_millis(wait) {
                        moves.push(d);
                        self.pad_dir = Some((d, Instant::now(), true));
                    }
                }
                (Some(d), _) => {
                    self.nav.pad_used = true;
                    moves.push(d);
                    self.pad_dir = Some((d, Instant::now(), false));
                }
                (None, _) => self.pad_dir = None,
            }
        }
        // the mouse moved, clicked or scrolled, or a key: what you did (not the window's own notes, such as gaining
        // focus, which could end a screensaver as it began and show as a short darkening)
        let pointer = ctx.input(|i| {
            i.pointer.delta().length() > 0.5
                || i.pointer.any_pressed()
                || i.raw_scroll_delta != Vec2::ZERO
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::PointerButton { .. } | egui::Event::MouseWheel { .. }))
        });
        if !moves.is_empty() || !acts.is_empty() || pointer {
            self.last_input = Instant::now();
            // the screensaver goes on any key, the mouse or the controller, and that press does nothing else
            if self.saver.on {
                self.hide_saver();
                return;
            }
        }
        if self.tv.as_ref().map(|t| !t.closing).unwrap_or(false) {
            for d in moves {
                self.tv_input(Some(d), None, ctx);
            }
            for a in acts {
                self.tv_input(None, Some(a), ctx);
            }
            return;
        }
        if self.flip.is_some() {
            for d in moves {
                self.flip_input(Some(d), None, ctx);
            }
            for a in acts {
                self.flip_input(None, Some(a), ctx);
            }
            return;
        }
        if self.pixel.is_some() {
            for d in moves {
                self.pixel_input(Some(d), None, ctx);
            }
            for a in acts {
                self.pixel_input(None, Some(a), ctx);
            }
            return;
        }
        if self.plaza.is_some() && self.creator.is_none() {
            for d in moves {
                self.plaza_input(Some(d), None, ctx);
            }
            for a in acts {
                self.plaza_input(None, Some(a), ctx);
            }
            return;
        }
        if self.creator.is_some() {
            for d in moves {
                self.creator_input(Some(d), None, ctx);
            }
            for a in acts {
                self.creator_input(None, Some(a), ctx);
            }
            return;
        }
        for d in moves {
            if self.ov.is_some() && matches!(d, Dir::Left | Dir::Right) && self.overlay_side(if matches!(d, Dir::Right) { 1 } else { -1 }) {
                continue;
            }
            let own = if self.page == Page::Consoles && self.dialog.is_none() && self.ov.is_none() { self.consoles_move(d) } else { None };
            let ok = own.unwrap_or_else(|| self.nav.moved(d));
            crate::sound::play(if ok { crate::sound::Sfx::Move } else { crate::sound::Sfx::Bump });
        }
        for a in acts {
            match a {
                "a" if self.nav.focus.is_some() => crate::sound::play(crate::sound::Sfx::Select),
                "b" if self.dialog.is_some() || self.page != Page::Home => crate::sound::play(crate::sound::Sfx::Back),
                _ => {}
            }
            self.action(a, ctx);
        }
    }
    fn action(&mut self, a: &str, ctx: &egui::Context) {
        if self.dialog.is_some() || self.ov.is_some() {
            if let Some(k) = ["lb", "rb", "x", "y"].into_iter().find(|k| *k == a) {
                self.shoulder = Some(k);
                if self.ov.is_some() {
                    return; // the in-game menu's music buttons (ui.rs overlay)
                }
            }
        }
        if self.dialog.is_none() && self.chan_prev.is_some() && self.page == Page::Home && (a == "lb" || a == "rb") {
            self.chan_step(if a == "rb" { 1 } else { -1 });
            return;
        }
        match a {
            "a" => {
                if let Some(f) = self.nav.focus.clone() {
                    self.nav.activate = Some(f);
                }
            }
            "b" => self.back(),
            "full" | "view" => self.toggle_fullscreen(ctx),
            "check" => self.check_all(true),
            "menu" => {
                if self.dialog.is_none() {
                    self.go(if self.page == Page::Settings { Page::Home } else { Page::Settings });
                }
            }
            "rs" => {
                if self.dialog.is_none() {
                    self.go(if self.page == Page::All { Page::Home } else { Page::All });
                }
            }
            "y" => {
                if self.dialog.is_none() && matches!(self.page, Page::Home | Page::All | Page::Consoles) {
                    if let Some(i) = self.focused_game() {
                        self.open_game_page(i);
                    }
                }
            }
            "x" => {
                if self.dialog.is_none() {
                    if let Some(i) = self.focused_game().or(Some(self.sel)) {
                        if self.games[i].state() == State::Update {
                            self.start_queue(vec![i]);
                        }
                    }
                }
            }
            "rb" => {
                if self.dialog.is_none() && matches!(self.page, Page::Home | Page::Game | Page::Consoles) {
                    let i = self.focused_game().unwrap_or(self.sel);
                    self.toggle_favourite(i);
                }
            }
            "lb" => {
                if self.dialog.is_none() && self.page == Page::All {
                    self.step_filter(1);
                } else if self.dialog.is_none() {
                    self.open_players(None);
                }
            }
            "ls" => {
                if self.dialog.is_none() && self.page == Page::All {
                    self.step_console(1);
                } else if self.dialog.is_none() && self.ov.is_none() && self.page == Page::Consoles {
                    self.back();
                } else if self.dialog.is_none() && self.ov.is_none() && self.page == Page::Home && self.style == "glow" {
                    self.open_consoles();
                }
            }
            _ => {}
        }
    }
    /// Channels: the channel page closes, the grid has its channel picked again
    pub fn close_channel(&mut self) {
        if let Some(g) = self.chan_prev.take() {
            crate::sound::play(crate::sound::Sfx::Back);
            self.sel = g;
            self.nav.focus = Some(format!("tile:{}", self.games[g].id));
        }
    }
    /// Channels: the channel before or after
    pub fn chan_step(&mut self, d: i32) {
        let Some(g) = self.chan_prev else { return };
        let row = self.home_row();
        let i = row.iter().position(|&x| x == g).map(|i| i as i32 + d).unwrap_or(-1);
        if i < 0 || i >= row.len() as i32 {
            crate::sound::play(crate::sound::Sfx::Bump);
            return;
        }
        crate::sound::play(crate::sound::Sfx::Move);
        self.chan_prev = Some(row[i as usize]);
        self.sel = row[i as usize];
    }
    pub fn focused_game(&self) -> Option<usize> {
        let f = self.nav.focus.as_deref()?;
        let id = f.strip_prefix("tile:").or_else(|| f.strip_prefix("jump:")).or_else(|| f.strip_prefix("while:")).or_else(|| f.strip_prefix("all:"))?;
        self.games.iter().position(|g| g.id == id)
    }
    pub fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        crate::win::window_edges(crate::desk::main_hwnd(), !self.fullscreen);
        settings::set("Fullscreen", if self.fullscreen { "True" } else { "" });
        settings::save();
    }
    /// -snapshot <png>: a picture of the window, written by the window itself (as Cove.exe's -Snapshot)
    fn snapshot(&mut self, ctx: &egui::Context) {
        let Some(file) = self.args.snapshot.clone() else { return };
        let due = *self.snap.get_or_insert_with(|| Instant::now() + Duration::from_millis(self.args.snapshot_delay.unwrap_or(4000)));
        // 1.5 s before the picture; in a longer run after 4 s, so COVE_PROFILE measures what it opened
        let lead = self.args.snapshot_delay.unwrap_or(4000).saturating_sub(4000).max(1500);
        if due.saturating_duration_since(Instant::now()) < Duration::from_millis(lead) {
            if let Some(f) = self.args.focus.take() {
                // "page:totk" is that game's page
                if let Some(i) = f.strip_prefix("page:").and_then(|id| self.games.iter().position(|g| g.id == id)) {
                    self.open_game_page(i);
                    return;
                }
                if let Some(i) = f.strip_prefix("rom:").and_then(|id| self.games.iter().position(|g| g.id == id)) {
                    self.open_rom_picker(i);
                    if let Some(Dialog::Rom { nsp_open, .. }) = &mut self.dialog {
                        *nsp_open = true;
                    }
                    return;
                }
                if f == "plaza" || f.starts_with("plaza:") {
                    self.open_plaza(ctx);
                    if let (Some(p), Some(ago)) = (self.plaza.as_mut(), f.strip_prefix("plaza:grab=").and_then(|x| x.parse().ok())) {
                        p.pretend_ago = ago;
                    }
                    if f == "plaza:whistle" {
                        self.plaza_do("whistle", ctx);
                    }
                    return;
                }
                // "creator:Hair" is the character maker on that tab
                if let Some(t) = f.strip_prefix("creator:") {
                    self.open_creator(ctx);
                    if let (Some(c), Some(i)) = (self.creator.as_mut(), crate::avatar::tabs().iter().position(|x| x.name == t)) {
                        c.select_tab(i as i64);
                    }
                    return;
                }
                // "consoles:N64" is the carousel on that console; "consoles:N64/rrd" goes right, right and down there
                if let Some(p) = f.strip_prefix("consoles:") {
                    let (con, moves) = p.split_once('/').unwrap_or((p, ""));
                    self.con = con.to_string();
                    self.open_consoles();
                    self.args.focus = Some(format!("moves:{}", moves));
                    return;
                }
                if let Some(m) = f.strip_prefix("moves:") {
                    let mut said = vec![];
                    for ch in m.chars() {
                        let d = match ch {
                            'l' => Dir::Left,
                            'r' => Dir::Right,
                            'u' => Dir::Up,
                            _ => Dir::Down,
                        };
                        let ok = self.consoles_move(d);
                        said.push(format!("{} {:?} {}", ch, ok, self.nav.focus.clone().unwrap_or_default()));
                    }
                    let _ = std::fs::write(format!("{}.txt", file), said.join("\n"));
                    return;
                }
                // "hero:shots!" is pressed too
                if let Some(k) = f.strip_suffix('!') {
                    self.nav.activate = Some(k.to_string());
                }
                self.nav.focus = Some(f.trim_end_matches('!').to_string());
            }
        }
        let got = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(img) = got {
            let px: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
            let _ = image::save_buffer(&file, &px, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8);
            self.quit = true;
        } else if Instant::now() >= due {
            self.snap = Some(Instant::now() + Duration::from_secs(5));
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    pub fn set_sort(&mut self, s: &str) {
        self.sort = s.into();
        settings::set("SortMode", s);
        settings::save();
    }
    pub fn toggle_favourite(&mut self, i: usize) {
        let id = self.games[i].id.clone();
        self.profiles.toggle_fav(&id);
        let on = self.profiles.is_fav(&id);
        let name = self.games[i].name.clone();
        if on {
            self.set_step(format!("{} is a favourite: it leads the home row.", name), self.pal.teal());
        } else {
            self.set_step(format!("{} isn't a favourite any more.", name), self.pal.muted());
        }
    }
    pub fn hide_game(&mut self, i: usize) {
        self.games[i].hidden = true;
        self.save_hidden();
        let name = self.games[i].name.clone();
        self.set_step(format!("{} is hidden. Settings > Library shows it again.", name), self.pal.muted());
        if self.page == Page::Game {
            self.page = self.game_back;
        }
    }
    pub fn toggle_test_versions(&mut self, i: usize) {
        let g = &self.games[i];
        let on = !engine::test_versions(g);
        let (id, name) = (g.id.clone(), g.name.clone());
        settings::set(&format!("TestVersions:{}", id), if on { "on" } else { "" });
        settings::save();
        self.set_step(
            if on {
                format!("{}: test versions on. A newer test version shows as an update; they can have bugs.", name)
            } else {
                format!("{}: test versions off. The next full release shows as an update.", name)
            },
            self.pal.teal(),
        );
        self.check_all(true);
    }
    /// something on screen that keeps the screensaver away (the TV, the browser, the creator...)
    pub fn overlay_blocks_saver(&self) -> bool {
        false
    }
    /// something that has its own sound, so the home music waits
    pub fn music_held(&self) -> bool {
        false
    }
    /// Settings > Theme: a launcher style, and its first theme (or the one in use, if it's that style's)
    pub fn set_style(&mut self, id: &str, ctx: &egui::Context) {
        crate::styles::set_current(id);
        self.style = crate::styles::current_id();
        self.chan_prev = None;
        settings::set("LauncherStyle", self.style);
        let keep = crate::theme::ALL.iter().any(|t| t.id == self.theme_id && t.style == self.style);
        if !keep {
            if let Some(t) = crate::theme::ALL.iter().find(|t| t.style == self.style) {
                let tid = t.id;
                self.set_theme(tid, ctx);
                return;
            }
        }
        settings::save();
    }
    pub fn set_theme(&mut self, id: &str, ctx: &egui::Context) {
        let (p, d) = Palette::of(id);
        theme::activate(&p);
        self.pal = p;
        self.theme_id = d.id.into();
        settings::set("Theme", d.id);
        settings::save();
        crate::ui::apply_style(ctx, &self.pal);
    }
}

fn found(dir: &str, rel: &str) -> bool {
    let p = data::combine(dir, &data::expand(rel));
    if !p.contains('*') && !p.contains('?') {
        return std::path::Path::new(&p).exists();
    }
    if engine::glob(&p).is_some() {
        return true;
    }
    let pp = std::path::Path::new(&p);
    let (Some(parent), Some(name)) = (pp.parent(), pp.file_name()) else { return false };
    let name = name.to_string_lossy().to_string();
    std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| e.path().is_dir() && engine::like(&e.file_name().to_string_lossy(), &name))
}

impl eframe::App for App {
    /// "-snapshot ... -focus plaza:grab=2.5" picks somebody up with a made-up mouse, 2.5 s before the picture is taken
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if self.args.snapshot.is_none() {
            return;
        }
        if let (Some(p), Some(r)) = (self.plaza.as_mut().filter(|p| p.pretend_ago > 0.0), raw.screen_rect) {
            p.pretend(p.pretend_ago, r, raw);
        }
    }
    /// the window is see-through where nothing is drawn: the in-game menu lets the game show around its panel
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.first_frame {
            self.first_frame = false;
            crate::ui::apply_style(ctx, &self.pal);
            crate::win::window_edges(crate::desk::main_hwnd(), !self.fullscreen);
            if self.ov.is_none() {
                crate::win::see_through(crate::desk::main_hwnd(), false);
            }
        }
        crate::hang::beat("the frame's start");
        {
            let focused = ctx.input(|i| i.focused);
            if focused != self.flick.0 {
                self.flick.0 = focused;
                if focused {
                    crate::hang::mark("window gets focus");
                } else {
                    // who took it (a helper program flashing a window of its own would)
                    let who = crate::pad_mouse::front_process().map(|(pid, n)| format!("{} (pid {})", if n.is_empty() { "?" } else { &n }, pid)).unwrap_or_else(|| "nothing / Cove itself".into());
                    crate::hang::mark(&format!("window loses focus to {}", who));
                    std::thread::spawn(|| {
                        // a short-lived window may be gone by the frame: look again a few times
                        for ms in [30u64, 80, 150] {
                            std::thread::sleep(std::time::Duration::from_millis(ms));
                            if let Some((pid, n)) = crate::pad_mouse::front_process() {
                                crate::hang::mark(&format!("  in front after {} ms: {} (pid {})", ms, n, pid));
                            }
                        }
                    });
                }
            }
            let d = self.dialog.as_ref().map(|d| format!("{:?}", std::mem::discriminant(d)));
            if d != self.flick.1 {
                crate::hang::mark(&match &d {
                    Some(k) => format!("a dialog opens, dimmed behind ({})", k),
                    None => "the dialog closes".into(),
                });
                self.flick.1 = d;
            }
            let now = Instant::now();
            if let Some(t) = self.flick.2 {
                let gap = (now - t).as_millis();
                if gap > 50 && focused {
                    crate::hang::mark(&format!("a slow frame: {} ms since the last one", gap));
                }
            }
            self.flick.2 = Some(now);
        }
        self.snapshot(ctx);
        let mut prof = std::mem::replace(&mut self.prof, crate::hang::Prof::new_off());
        let t = std::time::Instant::now();
        crate::hang::at("TV & Movies' picture (mpv)");
        crate::ui::tv_ui::gl(self, ctx, frame);
        let t = prof.add("tv", t);
        crate::hang::at("the messages from the background work");
        self.handle_msgs(ctx);
        let t = prof.add("msgs", t);
        crate::hang::at("the rest of the frame (input, drawing)");
        self.pump_faces(ctx);
        let t = prof.add("faces", t);
        self.input(ctx);
        let t = prof.add("input", t);
        self.tick(ctx);
        let t = prof.add("tick", t);
        self.tick_extras(ctx);
        let t = prof.add("extras", t);
        self.tick_online();
        let t = prof.add("online", t);
        self.nav.prev_stops = std::mem::take(&mut self.nav.stops);
        crate::ui::draw(self, ctx);
        crate::hang::covers(ctx);
        prof.add("draw", t);
        if std::env::var("COVE_PROFILE").is_ok() {
            let ev: Vec<String> = ctx.input(|i| i.raw.events.iter().map(|e| format!("{:?}", e).chars().take(24).collect()).collect());
            crate::hang::cause(&format!("events {}", ev.first().cloned().unwrap_or_else(|| "none".into())));
            crate::hang::cause(&format!("dt {}", (ctx.input(|i| i.unstable_dt) * 1000.0).round()));
            for c in ctx.repaint_causes() {
                crate::hang::cause(&format!("{}", c));
            }
        }
        prof.frame_done(&paths().logs);
        self.prof = prof;
        if self.nav.focus.is_some() && !self.nav.prev_stops.iter().chain(self.nav.stops.iter()).any(|s| Some(&s.0) == self.nav.focus.as_ref()) {
            // the focused control went away (a page changed): the first one on the page
            self.nav.focus = self.nav.stops.first().map(|s| s.0.clone());
        }
        self.nav.activate = None;
        // the installer is waiting for Cove to close
        self.quit |= crate::selfupdate::ready();
        if self.quit {
            settings::save();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // the clock, the controller and the background work keep the window ticking. egui takes a frame's time
        // (1/60 s) off every delay asked for, so 16 ms meant "at once": the window was drawn at the screen's full rate
        // (240 times a second) whenever a controller was connected. 33 ms gives 60 a second.
        let busy = self.running || self.checking || self.indeterminate || self.faces_loading;
        ctx.request_repaint_after(if self.pad_name.is_some() || busy { Duration::from_millis(33) } else { Duration::from_millis(500) });
        // in front: a picture every refresh of the screen, steadily. A full-screen OpenGL window is treated as a game
        // by G-Sync / FreeSync, which follows its frame rate: one going from 20 to 240 a second and back as you moved
        // around made the whole screen flicker darker (Cove.exe, drawn by Windows itself, never had that).
        // 60 a second, paced here (240, the screen's rate, kept a whole processor core busy); a frame asked for sooner
        // (the mouse moving) waits its turn, so the rate stays even
        if ctx.input(|i| i.focused) && self.playing.is_none() && !self.in_tray && settings::get("SteadyFrames") != "off" {
            let step = Duration::from_micros(16_667);
            let now = Instant::now();
            let next = self.frame_due.map(|t| if t + step < now { now } else { t }).unwrap_or(now);
            if next > now {
                std::thread::sleep(next - now);
            }
            self.frame_due = Some(next + step);
            ctx.request_repaint();
        } else {
            self.frame_due = None;
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if self.args.snapshot.is_none() {
            settings::save();
        }
    }
}

pub fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1073741824.0)
}
pub fn pos(x: f32, y: f32) -> Pos2 {
    Pos2::new(x, y)
}
pub fn v2(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}
pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    theme::mix(a, b, t)
}

