// The controller as a mouse (PadMouse.cs), for the windows that only work with one: the setup and launcher programs
// some ports come with (games.json "Helpers": Hookshot's builder, WarioLauncher, KarPur's launcher...). While one of
// those is in front the controller drives the pointer by itself; anything else can be driven the same way from the
// in-game menu (Quick settings > Controller as mouse).
//   left stick: the pointer   A: click (hold to drag)   X: right click   right stick: scroll
//   d-pad: arrow keys   LB / RB: previous / next field (Shift+Tab / Tab)   Menu: Enter   B: Escape
//   Y: the on-screen keyboard   View + Menu: the in-game menu
// It reads the controller with XInput on a thread of its own (60 times a second), so it works while another program
// is in front. Also here: making the controller buzz (XInputSetState), for the controller test.
use crate::data::Game;
use crate::overlay::{pad_state, BACK, START};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId, SetCursorPos};

static ON: AtomicBool = AtomicBool::new(false);
/// the controller browser (Browser.cs): while a browser is in front, the controller works it
static BROWSER: AtomicBool = AtomicBool::new(false);
const BROWSERS: [&str; 6] = ["msedge", "chrome", "firefox", "brave", "opera", "vivaldi"];
pub fn browser_mode(on: bool) {
    BROWSER.store(on, Ordering::Relaxed);
    if on {
        start();
    }
}
fn browser_in_front() -> bool {
    BROWSER.load(Ordering::Relaxed) && front_process().map(|(_, n)| BROWSERS.contains(&n.to_lowercase().as_str())).unwrap_or(false)
}
static HELPERS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static HELPERS_AT: Mutex<Option<Instant>> = Mutex::new(None);
/// whether the controller is a mouse now (switched on from the in-game menu)
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}
pub fn toggle() -> bool {
    let v = !on();
    ON.store(v, Ordering::Relaxed);
    start();
    v
}
/// the game has closed: the controller is a controller again
pub fn off() {
    ON.store(false, Ordering::Relaxed);
}
/// the ports' helper programs, from games.json (looked at again every few seconds)
pub fn set_helpers(games: &[Game]) {
    {
        let mut at = HELPERS_AT.lock().unwrap();
        if at.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(false) {
            return;
        }
        *at = Some(Instant::now());
    }
    let l: Vec<String> = games.iter().filter_map(|g| g.helpers.clone()).flat_map(|h| h.split(';').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect::<Vec<_>>()).collect();
    let any = !l.is_empty();
    *HELPERS.lock().unwrap() = l;
    if any {
        start();
    }
}
pub(crate) fn front_process() -> Option<(u32, String)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(w, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return Some((pid, String::new()));
        }
        let mut buf = [0u16; 520];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 {
            return Some((pid, String::new()));
        }
        let path = String::from_utf16_lossy(&buf[..n as usize]);
        let name = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        Some((pid, name))
    }
}
/// is one of the ports' own setup or launcher windows in front?
fn helper_in_front() -> bool {
    let Some((_, name)) = front_process() else { return false };
    if name.is_empty() {
        return false;
    }
    let n = name.to_lowercase();
    HELPERS.lock().unwrap().iter().any(|p| {
        let p = p.to_lowercase();
        match p.strip_suffix('*') {
            Some(pre) => n.starts_with(pre),
            None => n == p,
        }
    })
}

// ---------- sending the mouse and the keys ----------
fn send(inputs: &[INPUT]) {
    unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}
fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) {
    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    send(&[i]);
}
fn key(vk: VIRTUAL_KEY, up: bool) {
    let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } } };
    send(&[i]);
}
fn chord(keys: &[VIRTUAL_KEY]) {
    for k in keys {
        key(*k, false);
    }
    for k in keys.iter().rev() {
        key(*k, true);
    }
}

struct Feel {
    browser: bool,
    prev: u16,
    left: bool,
    scroll: f64,
    hscroll: f64,
}
const A: u16 = 0x1000;
const B: u16 = 0x2000;
const X: u16 = 0x4000;
const Y: u16 = 0x8000;
const LB: u16 = 0x100;
const RB: u16 = 0x200;
const UP: u16 = 0x1;
const DOWN: u16 = 0x2;
const LEFT: u16 = 0x4;
const RIGHT: u16 = 0x8;

/// one controller reading while the controller is a mouse
fn step(f: &mut Feel, st: &crate::overlay::PadState) {
    let b = st.buttons;
    let (pressed, released) = (b & !f.prev, f.prev & !b);
    f.prev = b;
    let (lx, ly) = (st.lx as f64 / 32767.0, st.ly as f64 / 32767.0);
    let mag = (lx * lx + ly * ly).sqrt();
    if mag > 0.2 {
        let k = ((mag - 0.2) / 0.8).powf(1.8) * 24.0 / mag;
        unsafe {
            let mut p = std::mem::zeroed();
            GetCursorPos(&mut p);
            SetCursorPos(p.x + (lx * k).round() as i32, p.y - (ly * k).round() as i32);
        }
    }
    let (rx, ry) = (st.rx as f64 / 32767.0, st.ry as f64 / 32767.0);
    if ry.abs() > 0.25 {
        f.scroll += ry.signum() * ((ry.abs() - 0.25) / 0.75).powf(1.5) * 40.0;
        let n = f.scroll as i32;
        if n != 0 {
            mouse(MOUSEEVENTF_WHEEL, n);
            f.scroll -= n as f64;
        }
    } else {
        f.scroll = 0.0;
    }
    if rx.abs() > 0.35 {
        f.hscroll += rx.signum() * ((rx.abs() - 0.35) / 0.65).powf(1.5) * 40.0;
        let n = f.hscroll as i32;
        if n != 0 {
            mouse(MOUSEEVENTF_HWHEEL, n);
            f.hscroll -= n as f64;
        }
    } else {
        f.hscroll = 0.0;
    }
    if pressed & A != 0 {
        mouse(MOUSEEVENTF_LEFTDOWN, 0);
        f.left = true;
    }
    if released & A != 0 && f.left {
        mouse(MOUSEEVENTF_LEFTUP, 0);
        f.left = false;
    }
    if pressed & X != 0 {
        mouse(MOUSEEVENTF_RIGHTDOWN, 0);
        mouse(MOUSEEVENTF_RIGHTUP, 0);
    }
    if pressed & Y != 0 {
        // Windows' on-screen keyboard
        let _ = crate::win::shell_execute("osk.exe", None, None, false);
    }
    if f.browser {
        // a browser: B back, LB / RB the tabs, Menu the address bar (with the keyboard), View full screen; the Xbox /
        // PS / Home button (or View + Menu) back to the launcher
        if pressed & B != 0 {
            chord(&[VK_MENU, VK_LEFT]);
        }
        if pressed & LB != 0 {
            chord(&[VK_CONTROL, VK_SHIFT, VK_TAB]);
        }
        if pressed & RB != 0 {
            chord(&[VK_CONTROL, VK_TAB]);
        }
        if pressed & START != 0 && b & BACK == 0 {
            chord(&[VK_CONTROL, 0x4C]);
            let _ = crate::win::shell_execute("osk.exe", None, None, false);
        }
        if released & BACK != 0 && f.prev & START == 0 && pressed & START == 0 && b & START == 0 {
            chord(&[VK_F11]);
        }
        if pressed & crate::overlay::GUIDE_BIT != 0 || (b & (BACK | START)) == (BACK | START) && (pressed & (BACK | START)) != 0 {
            release(f);
            crate::desk::show_main();
            crate::sound::play(crate::sound::Sfx::Back);
        }
    } else {
        if pressed & B != 0 {
            chord(&[VK_ESCAPE]);
        }
        if pressed & START != 0 && b & BACK == 0 {
            chord(&[VK_RETURN]);
        }
        if pressed & LB != 0 {
            chord(&[VK_SHIFT, VK_TAB]);
        }
        if pressed & RB != 0 {
            chord(&[VK_TAB]);
        }
    }
    for (bit, vk) in [(UP, VK_UP), (DOWN, VK_DOWN), (LEFT, VK_LEFT), (RIGHT, VK_RIGHT)] {
        if pressed & bit != 0 {
            key(vk, false);
        }
        if released & bit != 0 {
            key(vk, true);
        }
    }
}
fn release(f: &mut Feel) {
    if f.left {
        mouse(MOUSEEVENTF_LEFTUP, 0);
        f.left = false;
    }
    f.prev = 0;
}
/// the thread: started the first time it could be needed, then it stays (asleep most of the time)
fn start() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        std::thread::Builder::new()
            .name("pad-mouse".into())
            .spawn(|| {
                let mut f = Feel { browser: false, prev: 0, left: false, scroll: 0.0, hscroll: 0.0 };
                let mut checked = Instant::now() - Duration::from_secs(1);
                let mut helper = false;
                loop {
                    if checked.elapsed() > Duration::from_millis(250) {
                        checked = Instant::now();
                        helper = helper_in_front();
                        f.browser = browser_in_front();
                    }
                    let active = (on() && front_process().is_some()) || helper || f.browser;
                    if !active {
                        release(&mut f);
                        std::thread::sleep(Duration::from_millis(if on() || BROWSER.load(Ordering::Relaxed) || !HELPERS.lock().unwrap().is_empty() { 120 } else { 600 }));
                        continue;
                    }
                    match pad_state() {
                        Some(st) => step(&mut f, &st),
                        None => release(&mut f),
                    }
                    std::thread::sleep(Duration::from_millis(16));
                }
            })
            .ok();
    });
}

// ---------- buzz ----------
#[repr(C)]
struct Vibration {
    left: u16,
    right: u16,
}
type SetState = unsafe extern "system" fn(u32, *mut Vibration) -> u32;
fn set_state() -> Option<SetState> {
    static F: OnceLock<Option<usize>> = OnceLock::new();
    let p = *F.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        for dll in ["xinput1_4.dll", "xinput9_1_0.dll"] {
            let lib = LoadLibraryW(crate::win::wide(dll).as_ptr());
            if !lib.is_null() {
                if let Some(f) = GetProcAddress(lib, b"XInputSetState\0".as_ptr()) {
                    return Some(f as usize);
                }
            }
        }
        None
    });
    p.map(|f| unsafe { std::mem::transmute::<usize, SetState>(f) })
}
/// makes every connected Xbox controller buzz: strength 0..1, for a while
pub fn rumble(strength: f64, ms: u64) {
    let Some(f) = set_state() else { return };
    let v = (strength.clamp(0.0, 1.0) * 65535.0) as u16;
    std::thread::spawn(move || {
        for i in 0..4 {
            let mut vb = Vibration { left: v, right: v };
            unsafe { f(i, &mut vb) };
        }
        std::thread::sleep(Duration::from_millis(ms));
        for i in 0..4 {
            let mut vb = Vibration { left: 0, right: 0 };
            unsafe { f(i, &mut vb) };
        }
    });
}
