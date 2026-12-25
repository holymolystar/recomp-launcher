// The TV app's video player (Mpv.cs): mpv (libmpv-2.dll). It plays what IPTV and free TV send (HLS, MPEG-TS) and every
// file kind (MP4, MKV, AVI...). The library is downloaded once, the first time something is played (the newest
// "mpv-dev-x86_64" build from github.com/shinchiro/mpv-winbuild-cmake, about 30 MB, checked against its SHA-256),
// into tools\mpv; it's never shipped in the installer. Cove.exe and this share that copy.
// The picture: Cove.exe gave mpv a window of its own inside the launcher's, which nothing could be drawn over (so its
// controls lived in a see-through window on top). Here mpv draws each frame into a texture of the launcher's own
// (mpv's render API, OpenGL), which the page shows like any picture, with the controls drawn straight over it.
// Every libmpv call but the drawing runs on the player's own thread, never on the window's thread; the window thread
// only queues work and reads the state mpv reports (cached from its events).
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{c_char, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub fn dir() -> PathBuf {
    crate::data::paths().root.join("tools").join("mpv")
}
pub fn dll() -> PathBuf {
    dir().join("libmpv-2.dll")
}
pub fn ready() -> bool {
    dll().is_file()
}

// ---------- libmpv, loaded by hand ----------
type Handle = *mut c_void;
#[repr(C)]
struct RenderParam {
    kind: i32,
    data: *mut c_void,
}
#[repr(C)]
struct GlInit {
    get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    ctx: *mut c_void,
}
#[repr(C)]
struct GlFbo {
    fbo: i32,
    w: i32,
    h: i32,
    internal_format: i32,
}
#[allow(clippy::type_complexity)]
struct Lib {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> i32,
    terminate_destroy: unsafe extern "C" fn(Handle),
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32,
    command: unsafe extern "C" fn(Handle, *const *const c_char) -> i32,
    get_property_string: unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char,
    set_property_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32,
    free: unsafe extern "C" fn(*mut c_void),
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut c_void,
    wakeup: unsafe extern "C" fn(Handle),
    observe_property: unsafe extern "C" fn(Handle, u64, *const c_char, i32) -> i32,
    render_create: unsafe extern "C" fn(*mut Handle, Handle, *mut RenderParam) -> i32,
    render_render: unsafe extern "C" fn(Handle, *mut RenderParam) -> i32,
    render_update: unsafe extern "C" fn(Handle) -> u64,
    render_free: unsafe extern "C" fn(Handle),
}
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}
static LIB: OnceLock<Option<Lib>> = OnceLock::new();
fn lib() -> Option<&'static Lib> {
    LIB.get_or_init(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let w: Vec<u16> = dll().as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let m = LoadLibraryW(w.as_ptr());
        if m.is_null() {
            return None;
        }
        macro_rules! f {
            ($n:literal) => {{
                let p = GetProcAddress(m, concat!($n, "\0").as_ptr())?;
                std::mem::transmute(p)
            }};
        }
        Some(Lib {
            create: f!("mpv_create"),
            initialize: f!("mpv_initialize"),
            terminate_destroy: f!("mpv_terminate_destroy"),
            set_option_string: f!("mpv_set_option_string"),
            command: f!("mpv_command"),
            get_property_string: f!("mpv_get_property_string"),
            set_property_string: f!("mpv_set_property_string"),
            free: f!("mpv_free"),
            wait_event: f!("mpv_wait_event"),
            wakeup: f!("mpv_wakeup"),
            observe_property: f!("mpv_observe_property"),
            render_create: f!("mpv_render_context_create"),
            render_render: f!("mpv_render_context_render"),
            render_update: f!("mpv_render_context_update"),
            render_free: f!("mpv_render_context_free"),
        })
    })
    .as_ref()
}
fn c(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
unsafe fn s_of(p: *const c_char) -> Option<String> {
    if p.is_null() {
        None
    } else {
        Some(CStr::from_ptr(p).to_string_lossy().to_string())
    }
}

// what the window reads often; kept up to date from mpv's events
const WATCHED: [&str; 13] = ["time-pos", "duration", "idle-active", "pause", "path", "speed", "mute", "volume", "panscan", "keepaspect", "video-aspect-override", "audio-delay", "sub-delay"];

type Work = Box<dyn FnOnce(Handle) + Send>;
struct Shared {
    work: Mutex<VecDeque<Work>>,
    state: Mutex<HashMap<String, Option<String>>>,
    quit: AtomicBool,
    /// when a loadfile or stop was sent that mpv hasn't got through yet
    pending: Mutex<Option<Instant>>,
    busy_until: Mutex<Option<Instant>>,
    /// set from mpv's thread when a new frame is ready to draw
    redraw: AtomicBool,
}
#[derive(Clone, Copy)]
struct Ptr(Handle);
unsafe impl Send for Ptr {}
unsafe impl Sync for Ptr {}

/// a player: its handle, its thread, and (when it shows a picture) its texture
pub struct Player {
    ctx: Ptr,
    shared: Arc<Shared>,
    render: Option<Render>,
    headless: bool,
}
struct Render {
    rctx: Ptr,
    fbo: Option<eframe::glow::Framebuffer>,
    tex: Option<eframe::glow::Texture>,
    id: Option<eframe::egui::TextureId>,
    size: (i32, i32),
    want: (i32, i32),
}

/// anything mpv takes a second or more over goes in logs\mpv-slow.txt
fn slow(what: &str, t: Instant) {
    if t.elapsed().as_millis() >= 1000 {
        note(&format!("{} took {} ms", what, t.elapsed().as_millis()));
    }
}
pub fn note(what: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crate::data::paths().logs.join("mpv-slow.txt")) {
        let _ = writeln!(f, "{}  {}", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"), what);
    }
}
fn run(ctx: Ptr, sh: Arc<Shared>) {
    let Some(l) = lib() else { return };
    unsafe {
        for (i, w) in WATCHED.iter().enumerate() {
            (l.observe_property)(ctx.0, (i + 1) as u64, c(w).as_ptr(), 1 /* MPV_FORMAT_STRING */);
        }
    }
    loop {
        loop {
            let job = sh.work.lock().ok().and_then(|mut q| q.pop_front());
            match job {
                Some(j) => j(ctx.0),
                None => break,
            }
        }
        if sh.quit.load(Ordering::SeqCst) && sh.work.lock().map(|q| q.is_empty()).unwrap_or(true) {
            break;
        }
        let ev = unsafe { (l.wait_event)(ctx.0, 1.0) };
        if ev.is_null() {
            continue;
        }
        // mpv_event { int event_id; int error; uint64 reply_userdata; void* data }
        let id = unsafe { *(ev as *const i32) };
        if id == 6 {
            // MPV_EVENT_START_FILE
            *sh.pending.lock().unwrap() = None;
        }
        if id == 22 {
            // MPV_EVENT_PROPERTY_CHANGE -> mpv_event_property { char* name; int format; void* data }
            unsafe {
                let prop = *((ev as *const u8).add(16) as *const *const c_void);
                if prop.is_null() {
                    continue;
                }
                let name = s_of(*(prop as *const *const c_char));
                let fmt = *((prop as *const u8).add(8) as *const i32);
                let data = *((prop as *const u8).add(16) as *const *const *const c_char);
                let val = if fmt == 1 && !data.is_null() { s_of(*data) } else { None };
                if let Some(n) = name {
                    if n == "idle-active" && val.as_deref() == Some("yes") {
                        *sh.pending.lock().unwrap() = None;
                    }
                    sh.state.lock().unwrap().insert(n, val);
                }
            }
        }
    }
    let t = Instant::now();
    unsafe { (l.terminate_destroy)(ctx.0) };
    slow("closing the player", t);
}

unsafe extern "C" fn gl_proc(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    use windows_sys::Win32::Graphics::OpenGL::wglGetProcAddress;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
    if let Some(p) = wglGetProcAddress(name as *const u8) {
        let v = p as usize;
        if v > 3 && v != usize::MAX {
            return p as *mut c_void;
        }
    }
    let m = GetModuleHandleA(b"opengl32.dll\0".as_ptr());
    if m.is_null() {
        return std::ptr::null_mut();
    }
    GetProcAddress(m, name as *const u8).map(|p| p as *mut c_void).unwrap_or(std::ptr::null_mut())
}

impl Player {
    fn make(opts: &[(&str, String)], headless: bool) -> Result<Player, String> {
        let l = lib().ok_or("the video player (mpv) isn't here")?;
        let ctx = unsafe { (l.create)() };
        if ctx.is_null() {
            return Err("mpv didn't start".into());
        }
        unsafe {
            for (k, v) in opts {
                (l.set_option_string)(ctx, c(k).as_ptr(), c(v).as_ptr());
            }
            if (l.initialize)(ctx) < 0 {
                (l.terminate_destroy)(ctx);
                return Err("mpv didn't start".into());
            }
        }
        let shared = Arc::new(Shared {
            work: Mutex::new(VecDeque::new()),
            state: Mutex::new(HashMap::new()),
            quit: AtomicBool::new(false),
            pending: Mutex::new(None),
            busy_until: Mutex::new(None),
            redraw: AtomicBool::new(true),
        });
        let p = Ptr(ctx);
        let sh = shared.clone();
        std::thread::Builder::new().name("mpv".into()).spawn(move || run(p, sh)).map_err(|e| e.to_string())?;
        Ok(Player { ctx: p, shared, render: None, headless })
    }
    /// a player that draws into the launcher's own window
    pub fn new() -> Result<Player, String> {
        let agent = crate::tv::BROWSER_AGENT.to_string();
        let opts: Vec<(&str, String)> = vec![
            ("vo", "libmpv".into()),
            ("hwdec", "auto-safe".into()),
            ("idle", "yes".into()),
            ("keep-open", "no".into()),
            ("input-default-bindings", "no".into()),
            ("input-vo-keyboard", "no".into()),
            ("input-cursor", "no".into()),
            ("osc", "no".into()),
            ("terminal", "no".into()),
            ("osd-font-size", "34".into()),
            ("osd-bar", "yes".into()),
            ("cache", "yes".into()),
            ("demuxer-max-bytes", "150MiB".into()),
            ("network-timeout", "20".into()),
            ("user-agent", agent),
            ("audio-display", "no".into()),
            ("volume", "100".into()),
            // subtitles: Dutch first, then English; a .srt next to a file is found by itself
            ("slang", "nl,nld,dut,en,eng".into()),
            ("alang", "nl,nld,dut,en,eng".into()),
            ("sub-auto", "fuzzy".into()),
            ("sub-font-size", "46".into()),
            ("sub-border-size", "2.6".into()),
        ];
        Player::make(&opts, false)
    }
    /// a player with no picture and no sound: for recording a stream (stream-record) while you watch something else
    pub fn headless() -> Result<Player, String> {
        let opts: Vec<(&str, String)> = vec![
            ("vo", "null".into()),
            ("ao", "null".into()),
            ("idle", "yes".into()),
            ("terminal", "no".into()),
            ("cache", "yes".into()),
            ("network-timeout", "20".into()),
            ("input-default-bindings", "no".into()),
        ];
        Player::make(&opts, true)
    }
    fn post(&self, job: Work) -> bool {
        if self.shared.quit.load(Ordering::SeqCst) {
            return false;
        }
        self.shared.work.lock().unwrap().push_back(job);
        if let Some(l) = lib() {
            unsafe { (l.wakeup)(self.ctx.0) };
        }
        true
    }
    /// Some streams (DASH, .mpd) can leave mpv stuck for good while it closes them: a new file or a stop never gets
    /// through. Then this is true, and the player is best replaced by a fresh one.
    pub fn stuck(&self, seconds: f64) -> bool {
        self.shared.pending.lock().unwrap().map(|t| t.elapsed().as_secs_f64() > seconds).unwrap_or(false)
    }
    /// queued for the player's thread; this returns at once
    pub fn command(&self, args: &[&str]) {
        if args.is_empty() {
            return;
        }
        let first = args[0].to_string();
        // a new file or a stop: what the last one reported no longer counts
        if first == "loadfile" || first == "stop" {
            let mut st = self.shared.state.lock().unwrap();
            st.remove("time-pos");
            st.remove("duration");
            st.remove("path");
            if first == "loadfile" && args.len() > 1 {
                st.insert("idle-active".into(), Some("no".into()));
                st.insert("path".into(), Some(args[1].to_string()));
            }
        }
        let idle_now = self.get("idle-active").as_deref() == Some("yes");
        let copy: Vec<CString> = args.iter().map(|a| c(a)).collect();
        let sh = self.shared.clone();
        self.post(Box::new(move |ctx| {
            if first == "loadfile" || (first == "stop" && !idle_now) {
                *sh.pending.lock().unwrap() = Some(Instant::now());
            }
            let mut ptrs: Vec<*const c_char> = copy.iter().map(|x| x.as_ptr()).collect();
            ptrs.push(std::ptr::null());
            let t = Instant::now();
            if let Some(l) = lib() {
                unsafe { (l.command)(ctx, ptrs.as_ptr()) };
            }
            slow(&first, t);
        }));
    }
    /// What mpv last reported (time-pos, pause, idle-active...) comes straight from the cache. Anything else is asked
    /// of the player's thread, waiting at most a moment; a busy player gives None rather than freezing the window.
    pub fn get(&self, name: &str) -> Option<String> {
        if WATCHED.contains(&name) {
            return self.shared.state.lock().unwrap().get(name).cloned().flatten();
        }
        if self.shared.busy_until.lock().unwrap().map(|t| Instant::now() < t).unwrap_or(false) {
            return None;
        }
        let pair = Arc::new((Mutex::new(None::<Option<String>>), Condvar::new()));
        let p2 = pair.clone();
        let n = c(name);
        if !self.post(Box::new(move |ctx| {
            let mut got = None;
            if let Some(l) = lib() {
                unsafe {
                    let r = (l.get_property_string)(ctx, n.as_ptr());
                    if !r.is_null() {
                        got = s_of(r);
                        (l.free)(r as *mut c_void);
                    }
                }
            }
            *p2.0.lock().unwrap() = Some(got);
            p2.1.notify_all();
        })) {
            return None;
        }
        let (m, cv) = &*pair;
        let g = cv.wait_timeout_while(m.lock().unwrap(), Duration::from_millis(400), |v| v.is_none()).unwrap().0;
        match g.clone() {
            Some(v) => v,
            None => {
                *self.shared.busy_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(2));
                None
            }
        }
    }
    pub fn num(&self, name: &str) -> f64 {
        self.get(name).and_then(|v| v.trim().parse().ok()).unwrap_or(-1.0)
    }
    /// queued for the player's thread; a value mpv reports on is cached at once, so a read right after sees it
    pub fn set(&self, name: &str, value: &str) {
        if WATCHED.contains(&name) {
            self.shared.state.lock().unwrap().insert(name.into(), Some(value.into()));
        }
        let (n, v, what) = (c(name), c(value), format!("setting {}", name));
        self.post(Box::new(move |ctx| {
            let t = Instant::now();
            if let Some(l) = lib() {
                unsafe { (l.set_property_string)(ctx, n.as_ptr(), v.as_ptr()) };
            }
            slow(&what, t);
        }));
    }
    pub fn idle(&self) -> bool {
        self.get("idle-active").as_deref() != Some("no")
    }
    pub fn paused(&self) -> bool {
        self.get("pause").as_deref() == Some("yes")
    }

    // ---------- the picture ----------
    /// draws the newest frame into this player's texture, made (or remade) at the size it's shown at; call on the
    /// window's thread, every frame while it shows. Returns the texture to show.
    pub fn draw(&mut self, frame: &mut eframe::Frame, w: i32, h: i32) -> Option<eframe::egui::TextureId> {
        use eframe::glow::HasContext;
        if self.headless || w < 2 || h < 2 {
            return None;
        }
        let l = lib()?;
        let gl = frame.gl()?.clone();
        if self.render.is_none() {
            let mut api = c("opengl");
            let mut init = GlInit { get_proc_address: gl_proc, ctx: std::ptr::null_mut() };
            let mut params = [
                RenderParam { kind: 1, data: api.as_ptr() as *mut c_void },
                RenderParam { kind: 2, data: &mut init as *mut GlInit as *mut c_void },
                RenderParam { kind: 0, data: std::ptr::null_mut() },
            ];
            let mut rctx: Handle = std::ptr::null_mut();
            if unsafe { (l.render_create)(&mut rctx, self.ctx.0, params.as_mut_ptr()) } < 0 || rctx.is_null() {
                return None;
            }
            let _ = &mut api;
            self.render = Some(Render { rctx: Ptr(rctx), fbo: None, tex: None, id: None, size: (0, 0), want: (w, h) });
        }
        let r = self.render.as_mut()?;
        r.want = (w, h);
        unsafe {
            if r.size != (w, h) || r.tex.is_none() {
                if let Some(t) = r.tex.take() {
                    gl.delete_texture(t);
                }
                if let Some(f) = r.fbo.take() {
                    gl.delete_framebuffer(f);
                }
                let tex = gl.create_texture().ok()?;
                gl.bind_texture(eframe::glow::TEXTURE_2D, Some(tex));
                gl.tex_image_2d(eframe::glow::TEXTURE_2D, 0, eframe::glow::RGBA8 as i32, w, h, 0, eframe::glow::RGBA, eframe::glow::UNSIGNED_BYTE, eframe::glow::PixelUnpackData::Slice(None));
                gl.tex_parameter_i32(eframe::glow::TEXTURE_2D, eframe::glow::TEXTURE_MIN_FILTER, eframe::glow::LINEAR as i32);
                gl.tex_parameter_i32(eframe::glow::TEXTURE_2D, eframe::glow::TEXTURE_MAG_FILTER, eframe::glow::LINEAR as i32);
                gl.tex_parameter_i32(eframe::glow::TEXTURE_2D, eframe::glow::TEXTURE_WRAP_S, eframe::glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(eframe::glow::TEXTURE_2D, eframe::glow::TEXTURE_WRAP_T, eframe::glow::CLAMP_TO_EDGE as i32);
                let fbo = gl.create_framebuffer().ok()?;
                gl.bind_framebuffer(eframe::glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(eframe::glow::FRAMEBUFFER, eframe::glow::COLOR_ATTACHMENT0, eframe::glow::TEXTURE_2D, Some(tex), 0);
                gl.clear_color(0.0, 0.0, 0.0, 1.0);
                gl.clear(eframe::glow::COLOR_BUFFER_BIT);
                gl.bind_framebuffer(eframe::glow::FRAMEBUFFER, None);
                gl.bind_texture(eframe::glow::TEXTURE_2D, None);
                r.tex = Some(tex);
                r.fbo = Some(fbo);
                r.size = (w, h);
                // the texture is new: egui is told about it once (the old id stays unused)
                r.id = Some(frame.register_native_glow_texture(tex));
                self.shared.redraw.store(true, Ordering::SeqCst);
            }
            // a new frame from mpv (MPV_RENDER_UPDATE_FRAME), or the texture is new
            let flags = (l.render_update)(r.rctx.0);
            if flags & 1 != 0 || self.shared.redraw.swap(false, Ordering::SeqCst) {
                let mut fbo = GlFbo { fbo: r.fbo.map(|f| f.0.get() as i32).unwrap_or(0), w, h, internal_format: 0 };
                let mut flip: i32 = 1;
                let mut params = [
                    RenderParam { kind: 3, data: &mut fbo as *mut GlFbo as *mut c_void },
                    RenderParam { kind: 4, data: &mut flip as *mut i32 as *mut c_void },
                    RenderParam { kind: 0, data: std::ptr::null_mut() },
                ];
                (l.render_render)(r.rctx.0, params.as_mut_ptr());
                gl.bind_framebuffer(eframe::glow::FRAMEBUFFER, None);
            }
        }
        r.id
    }
    /// the picture's own size (0 when there's none yet)
    pub fn video_size(&self) -> (f64, f64) {
        (self.num("width").max(0.0), self.num("height").max(0.0))
    }
    /// closes the player: its picture now (on the window's thread), mpv on its own thread after what's queued
    pub fn close(mut self, frame: Option<&mut eframe::Frame>) {
        if let Some(r) = self.render.take() {
            if let Some(l) = lib() {
                unsafe { (l.render_free)(r.rctx.0) };
            }
            if let Some(gl) = frame.and_then(|f| f.gl().cloned()) {
                use eframe::glow::HasContext;
                unsafe {
                    if let Some(t) = r.tex {
                        gl.delete_texture(t);
                    }
                    if let Some(f) = r.fbo {
                        gl.delete_framebuffer(f);
                    }
                }
            }
        }
        self.shared.quit.store(true, Ordering::SeqCst);
        if let Some(l) = lib() {
            unsafe { (l.wakeup)(self.ctx.0) };
        }
        std::mem::forget(self);
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        // a player dropped without close(): its picture can't be let go without the window, so it waits for mpv
        if let Some(r) = self.render.take() {
            if let Some(l) = lib() {
                unsafe { (l.render_free)(r.rctx.0) };
            }
        }
        self.shared.quit.store(true, Ordering::SeqCst);
        if let Some(l) = lib() {
            unsafe { (l.wakeup)(self.ctx.0) };
        }
    }
}

// ---------- getting it, once ----------
/// The newest Windows build of libmpv from shinchiro's mpv-winbuild-cmake on GitHub, checked against the SHA-256
/// GitHub gives for it, unpacked with Windows' own tar.exe. Only when the user plays something and it isn't there.
pub fn download(say: &dyn Fn(&str)) -> Result<(), String> {
    use sha2_lite::sha256_hex;
    if ready() {
        return Ok(());
    }
    say("Getting the video player (mpv, about 30 MB, once)...");
    let agent = ureq::AgentBuilder::new().user_agent("Cove").timeout(Duration::from_secs(600)).build();
    let api = agent.get("https://api.github.com/repos/shinchiro/mpv-winbuild-cmake/releases/latest").call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    let rel = crate::json::parse(&api).ok_or("GitHub's answer wasn't readable")?;
    let re = regex::Regex::new(r"^mpv-dev-x86_64-\d{8}-git-[0-9a-f]+\.7z$").unwrap();
    let asset = crate::json::arr(rel.as_object(), "assets")
        .into_iter()
        .find(|a| re.is_match(&crate::json::str_(Some(a), "name").unwrap_or_default()))
        .ok_or("no Windows player in mpv's newest build")?
        .clone();
    let digest = crate::json::str_(Some(&asset), "digest").unwrap_or_default();
    let want = regex::Regex::new("^sha256:([0-9a-f]{64})$").unwrap().captures(&digest).map(|m| m[1].to_string());
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let arc = dir().join("mpv-dev.7z");
    let resp = agent.get(&crate::json::str_(Some(&asset), "browser_download_url").unwrap_or_default()).call().map_err(|e| e.to_string())?;
    let mut bytes = vec![];
    std::io::Read::read_to_end(&mut resp.into_reader(), &mut bytes).map_err(|e| e.to_string())?;
    if let Some(w) = want {
        if sha256_hex(&bytes) != w {
            return Err("the download didn't match its checksum".into());
        }
    }
    std::fs::write(&arc, &bytes).map_err(|e| e.to_string())?;
    say("Unpacking the video player...");
    let tar = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("tar.exe");
    use std::os::windows::process::CommandExt;
    let st = std::process::Command::new(tar).arg("-xf").arg(&arc).arg("-C").arg(dir()).arg("libmpv-2.dll").creation_flags(0x08000000).status();
    let _ = std::fs::remove_file(&arc);
    st.map_err(|e| e.to_string())?;
    if !ready() {
        return Err("libmpv-2.dll wasn't in the download".into());
    }
    Ok(())
}

/// SHA-256, small and self-contained (for the one download above)
pub(crate) mod sha2_lite {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    pub fn sha256_hex(data: &[u8]) -> String {
        let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
        let mut msg = data.to_vec();
        let bits = (data.len() as u64).wrapping_mul(8);
        msg.push(0x80);
        while msg.len() % 64 != 56 {
            msg.push(0);
        }
        msg.extend_from_slice(&bits.to_be_bytes());
        for chunk in msg.chunks(64) {
            let mut w = [0u32; 64];
            for i in 0..16 {
                w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
            }
            for i in 16..64 {
                let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
                let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
                w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
            }
            let mut v = h;
            for i in 0..64 {
                let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
                let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
                let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
                let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
                let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
                let t2 = s0.wrapping_add(maj);
                v = [t1.wrapping_add(t2), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
            }
            for i in 0..8 {
                h[i] = h[i].wrapping_add(v[i]);
            }
        }
        h.iter().map(|x| format!("{:08x}", x)).collect()
    }
    #[test]
    fn known() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

/// which keys the player's state is cached for
pub fn watched() -> HashSet<&'static str> {
    WATCHED.iter().copied().collect()
}
