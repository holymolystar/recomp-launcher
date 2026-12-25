// The plaza: everybody's character on a square of its own (square.rs), to walk about and to be picked up.
// - Your profiles live there, friends come by with what they're playing, and a few visitors, others every day.
// - They stroll, stop to talk, hop on the trampoline. Grab one with the mouse and it dangles from it, kicking; let go
//   to drop or throw it. Thrown ones tumble, bounce, knock others over like skittles, splash in the fountain, and one
//   that comes down on somebody's head stays there: they stack.
// - With a controller: left / right picks one, LB throws it, RB whistles for everyone, A its profile, X a new one.
// Everything here is in the square's own measures (a character is about 4.5 high); ui_plaza.rs draws it.
use crate::app::App;
use crate::avatar::Def;
use crate::avatar_art::{self, Crop, State};
use crate::mesh3::V;
use crate::season::Rng;
use crate::sound::{play, Sfx};
use crate::square::{self, Hour, EDGE, FOUNTAIN, FRONT, TRAMP, TRAMP_Y};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::f32::consts::{PI, TAU};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

/// one picture of a character, and how many of them are on its sheet
pub const PIC_W: u32 = 240;
pub const PIC_H: u32 = 336;
pub const COLS: u32 = 8;
pub const ROWS: u32 = 5;
/// how big a picture is on the square, and how far the feet are above its lower edge
pub const FRAME_W: f32 = 400.0 / 104.0;
pub const FRAME_H: f32 = 560.0 / 104.0;
pub const FEET: f32 = 20.0 / 104.0;
const STEPS: usize = 6;
// the pictures after the walking ones
pub const STAND: usize = 30;
const ASIDE: usize = 31;
const WAVE: usize = 32;
const KICK: usize = 33;
const FALL: usize = 35;
const DIZZY: usize = 36;
const CHEER: usize = 37;
const BLINK: usize = 38;
const LAUGH: usize = 39;
const GRAVITY: f32 = 30.0;

#[derive(Clone, PartialEq, Debug)]
pub enum Who {
    Profile(usize),
    Friend { id: String, playing: Option<String> },
    Visitor,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Idle,
    Walk,
    Held,
    Fly,
    Dizzy,
    /// standing on this one's head
    Ride(usize),
}
pub struct Walker {
    pub who: Who,
    pub name: String,
    pub look: String,
    pub quick: Option<TextureHandle>,
    pub sheet: Option<TextureHandle>,
    pub mode: Mode,
    pub at: V,
    pub vel: V,
    /// how high it is
    pub tall: f32,
    /// which way it looks: 0 at you, a quarter turn is to the right
    pub face: f32,
    /// turned in the air, and how fast; how far it's squashed, and how fast that springs back
    pub spin: f32,
    turn: f32,
    pub squash: f32,
    squash_v: f32,
    to: (f32, f32),
    /// what's left of what it's doing now, and how long it has been stuck on the way
    left: f32,
    phase: f32,
    pace: f32,
    run: bool,
    hops: u8,
    pub cheer: f32,
    pub wave: f32,
    pub says: Option<(String, f32)>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Bit {
    Dust,
    Drop,
    Star,
}
pub struct Speck {
    pub kind: Bit,
    pub at: V,
    pub vel: V,
    pub left: f32,
    pub all: f32,
}
enum Came {
    Rough(ColorImage),
    Square(ColorImage, [(ColorImage, [f32; 4]); 2]),
    Quick(String, ColorImage),
    Sheet(String, ColorImage),
}
pub struct Plaza {
    pub walkers: Vec<Walker>,
    pub idx: usize,
    pub hour: Hour,
    pub snow: bool,
    pub ground: Option<TextureHandle>,
    /// the fountain and the trampoline once more, to go in front of who's behind them (and where, 0..1)
    pub cuts: Vec<(TextureHandle, [f32; 4])>,
    came: Receiver<Came>,
    door: Sender<Came>,
    pub specks: Vec<Speck>,
    pub last: Instant,
    pub time: f32,
    /// the one in your hand, where it was taken, whether it has moved, and where the hand is
    pub grabbed: Option<usize>,
    pub grab_from: egui::Pos2,
    pub grab_moved: bool,
    pub hand: V,
    /// the trampoline gives a little
    pub sag: f32,
    pub card: Option<usize>,
    pub card_btn: usize,
    rnd: Rng,
    talk: f32,
    pretending: bool,
    pub pretend_ago: f32,
}

fn image(px: Vec<u8>, w: u32, h: u32) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px)
}
fn flat(a: V, b: V) -> f32 {
    (a.0 - b.0).hypot(a.2 - b.2)
}
/// the states on a character's sheet, in order
fn states() -> Vec<State> {
    let seen = State { no_shadow: true, pitch: 0.17, ..State::new() };
    let mut l = vec![];
    for d in 0..5 {
        for k in 0..STEPS {
            l.push(State { walk: (k as f64 + 0.5) * std::f64::consts::TAU / STEPS as f64, yaw: d as f32 * PI / 4.0, ..seen });
        }
    }
    let mood = |m: i32, pose: i32| State { mood: m, pose, ..seen };
    l.push(mood(-1, 0));
    l.push(State { yaw: PI / 5.0, ..mood(-1, 0) });
    l.push(mood(1, 1));
    // held: surprised, its legs going
    for (w, tilt) in [(1.2, 0.10), (4.3, -0.10)] {
        l.push(State { held: true, walk: w, mood: 3, head: (0.0, 0.0, tilt), ..seen });
    }
    l.push(State { held: true, walk: 2.0, mood: 3, ..seen });
    l.push(State { head: (0.0, 0.12, 0.16), ..mood(6, 6) });
    l.push(mood(2, 2));
    l.push(State { blink: true, ..mood(-1, 0) });
    l.push(State { head: (0.0, -0.08, 0.06), ..mood(2, 3) });
    l
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
fn one(def: &Def, st: &State) -> Option<Vec<u8>> {
    avatar_art::render(def, st, Crop::Full, PIC_W, PIC_H)
}
/// a character's whole sheet
fn sheet(def: &Def) -> Option<Vec<u8>> {
    let (w, h) = (PIC_W as usize, PIC_H as usize);
    let mut all = vec![0u8; w * h * (COLS * ROWS) as usize * 4];
    let line = w * COLS as usize * 4;
    for (k, st) in states().iter().enumerate() {
        let px = one(def, st)?;
        let (cx, cy) = (k % COLS as usize * w * 4, k / COLS as usize * h);
        for y in 0..h {
            let to = (cy + y) * line + cx;
            all[to..to + w * 4].copy_from_slice(&px[y * w * 4..(y + 1) * w * 4]);
        }
    }
    Some(all)
}
/// makes everyone's pictures, one after the other: first a quick one of each
fn draw_them(looks: Vec<String>, door: Sender<Came>, ctx: egui::Context) {
    std::thread::spawn(move || {
        for whole in [false, true] {
            for look in &looks {
                let def = Def::parse(look);
                let id = hash(look);
                let (cols, rows) = if whole { (COLS, ROWS) } else { (1, 1) };
                let (w, h) = (PIC_W * cols, PIC_H * rows);
                let px = std::panic::catch_unwind(|| {
                    square::kept(&format!("{}2-{:016x}.png", if whole { "all" } else { "one" }, id), w as usize, h as usize, image::ColorType::Rgba8, || if whole { sheet(&def) } else { one(&def, &states()[STAND]) })
                });
                let Ok(Some(px)) = px else { continue };
                let i = image(px, w, h);
                if door.send(if whole { Came::Sheet(look.clone(), i) } else { Came::Quick(look.clone(), i) }).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        }
    });
}
fn draw_square(hour: Hour, snow: bool, door: Sender<Came>, ctx: egui::Context) {
    std::thread::spawn(move || {
        if let Some((px, w, h)) = square::rough(hour, snow) {
            let _ = door.send(Came::Rough(image(px, w as u32, h as u32)));
            ctx.request_repaint();
        }
        if let Some(p) = square::picture(hour, snow) {
            let cuts = p.cuts.map(|c| {
                let (w, h) = (square::W as f32, square::H as f32);
                (image(c.px, c.w as u32, c.h as u32), [c.x as f32 / w, c.y as f32 / h, (c.x + c.w) as f32 / w, (c.y + c.h) as f32 / h])
            });
            let _ = door.send(Came::Square(image(p.px, square::W as u32, square::H as u32), cuts));
            ctx.request_repaint();
        }
    });
}

/// a place on the square itself, away from the fountain and the trampoline
fn inside(x: f32, z: f32) -> f32 {
    (x / EDGE).hypot(z / if z > 0.0 { FRONT } else { EDGE })
}
impl Walker {
    fn new(who: Who, name: String, look: String, rnd: &mut Rng) -> Walker {
        let def = Def::parse(&look);
        let b = crate::figure::Body::new(&def);
        let mut w = Walker {
            who,
            name,
            look,
            quick: None,
            sheet: None,
            mode: Mode::Idle,
            at: V::default(),
            vel: V::default(),
            tall: b.head + b.hs * 1.1,
            face: 0.0,
            spin: 0.0,
            turn: 0.0,
            squash: 0.0,
            squash_v: 0.0,
            to: (0.0, 0.0),
            left: 0.4 + rnd.f() * 3.0,
            phase: rnd.f() * TAU,
            // tall ones take long strides
            pace: 1.5 + 0.9 * def.d("height") as f32 + rnd.f() * 0.5,
            run: false,
            hops: 0,
            cheer: 0.0,
            wave: 0.0,
            says: None,
        };
        let s = spot(rnd);
        w.at = V(s.0, 0.0, s.1);
        w
    }
    fn say(&mut self, t: &str) {
        self.says = Some((t.to_string(), 1.5 + t.len() as f32 * 0.05));
    }
    pub fn ghost(&self) -> bool {
        self.who == Who::Visitor
    }
    /// which picture of the sheet, and whether it's mirrored
    pub fn frame(&self, time: f32) -> (usize, bool) {
        let mut a = (self.face + PI).rem_euclid(TAU) - PI;
        let left = a < 0.0;
        a = a.abs();
        match self.mode {
            Mode::Held => (KICK + (self.phase * 2.2) as usize % 2, false),
            Mode::Fly if self.cheer > 0.0 => (CHEER, false),
            Mode::Fly => ([KICK, FALL, KICK + 1][(self.phase * 1.8) as usize % 3], self.turn > 0.0),
            Mode::Dizzy => (DIZZY, false),
            Mode::Walk => {
                let d = (a / (PI / 4.0)).round() as usize;
                (d.min(4) * STEPS + (self.phase / TAU * STEPS as f32) as usize % STEPS, left)
            }
            _ if self.cheer > 0.0 => (if (time * 3.0) as usize % 2 == 0 { CHEER } else { LAUGH }, false),
            _ if self.wave > 0.0 => (WAVE, false),
            _ if a > 0.3 => (ASIDE, left),
            _ if (time + self.pace * 40.0).rem_euclid(3.4) < 0.13 => (BLINK, false),
            _ => (STAND, false),
        }
    }
}
fn spot(rnd: &mut Rng) -> (f32, f32) {
    for _ in 0..60 {
        let (x, z) = ((rnd.f() * 2.0 - 1.0) * EDGE, -EDGE + rnd.f() * (EDGE + FRONT));
        if inside(x, z) < 0.92 && (x - FOUNTAIN.0).hypot(z - FOUNTAIN.1) > FOUNTAIN.2 + 1.0 && (x - TRAMP.0).hypot(z - TRAMP.1) > TRAMP.2 + 1.0 {
            return (x, z);
        }
    }
    (0.0, 3.0)
}

const VISITORS: [&str; 18] = ["Pip", "Momo", "Otis", "Juno", "Bram", "Lola", "Kiki", "Rufus", "Wout", "Noor", "Gus", "Fay", "Ollie", "Zuri", "Teun", "Mabel", "Hugo", "Ivy"];
const LIFTED: [&str; 8] = ["Whoa!", "Put me down!", "Hey!", "Wheee!", "I can see my house!", "Not again...", "Careful!", "My shoes!"];
const THROWN: [&str; 5] = ["Aaaaah!", "Wheeee!", "Byeee!", "Why meee!", "Noooo!"];
const LANDED: [&str; 7] = ["Ow.", "Again! Again!", "I'm okay!", "10 out of 10.", "Who did that?", "My back...", "So many stars..."];
const HIT: [&str; 5] = ["Hey!", "Watch it!", "Oof!", "Strike!", "Excuse me?!"];
const WET: [&str; 5] = ["Splash!", "Brrr!", "I'm soaked!", "It's cold!", "Bath time!"];
const TALK: [(&str, &str); 9] = [("Hi!", "Oh, hey!"), ("Race you!", "You're on!"), ("What are you playing?", "Guess!"), ("Nice shoes.", "Thanks!"), ("Seen the trampoline?", "Seen it? I live on it."), ("One more level?", "Always."), ("Player two?", "Ready!"), ("Did you save?", "...Save?"), ("Watch out for the hand.", "What hand?")];

/// the look of a visitor: always the same one for a name, and a presentable one
fn guest(n: usize) -> Def {
    let base = 4100 + n as i32 * 370;
    (0..60).map(|k| Def::random(base + k)).find(|d| d.i("hair") > 0 && d.i("beard") < 3).unwrap_or_else(|| Def::random(base))
}
impl Plaza {
    /// a square with these on it; nothing is drawn yet
    fn with(people: Vec<(Who, String, String)>, idx: usize, seed: u64) -> Plaza {
        let mut rnd = Rng::new(seed);
        let walkers = people.into_iter().map(|(w, n, l)| Walker::new(w, n, l, &mut rnd)).collect();
        let (door, came) = channel();
        Plaza {
            walkers,
            idx,
            hour: Hour::now(),
            snow: {
                use chrono::Datelike;
                matches!(chrono::Local::now().month(), 12 | 1 | 2)
            },
            ground: None,
            cuts: vec![],
            came,
            door,
            specks: vec![],
            last: Instant::now(),
            time: 0.0,
            grabbed: None,
            grab_from: egui::Pos2::ZERO,
            grab_moved: false,
            hand: V::default(),
            sag: 0.0,
            card: None,
            card_btn: 0,
            rnd,
            talk: 4.0,
            pretending: false,
            pretend_ago: 0.0,
        }
    }
    pub fn open(app: &App, ctx: &egui::Context) -> Plaza {
        let mut people = vec![];
        for (i, p) in app.profiles.all.iter().enumerate().take(12) {
            people.push((Who::Profile(i), app.profiles.display_name(i), p.character.clone()));
        }
        // the visitors: others every day
        let day = chrono::Local::now().date_naive().signed_duration_since(chrono::NaiveDate::default()).num_days() as usize;
        for k in 0..4 {
            let n = (day * 5 + k * 5) % VISITORS.len();
            people.push((Who::Visitor, VISITORS[n].into(), guest(n).to_text()));
        }
        let idx = if app.profiles.is_guest() { 0 } else { app.profiles.current.min(app.profiles.all.len().saturating_sub(1)) };
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(1);
        let mut pz = Plaza::with(people, idx, seed);
        if let Some(w) = pz.walkers.get_mut(idx) {
            // you're in front, and say hello
            w.at = V(-1.5, 0.0, 5.0);
            w.wave = 2.5;
            w.left = 3.5;
        }
        draw_square(pz.hour, pz.snow, pz.door.clone(), ctx.clone());
        // yours first
        let mut looks: Vec<String> = pz.walkers.iter().map(|w| w.look.clone()).collect();
        looks.swap(0, idx);
        draw_them(looks, pz.door.clone(), ctx.clone());
        pz.meet(app, ctx);
        pz
    }
    /// friends who aren't here yet walk in
    pub fn meet(&mut self, app: &App, ctx: &egui::Context) {
        let Some(l) = &app.online.friends else { return };
        let mut new = vec![];
        for f in &l.0 {
            let here = self.walkers.iter_mut().find(|w| matches!(&w.who, Who::Friend { id, .. } if *id == f.id));
            if let Some(w) = here {
                w.who = Who::Friend { id: f.id.clone(), playing: f.playing.clone() };
            } else if self.walkers.len() < 18 {
                let mut w = Walker::new(Who::Friend { id: f.id.clone(), playing: f.playing.clone() }, f.name.clone(), f.look.clone(), &mut self.rnd);
                w.say(&f.playing.as_ref().map(|g| format!("I'm playing {}!", g)).unwrap_or_else(|| "Hi!".into()));
                new.push(f.look.clone());
                self.walkers.push(w);
            }
        }
        if !new.is_empty() {
            draw_them(new, self.door.clone(), ctx.clone());
        }
    }
    /// pictures in, and everything moves on
    pub fn tick(&mut self, ctx: &egui::Context) {
        let o = TextureOptions::LINEAR;
        // one big picture a frame, so nothing hitches
        if let Ok(c) = self.came.try_recv() {
            match c {
                Came::Rough(i) => self.ground = Some(ctx.load_texture("plaza-rough", i, o)),
                Came::Square(i, cuts) => {
                    self.ground = Some(ctx.load_texture("plaza-square", i, o));
                    self.cuts = cuts.into_iter().map(|(i, r)| (ctx.load_texture("plaza-cut", i, o), r)).collect();
                }
                Came::Quick(look, i) => {
                    let t = ctx.load_texture("plaza-one", i, o);
                    self.walkers.iter_mut().filter(|w| w.look == look).for_each(|w| w.quick = Some(t.clone()));
                }
                Came::Sheet(look, i) => {
                    let t = ctx.load_texture("plaza-all", i, o);
                    self.walkers.iter_mut().filter(|w| w.look == look).for_each(|w| w.sheet = Some(t.clone()));
                }
            }
        }
        let mut dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        while dt > 0.0 {
            let s = dt.min(1.0 / 90.0);
            self.step_on(s);
            dt -= s;
        }
    }
    fn pick(&mut self, l: &[&'static str]) -> &'static str {
        l[self.rnd.n(l.len())]
    }
    fn burst(&mut self, kind: Bit, at: V, n: usize, speed: f32) {
        for _ in 0..n {
            let a = self.rnd.f() * TAU;
            let s = speed * (0.4 + 0.6 * self.rnd.f());
            let up = match kind {
                Bit::Dust => 0.6 + self.rnd.f() * 1.2,
                Bit::Drop => 5.0 + self.rnd.f() * 6.0,
                Bit::Star => 3.0 + self.rnd.f() * 3.0,
            };
            let all = if kind == Bit::Dust { 0.55 } else { 0.9 } * (0.7 + 0.6 * self.rnd.f());
            self.specks.push(Speck { kind, at, vel: V(a.cos() * s, up, a.sin() * s), left: all, all });
        }
    }
    /// the one on this one's head
    fn rider(&self, i: usize) -> Option<usize> {
        self.walkers.iter().position(|w| w.mode == Mode::Ride(i))
    }
    /// sends one flying
    fn send(&mut self, i: usize, vel: V, turn: f32) {
        // who stands on it falls off
        if let Some(r) = self.rider(i) {
            let side = if self.rnd.f() < 0.5 { -1.0 } else { 1.0 };
            self.send(r, V(vel.0 * 0.5 + side * 2.5, 5.0, vel.2 * 0.5), side * 3.0);
        }
        let w = &mut self.walkers[i];
        w.mode = Mode::Fly;
        w.vel = vel;
        w.turn = turn;
        w.cheer = 0.0;
        w.wave = 0.0;
        w.run = false;
    }
    fn step_on(&mut self, dt: f32) {
        self.time += dt;
        self.sag *= (-dt * 7.0).exp();
        for s in &mut self.specks {
            s.left -= dt;
            s.at = s.at + s.vel * dt;
            if s.kind == Bit::Dust {
                s.vel = s.vel * (-dt * 4.0).exp();
            } else {
                s.vel.1 -= GRAVITY * 0.8 * dt;
            }
        }
        self.specks.retain(|s| s.left > 0.0 && s.at.1 > -0.1);
        self.small_talk(dt);
        for i in 0..self.walkers.len() {
            {
                let w = &mut self.walkers[i];
                w.cheer = (w.cheer - dt).max(0.0);
                w.wave = (w.wave - dt).max(0.0);
                if let Some(s) = &mut w.says {
                    s.1 -= dt;
                    if s.1 <= 0.0 {
                        w.says = None;
                    }
                }
                // squashed ones spring back
                w.squash_v += (-w.squash * 420.0 - w.squash_v * 17.0) * dt;
                w.squash = (w.squash + w.squash_v * dt).clamp(-0.35, 0.45);
            }
            match self.walkers[i].mode {
                Mode::Held => {
                    let hand = self.hand;
                    let w = &mut self.walkers[i];
                    w.phase += dt * 6.0;
                    let was = w.at;
                    let k = 1.0 - (-dt * 20.0).exp();
                    let to = V(hand.0, (hand.1 - w.tall * 0.93).max(0.0), hand.2);
                    w.at = w.at + (to - w.at) * k;
                    let now = (w.at - was) * (1.0 / dt);
                    w.vel = w.vel + (now - w.vel) * (1.0 - (-dt * 14.0).exp());
                    // it swings under the hand
                    let want = (w.vel.0 * 0.05).clamp(-1.1, 1.1) + (self.time * 7.0).sin() * 0.05;
                    w.turn += ((want - w.spin) * 90.0 - w.turn * 6.0) * dt;
                    w.spin += w.turn * dt;
                }
                Mode::Fly => self.fly(i, dt),
                Mode::Dizzy => {
                    let w = &mut self.walkers[i];
                    w.left -= dt;
                    w.spin = (w.spin * (-dt * 9.0).exp()) + (self.time * 6.0).sin() * 0.35 * dt * w.left.min(1.0);
                    if w.left <= 0.0 {
                        w.mode = Mode::Idle;
                        w.left = 0.5;
                    }
                }
                Mode::Ride(j) => {
                    let under = &self.walkers[j];
                    let (at, tall, base) = (under.at, under.tall, under.mode);
                    let lean = under.spin;
                    let w = &mut self.walkers[i];
                    w.left -= dt;
                    let sway = (self.time * 3.1 + i as f32).sin() * 0.10;
                    w.at = V(at.0 + sway * 0.5 + lean.sin() * tall * 0.5, at.1 + tall * 0.97, at.2);
                    w.spin = sway + lean * 0.5;
                    if w.left <= 0.0 && base != Mode::Held {
                        let a = self.rnd.f() * PI;
                        self.send(i, V(a.cos() * 3.5, 6.0, a.sin() * 3.0 + 0.5), 0.0);
                        self.walkers[i].cheer = 1.5;
                    }
                }
                Mode::Idle => {
                    let w = &mut self.walkers[i];
                    w.left -= dt;
                    w.spin *= (-dt * 9.0).exp();
                    if w.left <= 0.0 {
                        let r = self.rnd.f();
                        let to = if r < 0.12 { (TRAMP.0 - 1.9, TRAMP.1 + 1.9) } else { spot(&mut self.rnd) };
                        let w = &mut self.walkers[i];
                        w.to = to;
                        w.mode = Mode::Walk;
                        w.left = 12.0;
                    }
                }
                Mode::Walk => self.walk(i, dt),
            }
        }
        // nobody stands in somebody else
        for i in 0..self.walkers.len() {
            for j in 0..i {
                let stands = |w: &Walker| matches!(w.mode, Mode::Idle | Mode::Walk | Mode::Dizzy);
                let (a, b) = (&self.walkers[i], &self.walkers[j]);
                let d = flat(a.at, b.at);
                if stands(a) && stands(b) && d < 1.7 {
                    let n = if d > 0.01 { ((a.at.0 - b.at.0) / d, (a.at.2 - b.at.2) / d) } else { (1.0, 0.0) };
                    let push = (1.7 - d) * 3.0 * dt;
                    self.walkers[i].at.0 += n.0 * push;
                    self.walkers[i].at.2 += n.1 * push;
                    self.walkers[j].at.0 -= n.0 * push;
                    self.walkers[j].at.2 -= n.1 * push;
                }
            }
        }
    }
    fn small_talk(&mut self, dt: f32) {
        self.talk -= dt;
        if self.talk > 0.0 {
            return;
        }
        self.talk = 3.0 + self.rnd.f() * 5.0;
        let idle: Vec<usize> = (0..self.walkers.len()).filter(|&i| self.walkers[i].mode == Mode::Idle && self.walkers[i].says.is_none()).collect();
        for &i in &idle {
            for &j in &idle {
                if i != j && flat(self.walkers[i].at, self.walkers[j].at) < 4.2 {
                    let t = TALK[self.rnd.n(TALK.len())];
                    let to = |a: V, b: V| (b.0 - a.0).atan2((b.2 - a.2).max(0.3));
                    let (a, b) = (self.walkers[i].at, self.walkers[j].at);
                    self.walkers[i].face = to(a, b);
                    self.walkers[j].face = to(b, a);
                    self.walkers[i].say(t.0);
                    self.walkers[i].left = 4.0;
                    self.walkers[j].left = 4.5;
                    self.walkers[j].says = Some((t.1.into(), 3.6));
                    return;
                }
            }
        }
        // a friend tells what it's playing
        if let Some(w) = self.walkers.iter_mut().find(|w| w.says.is_none() && matches!(&w.who, Who::Friend { playing: Some(_), .. })) {
            if let Who::Friend { playing: Some(g), .. } = &w.who {
                let t = format!("I'm playing {}!", g);
                w.say(&t);
            }
        }
    }
    fn walk(&mut self, i: usize, dt: f32) {
        let w = &mut self.walkers[i];
        let (dx, dz) = (w.to.0 - w.at.0, w.to.1 - w.at.2);
        let d = dx.hypot(dz);
        let v = w.pace * if w.run { 2.3 } else { 1.0 };
        w.left -= dt;
        w.spin *= (-dt * 9.0).exp();
        if d < v * dt + 0.05 || w.left <= 0.0 {
            w.mode = Mode::Idle;
            w.face = 0.0;
            w.left = 1.0 + self.rnd.f() * 4.0;
            if w.run {
                w.run = false;
                w.cheer = 2.2;
                w.left = 4.5;
            } else if (w.at.0 - TRAMP.0 + 1.9).hypot(w.at.2 - TRAMP.1 - 1.9) < 0.3 {
                // onto the trampoline
                self.send(i, V(1.9 / 0.72, 12.2, -1.9 / 0.72), 0.0);
                self.walkers[i].cheer = 6.0;
                self.walkers[i].hops = 0;
            }
            return;
        }
        let (mut nx, mut nz) = (dx / d, dz / d);
        // around the fountain and the trampoline
        for (cx, cz, r) in [FOUNTAIN, TRAMP] {
            let (ox, oz) = (w.at.0 - cx, w.at.2 - cz);
            let o = ox.hypot(oz).max(0.01);
            let near = r + 0.75;
            let in_the_way = nx * ox + nz * oz < 0.0;
            if o < near + 0.8 && in_the_way {
                let side = if nx * -oz + nz * ox >= 0.0 { 1.0 } else { -1.0 };
                let k = ((near + 0.8 - o) / 0.8).clamp(0.0, 1.0);
                nx = nx * (1.0 - k) + (-oz / o * side) * k;
                nz = nz * (1.0 - k) + (ox / o * side) * k;
            }
            if o < near {
                w.at.0 = cx + ox / o * near;
                w.at.2 = cz + oz / o * near;
            }
        }
        w.at.0 += nx * v * dt;
        w.at.2 += nz * v * dt;
        w.at.1 = 0.0;
        w.phase += dt * v * 2.9;
        // it turns towards where it goes
        let want = nx.atan2(nz);
        let turn = (want - w.face + PI).rem_euclid(TAU) - PI;
        w.face += turn * (1.0 - (-dt * 9.0).exp());
    }
    fn fly(&mut self, i: usize, dt: f32) {
        let was = self.walkers[i].at;
        {
            let w = &mut self.walkers[i];
            w.phase += dt * 7.0;
            w.vel.1 -= GRAVITY * dt;
            w.at = w.at + w.vel * dt;
            w.spin += w.turn * dt;
            // the edge of the square: it bounces back
            let e = inside(w.at.0, w.at.2);
            if e > 1.04 {
                let f = if w.at.2 > 0.0 { FRONT } else { EDGE };
                let n = V(w.at.0 / EDGE / EDGE, 0.0, w.at.2 / f / f).norm();
                let out = w.vel.0 * n.0 + w.vel.2 * n.2;
                if out > 0.0 {
                    w.vel = w.vel - n * (out * 1.55);
                    w.turn = -w.turn * 0.7;
                    if out > 5.0 {
                        play(Sfx::Bump);
                    }
                }
                w.at.0 *= 1.04 / e;
                w.at.2 *= 1.04 / e;
            }
        }
        let (at, vel) = (self.walkers[i].at, self.walkers[i].vel);
        let speed = (vel.0 * vel.0 + vel.1 * vel.1 + vel.2 * vel.2).sqrt();
        // into or onto somebody
        for j in 0..self.walkers.len() {
            if j == i || !matches!(self.walkers[j].mode, Mode::Idle | Mode::Walk | Mode::Dizzy | Mode::Ride(_)) {
                continue;
            }
            let o = &self.walkers[j];
            let (d, top) = (flat(at, o.at), o.at.1 + o.tall * 0.97);
            if d < 1.35 && vel.1 < 0.0 && was.1 >= top - 0.25 && at.1 <= top && vel.0.hypot(vel.2) < 11.0 {
                // on its head: there it stays, if nobody's there yet
                if let Some(r) = self.rider(j).filter(|&r| r != i) {
                    self.send(r, V(vel.0 + 3.0, 5.5, 1.5), 4.0);
                }
                let t = self.pick(&["Get off!", "Heavy...", "Um, hello?", "Is my hat okay?"]);
                self.walkers[j].say(t);
                self.walkers[j].squash_v += 5.0;
                let t = self.pick(&["Nice view!", "Ta-da!", "Higher!", "Giddy up!"]);
                let w = &mut self.walkers[i];
                w.mode = Mode::Ride(j);
                w.left = 14.0;
                w.spin = 0.0;
                w.face = 0.0;
                w.cheer = 2.0;
                w.squash_v += 4.0;
                w.say(t);
                play(Sfx::ToggleOn);
                return;
            }
            let o = &self.walkers[j];
            if d < 1.45 && at.1 < o.at.1 + o.tall * 0.85 && at.1 + self.walkers[i].tall > o.at.1 && speed > 7.0 {
                let n = V(o.at.0 - at.0, 0.0, o.at.2 - at.2).norm();
                if vel.dot(n) <= 0.0 {
                    continue;
                }
                let t = self.pick(&HIT);
                self.burst(Bit::Star, V(at.0, at.1 + 2.0, at.2) + n * 0.7, 6, 4.0);
                let r = (self.rnd.f() - 0.5) * 8.0;
                self.send(j, V(vel.0 * 0.55, 5.0 + speed * 0.22, vel.2 * 0.55), r + vel.0.signum() * -4.0);
                self.walkers[j].say(t);
                let w = &mut self.walkers[i];
                w.at.1 = w.at.1.max(0.0);
                w.vel = V(vel.0 * 0.45, vel.1.abs() * 0.3 + 2.0, vel.2 * 0.45);
                play(Sfx::Bump);
                return;
            }
        }
        if vel.1 >= 0.0 {
            return;
        }
        // into the water, and out again
        let (fx, fz) = (at.0 - FOUNTAIN.0, at.2 - FOUNTAIN.1);
        let r = fx.hypot(fz);
        if r < FOUNTAIN.2 && at.1 < 0.6 {
            self.burst(Bit::Drop, V(at.0, 0.7, at.2), 34, 4.5);
            let t = self.pick(&WET);
            // out at the front, to where there's room
            let a = 0.35 + self.rnd.f() * (PI - 0.7);
            let w = &mut self.walkers[i];
            w.at.1 = 0.6;
            w.vel = V(a.cos() * 5.0, 12.5, a.sin() * 5.0 + 1.5);
            w.turn = 0.0;
            w.spin = 0.0;
            w.cheer = 0.0;
            w.squash_v += 6.0;
            w.say(t);
            play(Sfx::ToggleOff);
            return;
        }
        // the trampoline: a few jumps, higher and higher, then off
        if flat(at, V(TRAMP.0, 0.0, TRAMP.1)) < TRAMP.2 && at.1 < TRAMP_Y && was.1 >= TRAMP_Y - 0.3 {
            self.sag = 1.0;
            let hops = self.walkers[i].hops + 1;
            let a = self.rnd.f() * PI;
            let off = hops > 5;
            let high = 12.0 + hops as f32 * 1.6;
            let w = &mut self.walkers[i];
            w.at.1 = TRAMP_Y;
            w.hops = if off { 0 } else { hops };
            w.vel = if off { V(-a.sin() * 5.5, 12.0, a.cos() * 2.0 + 3.0) } else { V((TRAMP.0 - at.0) * 0.8, high, (TRAMP.1 - at.2) * 0.8) };
            w.spin = (w.spin + PI).rem_euclid(TAU) - PI;
            // it turns over once in the high ones, and lands on its feet
            let air = 2.0 * w.vel.1 / GRAVITY;
            w.turn = if hops == 3 || hops == 5 { (TAU - w.spin) / air } else { -w.spin / air };
            w.cheer = 3.0;
            w.squash_v += 7.0;
            if hops == 1 || hops == 4 {
                w.say(if hops == 1 { "Boing!" } else { "Higher!" });
            }
            play(Sfx::Move);
            return;
        }
        if at.1 > 0.0 {
            return;
        }
        // the ground
        let hard = -vel.1;
        let wild = self.walkers[i].cheer <= 0.0 && (self.walkers[i].turn.abs() > 1.5 || hard > 13.0);
        self.burst(Bit::Dust, V(at.0, 0.1, at.2), (hard * 0.7) as usize, 2.0 + hard * 0.16);
        let t = self.pick(&LANDED);
        let w = &mut self.walkers[i];
        w.at.1 = 0.0;
        w.hops = 0;
        w.squash_v += hard * 0.55;
        if hard > 8.5 && wild {
            w.vel = V(vel.0 * 0.6, hard * 0.36, vel.2 * 0.6);
            w.turn *= 0.55;
            play(Sfx::Bump);
            return;
        }
        w.spin = (w.spin + PI).rem_euclid(TAU) - PI;
        w.vel = V::default();
        w.turn = 0.0;
        w.face = 0.0;
        w.mode = if wild { Mode::Dizzy } else { Mode::Idle };
        w.left = if wild { 2.2 } else { 1.0 + self.rnd.f() };
        if wild && w.says.is_none() {
            w.say(t);
        }
        self.free(i);
    }
    /// not left standing inside the trampoline's or the fountain's side
    fn free(&mut self, i: usize) {
        let w = &mut self.walkers[i];
        for (cx, cz, r) in [FOUNTAIN, TRAMP] {
            let (ox, oz) = (w.at.0 - cx, w.at.2 - cz);
            let o = ox.hypot(oz).max(0.01);
            if o < r + 0.6 {
                w.at.0 = cx + ox / o * (r + 0.6);
                w.at.2 = cz + oz / o * (r + 0.6);
            }
        }
    }
    /// a made-up mouse for the pictures: takes the picked one, carries it to the left and flings it to the right
    pub fn pretend(&mut self, ago: f32, full: egui::Rect, raw: &mut egui::RawInput) {
        let t = self.time - (3.8 - ago);
        let half = full.height().max(full.width() * square::H as f32 / square::W as f32) / 2.0;
        raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. } | egui::Event::PointerGone | egui::Event::MouseMoved(_)));
        if t < -0.2 {
            return;
        }
        let w = &self.walkers[self.idx];
        let (x, y, _) = square::seen(V(w.at.0, w.at.1 + w.tall * 0.6, w.at.2));
        // from where it stands, up to the left, then quickly right
        let from = if self.grab_moved || t >= 0.1 { (full.center().x - self.grab_from.x) / -half } else { x };
        let (px, py) = if t < 0.1 {
            (x, y)
        } else if t < 2.0 {
            let k = ((t - 0.1) / 1.0).min(1.0);
            (from + (-0.75 - from) * k, y.min(0.0) * (1.0 - k) + 0.25 * k)
        } else {
            (-0.75 + (t - 2.0) * 5.0, 0.25 + (t - 2.0) * 0.8)
        };
        let pos = full.center() + egui::Vec2::new(px, -py) * half;
        raw.events.push(egui::Event::PointerMoved(pos));
        let down = (0.0..2.22).contains(&t);
        if down != self.pretending {
            self.pretending = down;
            raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: down, modifiers: Default::default() });
        }
    }
    /// the picked one looks at you and waves
    pub fn mark(&mut self, i: usize) {
        self.idx = i;
        if let Some(w) = self.walkers.get_mut(i) {
            if matches!(w.mode, Mode::Walk | Mode::Idle) && !w.run {
                w.mode = Mode::Idle;
                w.face = 0.0;
                w.left = w.left.max(2.6);
                w.wave = 1.8;
                w.squash_v += 2.2;
            }
        }
    }
    /// where the hand is, from a point of the picture: over the floor there, or higher up at the back
    pub fn reach(&mut self, x: f32, y: f32) {
        let d = square::ray(x, y);
        let grip = self.grabbed.and_then(|g| self.walkers.get(g)).map(|w| w.tall * 0.93 + 1.5).unwrap_or(5.0);
        let back = -EDGE * 0.8;
        let mut t = if d.1 < -0.001 { (grip - square::EYE.1) / d.1 } else { f32::MAX };
        // past the back: up instead of further away; in front: down
        let far = (back - square::EYE.2) / d.2;
        let near = (FRONT * 0.97 - square::EYE.2) / d.2;
        t = t.clamp(near, far);
        let p = square::EYE + d * t;
        self.hand = V(p.0.clamp(-EDGE * 1.25, EDGE * 1.25), p.1.clamp(0.5, 13.0), p.2);
    }
    pub fn lift(&mut self, i: usize) {
        let t = self.pick(&LIFTED);
        let w = &mut self.walkers[i];
        w.mode = Mode::Held;
        w.run = false;
        w.hops = 0;
        w.cheer = 0.0;
        w.wave = 0.0;
        w.turn = 0.0;
        w.spin = 0.0;
        w.vel = V::default();
        w.squash_v -= 5.0;
        w.say(t);
        play(Sfx::Select);
    }
    pub fn let_go(&mut self, i: usize) {
        self.grabbed = None;
        let v = self.walkers[i].vel;
        let s = v.0.hypot(v.2);
        // a throw goes up as well as along
        let k = (26.0 / s.max(1.0)).min(1.0) * 0.75;
        let up = (v.1 * 0.8).clamp(-4.0, 18.0) + if s > 3.0 { (s * 0.32 + 2.0).min(10.0) } else { 0.0 };
        let mode_was_tower = self.rider(i).is_some();
        let turn = if s > 5.0 { -v.0.signum() * (s * 0.42).min(10.0) } else { 0.0 };
        let t = self.pick(&THROWN);
        if mode_was_tower && s < 6.0 {
            // put down with somebody still on its head: they stay
            let w = &mut self.walkers[i];
            w.mode = Mode::Fly;
            w.vel = V(v.0 * k, up, v.2 * k);
            w.turn = 0.0;
        } else {
            self.send(i, V(v.0 * k, up, v.2 * k), turn);
        }
        if s > 7.0 {
            self.walkers[i].say(t);
            play(Sfx::Launch);
        } else {
            self.walkers[i].says = None;
        }
    }
    /// the controller's way: LB throws the picked one up in the air
    pub fn toss(&mut self) {
        let i = self.idx;
        if i >= self.walkers.len() || matches!(self.walkers[i].mode, Mode::Fly | Mode::Held) {
            return;
        }
        let a = self.rnd.f() * TAU;
        let (s, up, turn) = (2.0 + self.rnd.f() * 5.0, 15.0 + self.rnd.f() * 5.0, (self.rnd.f() - 0.5) * 16.0);
        let t = self.pick(&THROWN);
        self.send(i, V(a.cos() * s, up, a.sin() * s), turn);
        self.walkers[i].say(t);
        play(Sfx::Launch);
    }
    /// a whistle: everyone comes running and stands in rows in front of you
    pub fn whistle(&mut self) {
        play(Sfx::Open);
        let who: Vec<usize> = (0..self.walkers.len()).filter(|&i| !matches!(self.walkers[i].mode, Mode::Held)).collect();
        for (k, &i) in who.iter().enumerate() {
            let (row, at) = (k / 6, k % 6);
            let n = (who.len() - row * 6).min(6);
            let x = (at as f32 - (n as f32 - 1.0) / 2.0) * 2.15;
            let to = (x, 5.6 - row as f32 * 2.6 - (x * x) * 0.012);
            if let Mode::Ride(_) = self.walkers[i].mode {
                self.send(i, V(1.5, 5.0, 2.5), 0.0);
                continue;
            }
            let w = &mut self.walkers[i];
            if matches!(w.mode, Mode::Idle | Mode::Walk) {
                w.mode = Mode::Walk;
                w.to = to;
                w.run = true;
                w.left = 9.0;
                w.says = None;
            }
        }
    }
    /// left / right: the next one that way on the screen
    pub fn next(&mut self, d: i32) {
        if self.walkers.is_empty() {
            return;
        }
        let mut order: Vec<usize> = (0..self.walkers.len()).collect();
        let x = |i: usize| square::seen(self.walkers[i].at).0;
        order.sort_by(|a, b| x(*a).total_cmp(&x(*b)));
        let at = order.iter().position(|&i| i == self.idx).unwrap_or(0) as i32;
        let n = order.len() as i32;
        let next = order[(at + d).rem_euclid(n) as usize];
        play(Sfx::Move);
        self.mark(next);
    }
    /// the buttons on a character's card
    pub fn card_buttons(&self, i: usize, current: usize) -> Vec<&'static str> {
        match &self.walkers[i].who {
            Who::Profile(k) if *k != current => vec!["edit", "play", "close"],
            Who::Profile(_) => vec!["edit", "close"],
            Who::Friend { .. } => vec!["close"],
            Who::Visitor => vec!["keep", "close"],
        }
    }
}

impl App {
    pub fn open_plaza(&mut self, ctx: &egui::Context) {
        if self.plaza.is_some() {
            return;
        }
        self.dialog = None;
        self.plaza = Some(Plaza::open(self, ctx));
        play(Sfx::Open);
    }
    pub fn close_plaza(&mut self) {
        if self.plaza.take().is_some() {
            play(Sfx::Back);
        }
    }
    /// a new profile with a character of its own, straight into the editor
    pub fn plaza_new(&mut self, ctx: &egui::Context) {
        let k = self.profiles.add();
        self.profiles.switch(k);
        self.avatar_pics.clear();
        self.send_presence();
        play(Sfx::Select);
        self.plaza = None;
        self.plaza_return = true;
        self.open_creator(ctx);
    }
    /// a visitor that stays: it becomes a profile
    pub fn plaza_keep(&mut self, i: usize) {
        let Some((name, look)) = self.plaza.as_ref().and_then(|p| p.walkers.get(i)).filter(|w| w.ghost()).map(|w| (w.name.clone(), w.look.clone())) else { return };
        let k = self.profiles.add();
        if let Some(p) = self.profiles.all.get_mut(k) {
            p.name = name.clone();
            p.character = look;
        }
        self.profiles.save();
        self.avatar_pics.clear();
        play(Sfx::Select);
        let teal = self.pal.teal();
        self.set_step(format!("{} lives here now, as a profile of its own.", name), teal);
        if let Some(p) = self.plaza.as_mut() {
            p.card = None;
            p.walkers[i].who = Who::Profile(k);
            p.walkers[i].cheer = 3.0;
            p.walkers[i].say("I can stay? Yes!");
        }
    }
    /// its character in the editor; saving or leaving comes back to the plaza
    pub fn plaza_edit(&mut self, profile: usize, ctx: &egui::Context) {
        if self.profiles.current != profile {
            self.profiles.switch(profile);
            self.send_presence();
        }
        self.plaza = None;
        self.plaza_return = true;
        self.open_creator(ctx);
    }
    pub fn plaza_play_as(&mut self, profile: usize) {
        self.profiles.switch(profile);
        self.send_presence();
        play(Sfx::Select);
        let msg = format!("Playing as {}.", self.profiles.display_name(profile));
        let teal = self.pal.teal();
        self.set_step(msg, teal);
        if let Some(p) = self.plaza.as_mut() {
            p.card = None;
        }
    }
    /// one of the plaza's buttons, or one on a card
    pub fn plaza_do(&mut self, what: &str, ctx: &egui::Context) {
        let card = self.plaza.as_ref().and_then(|p| p.card);
        let profile = card.and_then(|i| self.plaza.as_ref().and_then(|p| p.walkers.get(i))).and_then(|w| if let Who::Profile(k) = w.who { Some(k) } else { None });
        match (what, profile) {
            ("edit", Some(k)) => self.plaza_edit(k, ctx),
            ("play", Some(k)) => self.plaza_play_as(k),
            ("keep", _) => {
                if let Some(i) = card {
                    self.plaza_keep(i)
                }
            }
            ("close", _) => {
                if let Some(p) = self.plaza.as_mut() {
                    p.card = None;
                }
                play(Sfx::Back);
            }
            ("new", _) => self.plaza_new(ctx),
            ("who", _) => {
                self.plaza = None;
                self.open_players(None);
            }
            ("back", _) => self.close_plaza(),
            ("whistle", _) => {
                if let Some(p) = self.plaza.as_mut() {
                    p.whistle()
                }
            }
            ("toss", _) => {
                if let Some(p) = self.plaza.as_mut() {
                    p.toss()
                }
            }
            ("card", _) => {
                if let Some(p) = self.plaza.as_mut().filter(|p| p.idx < p.walkers.len()) {
                    play(Sfx::Select);
                    p.card = Some(p.idx);
                    p.card_btn = 0;
                }
            }
            _ => {}
        }
    }
    pub fn plaza_input(&mut self, mv: Option<crate::app::Dir>, act: Option<&str>, ctx: &egui::Context) {
        use crate::app::Dir;
        let current = self.profiles.current;
        let Some(pz) = self.plaza.as_mut() else { return };
        if let Some(i) = pz.card {
            let buttons = pz.card_buttons(i, current);
            let at = pz.card_btn.min(buttons.len() - 1);
            match (mv, act) {
                (_, Some("b")) => self.plaza_do("close", ctx),
                (_, Some("a")) => self.plaza_do(buttons[at], ctx),
                (Some(Dir::Left), _) if at > 0 => {
                    pz.card_btn = at - 1;
                    play(Sfx::Move);
                }
                (Some(Dir::Right), _) if at + 1 < buttons.len() => {
                    pz.card_btn = at + 1;
                    play(Sfx::Move);
                }
                _ => {}
            }
            return;
        }
        match (mv, act) {
            (Some(Dir::Left), _) => pz.next(-1),
            (Some(Dir::Right), _) => pz.next(1),
            (_, Some("full")) | (_, Some("view")) => self.toggle_fullscreen(ctx),
            (_, Some(a)) => {
                let what = match a {
                    "b" => "back",
                    "a" => "card",
                    "y" => "who",
                    "x" => "new",
                    "lb" => "toss",
                    "rb" => "whistle",
                    _ => return,
                };
                self.plaza_do(what, ctx)
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn some(n: usize, seed: u64) -> Plaza {
        Plaza::with((0..n).map(|k| (Who::Profile(k), format!("P{}", k), Def::random(k as i32).to_text())).collect(), 0, seed)
    }
    fn all_well(p: &Plaza) {
        for w in &p.walkers {
            assert!(w.at.0.is_finite() && w.at.1.is_finite() && w.at.2.is_finite() && w.spin.is_finite(), "{:?}", w.at);
            assert!(w.at.1 >= -0.01 && w.at.1 < 60.0, "{:?} {:?}", w.mode, w.at);
            assert!(w.mode == Mode::Held || inside(w.at.0, w.at.2) < 1.35, "{:?} {:?}", w.mode, w.at);
        }
    }
    #[test]
    fn a_wild_hour() {
        // everybody thrown around for a long while: nobody gets lost, stuck in the air or on somebody who isn't there
        let mut p = some(9, 7);
        let mut seen = std::collections::HashSet::new();
        for k in 0..60 * 60 * 10 {
            p.step_on(1.0 / 60.0);
            if k % 50 == 0 {
                p.idx = p.rnd.n(9);
                p.toss();
            }
            if k % 1500 == 0 {
                p.whistle();
            }
            all_well(&p);
            for (i, w) in p.walkers.iter().enumerate() {
                seen.insert(format!("{:?}", w.mode).chars().take(4).collect::<String>());
                // no rings of riders
                let (mut j, mut n) = (i, 0);
                while let Mode::Ride(b) = p.walkers[j].mode {
                    j = b;
                    n += 1;
                    assert!(n < 9);
                }
            }
        }
        for m in ["Idle", "Walk", "Fly", "Dizz", "Ride"] {
            assert!(seen.contains(m), "{} never happened", m);
        }
        // left alone, everyone's back on the ground
        let mut calm = false;
        for _ in 0..60 * 120 {
            p.step_on(1.0 / 60.0);
            calm |= p.walkers.iter().all(|w| matches!(w.mode, Mode::Idle | Mode::Walk));
        }
        assert!(calm);
    }
    #[test]
    fn carried() {
        let mut p = some(2, 3);
        p.grabbed = Some(0);
        p.lift(0);
        for k in 0..60 {
            p.reach(-0.5 + k as f32 * 0.02, 0.1);
            p.step_on(1.0 / 60.0);
            all_well(&p);
        }
        // it hangs under the hand, off the ground, and flies on the way it was going
        let w = &p.walkers[0];
        assert!((w.at.0 - p.hand.0).abs() < 1.5 && w.at.1 > 0.5, "{:?} {:?}", w.at, p.hand);
        p.let_go(0);
        assert!(p.walkers[0].mode == Mode::Fly && p.walkers[0].vel.0 > 2.0);
    }
    #[test]
    fn on_a_head() {
        let mut p = some(2, 5);
        p.walkers[1].at = V(-6.0, 0.0, 3.0);
        p.walkers[1].left = 100.0;
        p.walkers[0].at = V(-6.0, 6.0, 3.0);
        p.send(0, V(0.0, 0.0, 0.0), 0.0);
        for _ in 0..60 {
            p.step_on(1.0 / 60.0);
        }
        assert_eq!(p.walkers[0].mode, Mode::Ride(1));
        assert!((p.walkers[0].at.1 - p.walkers[1].tall * 0.97).abs() < 0.01);
    }
    /// COVE_SQUARE=<folder>: a character's sheet, to look at
    #[test]
    fn a_sheet() {
        assert_eq!(states().len(), (COLS * ROWS) as usize);
        let Ok(dir) = std::env::var("COVE_SQUARE") else { return };
        let t = Instant::now();
        let px = sheet(&Def::random(4137)).unwrap();
        println!("Day sheet {:?}", t.elapsed());
        image::save_buffer(format!("{}/sheet.png", dir), &px, PIC_W * COLS, PIC_H * ROWS, image::ColorType::Rgba8).unwrap();
    }
}
