// The launcher on the desktop (Tray.cs, Extras.cs, Album.cs): its icon by the clock while it waits for a game, the
// small notes in the corner of the screen (over games too), the time since the PC was last touched, screenshots,
// and moving a game's window to the launcher's screen. All plain Win32: the tray icon and the toast live on a thread
// of their own with its own message loop, so they work while the launcher's window is hidden.
use crate::win::wide;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// ---------- the launcher's own window ----------
static MAIN: AtomicIsize = AtomicIsize::new(0);
pub fn set_main(h: isize) {
    MAIN.store(h, Ordering::Relaxed);
}
pub fn main_hwnd() -> HWND {
    MAIN.load(Ordering::Relaxed) as HWND
}
pub fn hide_main() {
    let h = main_hwnd();
    if !h.is_null() {
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}
/// the size of the launcher's window inside its frame, in real pixels (None while minimised or not made yet)
pub fn client_size() -> Option<(i32, i32)> {
    let h = main_hwnd();
    if h.is_null() {
        return None;
    }
    unsafe {
        if IsIconic(h) != 0 {
            return None;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetClientRect(h, &mut r) == 0 || r.right <= 0 || r.bottom <= 0 {
            return None;
        }
        Some((r.right, r.bottom))
    }
}
/// back in front, as it was (from any thread)
pub fn show_main() {
    let h = main_hwnd();
    if h.is_null() {
        return;
    }
    unsafe {
        ShowWindow(h, SW_SHOW);
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
    }
}
pub fn close_main() {
    let h = main_hwnd();
    if !h.is_null() {
        unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
    }
}
/// gives the launcher's memory back to Windows while it waits
pub fn trim_memory() {
    unsafe {
        windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(windows_sys::Win32::System::Threading::GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// seconds since the keyboard or mouse was last used
pub fn idle_seconds() -> f64 {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut li) != 0 {
            let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
            return now.wrapping_sub(li.dwTime) as f64 / 1000.0;
        }
    }
    0.0
}

// ---------- screens and windows ----------
#[derive(Clone, Copy, Debug)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
fn monitor_of(h: HWND) -> Option<(isize, Area)> {
    unsafe {
        let m = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(m, &mut mi) == 0 {
            return None;
        }
        let r = mi.rcMonitor;
        Some((m as isize, Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }))
    }
}
/// the screen the launcher is on (or the main one)
pub fn launcher_screen() -> Area {
    let h = main_hwnd();
    if !h.is_null() {
        if let Some((_, a)) = monitor_of(h) {
            return a;
        }
    }
    unsafe { Area { x: 0, y: 0, w: GetSystemMetrics(SM_CXSCREEN), h: GetSystemMetrics(SM_CYSCREEN) } }
}
pub fn screen_of(h: HWND) -> Area {
    monitor_of(h).map(|x| x.1).unwrap_or_else(launcher_screen)
}
/// the visible, titled top-level windows of some processes
pub fn windows_of(pids: &std::collections::HashSet<u32>) -> Vec<isize> {
    struct Ctx<'a>(&'a std::collections::HashSet<u32>, Vec<isize>);
    unsafe extern "system" fn cb(h: HWND, p: LPARAM) -> BOOL {
        let ctx = &mut *(p as *mut Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if ctx.0.contains(&pid) && IsWindowVisible(h) != 0 && GetWindowTextLengthW(h) > 0 && GetWindow(h, GW_OWNER).is_null() {
            ctx.1.push(h as isize);
        }
        1
    }
    let mut ctx = Ctx(pids, vec![]);
    unsafe { EnumWindows(Some(cb), &mut ctx as *mut _ as LPARAM) };
    ctx.1
}
/// a game window that opened on another screen is moved to the launcher's; one filling its screen fills this one
pub fn move_here(h: isize) -> bool {
    let h = h as HWND;
    let (Some((mine, here)), Some((theirs, there))) = (monitor_of(main_hwnd()), monitor_of(h)) else { return false };
    if mine == theirs || main_hwnd().is_null() {
        return false;
    }
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 {
            return false;
        }
        let (w, hh) = (r.right - r.left, r.bottom - r.top);
        if w >= there.w - 4 && hh >= there.h - 4 {
            SetWindowPos(h, std::ptr::null_mut(), here.x, here.y, here.w, here.h, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            let x = here.x + (r.left - there.x) * here.w / there.w.max(1);
            let y = here.y + (r.top - there.y) * here.h / there.h.max(1);
            SetWindowPos(h, std::ptr::null_mut(), x, y, w, hh, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
    true
}
/// Windows lets only the window in front hand the front to another; borrowing its input queue for a moment does it
pub fn bring_to_front(h: isize) {
    use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    let h = h as HWND;
    if h.is_null() {
        return;
    }
    unsafe {
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        let fg = GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut());
        let me = GetCurrentThreadId();
        let attached = fg != me && fg != 0 && AttachThreadInput(me, fg, 1) != 0;
        SetForegroundWindow(h);
        if attached {
            AttachThreadInput(me, fg, 0);
        }
    }
}

// ---------- the in-game menu's window (the launcher's own, put over the game and given back after) ----------
struct Before {
    place: WINDOWPLACEMENT,
    visible: bool,
    game: isize,
    exclusive: bool,
}
static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
/// Windows says a Direct3D game has the screen to itself (exclusive full screen)
pub fn exclusive_full_screen() -> bool {
    let mut st = 0;
    unsafe { SHQueryUserNotificationState(&mut st) == 0 && st == 3 }
}
pub fn foreground() -> isize {
    unsafe { GetForegroundWindow() as isize }
}
/// the launcher's window covers the game's screen, on top of everything; true when the game was in exclusive full
/// screen (it's minimised so the menu can show)
pub fn overlay_show() -> bool {
    let h = main_hwnd();
    if h.is_null() {
        return false;
    }
    crate::win::see_through(h, true);
    let mut b = BEFORE.lock().unwrap_or_else(|e| e.into_inner());
    unsafe {
        let game = GetForegroundWindow();
        let game = if game == h { b.as_ref().map(|x| x.game as HWND).unwrap_or(game) } else { game };
        let area = screen_of(game);
        if b.is_none() {
            let mut place: WINDOWPLACEMENT = std::mem::zeroed();
            place.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            GetWindowPlacement(h, &mut place);
            let exclusive = exclusive_full_screen();
            if exclusive && !game.is_null() {
                ShowWindow(game, SW_MINIMIZE);
            }
            *b = Some(Before { place, visible: IsWindowVisible(h) != 0, game: game as isize, exclusive });
        }
        ShowWindow(h, SW_SHOWNORMAL);
        SetWindowPos(h, HWND_TOPMOST, area.x, area.y, area.w, area.h, SWP_SHOWWINDOW);
    }
    drop(b);
    bring_to_front(h as isize);
    BEFORE.lock().map(|b| b.as_ref().map(|x| x.exclusive).unwrap_or(false)).unwrap_or(false)
}
/// the launcher's window goes back where it was; `to_game`: the game is brought back in front (from full screen too)
pub fn overlay_hide(to_game: bool, keep_shown: bool) {
    let h = main_hwnd();
    let Some(b) = BEFORE.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    crate::win::see_through(h, false);
    unsafe {
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        SetWindowPlacement(h, &b.place);
        if !b.visible && !keep_shown {
            ShowWindow(h, SW_HIDE);
        }
        if to_game && b.game != 0 {
            let g = b.game as HWND;
            if b.exclusive || IsIconic(g) != 0 {
                ShowWindow(g, SW_RESTORE);
            }
            bring_to_front(b.game);
        }
    }
}
/// the game's screen while the menu is open
pub fn overlay_game_screen() -> Area {
    let g = BEFORE.lock().ok().and_then(|b| b.as_ref().map(|x| x.game)).unwrap_or(0);
    if g == 0 { launcher_screen() } else { screen_of(g as HWND) }
}

/// a picture of part of the screen, saved as a PNG
pub fn screenshot(a: Area, file: &std::path::Path) -> Result<(), String> {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, a.w, a.h);
        let old = SelectObject(dc, bmp);
        BitBlt(dc, 0, 0, a.w, a.h, screen, a.x, a.y, SRCCOPY | CAPTUREBLT);
        SelectObject(dc, old);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = a.w;
        bi.bmiHeader.biHeight = -a.h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut px = vec![0u8; (a.w * a.h * 4) as usize];
        let n = GetDIBits(dc, bmp, 0, a.h as u32, px.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(std::ptr::null_mut(), screen);
        if n == 0 {
            return Err("the screen couldn't be read".into());
        }
        for p in px.chunks_mut(4) {
            p.swap(0, 2);
            p[3] = 255;
        }
        if let Some(d) = file.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        image::save_buffer(file, &px, a.w as u32, a.h as u32, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())
    }
}

// ---------- the tray icon and the toast: one thread with its own windows ----------
pub enum TrayCmd {
    Open,
    Quit,
}
const WM_TRAY: u32 = WM_APP + 1;
const WM_DO: u32 = WM_APP + 2;
const TOAST_TIMER: usize = 7;

enum Do {
    Show(String),
    Hide,
    Balloon(String, String),
    Toast(String, String),
}
struct Desk {
    tray_hwnd: isize,
    toast_hwnd: isize,
    queue: Vec<Do>,
    tray_on: bool,
    toast: (String, String),
}
static DESK: Mutex<Desk> = Mutex::new(Desk { tray_hwnd: 0, toast_hwnd: 0, queue: vec![], tray_on: false, toast: (String::new(), String::new()) });
static ON_CMD: OnceLock<Box<dyn Fn(TrayCmd) + Send + Sync>> = OnceLock::new();

/// starts the desk thread; `on` hears what the tray icon asks for
pub fn start(on: impl Fn(TrayCmd) + Send + Sync + 'static) {
    if ON_CMD.set(Box::new(on)).is_err() {
        return;
    }
    std::thread::Builder::new().name("Tray".into()).spawn(desk_thread).ok();
}
fn send(d: Do) {
    let h = {
        let Ok(mut s) = DESK.lock() else { return };
        s.queue.push(d);
        s.tray_hwnd
    };
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_DO, 0, 0) };
    }
}
/// the icon by the clock, with its tooltip
pub fn tray_show(tip: &str) {
    send(Do::Show(tip.to_string()));
}
pub fn tray_hide() {
    send(Do::Hide);
}
/// a short note by the clock (only while the icon shows)
pub fn notify(title: &str, text: &str) {
    send(Do::Balloon(title.to_string(), text.to_string()));
}
/// a small note in the corner of the screen, over games too, gone after a few seconds
pub fn toast(title: &str, text: &str) {
    send(Do::Toast(title.to_string(), text.to_string()));
    crate::sound::play(crate::sound::Sfx::Open);
}

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}
unsafe fn icon_data(h: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = h;
    d.uID = 1;
    d
}
unsafe fn app_icon() -> HICON {
    let i = LoadIconW(GetModuleHandleW(std::ptr::null()), 1 as _);
    if i.is_null() {
        LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
    } else {
        i
    }
}

fn desk_thread() {
    unsafe {
        let inst = GetModuleHandleW(std::ptr::null());
        let tray_class = wide("CoveTray");
        let toast_class = wide("CoveToast");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(tray_proc);
        wc.hInstance = inst;
        wc.lpszClassName = tray_class.as_ptr();
        RegisterClassW(&wc);
        let mut tc: WNDCLASSW = std::mem::zeroed();
        tc.lpfnWndProc = Some(toast_proc);
        tc.hInstance = inst;
        tc.lpszClassName = toast_class.as_ptr();
        tc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        RegisterClassW(&tc);
        let tray = CreateWindowExW(0, tray_class.as_ptr(), wide("Cove tray").as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        let toast = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            toast_class.as_ptr(),
            wide("Cove").as_ptr(),
            WS_POPUP,
            0,
            0,
            400,
            100,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            inst,
            std::ptr::null(),
        );
        SetLayeredWindowAttributes(toast, 0, 242, LWA_ALPHA);
        let pending = {
            let mut s = DESK.lock().unwrap_or_else(|e| e.into_inner());
            s.tray_hwnd = tray as isize;
            s.toast_hwnd = toast as isize;
            !s.queue.is_empty()
        };
        if pending {
            PostMessageW(tray, WM_DO, 0, 0);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn cmd(c: TrayCmd) {
    if let Some(f) = ON_CMD.get() {
        f(c);
    }
}

unsafe extern "system" fn tray_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_DO => {
            let (list, toast_hwnd) = {
                let mut s = DESK.lock().unwrap_or_else(|e| e.into_inner());
                (std::mem::take(&mut s.queue), s.toast_hwnd)
            };
            for d in list {
                match d {
                    Do::Show(tip) => {
                        let mut nd = icon_data(h);
                        nd.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                        nd.uCallbackMessage = WM_TRAY;
                        nd.hIcon = app_icon();
                        let tip = if tip.chars().count() > 63 { tip.chars().take(60).collect::<String>() + "..." } else { tip };
                        copy_into(&mut nd.szTip, &tip);
                        let on = DESK.lock().map(|s| s.tray_on).unwrap_or(false);
                        Shell_NotifyIconW(if on { NIM_MODIFY } else { NIM_ADD }, &nd);
                        if let Ok(mut s) = DESK.lock() {
                            s.tray_on = true;
                        }
                    }
                    Do::Hide => {
                        let nd = icon_data(h);
                        Shell_NotifyIconW(NIM_DELETE, &nd);
                        if let Ok(mut s) = DESK.lock() {
                            s.tray_on = false;
                        }
                    }
                    Do::Balloon(title, text) => {
                        if !DESK.lock().map(|s| s.tray_on).unwrap_or(false) {
                            continue;
                        }
                        let mut nd = icon_data(h);
                        nd.uFlags = NIF_INFO;
                        copy_into(&mut nd.szInfoTitle, &title);
                        copy_into(&mut nd.szInfo, &text);
                        nd.dwInfoFlags = NIIF_INFO;
                        nd.Anonymous.uTimeout = 6000;
                        Shell_NotifyIconW(NIM_MODIFY, &nd);
                    }
                    Do::Toast(title, text) => {
                        if let Ok(mut s) = DESK.lock() {
                            s.toast = (title, text);
                        }
                        show_toast(toast_hwnd as HWND);
                    }
                }
            }
            0
        }
        WM_TRAY => {
            let ev = (l & 0xFFFF) as u32;
            if ev == WM_LBUTTONDBLCLK || ev == NIN_BALLOONUSERCLICK || ev == WM_LBUTTONUP {
                cmd(TrayCmd::Open);
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, 1, wide("Open Cove").as_ptr());
                AppendMenuW(menu, MF_STRING, 2, wide("Quit").as_ptr());
                let mut p: POINT = std::mem::zeroed();
                GetCursorPos(&mut p);
                SetForegroundWindow(h);
                let c = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, std::ptr::null());
                DestroyMenu(menu);
                match c {
                    1 => cmd(TrayCmd::Open),
                    2 => {
                        let nd = icon_data(h);
                        Shell_NotifyIconW(NIM_DELETE, &nd);
                        cmd(TrayCmd::Quit)
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            let nd = icon_data(h);
            Shell_NotifyIconW(NIM_DELETE, &nd);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

fn dpi_scale(h: HWND) -> f32 {
    unsafe {
        let dc = GetDC(h);
        let d = GetDeviceCaps(dc, LOGPIXELSY as _);
        ReleaseDC(h, dc);
        if d > 0 { d as f32 / 96.0 } else { 1.0 }
    }
}
unsafe fn font(size: f32, weight: i32) -> HFONT {
    CreateFontW(-(size as i32), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, CLEARTYPE_QUALITY as _, 0, wide("Segoe UI").as_ptr())
}
fn toast_text() -> (Vec<u16>, Vec<u16>) {
    let s = DESK.lock().unwrap_or_else(|e| e.into_inner());
    // ending in a 0, so the pointer always points at real memory, even for no text (DrawTextW is given -1: up to the 0)
    (s.toast.0.encode_utf16().chain(std::iter::once(0)).collect(), s.toast.1.encode_utf16().chain(std::iter::once(0)).collect())
}
unsafe fn show_toast(h: HWND) {
    let k = dpi_scale(h);
    let (title, text) = toast_text();
    let width = (368.0 * k) as i32;
    let pad = (20.0 * k) as i32;
    // the height its words need
    let dc = GetDC(h);
    let f1 = font(15.0 * k * 1.33, 600);
    let f2 = font(13.0 * k * 1.33, 400);
    let mut r1 = RECT { left: 0, top: 0, right: width - 2 * pad, bottom: 0 };
    let mut r2 = r1;
    let old = SelectObject(dc, f1);
    DrawTextW(dc, title.as_ptr(), -1, &mut r1, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(dc, f2);
    DrawTextW(dc, text.as_ptr(), -1, &mut r2, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(f1);
    DeleteObject(f2);
    ReleaseDC(h, dc);
    let height = (14.0 * k) as i32 + r1.bottom + (3.0 * k) as i32 + r2.bottom + (19.0 * k) as i32;
    let mut work: RECT = std::mem::zeroed();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut _ as *mut _, 0);
    let margin = (16.0 * k) as i32;
    SetWindowPos(h, HWND_TOPMOST, work.right - width - margin, work.bottom - height - margin, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    let rgn = CreateRoundRectRgn(0, 0, width + 1, height + 1, (32.0 * k) as i32, (32.0 * k) as i32);
    SetWindowRgn(h, rgn, 1);
    InvalidateRect(h, std::ptr::null(), 1);
    SetTimer(h, TOAST_TIMER, 7000, None);
}
unsafe extern "system" fn toast_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            let k = dpi_scale(h);
            let bg = CreateSolidBrush(0x001D1811); // #11181D
            FillRect(dc, &r, bg);
            DeleteObject(bg);
            let bar = CreateSolidBrush(0x00A0B83F); // #3FB8A0
            let br = RECT { left: 0, top: r.bottom - (3.0 * k) as i32, right: r.right, bottom: r.bottom };
            FillRect(dc, &br, bar);
            DeleteObject(bar);
            let (title, text) = toast_text();
            let pad = (20.0 * k) as i32;
            SetBkMode(dc, TRANSPARENT as _);
            let f1 = font(15.0 * k * 1.33, 600);
            let f2 = font(13.0 * k * 1.33, 400);
            let old = SelectObject(dc, f1);
            SetTextColor(dc, 0x00FFFFFF);
            let mut r1 = RECT { left: pad, top: (14.0 * k) as i32, right: r.right - pad, bottom: r.bottom };
            let mut calc = r1;
            DrawTextW(dc, title.as_ptr(), -1, &mut calc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            DrawTextW(dc, title.as_ptr(), -1, &mut r1, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, f2);
            SetTextColor(dc, 0x00DBD2C4); // #c4d2db
            let mut r2 = RECT { left: pad, top: calc.bottom + (3.0 * k) as i32, right: r.right - pad, bottom: r.bottom };
            DrawTextW(dc, text.as_ptr(), -1, &mut r2, DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(dc, old);
            DeleteObject(f1);
            DeleteObject(f2);
            EndPaint(h, &ps);
            0
        }
        WM_TIMER if w == TOAST_TIMER => {
            KillTimer(h, TOAST_TIMER);
            ShowWindow(h, SW_HIDE);
            0
        }
        WM_LBUTTONUP => {
            ShowWindow(h, SW_HIDE);
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(h, m, w, l),
    }
}

// the launcher waits in the tray (the game watch brings it back straight away, even while it isn't drawing)
static TRAY_WAITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn tray_waiting() -> bool {
    TRAY_WAITING.load(Ordering::Relaxed)
}
pub fn set_tray_waiting(on: bool) {
    TRAY_WAITING.store(on, Ordering::Relaxed);
}
