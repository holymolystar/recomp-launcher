// Cove (formerly Recomp Launcher). Its files are in the folder with games.json: settings.json, cache.json, playtime.json,
// roms.json, profiles\, icons\ and cache\. The PowerShell workers beside it do the installing. Comments that name a .cs
// file mean the C# version it was ported from (2.6.0, in the repository's history).
#![windows_subsystem = "windows"]

mod about;
mod album;
mod app;
mod boot;
mod creator;
mod audio;
mod avatar;
mod avatar_art;
mod figure;
mod light3;
mod mesh3;
mod data;
mod desk;
mod disc;
mod engine;
mod extras;
mod icons;
mod jobs;
mod json;
mod melon;
mod music;
mod online;
mod qr;
mod remote;
mod overlay;
mod pad_mouse;
mod folders;
mod system;
mod tailscale;
mod xci;
mod hang;
mod browser;
mod plaza;
mod profiles;
mod season;
mod selfupdate;
mod social;
mod sound;
mod styles;
mod svgdc;
mod tv;
mod tv_free;
mod cinemeta;
mod mpv;
mod tv_rows;
mod webimg;
mod square;
mod stores;
mod theme;
mod trophies;
mod ui;
mod versions;
mod win;

use std::path::{Path, PathBuf};

/// the launcher's folder: the one with games.json, from where this exe is up (rust\target\release\cove.exe finds
/// the Cove folder three levels up), or -root
fn find_root(args: &app::Args) -> Option<PathBuf> {
    if let Some(r) = &args.root {
        let p = PathBuf::from(r);
        return p.join("games.json").is_file().then_some(p);
    }
    let exe = std::env::current_exe().ok()?;
    let mut d: Option<&Path> = exe.parent();
    while let Some(dir) = d {
        if dir.join("games.json").is_file() {
            return Some(dir.to_path_buf());
        }
        d = dir.parent();
    }
    None
}

fn fatal_log(root: Option<&Path>, text: &str) {
    if let Some(r) = root {
        let logs = r.join("logs");
        let _ = std::fs::create_dir_all(&logs);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs.join("launcher-errors.txt")) {
            let _ = writeln!(f, "{}  [rust] {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), text);
        }
    }
}

/// a crash Rust can't catch (an access violation in Windows or a DLL): where it happened goes to
/// logs\launcher-errors.txt, so it can be found
fn crash_log(root: PathBuf) {
    use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, EXCEPTION_POINTERS};
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let _ = ROOT.set(root);
    unsafe extern "system" fn handler(e: *mut EXCEPTION_POINTERS) -> i32 {
        let code = unsafe { (*(*e).ExceptionRecord).ExceptionCode } as u32;
        // only the fatal ones: an access violation, a stack overflow, an illegal instruction
        if code == 0xC0000005 || code == 0xC00000FD || code == 0xC000001D {
            static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
                let bt = std::backtrace::Backtrace::force_capture();
                let addr = unsafe { (*(*e).ExceptionRecord).ExceptionAddress } as usize;
                fatal_log(ROOT.get().map(|p| p.as_path()), &format!("crash 0x{:08X} at 0x{:X} on thread {:?}\n{}", code, addr, std::thread::current().name(), bt));
            }
        }
        0 // EXCEPTION_CONTINUE_SEARCH
    }
    unsafe { AddVectoredExceptionHandler(1, Some(handler)) };
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let args = app::Args::parse(&argv);
    let Some(root) = find_root(&args) else {
        win::message_box("Cove couldn't find games.json next to it or in a folder above it. Start it with -root <folder>.", "Cove");
        return;
    };
    let root = std::fs::canonicalize(&root).map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or(root);
    data::set_root(root.clone());
    // a timing test of TV & Movies' loading (logs\tv-load.txt), with no window
    if std::env::var("COVE_TVBENCH").is_ok() {
        let accs: Vec<tv::Acc> = tv::store().accounts.clone();
        for a in accs {
            if let Err(e) = tv::load_account(&a) {
                let _ = std::fs::write(root.join("logs").join("tv-load-error.txt"), e.chars().filter(|c| !c.is_control()).take(200).collect::<String>());
            }
            let _ = tv_rows::provider_home(&a);
            for page in ["iptv-live", "iptv-movies", "iptv-series"] {
                let mut t = std::time::Instant::now();
                tv::lap(&format!("--- {}", page), &mut t);
                let _ = tv_rows::iptv_rows(&a, page);
            }
        }
        return;
    }

    // the installer's stand-in for the old program only passes on to Cove.exe
    if selfupdate::forward(&root, &argv) {
        return;
    }
    let inst = win::single_instance(&root.to_string_lossy(), args.restart);
    if !inst.first && args.snapshot.is_none() {
        win::signal_show(&inst.key);
        return;
    }

    win::set_app_id();
    if args.snapshot.is_none() {
        selfupdate::move_over(&root);
    }
    hang::trace_logs();
    crash_log(root.clone());
    hang::start(root.join("logs"));
    tv::prefetch();
    let r2 = root.clone();
    std::panic::set_hook(Box::new(move |info| {
        // once per place, with the thread and where it came from
        static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let first = SEEN.lock().map(|mut s| if s.contains(&at) { false } else { s.push(at.clone()); true }).unwrap_or(true);
        if first {
            let bt = std::backtrace::Backtrace::force_capture().to_string();
            let ours: Vec<&str> = bt.lines().filter(|l| l.contains("cove::") || l.contains(r".\src\")).take(24).collect();
            fatal_log(Some(&r2), &format!("{} (thread {:?})\n{}", info, std::thread::current().name(), ours.join("\n")));
        }
    }));

    let mut vp = eframe::egui::ViewportBuilder::default()
        .with_title("Cove")
        .with_inner_size([1280.0, 780.0])
        .with_min_inner_size([900.0, 600.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_app_id("Cove");
    if let Ok(b) = std::fs::read(root.join("logo.png")) {
        if let Ok(img) = image::load_from_memory(&b) {
            let img = img.to_rgba8();
            vp = vp.with_icon(eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() });
        }
    }
    let opts = eframe::NativeOptions { viewport: vp, centered: true, ..Default::default() };
    let res = eframe::run_native("Cove", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, args)))));
    if let Err(e) = res {
        fatal_log(Some(&root), &format!("the window couldn't open: {}", e));
        win::message_box(&format!("Cove couldn't open its window: {}", e), "Cove");
    }
    drop(inst);
}
