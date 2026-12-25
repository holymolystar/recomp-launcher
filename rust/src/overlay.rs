// The in-game menu (Overlay.cs, OverlayPages.cs): while a game started from the launcher runs, the Xbox / PS / Home
// button (or View and Menu together, for when Steam keeps the Xbox button for itself, or the game does: Settings
// GuideLeft / GuideTaken, games.json OwnGuide) opens a panel over the game: the game, how long it's been played, the
// clock and battery, and Resume, Go to the launcher, Close the game, Quick settings, Power and Take a screenshot.
// B or the same button again resumes.
// The launcher's own window is laid over the game's screen, on top of everything, and given back after. A game in
// exclusive full screen is minimised while the menu shows (nothing can draw over it) and goes back after.
// The controller is watched on a thread of its own, since the launcher's window isn't drawing while the game runs.
use crate::app::{App, Msg};
use crate::data::{playtime, settings};
use crate::{audio, desk, sound};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// 0 no game; 1 a game runs and the Xbox button is ours; 2 the game keeps the Xbox button (View + Menu only)
static GUIDE: AtomicU8 = AtomicU8::new(0);
static OPEN: AtomicBool = AtomicBool::new(false);
pub fn set_game(mode: u8) {
    GUIDE.store(mode, Ordering::Relaxed);
}
pub fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

pub struct Overlay {
    pub page: &'static str,
    pub note: String,
    pub close_step: u8,
    pub close_at: Option<Instant>,
    pub power_armed: Option<usize>,
    pub exclusive: bool,
    pub since: Instant,
}

// ---------- the controller, read with the Xbox button too (XInput's unnamed function number 100) ----------
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct PadState {
    pub packet: u32,
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}
pub const GUIDE_BIT: u16 = 0x400;
pub const BACK: u16 = 0x20;
pub const START: u16 = 0x10;
type GetState = unsafe extern "system" fn(u32, *mut PadState) -> u32;
#[repr(C)]
struct BatteryInfo {
    kind: u8,
    level: u8,
}
type GetBattery = unsafe extern "system" fn(u32, u8, *mut BatteryInfo) -> u32;
struct XInput {
    get: Option<GetState>,
    battery: Option<GetBattery>,
}
fn xinput() -> &'static XInput {
    static X: std::sync::OnceLock<XInput> = std::sync::OnceLock::new();
    X.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let lib = LoadLibraryW(crate::win::wide("xinput1_4.dll").as_ptr());
        if lib.is_null() {
            let old = LoadLibraryW(crate::win::wide("xinput9_1_0.dll").as_ptr());
            let get = if old.is_null() { None } else { GetProcAddress(old, b"XInputGetState\0".as_ptr()).map(|f| std::mem::transmute::<_, GetState>(f)) };
            return XInput { get, battery: None };
        }
        let ex = GetProcAddress(lib, 100usize as *const u8).or_else(|| GetProcAddress(lib, b"XInputGetState\0".as_ptr()));
        XInput {
            get: ex.map(|f| std::mem::transmute::<_, GetState>(f)),
            battery: GetProcAddress(lib, b"XInputGetBatteryInformation\0".as_ptr()).map(|f| std::mem::transmute::<_, GetBattery>(f)),
        }
    })
}
static LAST: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);
/// the first connected Xbox controller (the one that answered last is asked first)
pub fn pad_state() -> Option<PadState> {
    let get = xinput().get?;
    let last = LAST.load(Ordering::Relaxed);
    for k in 0..4 {
        let i = if last >= 0 { (last + k) % 4 } else { k };
        let mut s = PadState::default();
        if unsafe { get(i as u32, &mut s) } == 0 {
            LAST.store(i, Ordering::Relaxed);
            return Some(s);
        }
        if last >= 0 {
            break;
        }
    }
    LAST.store(-1, Ordering::Relaxed);
    None
}
/// the battery of the controller that answered last (None: wired, or it can't tell)
pub fn pad_battery() -> Option<i32> {
    let f = xinput().battery?;
    let last = LAST.load(Ordering::Relaxed);
    if last < 0 {
        return None;
    }
    let mut b = BatteryInfo { kind: 0, level: 0 };
    if unsafe { f(last as u32, 0, &mut b) } != 0 || b.kind == 0 || b.kind == 1 || b.kind == 0xFF {
        return None;
    }
    Some(match b.level {
        0 => 5,
        1 => 25,
        2 => 60,
        _ => 100,
    })
}
/// the PC's battery, when it has one
pub fn pc_battery() -> Option<i32> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    unsafe {
        if GetSystemPowerStatus(&mut s) == 0 || s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
            return None;
        }
    }
    Some(s.BatteryLifePercent as i32)
}

/// the watch: the menu button while a game runs
pub fn start_watch(tx: std::sync::mpsc::Sender<Msg>, ctx: eframe::egui::Context) {
    std::thread::Builder::new()
        .name("In-game menu".into())
        .spawn(move || {
            let mut was = false;
            loop {
                let mode = GUIDE.load(Ordering::Relaxed);
                if mode == 0 && !is_open() {
                    was = false;
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }
                let Some(s) = pad_state() else {
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                };
                let b = s.buttons;
                let ours = mode != 2 || is_open();
                let key = (ours && b & GUIDE_BIT != 0) || (b & (BACK | START)) == (BACK | START);
                if key && !was && settings::get("PadMenu") != "off" {
                    let open = !is_open();
                    let exclusive = if open { desk::overlay_show() } else { false };
                    let _ = tx.send(Msg::Overlay(open, exclusive));
                    ctx.request_repaint();
                }
                was = key;
                std::thread::sleep(Duration::from_millis(16));
            }
        })
        .ok();
}

/// does the game keep the Xbox / PS / Home button for itself?
pub fn guide_left_to(g: &crate::data::Game) -> bool {
    let has = |key: &str| settings::get(key).split(',').any(|x| x == g.id);
    if has("GuideLeft") {
        return true;
    }
    if has("GuideTaken") {
        return false;
    }
    g.own_guide
}

impl App {
    pub fn overlay_set_game(&self) {
        let mode = match &self.playing {
            Some(p) if guide_left_to(&self.games[p.g]) => 2,
            Some(_) => 1,
            None => 0,
        };
        set_game(mode);
    }
    /// the game page's In-game menu button: the Xbox button for the launcher's menu, or left to the game
    pub fn toggle_guide(&mut self, i: usize) {
        let g = &self.games[i];
        let left = !guide_left_to(g);
        let with = |key: &str, on: bool| {
            let mut l: Vec<String> = settings::get(key).split(',').filter(|x| !x.is_empty() && *x != g.id).map(String::from).collect();
            if on {
                l.push(g.id.clone());
            }
            l.join(",")
        };
        let (a, b) = (with("GuideLeft", left), with("GuideTaken", !left));
        settings::set("GuideLeft", &a);
        settings::set("GuideTaken", &b);
        settings::save();
        sound::play(sound::Sfx::Select);
        let name = g.name.clone();
        self.set_step(
            if left { format!("{} keeps the Xbox button: the launcher's in-game menu opens with View + Menu there.", name) } else { format!("The Xbox button opens the launcher's in-game menu in {} (View + Menu works too).", name) },
            self.pal.teal(),
        );
        self.overlay_set_game();
    }
    pub fn on_overlay(&mut self, open: bool, exclusive: bool) {
        if open {
            if self.playing.is_none() {
                desk::overlay_hide(false, false);
                return;
            }
            OPEN.store(true, Ordering::Relaxed);
            self.ov = Some(Overlay { page: "main", note: String::new(), close_step: 0, close_at: None, power_armed: None, exclusive, since: Instant::now() });
            self.nav.focus = Some("ov:main:0".into());
            sound::play(sound::Sfx::Open);
        } else {
            self.resume_game();
        }
    }
    pub fn resume_game(&mut self) {
        if self.ov.take().is_none() {
            return;
        }
        OPEN.store(false, Ordering::Relaxed);
        sound::play(sound::Sfx::Back);
        desk::overlay_hide(true, false);
        self.nav.focus = None;
    }
    /// "Go to the launcher": the menu closes and the launcher comes back, the game keeps running
    pub fn overlay_to_launcher(&mut self, ctx: &eframe::egui::Context) {
        self.ov = None;
        OPEN.store(false, Ordering::Relaxed);
        desk::overlay_hide(false, true);
        self.come_back(None, ctx);
        self.nav.focus = None;
    }
    /// B in the menu: back to its first page, or resume
    pub fn overlay_back(&mut self) {
        let Some(o) = self.ov.as_mut() else { return };
        if o.page != "main" {
            o.page = "main";
            o.note.clear();
            o.power_armed = None;
            sound::play(sound::Sfx::Back);
            self.nav.focus = Some("ov:main:0".into());
        } else {
            self.resume_game();
        }
    }
    pub fn overlay_choose(&mut self, page: &str, k: usize, ctx: &eframe::egui::Context) {
        let Some(p) = self.playing.as_ref() else { return };
        let g = p.g;
        match (page, k) {
            ("main", 0) => self.resume_game(),
            ("main", 1) => self.overlay_to_launcher(ctx),
            ("main", 2) => {
                let o = self.ov.as_mut().unwrap();
                match o.close_step {
                    0 => {
                        o.close_step = 1;
                        o.note = "Save first: the game closes as with its own close button.".into();
                        sound::play(sound::Sfx::Bump);
                    }
                    1 => {
                        // as the window's X button would: the game can still save or ask
                        let pids = crate::engine::game_pids(&self.games[g], &crate::engine::Procs::now());
                        for h in desk::windows_of(&pids) {
                            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(h as _, windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE, 0, 0) };
                        }
                        let o = self.ov.as_mut().unwrap();
                        o.close_step = 2;
                        o.close_at = Some(Instant::now());
                        o.note.clear();
                        sound::play(sound::Sfx::Back);
                    }
                    3 => {
                        let pids = crate::engine::game_pids(&self.games[g], &crate::engine::Procs::now());
                        for pid in pids {
                            crate::win::kill(pid);
                        }
                        let o = self.ov.as_mut().unwrap();
                        o.close_step = 2;
                        o.note.clear();
                        sound::play(sound::Sfx::Back);
                    }
                    _ => {}
                }
            }
            ("main", 3) | ("main", 4) => {
                let o = self.ov.as_mut().unwrap();
                o.page = if k == 3 { "quick" } else { "power" };
                o.note.clear();
                o.power_armed = None;
                sound::play(sound::Sfx::Open);
                self.nav.focus = Some(format!("ov:{}:0", o.page));
            }
            ("main", 5) => self.overlay_screenshot(),
            ("quick", 0) => {
                audio::set_muted(!audio::muted());
                sound::play(sound::Sfx::Select);
            }
            ("quick", 1) => self.cycle_output(1),
            ("quick", 2) => {
                // Windows' Bluetooth page, to pair a controller or headset
                self.overlay_to_launcher(ctx);
                let _ = crate::win::shell_execute("ms-settings:bluetooth", None, None, false);
            }
            ("quick", 3) => {
                // the controller drives the pointer in whatever is in front (PadMouse)
                let on = crate::pad_mouse::toggle();
                sound::play(if on { sound::Sfx::ToggleOn } else { sound::Sfx::ToggleOff });
                if let Some(o) = self.ov.as_mut() {
                    o.note = if on { "The controller is a mouse now: the left stick moves the pointer, A clicks. View + Menu, then this again, turns it off.".into() } else { "The controller is a controller again.".into() };
                }
            }
            ("quick", _) | ("power", 3) => self.overlay_back(),
            ("power", k) => {
                let names = ["Sleep", "Restart", "Shut down"];
                let o = self.ov.as_mut().unwrap();
                if o.power_armed != Some(k) {
                    o.power_armed = Some(k);
                    o.note = if k == 0 { "The game waits while the PC sleeps.".into() } else { "The game closes without saving: save first.".into() };
                    sound::play(sound::Sfx::Bump);
                    let _ = names;
                    return;
                }
                sound::play(sound::Sfx::Back);
                self.ov = None;
                OPEN.store(false, Ordering::Relaxed);
                desk::overlay_hide(false, false);
                if k == 0 {
                    unsafe { windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0) };
                } else {
                    let _ = crate::win::shell_execute("shutdown", Some(if k == 1 { "/r /t 0" } else { "/s /t 0" }), None, true);
                }
            }
            _ => {}
        }
    }
    /// left / right on Quick settings: the volume in steps of 5, or the next output
    pub fn overlay_side(&mut self, d: i32) -> bool {
        let Some(o) = self.ov.as_ref() else { return false };
        if o.page != "quick" {
            return false;
        }
        match self.nav.focus.as_deref() {
            Some("ov:quick:0") => {
                let v = audio::level();
                if v >= 0 {
                    audio::set_muted(false);
                    audio::set_level((v / 5 + d) * 5);
                    sound::play(sound::Sfx::Move);
                }
                true
            }
            Some("ov:quick:1") => {
                self.cycle_output(d);
                true
            }
            _ => false,
        }
    }
    fn cycle_output(&mut self, d: i32) {
        let (outs, cur) = audio::outputs();
        let note = if outs.len() < 2 {
            sound::play(sound::Sfx::Bump);
            "Only one sound output is plugged in.".to_string()
        } else {
            let i = outs.iter().position(|o| Some(&o.id) == cur.as_ref()).unwrap_or(0) as i32;
            let n = outs.len() as i32;
            let next = &outs[((i + d) % n + n) as usize % n as usize];
            if audio::use_output(&next.id) {
                sound::play(sound::Sfx::Select);
                format!("The sound plays on {} now.", next.name)
            } else {
                sound::play(sound::Sfx::Bump);
                "Windows didn't switch the sound output.".to_string()
            }
        };
        if let Some(o) = self.ov.as_mut() {
            o.note = note;
        }
    }
    /// a picture of the game's screen into the Album: the menu steps out of the picture for a moment
    fn overlay_screenshot(&mut self) {
        let name = self.playing.as_ref().map(|p| self.games[p.g].name.clone());
        let area = desk::overlay_game_screen();
        desk::hide_main();
        std::thread::sleep(Duration::from_millis(250));
        let r = crate::album::save(name.as_deref(), area);
        desk::show_main();
        desk::bring_to_front(desk::main_hwnd() as isize);
        sound::play(if r.is_ok() { sound::Sfx::Select } else { sound::Sfx::Bump });
        if let Some(o) = self.ov.as_mut() {
            o.note = match r {
                Ok(_) => "Saved to the Album (Album on Home).".into(),
                Err(e) => format!("The screenshot didn't save: {}", e),
            };
        }
    }
    /// once a second: a close that didn't take offers to force it
    pub fn overlay_tick(&mut self) {
        let Some(p) = self.playing.as_ref() else {
            if self.ov.is_some() {
                self.ov = None;
                OPEN.store(false, Ordering::Relaxed);
                desk::overlay_hide(false, false);
            }
            return;
        };
        let g = p.g;
        let Some(o) = self.ov.as_mut() else { return };
        if o.close_step == 2 && o.close_at.map(|t| t.elapsed().as_secs() > 5).unwrap_or(false) {
            o.close_step = 3;
            o.note = format!("{} didn't close. Force close ends it at once: anything not saved is lost.", self.games[g].name);
        }
    }
    pub fn overlay_sub(&self) -> String {
        let Some(p) = self.playing.as_ref() else { return String::new() };
        let played = p.since.elapsed().as_secs_f64();
        format!("Playing for {}  \u{2022}  {} in all", playtime::format(played), playtime::format(p.before + played))
    }
}
