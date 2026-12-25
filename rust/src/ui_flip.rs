// Flip book (FlipBook.cs): draw little animations page by page, like the corner of a school notebook, with the
// controller or the mouse. The page before shows faintly under the one you draw on (see-through), so each drawing can
// move on a little from the last; Play flips through them as a cartoon. Saved to Pictures\Cove\Flip book\ as an
// animated GIF (to share) and a sheet of its pages with a few details (to open again and go on drawing).
// The notebook in the middle, the tools down the left, the pages along the bottom, Play and Save at the top, and the
// buttons that work right now along the very bottom. Three places, as on a console's drawing app:
//   Drawing   the stick moves the pen (the further, the faster); hold A to draw with the tool, hold X to rub out;
//             LB / RB turn to the page before or after; LT undoes; RT plays or stops; Y (or left on the d-pad) goes
//             to the tools, down on the d-pad to the pages; Menu saves; B leaves (twice when it isn't saved)
//   Tools     up / down pick a tool, left / right change it (colour, size, speed), A uses it; B back to drawing
//   Pages     left / right pick a page; A draws on it; X copies it; Y takes it out; the + at the end adds a page
// Mouse: draw with the left button, rub out with the right, the wheel turns the pages; click the tools and pages.
// Keyboard: arrows / Page Up / Page Down turn pages, Space plays, N new page, C copy, E rubber, Q colour, + / - size,
// O see-through, Delete clears, Ctrl+Z undo, Ctrl+S save, Escape leave.
use super::*;
use crate::sound::{play, Sfx};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FW: usize = 256;
const FH: usize = 192;
const INKS: [&str; 8] = ["#141414", "#e8453c", "#2f6ae0", "#3fa34d", "#ffb81c", "#9b4ce0", "#ff6ec7", "#ffffff"];
const INK_NAMES: [&str; 8] = ["Black", "Red", "Blue", "Green", "Yellow", "Purple", "Pink", "White"];
const PAPERS: [&str; 3] = ["#fbfaf4", "#f4ead2", "#202326"];
const PAPER_NAMES: [&str; 3] = ["White", "Cream", "Black"];
const SPEEDS: [u32; 7] = [2, 4, 6, 8, 12, 15, 20];
const SIZES: [usize; 4] = [1, 2, 4, 7];
const TOOLS: [(&str, &str, &str); 9] = [
    ("pen", "\u{EDFB}", "Pen"),
    ("eraser", "\u{E75C}", "Rubber"),
    ("ink", "", "Colour"),
    ("size", "", "Size"),
    ("onion", "\u{E7B3}", "See-through"),
    ("paper", "\u{E7C3}", "Paper"),
    ("speed", "\u{E916}", "Speed"),
    ("undo", "\u{E7A7}", "Undo"),
    ("clear", "\u{E74D}", "Clear page"),
];

type Page = Vec<[u8; 4]>;
fn blank() -> Page {
    vec![[0; 4]; FW * FH]
}
pub fn flip_dir() -> PathBuf {
    crate::album::dir().join("Flip book")
}
fn ink_rgba(h: &str) -> [u8; 4] {
    let c = hex(h);
    [c.r(), c.g(), c.b(), 255]
}

pub struct Flip {
    frames: Vec<Page>,
    undo: Vec<Page>,
    idx: usize,
    ink: usize,
    size: usize,
    speed: usize,
    paper: usize,
    tool: usize,
    pick: usize,
    x: f64,
    y: f64,
    last: Option<(f64, f64)>,
    zone: &'static str,
    changed: bool,
    leave_asked: bool,
    clear_asked: bool,
    delete_asked: bool,
    playing: bool,
    play_at: usize,
    play_next: Instant,
    onion: bool,
    eraser: bool,
    file: Option<PathBuf>,
    msg: String,
    /// the page's picture, the page before's, and each page small
    tex: Vec<Option<egui::TextureHandle>>,
    dirty: Vec<bool>,
    held: (bool, bool),
    mouse: bool,
    turned: Option<(Instant, f32)>,
    stick_last: Instant,
}

impl Flip {
    fn say(&mut self, s: impl Into<String>) {
        self.msg = s.into();
    }
    fn mark(&mut self, i: usize) {
        if i < self.dirty.len() {
            self.dirty[i] = true;
        }
    }
    fn sync(&mut self) {
        self.tex.resize(self.frames.len(), None);
        self.dirty.resize(self.frames.len(), true);
    }
    fn start_stroke(&mut self) {
        self.stop();
        self.undo.push(self.frames[self.idx].clone());
        if self.undo.len() > 50 {
            self.undo.remove(0);
        }
        self.last = None;
        self.clear_asked = false;
    }
    /// a dot of the pen at (x, y), and the line to it from the last one
    fn draw_at(&mut self, x: f64, y: f64, erase: bool) {
        let c = if erase { [0, 0, 0, 0] } else { ink_rgba(INKS[self.ink]) };
        let r = SIZES[self.size] as f64 / 2.0;
        let steps = match self.last {
            None => 1,
            Some((lx, ly)) => ((x - lx).abs().max((y - ly).abs()) * 2.0).ceil() as usize + 1,
        };
        let px = &mut self.frames[self.idx];
        for s in 0..steps {
            let t = if steps == 1 { 1.0 } else { s as f64 / (steps - 1) as f64 };
            let (cx, cy) = match self.last {
                None => (x, y),
                Some((lx, ly)) => (lx + (x - lx) * t, ly + (y - ly) * t),
            };
            let rr = if erase { (r * 1.6).max(2.5) } else { r };
            for yy in (cy - rr).floor() as i64..=(cy + rr).ceil() as i64 {
                for xx in (cx - rr).floor() as i64..=(cx + rr).ceil() as i64 {
                    if xx < 0 || yy < 0 || xx >= FW as i64 || yy >= FH as i64 {
                        continue;
                    }
                    let (dx, dy) = (xx as f64 + 0.5 - cx, yy as f64 + 0.5 - cy);
                    let inside = if rr <= 0.5 { dx.abs() <= 0.5 && dy.abs() <= 0.5 } else { dx * dx + dy * dy <= rr * rr };
                    if inside {
                        px[yy as usize * FW + xx as usize] = c;
                    }
                }
            }
        }
        self.last = Some((x, y));
        self.changed = true;
        self.leave_asked = false;
        let i = self.idx;
        self.mark(i);
    }
    fn undo_step(&mut self) {
        match self.undo.pop() {
            Some(p) => {
                self.frames[self.idx] = p;
                self.changed = true;
                let i = self.idx;
                self.mark(i);
                play(Sfx::Back);
                self.say("Undone.");
            }
            None => {
                play(Sfx::Bump);
                self.say("Nothing to undo on this page.");
            }
        }
    }
    fn clear(&mut self) {
        if !self.clear_asked {
            self.clear_asked = true;
            self.say("Clear this page? Press it again.");
            play(Sfx::Bump);
            return;
        }
        self.clear_asked = false;
        self.start_stroke();
        self.frames[self.idx] = blank();
        self.changed = true;
        let i = self.idx;
        self.mark(i);
        self.say("Cleared. Undo brings it back.");
        play(Sfx::Select);
    }
    /// turning to another page: the book moves a little that way, as a page turns
    fn turn_to(&mut self, j: i64) {
        if j < 0 || j >= self.frames.len() as i64 {
            play(Sfx::Bump);
            return;
        }
        let d = (j - self.idx as i64).signum() as f32;
        self.undo.clear();
        self.idx = j as usize;
        play(Sfx::Move);
        if d != 0.0 {
            self.turned = Some((Instant::now(), d));
        }
    }
    fn step(&mut self, d: i64) {
        self.stop();
        self.turn_to(self.idx as i64 + d);
    }
    fn new_page(&mut self, after: bool) {
        self.stop();
        if self.frames.len() >= 300 {
            play(Sfx::Bump);
            return;
        }
        let at = if after { self.frames.len() } else { self.idx + 1 };
        self.frames.insert(at, blank());
        self.tex.insert(at, None);
        self.dirty.insert(at, true);
        self.changed = true;
        self.turn_to(at as i64);
        self.say(format!("A new page: page {}. The page before shows through.", at + 1));
        self.zone = "draw";
        play(Sfx::Select);
    }
    fn copy_page(&mut self, i: usize) {
        self.stop();
        if self.frames.len() >= 300 {
            play(Sfx::Bump);
            return;
        }
        let p = self.frames[i].clone();
        self.frames.insert(i + 1, p);
        self.tex.insert(i + 1, None);
        self.dirty.insert(i + 1, true);
        self.changed = true;
        self.pick = i + 1;
        self.turn_to(i as i64 + 1);
        self.say(format!("Page {} copied as page {}.", i + 1, i + 2));
        self.zone = "pages";
        play(Sfx::Select);
    }
    fn delete_page(&mut self, i: usize) {
        self.stop();
        if !self.delete_asked {
            self.delete_asked = true;
            self.say(format!("Take out page {}? Press Y again.", i + 1));
            play(Sfx::Bump);
            return;
        }
        self.delete_asked = false;
        if self.frames.len() == 1 {
            self.frames[0] = blank();
            self.mark(0);
        } else {
            self.frames.remove(i);
            self.tex.remove(i);
            self.dirty.remove(i);
        }
        self.undo.clear();
        self.changed = true;
        self.pick = i.min(self.frames.len() - 1);
        self.idx = self.pick;
        self.say(format!("Page {} taken out.", i + 1));
        play(Sfx::Back);
        self.zone = "pages";
    }
    fn toggle_onion(&mut self) {
        self.onion = !self.onion;
        play(Sfx::Select);
        self.say(if self.onion { "See-through on: the page before shows faintly." } else { "See-through off." });
    }
    fn next_paper(&mut self, d: i64) {
        let n = PAPERS.len() as i64;
        self.paper = (((self.paper as i64 + d) % n + n) % n) as usize;
        self.changed = true;
        play(Sfx::Select);
        self.say(format!("{} paper", PAPER_NAMES[self.paper]));
    }
    fn set_ink(&mut self, i: i64) {
        let n = INKS.len() as i64;
        self.ink = (((i % n) + n) % n) as usize;
        self.eraser = false;
        self.say(INK_NAMES[self.ink]);
    }
    fn set_size(&mut self, d: i64) {
        self.size = (self.size as i64 + d).clamp(0, SIZES.len() as i64 - 1) as usize;
        play(Sfx::Move);
        self.say(format!("Size {} of {}", self.size + 1, SIZES.len()));
    }
    fn set_speed(&mut self, d: i64) {
        self.speed = (self.speed as i64 + d).clamp(0, SPEEDS.len() as i64 - 1) as usize;
        self.changed = true;
        play(Sfx::Move);
    }
    fn toggle_play(&mut self) {
        if self.playing {
            self.stop();
        } else {
            self.play();
        }
    }
    fn play(&mut self) {
        if self.frames.len() < 2 {
            self.say("Add a page or two first: the + after the pages, or down on the d-pad.");
            play(Sfx::Bump);
            return;
        }
        self.playing = true;
        self.play_at = self.idx;
        self.play_next = Instant::now() + Duration::from_millis(1000 / SPEEDS[self.speed] as u64);
        self.say("Playing.");
    }
    fn stop(&mut self) {
        if !self.playing {
            return;
        }
        self.playing = false;
        self.idx = self.play_at;
        self.say("");
    }
    /// a tool: d = -1 / +1 changes it (colour, size, paper, speed), d = 0 uses it (A, or a click)
    fn use_tool(&mut self, d: i64, clicked: bool) {
        let id = TOOLS[self.tool].0;
        if d != 0 {
            match id {
                "ink" => {
                    self.set_ink(self.ink as i64 + d);
                    play(Sfx::Move);
                }
                "size" => self.set_size(d),
                "paper" => self.next_paper(d),
                "speed" => {
                    self.set_speed(d);
                    self.say(format!("{} pages a second", SPEEDS[self.speed]));
                }
                _ => play(Sfx::Bump),
            }
            self.zone = "tools";
            return;
        }
        match id {
            "pen" | "eraser" => {
                self.eraser = id == "eraser";
                play(Sfx::Select);
                self.zone = "draw";
                return;
            }
            "ink" | "size" => {
                play(Sfx::Select);
                if !clicked {
                    self.zone = "draw";
                    return;
                }
                if id == "ink" {
                    self.set_ink(self.ink as i64 + 1);
                } else {
                    self.set_size(1);
                }
                self.zone = "tools";
                return;
            }
            "onion" => self.toggle_onion(),
            "paper" => self.next_paper(1),
            "speed" => self.toggle_play(),
            "undo" => self.undo_step(),
            _ => self.clear(),
        }
        self.zone = if clicked { "draw" } else { "tools" };
    }

    // ---------- saving and opening ----------
    /// <name>.flip.png: the pages side by side on one sheet, its paper and speed written in the picture's text;
    /// <name>.gif: the animation, to share
    fn save(&mut self) -> Result<(), String> {
        self.stop();
        std::fs::create_dir_all(flip_dir()).map_err(|e| e.to_string())?;
        let file = self.file.clone().unwrap_or_else(|| flip_dir().join(format!("Flip {}.flip.png", chrono::Local::now().format("%Y-%m-%d %H.%M.%S"))));
        let n = self.frames.len();
        let mut sheet = vec![0u8; FW * n * FH * 4];
        for (i, f) in self.frames.iter().enumerate() {
            for y in 0..FH {
                for x in 0..FW {
                    let o = (y * FW * n + i * FW + x) * 4;
                    sheet[o..o + 4].copy_from_slice(&f[y * FW + x]);
                }
            }
        }
        {
            let w = std::io::BufWriter::new(std::fs::File::create(&file).map_err(|e| e.to_string())?);
            let mut enc = png::Encoder::new(w, (FW * n) as u32, FH as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.add_text_chunk("Description".into(), format!("flipbook;frames={};speed={};paper={}", n, self.speed, self.paper)).map_err(|e| e.to_string())?;
            let mut wr = enc.write_header().map_err(|e| e.to_string())?;
            wr.write_image_data(&sheet).map_err(|e| e.to_string())?;
        }
        self.write_gif(&PathBuf::from(file.to_string_lossy().replace(".flip.png", ".gif")))?;
        self.file = Some(file);
        self.changed = false;
        self.leave_asked = false;
        Ok(())
    }
    /// an animated GIF that loops, each page on its paper, at the flip book's speed (in its few colours, exact)
    fn write_gif(&self, file: &Path) -> Result<(), String> {
        let mut cols: Vec<[u8; 3]> = vec![];
        let paper = ink_rgba(PAPERS[self.paper]);
        cols.push([paper[0], paper[1], paper[2]]);
        for s in INKS {
            let c = ink_rgba(s);
            if !cols.contains(&[c[0], c[1], c[2]]) {
                cols.push([c[0], c[1], c[2]]);
            }
        }
        while cols.len() < 16 {
            cols.push([0, 0, 0]);
        }
        let pal: Vec<u8> = cols.iter().flatten().copied().collect();
        let f = std::fs::File::create(file).map_err(|e| e.to_string())?;
        let mut enc = gif::Encoder::new(f, FW as u16, FH as u16, &pal).map_err(|e| e.to_string())?;
        enc.set_repeat(gif::Repeat::Infinite).map_err(|e| e.to_string())?;
        let delay = (100.0 / SPEEDS[self.speed] as f64).round() as u16;
        for fr in &self.frames {
            let idx: Vec<u8> = fr
                .iter()
                .map(|p| {
                    if p[3] == 0 {
                        return 0;
                    }
                    cols.iter()
                        .enumerate()
                        .min_by_key(|(_, c)| (0..3).map(|k| (c[k] as i32 - p[k] as i32).pow(2)).sum::<i32>())
                        .map(|(i, _)| i as u8)
                        .unwrap_or(0)
                })
                .collect();
            let mut frame = gif::Frame::default();
            frame.width = FW as u16;
            frame.height = FH as u16;
            frame.buffer = std::borrow::Cow::Owned(idx);
            frame.delay = delay;
            enc.write_frame(&frame).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn load(&mut self, file: &Path) -> bool {
        let Ok(img) = image::open(file) else { return false };
        let img = img.to_rgba8();
        // its details, from the picture's text
        if let Ok(f) = std::fs::File::open(file) {
            if let Ok(r) = png::Decoder::new(std::io::BufReader::new(f)).read_info() {
                for t in &r.info().uncompressed_latin1_text {
                    if t.keyword != "Description" {
                        continue;
                    }
                    for kv in t.text.split(';') {
                        let Some((k, v)) = kv.split_once('=') else { continue };
                        let Ok(v) = v.parse::<i64>() else { continue };
                        match k {
                            "speed" => self.speed = v.clamp(0, SPEEDS.len() as i64 - 1) as usize,
                            "paper" => self.paper = v.clamp(0, PAPERS.len() as i64 - 1) as usize,
                            _ => {}
                        }
                    }
                }
            }
        }
        let (w, h) = (img.width() as usize, img.height() as usize);
        let n = (w / FW).max(1);
        self.frames.clear();
        for i in 0..n {
            let mut p = blank();
            for y in 0..FH.min(h) {
                for x in 0..FW {
                    if i * FW + x < w {
                        p[y * FW + x] = img.get_pixel((i * FW + x) as u32, y as u32).0;
                    }
                }
            }
            self.frames.push(p);
        }
        true
    }
}

impl App {
    pub fn open_flip(&mut self, file: Option<PathBuf>) {
        let mut f = Flip {
            frames: vec![],
            undo: vec![],
            idx: 0,
            ink: 0,
            size: 1,
            speed: 3,
            paper: 0,
            tool: 0,
            pick: 0,
            x: FW as f64 / 2.0,
            y: FH as f64 / 2.0,
            last: None,
            zone: "draw",
            changed: false,
            leave_asked: false,
            clear_asked: false,
            delete_asked: false,
            playing: false,
            play_at: 0,
            play_next: Instant::now(),
            onion: true,
            eraser: false,
            file: file.clone(),
            msg: String::new(),
            tex: vec![],
            dirty: vec![],
            // the A that opened it doesn't draw
            held: (true, true),
            mouse: false,
            turned: None,
            stick_last: Instant::now(),
        };
        if let Some(p) = &file {
            if !f.load(p) {
                f.say("Couldn't open that one; here's a new one.");
                f.file = None;
            }
        }
        if f.frames.is_empty() {
            f.frames.push(blank());
        }
        f.ink = if f.paper == 2 { 7 } else { 0 };
        f.sync();
        self.dialog = None;
        self.flip = Some(f);
        play(Sfx::Open);
    }
    fn flip_leave(&mut self) {
        let Some(f) = self.flip.as_mut() else { return };
        if f.changed && !f.leave_asked {
            f.leave_asked = true;
            f.say("Not saved yet. Press B again to leave without saving, or Menu to save.");
            play(Sfx::Bump);
            return;
        }
        self.flip = None;
        play(Sfx::Back);
    }
    fn flip_save(&mut self) {
        let Some(f) = self.flip.as_mut() else { return };
        match f.save() {
            Ok(()) => {
                f.say("Saved, with a GIF beside it to share: Pictures\\Cove\\Flip book.");
                play(Sfx::Select);
            }
            Err(e) => {
                f.say(format!("Couldn't save: {}", e));
                play(Sfx::Bump);
            }
        }
    }
    fn pad_held(&self, b: gilrs::Button) -> bool {
        self.gilrs.as_ref().map(|g| g.gamepads().any(|(_, p)| p.is_pressed(b))).unwrap_or(false)
    }
    pub fn flip_input(&mut self, mv: Option<crate::app::Dir>, act: Option<&str>, ctx: &egui::Context) {
        use crate::app::Dir;
        let dpad = |app: &App, d: Dir| {
            app.pad_held(match d {
                Dir::Up => gilrs::Button::DPadUp,
                Dir::Down => gilrs::Button::DPadDown,
                Dir::Left => gilrs::Button::DPadLeft,
                Dir::Right => gilrs::Button::DPadRight,
            })
        };
        let from_key = |d: Dir| {
            ctx.input(|i| {
                i.key_down(match d {
                    Dir::Up => egui::Key::ArrowUp,
                    Dir::Down => egui::Key::ArrowDown,
                    Dir::Left => egui::Key::ArrowLeft,
                    Dir::Right => egui::Key::ArrowRight,
                })
            })
        };
        let south = self.pad_held(gilrs::Button::South);
        let is_dpad = mv.map(|d| dpad(self, d)).unwrap_or(false);
        let is_key = mv.map(from_key).unwrap_or(false);
        let mut leave = false;
        let mut save = false;
        let Some(f) = self.flip.as_mut() else { return };
        match f.zone {
            "tools" => match (mv, act) {
                (Some(Dir::Up), _) => {
                    f.tool = f.tool.saturating_sub(1);
                    play(Sfx::Move);
                }
                (Some(Dir::Down), _) => {
                    f.tool = (f.tool + 1).min(TOOLS.len() - 1);
                    play(Sfx::Move);
                }
                (Some(Dir::Left), _) | (_, Some("lb")) => f.use_tool(-1, false),
                (Some(Dir::Right), _) | (_, Some("rb")) => f.use_tool(1, false),
                (_, Some("a")) => f.use_tool(0, false),
                (_, Some("b")) | (_, Some("y")) => {
                    play(Sfx::Back);
                    f.zone = "draw";
                }
                _ => {}
            },
            "pages" => match (mv, act) {
                (Some(Dir::Left), _) | (_, Some("lb")) => {
                    if f.pick > 0 {
                        f.pick -= 1;
                        f.delete_asked = false;
                        play(Sfx::Move);
                    } else {
                        play(Sfx::Bump);
                    }
                }
                (Some(Dir::Right), _) | (_, Some("rb")) => {
                    if f.pick < f.frames.len() {
                        f.pick += 1;
                        f.delete_asked = false;
                        play(Sfx::Move);
                    } else {
                        play(Sfx::Bump);
                    }
                }
                (_, Some("a")) => {
                    if f.pick >= f.frames.len() {
                        f.new_page(true);
                    } else {
                        let p = f.pick as i64;
                        f.turn_to(p);
                        f.zone = "draw";
                    }
                }
                (_, Some("x")) if f.pick < f.frames.len() => {
                    let p = f.pick;
                    f.copy_page(p);
                }
                (_, Some("y")) if f.pick < f.frames.len() => {
                    let p = f.pick;
                    f.delete_page(p);
                }
                (Some(Dir::Up), _) | (_, Some("b")) => {
                    play(Sfx::Back);
                    f.delete_asked = false;
                    f.zone = "draw";
                }
                (_, Some("rt")) => f.toggle_play(),
                _ => {}
            },
            _ => match (mv, act) {
                (_, Some("b")) => leave = true,
                (_, Some("menu")) => save = true,
                (_, Some("lb")) => f.step(-1),
                (_, Some("rb")) => f.step(1),
                (_, Some("lt")) => f.undo_step(),
                (_, Some("rt")) => f.toggle_play(),
                // Space / Enter on the keyboard plays; the controller's A draws (in the frame's tick)
                (_, Some("a")) if !south => f.toggle_play(),
                (_, Some("y")) => {
                    play(Sfx::Open);
                    f.zone = "tools";
                }
                (_, Some("full")) => {
                    self.toggle_fullscreen(ctx);
                    return;
                }
                (Some(Dir::Left), _) if is_dpad => {
                    play(Sfx::Open);
                    f.zone = "tools";
                }
                (Some(Dir::Down), _) if is_dpad => {
                    play(Sfx::Open);
                    f.zone = "pages";
                    f.pick = f.idx;
                }
                (Some(Dir::Left), _) if is_key => f.step(-1),
                (Some(Dir::Right), _) if is_key => f.step(1),
                _ => {}
            },
        }
        if leave {
            self.flip_leave();
        }
        if save {
            self.flip_save();
        }
    }
    /// every frame: the stick moves the pen smoothly, A / X held draw and rub out, and playing turns the pages
    fn flip_tick(&mut self) {
        let mut stick = (0.0f64, 0.0f64);
        let (mut a, mut x) = (false, false);
        if let Some(g) = self.gilrs.as_ref() {
            for (_, p) in g.gamepads() {
                let (lx, ly) = (p.value(gilrs::Axis::LeftStickX) as f64, -(p.value(gilrs::Axis::LeftStickY) as f64));
                if lx.abs() + ly.abs() > stick.0.abs() + stick.1.abs() {
                    stick = (lx, ly);
                }
                a |= p.is_pressed(gilrs::Button::South);
                x |= p.is_pressed(gilrs::Button::West);
            }
        }
        let Some(f) = self.flip.as_mut() else { return };
        if f.playing && Instant::now() >= f.play_next {
            f.play_at = (f.play_at + 1) % f.frames.len();
            f.play_next = Instant::now() + Duration::from_millis(1000 / SPEEDS[f.speed] as u64);
        }
        let dt = (f.stick_last.elapsed().as_secs_f64() * 60.0).min(4.0);
        f.stick_last = Instant::now();
        if f.zone != "draw" {
            f.held = (a, x);
            return;
        }
        let pressed = (a && !f.held.0) || (x && !f.held.1);
        f.held = (a, x);
        let erase = x || (f.eraser && a);
        if pressed {
            f.start_stroke();
            let (px, py) = (f.x, f.y);
            f.draw_at(px, py, erase);
        }
        if !a && !x && !f.mouse {
            f.last = None;
        }
        // the stick: faster the further it's pushed (a small dead zone)
        let mag = (stick.0 * stick.0 + stick.1 * stick.1).sqrt();
        if mag > 0.18 {
            let k = (mag - 0.18) / 0.82;
            let k = (k * k * 3.2 + 0.25) * dt;
            f.x = (f.x + stick.0 / mag * k).clamp(0.0, FW as f64 - 1.0);
            f.y = (f.y + stick.1 / mag * k).clamp(0.0, FH as f64 - 1.0);
            if a || x {
                let (px, py) = (f.x, f.y);
                f.draw_at(px, py, erase);
            }
        }
    }
}

fn page_texture(ctx: &egui::Context, f: &mut Flip, i: usize) -> Option<egui::TextureId> {
    f.sync();
    if f.dirty[i] || f.tex[i].is_none() {
        let flat: Vec<u8> = f.frames[i].iter().flatten().copied().collect();
        let img = egui::ColorImage::from_rgba_unmultiplied([FW, FH], &flat);
        match &mut f.tex[i] {
            Some(t) => t.set(img, egui::TextureOptions::NEAREST),
            None => f.tex[i] = Some(ctx.load_texture(format!("flip-{}", i), img, egui::TextureOptions::NEAREST)),
        }
        f.dirty[i] = false;
    }
    f.tex[i].as_ref().map(|t| t.id())
}

fn glass(p: &egui::Painter, r: Rect, rad: u8, a: u8) {
    p.rect_filled(r, CornerRadius::same(rad), Color32::from_white_alpha(a));
    p.rect_stroke(r, CornerRadius::same(rad), Stroke::new(1.2_f32, Color32::from_white_alpha(0x30)), StrokeKind::Inside);
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    app.flip_tick();
    // keys of its own
    let k = ctx.input_mut(|i| {
        let mut v = vec![];
        for (m, key, name) in [
            (egui::Modifiers::CTRL, egui::Key::Z, "undo"),
            (egui::Modifiers::CTRL, egui::Key::S, "save"),
            (egui::Modifiers::NONE, egui::Key::PageUp, "prev"),
            (egui::Modifiers::NONE, egui::Key::PageDown, "next"),
            (egui::Modifiers::NONE, egui::Key::N, "new"),
            (egui::Modifiers::NONE, egui::Key::C, "copy"),
            (egui::Modifiers::NONE, egui::Key::E, "eraser"),
            (egui::Modifiers::NONE, egui::Key::Q, "ink"),
            (egui::Modifiers::NONE, egui::Key::Plus, "bigger"),
            (egui::Modifiers::NONE, egui::Key::Equals, "bigger"),
            (egui::Modifiers::NONE, egui::Key::Minus, "smaller"),
            (egui::Modifiers::NONE, egui::Key::O, "onion"),
            (egui::Modifiers::NONE, egui::Key::Delete, "clear"),
        ] {
            if i.consume_key(m, key) {
                v.push(name);
            }
        }
        v
    });
    for name in k {
        if name == "save" {
            app.flip_save();
            continue;
        }
        let Some(f) = app.flip.as_mut() else { return };
        match name {
            "undo" => f.undo_step(),
            "prev" => f.step(-1),
            "next" => f.step(1),
            "new" => f.new_page(false),
            "copy" => {
                let i = f.idx;
                f.copy_page(i);
                f.zone = "draw";
            }
            "eraser" => f.eraser = !f.eraser,
            "ink" => f.set_ink(f.ink as i64 + 1),
            "bigger" => f.set_size(1),
            "smaller" => f.set_size(-1),
            "onion" => f.toggle_onion(),
            _ => f.clear(),
        }
    }
    let full = ctx.content_rect();
    let mut act: Option<&'static str> = None;
    egui::Area::new(egui::Id::new("flip")).order(egui::Order::Foreground).fixed_pos(full.min).show(ctx, |ui| {
        ui.set_min_size(full.size());
        ui.interact(full, ui.id().with("fl-block"), Sense::click());
        let p = ui.painter().clone();
        p.rect_filled(full, CornerRadius::ZERO, hex("#090C0F"));
        for k in 0..12 {
            let fk = 1.0 - k as f32 / 12.0;
            p.circle_filled(full.center(), full.width() * 0.5 * fk, alpha(pal.accent, (4.0 + (1.0 - fk) * 5.0) as u8));
        }
        let Some(f) = app.flip.as_mut() else { return };
        let rows = [full.min.y, full.min.y + 84.0, full.max.y - 168.0, full.max.y - 56.0, full.max.y];
        let cols = [full.min.x, full.min.x + 150.0, full.max.x - 150.0, full.max.x];

        // ---------- the top: the name and the page; Play and Save ----------
        p.text(Pos2::new(full.min.x + 40.0, rows[0] + 26.0), Align2::LEFT_TOP, "FLIP BOOK", semi(11.0), pal.teal());
        let title = f.file.as_ref().map(|x| x.file_name().map(|n| n.to_string_lossy().replace(".flip.png", "")).unwrap_or_default()).unwrap_or_else(|| "New flip book".into());
        p.text(Pos2::new(full.min.x + 40.0, rows[0] + 40.0), Align2::LEFT_TOP, elide(&title, 30), black(24.0), pal.text());
        let shown = if f.playing { f.play_at } else { f.idx };
        p.text(Pos2::new(full.center().x, rows[0] + 52.0), Align2::CENTER_CENTER, format!("Page {} of {}", shown + 1, f.frames.len()), semi(20.0), pal.text());
        let mut rx = full.max.x - 40.0;
        for (key, glyph, label, on) in [("save", "\u{E74E}", "Save", f.changed), ("play", if f.playing { "\u{E71A}" } else { "\u{E768}" }, if f.playing { "Stop" } else { "Play" }, f.playing)] {
            let w = 54.0 + 8.0 * label.len() as f32;
            let r = Rect::from_min_size(Pos2::new(rx - w, rows[0] + 32.0), Vec2::new(w, 40.0));
            rx -= w + 8.0;
            let rs = ui.interact(r, ui.id().with(("fl-top", key)), Sense::click());
            if on {
                p.rect_filled(r, CornerRadius::same(20), alpha(pal.accent, 0xB0));
            } else {
                glass(&p, r, 20, if rs.hovered() { 0x30 } else { 0x22 });
            }
            p.text(r.min + Vec2::new(18.0, 20.0), Align2::LEFT_CENTER, glyph, icon(15.0), pal.text());
            p.text(r.min + Vec2::new(42.0, 20.0), Align2::LEFT_CENTER, label, semi(15.0), pal.text());
            if rs.clicked() {
                act = Some(key);
            }
        }
        // the speed
        let sr = Rect::from_min_size(Pos2::new(rx - 150.0, rows[0] + 32.0), Vec2::new(150.0, 40.0));
        glass(&p, sr, 20, 0x22);
        p.text(sr.center(), Align2::CENTER_CENTER, format!("{} fps", SPEEDS[f.speed]), semi(14.0), pal.text());
        for (d, g, x) in [(-1i64, "\u{E76B}", sr.min.x + 22.0), (1, "\u{E76C}", sr.max.x - 22.0)] {
            let r = Rect::from_center_size(Pos2::new(x, sr.center().y), Vec2::splat(28.0));
            p.text(r.center(), Align2::CENTER_CENTER, g, icon(12.0), pal.text());
            if ui.interact(r, ui.id().with(("fl-speed", d)), Sense::click()).clicked() {
                f.set_speed(d);
            }
        }

        // ---------- the tools, down the left ----------
        let tool_h = 52.0;
        let tp = Rect::from_center_size(Pos2::new((cols[0] + cols[1]) / 2.0, (rows[1] + rows[2]) / 2.0), Vec2::new(104.0, TOOLS.len() as f32 * tool_h + 14.0));
        glass(&p, tp, 30, 0x18);
        for (i, (id, glyph, name)) in TOOLS.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(tp.min.x + 6.0, tp.min.y + 8.0 + i as f32 * tool_h), Vec2::new(92.0, tool_h - 2.0));
            let active = (*id == "pen" && !f.eraser) || (*id == "eraser" && f.eraser) || (*id == "onion" && f.onion);
            let focus = f.zone == "tools" && i == f.tool;
            if active {
                p.rect_filled(r, CornerRadius::same(20), alpha(pal.accent, 0xC0));
            }
            if focus {
                p.rect_stroke(r, CornerRadius::same(20), Stroke::new(2.5_f32, pal.text()), StrokeKind::Inside);
                p.rect_stroke(r.expand(3.0), CornerRadius::same(23), Stroke::new(3.0_f32, alpha(pal.teal(), 110)), StrokeKind::Outside);
            }
            let fc = Pos2::new(r.center().x, r.min.y + 17.0);
            match *id {
                "ink" => {
                    p.circle_filled(fc, 11.0, hex(INKS[f.ink]));
                    p.circle_stroke(fc, 11.0, Stroke::new(2.0_f32, Color32::WHITE));
                }
                "size" => {
                    p.circle_filled(fc, (5.0 + SIZES[f.size] as f32 * 2.4) / 2.0, pal.text());
                }
                _ => {
                    p.text(fc, Align2::CENTER_CENTER, *glyph, icon(21.0), pal.text());
                }
            }
            p.text(Pos2::new(r.center().x, r.max.y - 10.0), Align2::CENTER_CENTER, *name, semi(11.0), pal.text());
            let rs = ui.interact(r, ui.id().with(("fl-tool", i)), Sense::click());
            if rs.clicked() {
                f.tool = i;
                f.use_tool(0, true);
            }
        }
        // the colours, beside the tools while Colour is picked
        if f.zone == "tools" && TOOLS[f.tool].0 == "ink" {
            let ip = Rect::from_min_size(Pos2::new(tp.max.x + 6.0, tp.center().y - 2.0 * 46.0 - 6.0), Vec2::new(2.0 * 46.0 + 12.0, 4.0 * 46.0 + 12.0));
            glass(&p, ip, 24, 0x22);
            for (i, h) in INKS.iter().enumerate() {
                let c = Pos2::new(ip.min.x + 6.0 + 23.0 + (i % 2) as f32 * 46.0, ip.min.y + 6.0 + 23.0 + (i / 2) as f32 * 46.0);
                p.circle_filled(c, 18.0, hex(h));
                if i == f.ink {
                    p.circle_stroke(c, 16.5, Stroke::new(3.0_f32, Color32::WHITE));
                }
                if ui.interact(Rect::from_center_size(c, Vec2::splat(36.0)), ui.id().with(("fl-ink", i)), Sense::click()).on_hover_text(INK_NAMES[i]).clicked() {
                    f.set_ink(i as i64);
                    play(Sfx::Select);
                }
            }
        }

        // ---------- the notebook ----------
        let area = Rect::from_min_max(Pos2::new(cols[1] + 10.0, rows[1] + 26.0), Pos2::new(cols[2] - 10.0, rows[2] - 10.0));
        let k = (area.width() / (FW as f32 * 3.0)).min(area.height() / (FH as f32 * 3.0)).min(1.0) * 3.0;
        let mut book = Rect::from_center_size(area.center(), Vec2::new(FW as f32 * k, FH as f32 * k));
        let mut fade = 1.0;
        if let Some((t, d)) = f.turned {
            let s = t.elapsed().as_secs_f32() / 0.22;
            if s < 1.0 {
                let e = 1.0 - (1.0 - s).powi(3);
                book = book.translate(Vec2::new(d * 36.0 * (1.0 - e), 0.0));
                fade = 0.55 + 0.45 * e;
            } else {
                f.turned = None;
            }
        }
        // pages stacked behind: the book's thickness
        for i in (1..=3).rev() {
            let c = if pal.light { hex("#e4e4e8") } else { hex("#c9ccc8") };
            p.rect_filled(book.translate(Vec2::new(i as f32 * 4.0, i as f32 * 5.0)), CornerRadius::same(10), alpha(c, ((0.35 + 0.15 * (3 - i) as f32) * 255.0) as u8));
        }
        p.rect_filled(book.translate(Vec2::new(0.0, 8.0)).expand(6.0), CornerRadius::same(14), Color32::from_black_alpha(70));
        let paper = hex(PAPERS[f.paper]);
        p.rect_filled(book, CornerRadius::same(10), mix(paper, hex("#090C0F"), 1.0 - fade));
        // faint lines, as in a notebook
        let line = if f.paper == 2 { Color32::from_white_alpha(0x26) } else { Color32::from_rgba_unmultiplied(0x5a, 0x8f, 0xd6, 0x30) };
        let mut ly = book.min.y + 35.0 * k / 3.0;
        while ly < book.max.y {
            p.line_segment([Pos2::new(book.min.x, ly), Pos2::new(book.max.x, ly)], Stroke::new(1.0_f32, line));
            ly += 36.0 * k / 3.0;
        }
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        let show = if f.playing { f.play_at } else { f.idx };
        if f.onion && !f.playing && f.idx > 0 {
            if let Some(t) = page_texture(ctx, f, f.idx - 1) {
                p.image(t, book, uv, Color32::from_white_alpha(56));
            }
        }
        if let Some(t) = page_texture(ctx, f, show) {
            p.image(t, book, uv, Color32::WHITE);
        }
        // the rings of the binding along the top edge
        for i in 0..14 {
            let x = book.center().x + (i as f32 - 6.5) * 54.0 * k / 3.0;
            if x < book.min.x + 10.0 || x > book.max.x - 10.0 {
                continue;
            }
            p.circle_filled(Pos2::new(x, book.min.y + 10.0), 5.0, hex("#0A0E11"));
            p.rect_filled(Rect::from_min_size(Pos2::new(x - 4.0, book.min.y - 14.0), Vec2::new(8.0, 22.0)), CornerRadius::same(4), hex("#c4c8ce"));
        }
        // the mouse: left draws, right rubs out, the wheel turns the pages
        let rs = ui.interact(book, ui.id().with("fl-page"), Sense::click_and_drag());
        if rs.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                f.step(if wheel < 0.0 { 1 } else { -1 });
            }
        }
        let (l, r) = ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            let (px, py) = (((pos.x - book.min.x) / k) as f64, ((pos.y - book.min.y) / k) as f64);
            let inside = book.contains(pos);
            if (l || r) && (f.mouse || (inside && rs.is_pointer_button_down_on())) {
                if !f.mouse {
                    f.mouse = true;
                    f.start_stroke();
                    f.zone = "draw";
                }
                f.x = px.clamp(0.0, FW as f64 - 1.0);
                f.y = py.clamp(0.0, FH as f64 - 1.0);
                let (x, y, e) = (f.x, f.y, f.eraser || r);
                f.draw_at(x, y, e);
            } else if inside && !l && !r {
                f.x = px.clamp(0.0, FW as f64 - 1.0);
                f.y = py.clamp(0.0, FH as f64 - 1.0);
            }
        }
        if !l && !r && f.mouse {
            f.mouse = false;
            f.last = None;
        }
        // the pen
        let rad = ((SIZES[f.size] as f32 * 3.0 / 2.0 + 1.0).max(2.0) * if f.eraser { 1.6 } else { 1.0 }) * k / 3.0;
        let cp = Pos2::new(book.min.x + f.x as f32 * k, book.min.y + f.y as f32 * k);
        let pen_fill = if f.eraser { Color32::from_white_alpha(0x50) } else { alpha(hex(INKS[f.ink]), 128) };
        p.circle_filled(cp, rad, pen_fill);
        p.circle_stroke(cp, rad, Stroke::new(1.5_f32, if f.paper == 2 { Color32::WHITE } else { Color32::BLACK }));

        // ---------- the pages along the bottom ----------
        let strip = Rect::from_min_max(Pos2::new(full.min.x + 40.0, rows[2] + 6.0), Pos2::new(full.max.x - 40.0, rows[3] - 6.0));
        glass(&p, strip, 26, 0x14);
        let n = f.frames.len();
        let cell = 106.0;
        let focus_at = if f.zone == "pages" { f.pick } else { f.idx };
        let visible = ((strip.width() - 24.0) / cell).floor().max(1.0) as usize;
        let first = focus_at.saturating_sub(visible / 2).min((n + 1).saturating_sub(visible));
        let mut clicked_page: Option<usize> = None;
        for i in first..(n + 1).min(first + visible) {
            let plus = i == n;
            let on = !plus && i == f.idx;
            let picked = f.zone == "pages" && i == f.pick;
            let r = Rect::from_min_size(Pos2::new(strip.min.x + 12.0 + (i - first) as f32 * cell, strip.min.y + if on { 12.0 } else { 20.0 }), Vec2::new(96.0, 72.0));
            if plus {
                glass(&p, r, 6, 0x10);
                p.text(r.center(), Align2::CENTER_CENTER, "\u{E710}", icon(20.0), pal.text());
            } else {
                p.rect_filled(r, CornerRadius::same(6), paper);
                if let Some(t) = page_texture(ctx, f, i) {
                    p.image(t, r, uv, Color32::WHITE);
                }
                let nr = Rect::from_min_size(r.min + Vec2::new(4.0, 4.0), Vec2::new(10.0 + 7.0 * (i + 1).to_string().len() as f32, 16.0));
                p.rect_filled(nr, CornerRadius::same(8), Color32::from_black_alpha(0xB0));
                p.text(nr.center(), Align2::CENTER_CENTER, (i + 1).to_string(), semi(10.5), Color32::WHITE);
            }
            if picked || on {
                p.rect_stroke(r.expand(3.0), CornerRadius::same(9), Stroke::new(3.0_f32, if picked { pal.text() } else { pal.teal() }), StrokeKind::Inside);
            }
            if ui.interact(r, ui.id().with(("fl-strip", i)), Sense::click()).clicked() {
                clicked_page = Some(i);
            }
        }
        if let Some(i) = clicked_page {
            f.stop();
            if i == n {
                f.new_page(true);
            } else {
                f.turn_to(i as i64);
                f.zone = "draw";
            }
        }

        // ---------- the bottom line: what was done, and the buttons that work now ----------
        p.text(Pos2::new(full.min.x + 44.0, rows[3] + 28.0), Align2::LEFT_CENTER, elide(&f.msg, 70), semi(13.0), pal.gold());
        let tool_lr = match TOOLS[f.tool].0 {
            "ink" => Some("Colour"),
            "size" => Some("Size"),
            "paper" => Some("Paper"),
            "speed" => Some("Speed"),
            _ => None,
        };
        let tool_a = match TOOLS[f.tool].0 {
            "pen" => "Draw with it".to_string(),
            "eraser" => "Rub out with it".into(),
            "ink" => "Draw in it".into(),
            "size" => "Draw with it".into(),
            "onion" => if f.onion { "Turn off" } else { "Turn on" }.into(),
            "paper" => "Next paper".into(),
            "speed" => if f.playing { "Stop" } else { "Play" }.into(),
            "undo" => "Undo".into(),
            _ => if f.clear_asked { "Again: clear" } else { "Clear" }.into(),
        };
        let hints: Vec<(&str, String)> = match f.zone {
            "tools" => {
                let mut v = vec![("\u{271B}", "Tool".to_string()), ("A", tool_a)];
                if let Some(t) = tool_lr {
                    v.push(("\u{25C0}\u{25B6}", t.to_string()));
                }
                v.push(("B", "Back to drawing".into()));
                v
            }
            "pages" => vec![
                ("\u{271B}", "Page".into()),
                ("A", if f.pick >= n { "New page".into() } else { "Draw on it".into() }),
                ("X", "Copy page".into()),
                ("Y", if f.delete_asked { "Again: take out".into() } else { "Take out".into() }),
                ("B", "Back to drawing".into()),
            ],
            _ => vec![
                ("A", if f.eraser { "Rub out".into() } else { "Draw".into() }),
                ("LB", "Page".into()),
                ("RB", "Page".into()),
                ("RT", if f.playing { "Stop".into() } else { "Play".into() }),
                ("LT", "Undo".into()),
                ("Y", "Tools".into()),
                ("\u{25BC}", "Pages".into()),
                ("\u{2261}", "Save".into()),
                ("B", "Leave".into()),
            ],
        };
        let mut x = full.max.x - 36.0;
        for (key, label) in hints.iter().rev() {
            let w = p.layout_no_wrap(label.clone(), text(12.5), pal.muted()).size().x;
            p.text(Pos2::new(x - w, rows[3] + 28.0), Align2::LEFT_CENTER, label, text(12.5), pal.muted());
            let kc = Pos2::new(x - w - 16.0, rows[3] + 28.0);
            p.circle_filled(kc, 11.0, Color32::from_white_alpha(0x22));
            p.text(kc, Align2::CENTER_CENTER, *key, semi(if key.chars().count() > 1 { 9.5 } else { 11.5 }), pal.text());
            x = x - w - 44.0;
        }
        ctx.request_repaint_after(Duration::from_millis(33));
    });
    match act {
        Some("save") => app.flip_save(),
        Some("play") => {
            if let Some(f) = app.flip.as_mut() {
                f.toggle_play();
            }
        }
        _ => {}
    }
}

// ---------- the list of flip books, to start one or open one ----------
pub(super) fn flip_books(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    use super::online_ui::{list_page, Ev, Row};
    use crate::app::Dialog;
    let mut files: Vec<(PathBuf, std::time::SystemTime)> = std::fs::read_dir(flip_dir())
        .map(|d| d.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".flip.png")).map(|e| (e.path(), e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH))).collect())
        .unwrap_or_default();
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(40);
    let mut rows = vec![Row::new("\u{E710}", hex("#ff6ec7"), "New flip book", "An empty notebook")];
    for (f, when) in &files {
        let key = format!("flip|{}", f.display());
        let pic = match app.avatar_pics.get(&key) {
            Some(t) => t.clone(),
            None => {
                let t = image::open(f).ok().map(|i| {
                    let first = i.crop_imm(0, 0, FW as u32, FH as u32).resize(92, 69, image::imageops::FilterType::Nearest).to_rgba8();
                    ctx.load_texture("flip-thumb", egui::ColorImage::from_rgba_unmultiplied([first.width() as usize, first.height() as usize], first.as_raw()), egui::TextureOptions::LINEAR)
                });
                app.avatar_pics.insert(key, t.clone());
                t
            }
        };
        let name = f.file_name().map(|n| n.to_string_lossy().replace(".flip.png", "")).unwrap_or_default();
        let t: chrono::DateTime<chrono::Local> = (*when).into();
        let mut r = Row::new("\u{E70F}", hex("#ffb81c"), name, t.format("%-d %b %Y, %H:%M").to_string());
        r.pic = pic.map(|t| t.id());
        rows.push(r);
    }
    match list_page(app, ctx, "FLIP BOOK", "Flip book", "Draw a little animation, page by page. Saved in Pictures\\Cove\\Flip book.", &rows, "", None, 560.0) {
        Some(Ev::Do(0)) => app.open_flip(None),
        Some(Ev::Do(i)) if i <= files.len() => {
            let f = files[i - 1].0.clone();
            app.open_flip(Some(f));
        }
        Some(Ev::Close) => {}
        _ => *keep = Some(Dialog::FlipBooks),
    }
}
