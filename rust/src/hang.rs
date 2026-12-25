// HangWatch.cs: when the launcher stops responding (its window thread stuck for 3 seconds or more), what it was doing
// is written to logs\ui-hang.txt, once per hang, so the cause can be found instead of guessed. Each frame gives a
// small sign of life (and says where it is); a thread of its own watches for it. Cove.exe writes the window thread's
// whole stack; here it's the last place the frame named, as Rust can't look into another thread's stack.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

static BEAT: AtomicU64 = AtomicU64::new(0);
static WHERE: Mutex<&'static str> = Mutex::new("starting");

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
/// a sign of life from the window thread, and where it is
pub fn beat(at: &'static str) {
    BEAT.store(now_ms(), Ordering::Relaxed);
    *WHERE.lock().unwrap_or_else(|e| e.into_inner()) = at;
}
/// where the frame is now (without a new beat)
pub fn at(place: &'static str) {
    *WHERE.lock().unwrap_or_else(|e| e.into_inner()) = place;
}
static LOGS: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
pub fn start(logs: std::path::PathBuf) {
    let _ = LOGS.set(logs.clone());
    BEAT.store(now_ms(), Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("hang-watch".into()).spawn(move || {
        let mut logged = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let age = now_ms().saturating_sub(BEAT.load(Ordering::Relaxed));
            // a hidden or minimised window isn't drawn, so it gives no sign of life: that's not a hang
            let shown = crate::desk::client_size().is_some() && unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(crate::desk::main_hwnd()) } != 0;
            if age < 3000 || !shown {
                if age < 3000 {
                    logged = false;
                }
                continue;
            }
            if logged {
                continue;
            }
            logged = true;
            let place = *WHERE.lock().unwrap_or_else(|e| e.into_inner());
            let line = format!("{}  not responding for {:.1} s, the window thread was in: {}\r\n", chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"), age as f64 / 1000.0, place);
            let _ = std::fs::create_dir_all(&logs);
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs.join("ui-hang.txt")) {
                use std::io::Write;
                let _ = f.write_all(line.as_bytes());
            }
        }
    });
}

// ---------- frame times (COVE_PROFILE=1): each part of a frame, summed over a few seconds, to logs\frame-times.txt ----------
pub struct Prof {
    on: bool,
    parts: Vec<(&'static str, f64, f64)>,
    frames: u32,
    since: std::time::Instant,
    gap_max: f64,
    last_end: Option<std::time::Instant>,
}
impl Prof {
    pub fn new() -> Prof {
        Prof { on: std::env::var("COVE_PROFILE").is_ok(), parts: vec![], frames: 0, since: std::time::Instant::now(), gap_max: 0.0, last_end: None }
    }
    pub fn new_off() -> Prof {
        Prof { on: false, parts: vec![], frames: 0, since: std::time::Instant::now(), gap_max: 0.0, last_end: None }
    }
    pub fn add(&mut self, name: &'static str, t: std::time::Instant) -> std::time::Instant {
        let now = std::time::Instant::now();
        if self.on {
            let ms = (now - t).as_secs_f64() * 1000.0;
            match self.parts.iter_mut().find(|p| p.0 == name) {
                Some(p) => {
                    p.1 += ms;
                    p.2 = p.2.max(ms);
                }
                None => self.parts.push((name, ms, ms)),
            }
        }
        now
    }
    pub fn frame_done(&mut self, logs: &std::path::Path) {
        if !self.on {
            return;
        }
        let now = std::time::Instant::now();
        if let Some(l) = self.last_end {
            self.gap_max = self.gap_max.max((now - l).as_secs_f64() * 1000.0);
        }
        self.last_end = Some(now);
        self.frames += 1;
        if self.since.elapsed().as_secs_f64() < 3.0 {
            return;
        }
        let secs = self.since.elapsed().as_secs_f64();
        let mut line = format!("{}  {:.1} fps, longest gap {:.0} ms:", chrono::Local::now().format("%H:%M:%S"), self.frames as f64 / secs, self.gap_max);
        let sub: Vec<_> = SUB.with(|s| std::mem::take(&mut *s.borrow_mut()));
        for (n, sum, max) in self.parts.iter().chain(sub.iter()) {
            line += &format!("  {} avg {:.2} max {:.1} ms;", n, sum / self.frames.max(1) as f64, max);
        }
        for (c, n) in std::mem::take(&mut *CAUSES.lock().unwrap_or_else(|e| e.into_inner())) {
            line += &format!("  [{} x{}]", c, n);
        }
        line += "\r\n";
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(logs.join("frame-times.txt")) {
            use std::io::Write;
            let _ = f.write_all(line.as_bytes());
        }
        self.parts.clear();
        self.frames = 0;
        self.gap_max = 0.0;
        self.since = now;
    }
}

thread_local! {
    static SUB: std::cell::RefCell<Vec<(&'static str, f64, f64)>> = const { std::cell::RefCell::new(Vec::new()) };
}
/// times a part of the drawing (COVE_PROFILE=1)
pub fn time<R>(name: &'static str, f: impl FnOnce() -> R) -> R {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var("COVE_PROFILE").is_ok()) {
        return f();
    }
    let t = std::time::Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    SUB.with(|s| {
        let mut s = s.borrow_mut();
        match s.iter_mut().find(|p| p.0 == name) {
            Some(p) => {
                p.1 += ms;
                p.2 = p.2.max(ms);
            }
            None => s.push((name, ms, ms)),
        }
    });
    r
}

static CAUSES: std::sync::Mutex<Vec<(String, u32)>> = std::sync::Mutex::new(Vec::new());
/// why a frame was drawn (COVE_PROFILE=1)
pub fn cause(c: &str) {
    let mut l = CAUSES.lock().unwrap_or_else(|e| e.into_inner());
    match l.iter_mut().find(|x| x.0 == c) {
        Some(x) => x.1 += 1,
        None => l.push((c.to_string(), 1)),
    }
}

/// with COVE_PROFILE=trace: eframe's and winit's own notes, counted by kind, in the frame-times line
struct Tally;
impl log::Log for Tally {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, r: &log::Record) {
        let t = r.target();
        if t.starts_with("eframe") || t.starts_with("winit") || t.starts_with("egui") {
            let m = format!("{}", r.args());
            let k: String = if m.starts_with("request_repaint_callback") { m.chars().take(140).collect() } else { m.split(|c: char| c == '(' || c == '{' || c == ':').next().unwrap_or("").chars().take(60).collect() };
            cause(&format!("log {}", k));
        }
    }
    fn flush(&self) {}
}
pub fn trace_logs() {
    if std::env::var("COVE_PROFILE").map(|v| v == "trace").unwrap_or(false) {
        static T: Tally = Tally;
        let _ = log::set_logger(&T);
        log::set_max_level(log::LevelFilter::Trace);
    }
}

/// what could darken the window, with the time to the millisecond, in logs\flicker-log.txt (kept short: rare events)
pub fn mark(what: &str) {
    let Some(dir) = LOGS.get() else { return };
    let line = format!("{}  {}\r\n", chrono::Local::now().format("%H:%M:%S%.3f"), what);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("flicker-log.txt")) {
        use std::io::Write;
        let _ = f.write_all(line.as_bytes());
    }
}

/// each frame: what covers most of the window, layer by layer (a dark see-through cover, or no solid background at
/// all, is what a flicker to dark would be). A line in logs\flicker-log.txt whenever that changes.
pub fn covers(ctx: &eframe::egui::Context) {
    use eframe::egui::{epaint::Shape, LayerId, Order};
    static LAST: Mutex<String> = Mutex::new(String::new());
    let screen = ctx.content_rect();
    let big = |r: eframe::egui::Rect| r.intersect(screen).area() >= screen.area() * 0.8;
    let mut layers: Vec<LayerId> = ctx.memory(|m| m.layer_ids().collect());
    if !layers.contains(&LayerId::background()) {
        layers.push(LayerId::background());
    }
    let mut found: Vec<String> = vec![];
    let mut solid = false;
    ctx.graphics(|g| {
        for l in &layers {
            let Some(list) = g.get(*l) else { continue };
            for cs in list.all_entries() {
                fn walk(s: &Shape, out: &mut Vec<(eframe::egui::Rect, eframe::egui::Color32, &'static str)>) {
                    match s {
                        Shape::Vec(v) => v.iter().for_each(|x| walk(x, out)),
                        Shape::Rect(r) => out.push((r.rect, r.fill, "rect")),
                        Shape::Mesh(m) => {
                            let b = m.calc_bounds();
                            let c = m.vertices.first().map(|v| v.color).unwrap_or_default();
                            out.push((b, c, if m.texture_id == eframe::egui::TextureId::default() { "mesh" } else { "picture" }));
                        }
                        _ => {}
                    }
                }
                let mut v = vec![];
                walk(&cs.shape, &mut v);
                for (r, c, kind) in v {
                    if !big(r) || !big(cs.clip_rect) {
                        continue;
                    }
                    if c.a() == 255 && *l == LayerId::background() || (c.a() == 255 && l.order == Order::Background) {
                        solid = true;
                        continue;
                    }
                    if c.a() == 0 {
                        continue;
                    }
                    found.push(format!("{:?}/{} {} rgba({},{},{},{})", l.order, l.short_debug_format(), kind, c.r(), c.g(), c.b(), c.a()));
                }
            }
        }
    });
    found.dedup();
    let now = format!("{}{}", if solid { "" } else { "NO SOLID BACKGROUND; " }, found.join("; "));
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != now {
        mark(&format!("covers: {}", if now.is_empty() { "nothing over the background" } else { &now }));
        *last = now;
    }
}
