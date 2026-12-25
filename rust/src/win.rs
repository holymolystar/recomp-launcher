// The few Windows calls the launcher needs: starting things the way Explorer does (ShellExecute), a program's
// version resource, its icon, the one-launcher-per-folder lock, and free disk space.
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// ProcessStartInfo with UseShellExecute: a program, a document, a folder or a URI (steam://...)
pub fn shell_execute(file: &str, args: Option<&str>, dir: Option<&str>, hidden: bool) -> Result<(), String> {
    let f = wide(file);
    let a = args.filter(|x| !x.is_empty()).map(wide);
    let d = dir.filter(|x| !x.is_empty()).map(wide);
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            f.as_ptr(),
            a.as_ref().map(|x| x.as_ptr()).unwrap_or(std::ptr::null()),
            d.as_ref().map(|x| x.as_ptr()).unwrap_or(std::ptr::null()),
            if hidden { SW_HIDE } else { SW_SHOWNORMAL },
        )
    } as isize;
    if r > 32 {
        Ok(())
    } else {
        Err(match r {
            2 => "the file wasn't found".into(),
            3 => "the folder wasn't found".into(),
            5 => "access was denied".into(),
            _ => format!("Windows couldn't open it (error {})", r),
        })
    }
}

/// a program run with Windows' permission (the UAC prompt), waited for; false when the prompt was answered No
pub fn run_as_admin_wait(file: &str, args: &str) -> bool {
    let verb = wide("runas");
    let f = wide(file);
    let a = wide(args);
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = f.as_ptr();
        info.lpParameters = a.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 {
            return false;
        }
        if !info.hProcess.is_null() {
            WaitForSingleObject(info.hProcess, INFINITE);
            CloseHandle(info.hProcess);
        }
        true
    }
}

/// (FileVersion, ProductVersion) from a program's version resource
pub fn file_versions(path: &str) -> (Option<String>, Option<String>) {
    unsafe {
        let p = wide(path);
        let mut h = 0u32;
        let size = GetFileVersionInfoSizeW(p.as_ptr(), &mut h);
        if size == 0 {
            return (None, None);
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(p.as_ptr(), 0, size, buf.as_mut_ptr() as _) == 0 {
            return (None, None);
        }
        // the first language and code page listed
        let mut tr: *mut u16 = null_mut();
        let mut len = 0u32;
        let mut langs = vec![];
        if VerQueryValueW(buf.as_ptr() as _, wide("\\VarFileInfo\\Translation").as_ptr(), &mut tr as *mut _ as _, &mut len) != 0 && len >= 4 {
            langs.push(format!("{:04x}{:04x}", *tr, *tr.add(1)));
        }
        langs.extend(["040904b0".to_string(), "040904e4".to_string(), "000004b0".to_string()]);
        let q = |name: &str| -> Option<String> {
            for l in &langs {
                let mut v: *mut u16 = null_mut();
                let mut n = 0u32;
                let key = wide(&format!("\\StringFileInfo\\{}\\{}", l, name));
                if VerQueryValueW(buf.as_ptr() as _, key.as_ptr(), &mut v as *mut _ as _, &mut n) != 0 && n > 0 {
                    let s = std::slice::from_raw_parts(v, n as usize);
                    let s = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
            None
        };
        (q("FileVersion"), q("ProductVersion"))
    }
}

/// a program's icon as RGBA (size x size), or None
pub fn exe_icon(path: &str, size: i32) -> Option<(Vec<u8>, usize, usize)> {
    unsafe {
        let p = wide(path);
        let mut h: HICON = null_mut();
        let mut id = 0u32;
        let n = PrivateExtractIconsW(p.as_ptr(), 0, size, size, &mut h, &mut id, 1, 0);
        if n < 1 || h.is_null() {
            return None;
        }
        let out = icon_rgba(h);
        DestroyIcon(h);
        out
    }
}

unsafe fn icon_rgba(h: HICON) -> Option<(Vec<u8>, usize, usize)> {
    let mut info: ICONINFO = std::mem::zeroed();
    if GetIconInfo(h, &mut info) == 0 {
        return None;
    }
    let mut bm: BITMAP = std::mem::zeroed();
    let ok = GetObjectW(info.hbmColor as _, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
    let res = if ok != 0 && bm.bmWidth > 0 {
        let (w, hgt) = (bm.bmWidth as usize, bm.bmHeight as usize);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w as i32;
        bi.bmiHeader.biHeight = -(hgt as i32);
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        let mut px = vec![0u8; w * hgt * 4];
        let dc = GetDC(null_mut());
        let got = GetDIBits(dc, info.hbmColor, 0, hgt as u32, px.as_mut_ptr() as _, &mut bi, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), dc);
        if got == 0 {
            None
        } else {
            let any_alpha = px.chunks(4).any(|c| c[3] != 0);
            for c in px.chunks_mut(4) {
                c.swap(0, 2);
                if !any_alpha {
                    c[3] = 255;
                }
            }
            Some((px, w, hgt))
        }
    } else {
        None
    };
    if !info.hbmColor.is_null() {
        DeleteObject(info.hbmColor as _);
    }
    if !info.hbmMask.is_null() {
        DeleteObject(info.hbmMask as _);
    }
    res
}

/// One launcher per folder: the same named mutex Cove.exe makes ("RecompLauncher-<FNV-1a of the folder>"), so the
/// two never run on one folder at the same time. Another start asks the open one to come forward.
pub struct Instance {
    _mutex: HANDLE,
    pub key: String,
    pub first: bool,
}
pub fn instance_key(root: &str) -> String {
    let mut h: u32 = 2166136261;
    for ch in root.to_lowercase().encode_utf16() {
        h ^= ch as u32;
        h = h.wrapping_mul(16777619);
    }
    format!("RecompLauncher-{:08x}", h)
}
pub fn single_instance(root: &str, restart: bool) -> Instance {
    let key = instance_key(root);
    unsafe {
        let m = CreateMutexW(std::ptr::null(), 1, wide(&key).as_ptr());
        let mut first = GetLastError() != ERROR_ALREADY_EXISTS;
        if !first && restart {
            let w = WaitForSingleObject(m, 20000);
            first = w == WAIT_OBJECT_0 || w == WAIT_ABANDONED;
        }
        Instance { _mutex: m, key, first }
    }
}
/// tells the launcher that's already open to come to the front
pub fn signal_show(key: &str) {
    unsafe {
        let e = OpenEventW(EVENT_MODIFY_STATE, 0, wide(&format!("{}-show", key)).as_ptr());
        if !e.is_null() {
            SetEvent(e);
            CloseHandle(e);
        }
    }
}
/// waits (on its own thread) for other starts; calls back each time
pub fn listen_show(key: &str, on_show: impl Fn() + Send + 'static) {
    let name = wide(&format!("{}-show", key));
    let ev = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) } as usize;
    if ev == 0 {
        return;
    }
    std::thread::spawn(move || loop {
        unsafe {
            if WaitForSingleObject(ev as HANDLE, INFINITE) != WAIT_OBJECT_0 {
                return;
            }
        }
        on_show();
    });
}

/// free bytes on the drive a folder is on
pub fn free_space(dir: &str) -> Option<u64> {
    unsafe {
        let mut free = 0u64;
        let p = wide(dir);
        if GetDiskFreeSpaceExW(p.as_ptr(), &mut free, null_mut(), null_mut()) != 0 {
            Some(free)
        } else {
            None
        }
    }
}

pub fn message_box(text: &str, title: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(text).as_ptr(), wide(title).as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

/// minimises the visible windows of the given processes (the stores' own windows when a game starts)
pub fn minimise_windows_of(pids: &std::collections::HashSet<u32>) {
    struct Ctx<'a>(&'a std::collections::HashSet<u32>);
    unsafe extern "system" fn cb(h: HWND, p: LPARAM) -> BOOL {
        let ctx = &*(p as *const Ctx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if ctx.0.contains(&pid) && IsWindowVisible(h) != 0 && IsIconic(h) == 0 && GetWindowTextLengthW(h) > 0 {
            ShowWindow(h, SW_MINIMIZE);
        }
        1
    }
    let ctx = Ctx(pids);
    unsafe {
        EnumWindows(Some(cb), &ctx as *const _ as LPARAM);
    }
}

/// plays a WAV held in memory, without waiting (the interface sounds)
pub fn play_wav(wav: &'static [u8]) {
    use windows_sys::Win32::Media::Audio::*;
    unsafe {
        PlaySoundW(wav.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

/// ends a process at once
pub fn kill(pid: u32) {
    use windows_sys::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if !h.is_null() {
            TerminateProcess(h, 1);
            windows_sys::Win32::Foundation::CloseHandle(h);
        }
    }
}

// ---------- Native.cs: the taskbar identity and Windows 11's window corners ----------
/// the process's own taskbar identity: the one its Start menu shortcut carries too, which gives the taskbar button its
/// icon (the name is from before it was called Cove, and pins use it)
pub fn set_app_id() {
    let id = wide("RecompLauncher.App");
    unsafe {
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
}
/// Windows 11 window corners (rounded, or square in full screen) and its thin grey line around a window (none in full
/// screen). Nothing happens on Windows 10.
pub fn window_edges(h: HWND, windowed: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    if h.is_null() {
        return;
    }
    let corner: i32 = if windowed { 2 } else { 1 };
    let border: u32 = if windowed { 0xFFFF_FFFF } else { 0xFFFF_FFFE };
    unsafe {
        DwmSetWindowAttribute(h, 33, &corner as *const i32 as *const _, 4);
        DwmSetWindowAttribute(h, 34, &border as *const u32 as *const _, 4);
    }
}

/// whether the window is see-through where nothing is drawn. Only the in-game menu needs it (the game shows around its
/// panel); the rest of the time the window is solid: a see-through window went briefly darker now and then while the
/// launcher was used, on some graphics cards.
pub fn see_through(h: HWND, on: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DwmEnableBlurBehindWindow, DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND};
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
    if h.is_null() {
        return;
    }
    unsafe {
        if on {
            let region = CreateRectRgn(0, 0, -1, -1);
            let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: 1, hRgnBlur: region, fTransitionOnMaximized: 0 };
            DwmEnableBlurBehindWindow(h, &bb);
            DeleteObject(region);
        } else {
            let bb = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE, fEnable: 0, hRgnBlur: std::ptr::null_mut(), fTransitionOnMaximized: 0 };
            DwmEnableBlurBehindWindow(h, &bb);
        }
    }
}
