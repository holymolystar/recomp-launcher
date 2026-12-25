// The character maker (Creator.cs): full screen, the parts of a character down the left, the character on its stage (in
// 3D: it follows the pointer with its head, blinks, breathes, hops when something changes, and turns when you drag it),
// the choices on the right as pictures of each part on your own character, with colours and sliders. Save keeps it for
// the current profile; Undo goes back a step at a time; Random makes a new character.
// Controller: LB / RB change what you're changing, the stick and d-pad move (left from the first column goes to the
// list), A picks, left / right move a slider, LT / RT or the right stick turn the character (press it: to the front),
// X random, Y undo, Menu saves, B leaves (twice when there are changes), View the name.
// The stage and the small pictures are each drawn on a thread of their own, so the maker never waits for them: the
// stage always draws the newest wish, pictures of a character that has changed since are dropped.
use crate::app::App;
use crate::avatar::{self, Def, Item, Kind};
use crate::avatar_art::{self, Crop, State};
use crate::sound::{play, Sfx};
use eframe::egui::{self, ColorImage, Rect, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub enum Job {
    Thumb { gen: u64, def: Def, key: &'static str, i: usize, px: u32 },
    Picture { gen: u64, def: Def },
}
pub enum Done {
    Thumb { gen: u64, key: &'static str, i: usize, img: ColorImage },
    Picture { img: ColorImage },
}

// ---------- the stage ----------
/// what the stage should show: the part of the canvas (its middle and height), how it stands
#[derive(Clone)]
struct Wish {
    def: Def,
    text: String,
    st: State,
    view: (f64, f64, f64, f64),
    px: (u32, u32),
    /// it's moving: the light is worked out a little less finely
    quick: bool,
}
impl Wish {
    fn close(&self, o: &Wish) -> bool {
        let near = |a: f32, b: f32| (a - b).abs() < 0.0015;
        let (a, b) = (&self.st, &o.st);
        self.text == o.text
            && self.px == o.px
            && a.mood == b.mood
            && a.blink == b.blink
            && near(a.yaw, b.yaw)
            && near(a.head.0, b.head.0)
            && near(a.head.1, b.head.1)
            && near(a.head.2, b.head.2)
            && (self.view.0 - o.view.0).abs() + (self.view.1 - o.view.1).abs() + (self.view.3 - o.view.3).abs() < 0.3
    }
}
#[derive(Default)]
struct Stage {
    wish: Mutex<(Option<Wish>, bool)>,
    wake: Condvar,
    shot: Mutex<Option<(ColorImage, (f64, f64, f64, f64))>>,
}
fn stage(s: Arc<Stage>, ctx: egui::Context) {
    std::thread::Builder::new()
        .name("Character stage".into())
        .spawn(move || {
            // the last models: open and shut eyes alternate
            let mut kept: Vec<(String, crate::figure::Figure)> = vec![];
            loop {
                let w = {
                    let mut g = s.wish.lock().unwrap_or_else(|e| e.into_inner());
                    loop {
                        if g.1 {
                            return;
                        }
                        if let Some(w) = g.0.take() {
                            break w;
                        }
                        g = s.wake.wait(g).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let key = format!("{}|{}|{}", w.text, w.st.mood, w.st.blink);
                let at = match kept.iter().position(|k| k.0 == key) {
                    Some(i) => i,
                    None => {
                        if kept.len() > 3 {
                            kept.remove(0);
                        }
                        kept.push((key, avatar_art::build(&w.def, &w.st, true, false)));
                        kept.len() - 1
                    }
                };
                let px = avatar_art::shoot(&kept[at].1, &w.st, w.view, w.px.0, w.px.1, 2, w.quick);
                *s.shot.lock().unwrap_or_else(|e| e.into_inner()) = Some((img(px, w.px.0, w.px.1), w.view));
                ctx.request_repaint();
            }
        })
        .ok();
}

/// what a choice on the right is
#[derive(Clone)]
pub enum Stop {
    Part(&'static Item, usize),
    Colour(&'static Item, &'static str),
    Slider(&'static Item),
}

impl PartialEq for Stop {
    fn eq(&self, o: &Stop) -> bool {
        match (self, o) {
            (Stop::Part(a, i), Stop::Part(b, j)) => a.key == b.key && i == j,
            (Stop::Colour(a, x), Stop::Colour(b, y)) => a.key == b.key && x == y,
            (Stop::Slider(a), Stop::Slider(b)) => a.key == b.key,
            _ => false,
        }
    }
}

pub struct Creator {
    pub def: Def,
    start: Option<String>,
    undo: Vec<String>,
    last_key: Option<String>,
    last_push: Instant,
    pub tab: usize,
    pub in_tabs: bool,
    pub idx: usize,
    pub confirm: bool,
    pub msg: String,
    pub name_edit: Option<String>,
    pub was_full: bool,
    pub opened: Instant,
    pub hop: Option<Instant>,
    /// blinking: shut until, or open until the next blink
    pub blink_shut: bool,
    blink_next: Instant,
    // pictures
    gen: Arc<AtomicU64>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    stage: Arc<Stage>,
    asked: Option<(Wish, Instant)>,
    /// the stage's picture and the part of the canvas it shows
    pub view: Option<(TextureHandle, (f64, f64, f64, f64))>,
    /// where the stage is on the screen (the screen says), and pixels per point
    pub area: Rect,
    pub dots: f32,
    /// turned (radians), where it's turning to, and how fast it still spins after a drag
    pub yaw: f32,
    pub yaw_to: Option<f32>,
    pub spin: f32,
    pub dragging: bool,
    show_back: Option<Instant>,
    /// where the head looks: now, and where the pointer is (none: a look around now and then)
    look: (f32, f32),
    pub look_at: Option<(f32, f32)>,
    glance: (f32, f32),
    glance_next: Instant,
    last: Instant,
    picture_for: String,
    pub picture: Option<TextureHandle>,
    pub thumbs: HashMap<(&'static str, usize), TextureHandle>,
    thumbs_for: Option<(usize, String)>,
    thumbs_due: Option<Instant>,
    /// the camera: the middle and height of the canvas part shown now
    pub cam: (f64, f64, f64),
    /// the choices on the right this frame, where they are (for the controller)
    pub stops: Vec<(Stop, Rect)>,
    pub scroll_to: bool,
    pub top: bool,
}

impl Drop for Creator {
    fn drop(&mut self) {
        self.stage.wish.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        self.stage.wake.notify_all();
        // the pictures still waiting are for nobody now
        self.gen.fetch_add(1, Ordering::Relaxed);
    }
}
fn img(px: Vec<u8>, w: u32, h: u32) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px)
}
fn worker(gen: Arc<AtomicU64>, jobs: Receiver<Job>, done: Sender<Done>, ctx: egui::Context) {
    std::thread::Builder::new()
        .name("Character pictures".into())
        .spawn(move || {
            while let Ok(j) = jobs.recv() {
                let out = match j {
                    Job::Thumb { gen: g, def, key, i, px } => {
                        if g != gen.load(Ordering::Relaxed) {
                            continue;
                        }
                        match avatar_art::part_picture(&def, key, i, px) {
                            Some(p) => Done::Thumb { gen: g, key, i, img: img(p, px, px) },
                            None => continue,
                        }
                    }
                    Job::Picture { gen: g, def } => {
                        if g != gen.load(Ordering::Relaxed) {
                            continue;
                        }
                        match avatar_art::portrait(&def, 240) {
                            Some(p) => Done::Picture { img: img(p, 240, 240) },
                            None => continue,
                        }
                    }
                };
                if done.send(out).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        })
        .ok();
}

/// where the camera goes for a tab: the middle and height of the canvas part
pub fn tab_cam(def: &Def, tab: usize) -> (f64, f64, f64) {
    let t = &avatar::tabs()[tab];
    let (_, y, w, h) = avatar_art::crop_rect(def, Crop::Head);
    match t.name {
        "Hat" => (200.0, y + h * 0.38, w * 1.95),
        "Bottoms" | "Shoes" => (200.0, 455.0, 330.0),
        "Top" => (200.0, y + h * 0.95, 480.0),
        _ if t.zoom => (200.0, y + h * 0.52, w * 1.78),
        _ => (200.0, 312.0, 610.0),
    }
}
/// tabs left out of the maker: what only Cove.exe's flat characters have
fn hidden(key: &str) -> bool {
    key == "style"
}
pub fn tab_items(tab: usize) -> impl Iterator<Item = &'static Item> {
    avatar::tabs()[tab].items.iter().filter(|i| !hidden(i.key))
}

impl Creator {
    pub fn open(app: &App, ctx: &egui::Context) -> Creator {
        let saved = app.profiles.cur().character.clone();
        let seed = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) & 0x7fff_ffff) as i32;
        let def = if saved.is_empty() { Def::random(seed) } else { Def::parse(&saved) };
        let (jtx, jrx) = channel();
        let (dtx, drx) = channel();
        let gen = Arc::new(AtomicU64::new(1));
        worker(gen.clone(), jrx, dtx, ctx.clone());
        let show = Arc::new(Stage::default());
        stage(show.clone(), ctx.clone());
        let cam = tab_cam(&def, 0);
        Creator {
            start: if saved.is_empty() { None } else { Some(def.to_text()) },
            def,
            undo: vec![],
            last_key: None,
            last_push: Instant::now(),
            tab: 0,
            in_tabs: true,
            idx: 0,
            confirm: false,
            msg: String::new(),
            name_edit: None,
            was_full: app.fullscreen,
            opened: Instant::now(),
            hop: None,
            blink_shut: false,
            blink_next: Instant::now() + Duration::from_secs(3),
            gen,
            jobs: jtx,
            done: drx,
            stage: show,
            asked: None,
            view: None,
            area: Rect::NOTHING,
            dots: 1.0,
            yaw: -0.9,
            yaw_to: Some(0.0),
            spin: 0.0,
            dragging: false,
            show_back: None,
            look: (0.0, 0.0),
            look_at: None,
            glance: (0.12, 0.0),
            glance_next: Instant::now() + Duration::from_secs(2),
            last: Instant::now(),
            picture_for: String::new(),
            picture: None,
            thumbs: HashMap::new(),
            thumbs_for: None,
            thumbs_due: None,
            cam,
            stops: vec![],
            scroll_to: true,
            top: true,
        }
    }
    pub fn tab_name(&self) -> &'static str {
        avatar::tabs()[self.tab].name
    }
    pub fn shows_picture(&self) -> bool {
        matches!(self.tab_name(), "Pose" | "Backdrop")
    }
    fn mood(&self) -> i32 {
        if self.tab_name() == "Pose" {
            -1
        } else {
            0
        }
    }
    /// each frame: turning, looking, blinking, the camera; pictures asked for and taken in
    pub fn tick(&mut self, ctx: &egui::Context, turn: f32) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.05);
        self.last = now;
        let still = crate::data::settings::get("Motion") == "reduced";
        // turned with the controller, spinning on after a drag, or turning to where it should
        if turn.abs() > 0.12 {
            self.yaw += turn * dt * 3.4;
            self.yaw_to = None;
            self.spin = 0.0;
            self.show_back = None;
        } else if !self.dragging {
            if self.spin.abs() > 0.02 {
                self.yaw += self.spin * dt;
                self.spin *= (-dt * 3.2).exp();
            }
            if let Some(to) = self.yaw_to {
                // the short way round
                let tau = std::f32::consts::TAU;
                let d = (to - self.yaw + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
                self.yaw += d * (1.0 - (-dt * 7.0).exp());
                if d.abs() < 0.003 {
                    self.yaw = to;
                    self.yaw_to = None;
                }
            }
        }
        if self.show_back.map(|t| t.elapsed() > Duration::from_millis(1900)).unwrap_or(false) {
            self.show_back = None;
            self.yaw_to = Some(0.0);
        }
        // the head follows the pointer; with a controller it looks around now and then
        if now >= self.glance_next {
            let h = (self.opened.elapsed().as_millis() % 97) as f32 / 97.0;
            self.glance = if h < 0.35 { (0.0, 0.0) } else { ((h - 0.62) * 0.9, (h * 7.0).sin() * 0.05) };
            self.glance_next = now + Duration::from_millis(2600 + (h * 2600.0) as u64);
        }
        let to = if still { (0.0, 0.0) } else { self.look_at.unwrap_or(self.glance) };
        let k = 1.0 - (-dt * 6.0).exp();
        self.look = (self.look.0 + (to.0 - self.look.0) * k, self.look.1 + (to.1 - self.look.1) * k);
        if now >= self.blink_next {
            self.blink_shut = !self.blink_shut;
            let wait = if self.blink_shut { 120 } else { 1800 + (self.opened.elapsed().as_micros() as u64 % 3200) };
            self.blink_next = now + Duration::from_millis(wait);
        }
        ctx.request_repaint_after(self.blink_next.saturating_duration_since(now).min(Duration::from_millis(33)));
        let want = tab_cam(&self.def, self.tab);
        let k = 1.0 - (-dt as f64 * 7.5).exp();
        self.cam = (self.cam.0 + (want.0 - self.cam.0) * k, self.cam.1 + (want.1 - self.cam.1) * k, self.cam.2 + (want.2 - self.cam.2) * k);
        let text = self.def.to_text();
        // the stage: a new wish when something moved, and one last fine picture when it stands still
        if self.area.width() > 40.0 {
            let (aw, ah) = (self.area.width() as f64, self.area.height() as f64);
            let k = (self.dots as f64).min(1080.0 / ah.max(aw));
            let px = ((aw * k) as u32, (ah * k) as u32);
            let (h, w) = (self.cam.2, self.cam.2 * aw / ah);
            let st = State { mood: self.mood(), blink: self.blink_shut, yaw: self.yaw, head: (self.look.0, self.look.1, self.look.0 * 0.18), ..State::new() };
            let mut wish = Wish { def: self.def.clone(), text: text.clone(), st, view: (self.cam.0 - w / 2.0, self.cam.1 - h / 2.0, w, h), px, quick: true };
            let send = match &self.asked {
                Some((a, at)) if a.close(&wish) => {
                    if a.quick && at.elapsed() > Duration::from_millis(140) {
                        wish.quick = false;
                        true
                    } else {
                        false
                    }
                }
                _ => true,
            };
            if send {
                self.asked = Some((wish.clone(), now));
                self.stage.wish.lock().unwrap_or_else(|e| e.into_inner()).0 = Some(wish);
                self.stage.wake.notify_one();
            }
        }
        if let Some((pic, view)) = self.stage.shot.lock().unwrap_or_else(|e| e.into_inner()).take() {
            match &mut self.view {
                Some((t, v)) => {
                    t.set(pic, TextureOptions::LINEAR);
                    *v = view;
                }
                None => self.view = Some((ctx.load_texture("creator-stage", pic, TextureOptions::LINEAR), view)),
            }
        }
        // the part pictures, a moment after the last change
        let tkey = (self.tab, text.clone());
        if self.thumbs_for.as_ref() != Some(&tkey) {
            if self.thumbs_due.is_none() {
                self.thumbs_due = Some(now + Duration::from_millis(if self.thumbs_for.as_ref().map(|t| t.0) == Some(self.tab) { 160 } else { 0 }));
            }
            if self.thumbs_due.map(|d| now >= d).unwrap_or(false) {
                self.thumbs_due = None;
                if self.thumbs_for.as_ref().map(|t| t.0) != Some(self.tab) {
                    self.thumbs.clear();
                }
                self.thumbs_for = Some(tkey);
                let g = self.gen.fetch_add(1, Ordering::Relaxed) + 1;
                if self.shows_picture() && self.picture_for != text {
                    self.picture_for = text;
                    let _ = self.jobs.send(Job::Picture { gen: g, def: self.def.clone() });
                }
                let px = ((126.0 * self.dots) as u32).clamp(120, 252);
                for it in tab_items(self.tab).filter(|i| i.kind == Kind::Part) {
                    for i in 0..it.names.len() {
                        let _ = self.jobs.send(Job::Thumb { gen: g, def: self.def.clone(), key: it.key, i, px });
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(40));
            }
        }
        while let Ok(d) = self.done.try_recv() {
            match d {
                Done::Picture { img, .. } => self.picture = Some(ctx.load_texture("creator-picture", img, TextureOptions::LINEAR)),
                Done::Thumb { gen, key, i, img } => {
                    if gen == self.gen.load(Ordering::Relaxed) {
                        match self.thumbs.get_mut(&(key, i)) {
                            Some(t) => t.set(img, TextureOptions::LINEAR),
                            None => {
                                self.thumbs.insert((key, i), ctx.load_texture(format!("cr-{}-{}", key, i), img, TextureOptions::LINEAR));
                            }
                        }
                    }
                }
            }
        }
    }

    // ---------- changes ----------
    fn push_undo(&mut self, key: &str) {
        if self.last_key.as_deref() == Some(key) && self.last_push.elapsed() < Duration::from_millis(700) {
            self.last_push = Instant::now();
            return;
        }
        self.undo.push(self.def.to_text());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.last_key = Some(key.into());
        self.last_push = Instant::now();
    }
    fn changed(&mut self, pop: bool) {
        self.confirm = false;
        self.msg.clear();
        if pop {
            self.hop = Some(Instant::now());
        }
    }
    pub fn is_picked(&self, s: &Stop) -> bool {
        match s {
            Stop::Part(it, i) => self.def.i(it.key) == *i,
            Stop::Colour(it, hex) => self.def.c(it.key).eq_ignore_ascii_case(hex),
            Stop::Slider(_) => false,
        }
    }
    pub fn pick(&mut self, s: &Stop) {
        if let Stop::Slider(_) = s {
            return;
        }
        if self.is_picked(s) {
            play(Sfx::Bump);
            return;
        }
        match s {
            Stop::Part(it, i) => {
                self.push_undo(&format!("{}{}", it.key, i));
                self.def.set(it.key, *i as f64);
                // something for the back: a turn to show it
                if it.key == "back" && *i > 0 {
                    self.yaw_to = Some(2.6);
                    self.show_back = Some(Instant::now());
                }
            }
            Stop::Colour(it, hex) => {
                self.push_undo(&format!("{}{}", it.key, hex));
                // hair colour carries to the eyebrows and beard when they matched it
                if it.key == "hairCol" {
                    let was = self.def.c("hairCol").to_string();
                    for k in ["browCol", "beardCol"] {
                        if self.def.c(k) == was {
                            self.def.set_colour(k, hex);
                        }
                    }
                }
                self.def.set_colour(it.key, hex);
            }
            Stop::Slider(_) => {}
        }
        play(Sfx::Select);
        self.changed(true);
    }
    pub fn set(&mut self, it: &Item, v: f64, pop: bool) {
        self.push_undo(it.key);
        let before = self.def.d(it.key);
        self.def.set(it.key, v);
        if (before - self.def.d(it.key)).abs() < 1e-9 {
            return;
        }
        if pop {
            play(Sfx::Move);
        }
        self.changed(false);
    }
    pub fn undo(&mut self) {
        let Some(s) = self.undo.pop() else {
            play(Sfx::Bump);
            return;
        };
        self.def = Def::parse(&s);
        self.last_key = None;
        play(Sfx::Back);
        self.changed(true);
    }
    pub fn random(&mut self) {
        self.undo.push(self.def.to_text());
        self.last_key = None;
        let seed = (Instant::now().duration_since(self.opened).as_nanos() as i64 ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as i64).unwrap_or(7)) as i32 & 0x7fff_ffff;
        self.def = Def::random(seed);
        play(Sfx::Select);
        self.changed(true);
    }
    pub fn select_tab(&mut self, i: i64) {
        let n = avatar::tabs().len() as i64;
        self.tab = (((i % n) + n) % n) as usize;
        self.stops.clear();
        self.idx = 0;
        self.top = true;
        self.scroll_to = true;
        self.picture = None;
        self.picture_for.clear();
        self.yaw_to = Some(0.0);
        self.spin = 0.0;
    }
    /// leaving without saving asks first when something changed
    pub fn wants_leave(&mut self) -> bool {
        let changed = self.start.as_deref() != Some(self.def.to_text().as_str());
        if changed && !self.confirm {
            self.confirm = true;
            self.msg = "Your changes aren't saved. Press B (or Cancel) again to leave anyway.".into();
            play(Sfx::Bump);
            return false;
        }
        true
    }
    pub fn first_picked(&self) -> usize {
        self.stops.iter().position(|(s, _)| self.is_picked(s)).unwrap_or(0)
    }
}

// ---------- open, close and the controller ----------
impl App {
    pub fn open_creator(&mut self, ctx: &egui::Context) {
        if self.creator.is_some() {
            return;
        }
        let c = Creator::open(self, ctx);
        if !self.fullscreen && self.args.snapshot.is_none() {
            self.fullscreen = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        self.creator = Some(c);
        play(Sfx::Open);
        crate::music::jingle(true);
    }
    pub fn close_creator(&mut self, save: bool, ctx: &egui::Context) {
        let Some(c) = self.creator.take() else { return };
        if save {
            let text = c.def.to_text();
            let p = self.profiles.cur_mut();
            p.character = text;
            p.avatar = "char".into();
            self.profiles.save();
            self.avatar_pics.clear();
            play(Sfx::Select);
        } else {
            play(Sfx::Back);
        }
        crate::music::jingle(false);
        if !c.was_full && self.fullscreen {
            self.fullscreen = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        if self.plaza_return {
            self.plaza_return = false;
            self.open_plaza(ctx);
        }
    }
    /// a move or a press while the creator is open; true when it took it
    pub fn creator_input(&mut self, mv: Option<crate::app::Dir>, act: Option<&str>, ctx: &egui::Context) {
        use crate::app::Dir;
        let Some(c) = self.creator.as_mut() else { return };
        if c.name_edit.is_some() {
            return;
        }
        if let Some(a) = act {
            match a {
                "lb" | "rb" => {
                    play(Sfx::Move);
                    let t = c.tab as i64 + if a == "lb" { -1 } else { 1 };
                    c.select_tab(t);
                }
                "x" => c.random(),
                "y" => c.undo(),
                "view" => c.name_edit = Some(self.profiles.cur().name.clone()),
                "menu" => self.close_creator(true, ctx),
                "full" => self.toggle_fullscreen(ctx),
                "rs" => {
                    c.yaw_to = Some(0.0);
                    c.spin = 0.0;
                }
                "b" => {
                    if !c.in_tabs {
                        c.in_tabs = true;
                        play(Sfx::Back);
                    } else if c.wants_leave() {
                        self.close_creator(false, ctx);
                    }
                }
                "a" => {
                    if c.in_tabs {
                        if !c.stops.is_empty() {
                            c.in_tabs = false;
                            c.idx = c.first_picked();
                            c.scroll_to = true;
                            play(Sfx::Move);
                        }
                    } else if let Some((s, _)) = c.stops.get(c.idx).cloned() {
                        c.pick(&s);
                    }
                }
                _ => {}
            }
            return;
        }
        let Some(d) = mv else { return };
        if c.in_tabs {
            match d {
                Dir::Up | Dir::Down => {
                    play(Sfx::Move);
                    let t = c.tab as i64 + if matches!(d, Dir::Up) { -1 } else { 1 };
                    c.select_tab(t);
                }
                Dir::Right => {
                    if !c.stops.is_empty() {
                        c.in_tabs = false;
                        c.idx = c.first_picked();
                        c.scroll_to = true;
                        play(Sfx::Move);
                    }
                }
                Dir::Left => {}
            }
            return;
        }
        if c.idx >= c.stops.len() {
            c.idx = 0;
        }
        let Some((cur, r0)) = c.stops.get(c.idx).cloned() else { return };
        if let Stop::Slider(it) = cur {
            if matches!(d, Dir::Left | Dir::Right) {
                let v = c.def.d(it.key) + if matches!(d, Dir::Left) { -1.0 } else { 1.0 } * (it.max - it.min) / 24.0;
                c.set(it, v, true);
                return;
            }
        }
        let (dx, dy) = match d {
            Dir::Left => (-1.0, 0.0),
            Dir::Right => (1.0, 0.0),
            Dir::Up => (0.0, -1.0),
            Dir::Down => (0.0, 1.0),
        };
        let c0 = r0.center();
        let mut best = None;
        let mut best_score = f32::MAX;
        for (i, (_, r)) in c.stops.iter().enumerate() {
            if i == c.idx {
                continue;
            }
            let cc = r.center();
            let along = (cc.x - c0.x) * dx + (cc.y - c0.y) * dy;
            let across = ((cc.x - c0.x) * dy).abs() + ((cc.y - c0.y) * dx).abs();
            if along < 8.0 {
                continue;
            }
            let score = along + across * if dy != 0.0 { 0.5 } else { 3.0 };
            if score < best_score {
                best_score = score;
                best = Some(i);
            }
        }
        match best {
            Some(i) => {
                play(Sfx::Move);
                c.idx = i;
                c.scroll_to = true;
            }
            None if dx < 0.0 => {
                c.in_tabs = true;
                play(Sfx::Move);
            }
            None => play(Sfx::Bump),
        }
    }
    /// a profile's picture: its character, a game's artwork, a picture from the avatars folder, or the logo
    pub fn avatar_picture(&mut self, ctx: &egui::Context, key: &str, character: &str) -> Option<TextureHandle> {
        if let Some(id) = key.strip_prefix("game:") {
            if let Some(t) = self.faces.get(id) {
                return Some(t.clone());
            }
            return self.logo.clone();
        }
        let cache = if key == "char" { format!("char|{}", character) } else { key.to_string() };
        if let Some(t) = self.avatar_pics.get(&cache) {
            return t.clone().or_else(|| self.logo.clone());
        }
        let made = if key == "char" {
            let look = character.to_string();
            let Some(m) = kept_picture(ctx, &format!("face|{}", character), 192, 192, move || avatar_art::portrait(&Def::parse(&look), 192)) else { return None };
            m
        } else if let Some(f) = key.strip_prefix("pic:") {
            image::open(crate::data::paths().root.join("avatars").join(f)).ok().map(|i| {
                let i = i.resize_to_fill(192, 192, image::imageops::FilterType::Triangle).to_rgba8();
                img(i.into_raw(), 192, 192)
            })
        } else {
            None
        };
        let t = made.map(|ci| ctx.load_texture(format!("avatar-{}", cache.len()), ci, TextureOptions::LINEAR));
        self.avatar_pics.insert(cache, t.clone());
        t.or_else(|| self.logo.clone())
    }
    /// a friend's character, the head on its backdrop (FriendList.cs)
    pub fn look_picture(&mut self, ctx: &egui::Context, look: &str) -> Option<TextureHandle> {
        if look.is_empty() {
            return None;
        }
        let cache = format!("head|{}", look);
        if let Some(t) = self.avatar_pics.get(&cache) {
            return t.clone();
        }
        let own = look.to_string();
        let made = kept_picture(ctx, &cache, 128, 128, move || avatar_art::render(&Def::parse(&own), &State::with_backdrop(), Crop::Head, 128, 128))?;
        let t = made.map(|ci| ctx.load_texture("friend-look", ci, TextureOptions::LINEAR));
        self.avatar_pics.insert(cache, t.clone());
        t
    }
}

// ---------- pictures that are kept ----------
/// A character's picture takes a moment to make, so it's made on a thread and kept as a file (cache\\characters, named by
/// what it shows). None: it's being made, ask again next frame. Some(None): it can't be made.
#[allow(clippy::option_option)]
pub fn kept_picture(ctx: &egui::Context, what: &str, w: u32, h: u32, make: impl FnOnce() -> Option<Vec<u8>> + Send + 'static) -> Option<Option<ColorImage>> {
    type Made = HashMap<u64, Option<Option<ColorImage>>>;
    static MADE: Mutex<Option<Made>> = Mutex::new(None);
    // the number goes up when the characters are drawn differently
    let mut id = 0xcbf2_9ce4_8422_2325u64;
    for b in format!("3d-1|{}|{}|{}", w, h, what).bytes() {
        id = (id ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let mut g = MADE.lock().unwrap_or_else(|e| e.into_inner());
    let all = g.get_or_insert_with(HashMap::new);
    match all.get(&id) {
        Some(None) => return None,
        Some(Some(_)) => return all.remove(&id).flatten(),
        None => {}
    }
    let dir = crate::data::paths().root.join("cache").join("characters");
    let file = dir.join(format!("{:016x}.png", id));
    if let Some(i) = std::fs::read(&file).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| i.to_rgba8()).filter(|i| i.dimensions() == (w, h)) {
        return Some(Some(img(i.into_raw(), w, h)));
    }
    all.insert(id, None);
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let px = std::panic::catch_unwind(std::panic::AssertUnwindSafe(make)).ok().flatten();
        if let Some(px) = &px {
            // written whole under another name first, so a half file is never read
            let part = file.with_extension("part");
            let _ = std::fs::create_dir_all(&dir);
            if image::save_buffer_with_format(&part, px, w, h, image::ColorType::Rgba8, image::ImageFormat::Png).is_ok() {
                let _ = std::fs::rename(&part, &file);
            }
        }
        if let Some(all) = MADE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            all.insert(id, Some(px.map(|p| img(p, w, h))));
        }
        ctx.request_repaint();
    });
    None
}
