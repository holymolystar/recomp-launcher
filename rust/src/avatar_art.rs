// Pictures of a character (avatar::Def). The character is a 3D model (figure.rs) in soft light (light3.rs); its eyes,
// mouth and the marks on its skin are drawn here as a sharp picture that's laid over the front of the head.
// What a crop covers is given on a 400 x 600 canvas with the floor at 580, a head's radius is 104.
use crate::avatar::Def;
use crate::figure::{self, Body, Decal, Figure};
use crate::light3::{self, View};
use crate::svgdc::{self, a, argb, b, bc, col, p, radial, shade, Brush, Dc, Geo, Rgba};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy)]
pub struct State {
    /// -1: the character's own mood setting
    pub mood: i32,
    pub pose: i32,
    pub blink: bool,
    pub walk: f64,
    pub held: bool,
    pub no_shadow: bool,
    pub backdrop: bool,
    /// turned around, seen from above (radians); the head's own turn, nod and tilt; stretched (1 = as made)
    pub yaw: f32,
    pub pitch: f32,
    pub head: (f32, f32, f32),
    pub tall: f32,
}
impl State {
    pub fn new() -> State {
        State { mood: -1, pose: -1, blink: false, walk: 0.0, held: false, no_shadow: false, backdrop: false, yaw: 0.0, pitch: 0.0, head: (0.0, 0.0, 0.0), tall: 1.0 }
    }
    pub fn with_backdrop() -> State {
        State { backdrop: true, ..State::new() }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Crop {
    Full,
    Portrait,
    Head,
    Features,
}
pub const W: f64 = 400.0;
pub const H: f64 = 600.0;

/// (x, y, w, h) of a crop
pub fn crop_rect(d: &Def, c: Crop) -> (f64, f64, f64, f64) {
    let l = Body::new(d);
    let hs = l.hs as f64;
    let head_y = 580.0 - l.head as f64 * 104.0;
    match c {
        Crop::Portrait => (40.0, head_y - 158.0, 320.0, 320.0),
        Crop::Head => {
            let s = 152.0 * hs;
            (200.0 - s, head_y - s - 6.0, 2.0 * s, 2.0 * s)
        }
        Crop::Features => {
            let s = 84.0 * hs;
            (200.0 - s, head_y + 14.0 * hs - s, 2.0 * s, 2.0 * s)
        }
        Crop::Full => (0.0, 40.0, W, H - 40.0),
    }
}
fn pose_of(d: &Def, st: &State) -> (usize, f32, usize) {
    let mood = if st.mood >= 0 { st.mood as usize } else { d.i("mood") };
    let pose = if st.held { 2 } else if st.walk != 0.0 { 0 } else if st.pose >= 0 { st.pose as usize } else { d.i("pose") };
    (pose, st.walk as f32, mood)
}
/// the model for a state (its shapes are kept, so this is quick when little changed)
pub fn build(d: &Def, st: &State, body: bool, small: bool) -> Figure {
    let (pose, walk, mood) = pose_of(d, st);
    figure::build(d, pose, walk, mood, face(d, mood, st.blink), body, small)
}
/// a picture of a model that's been built
pub fn shoot(f: &Figure, st: &State, view: (f64, f64, f64, f64), w: u32, h: u32, fine: usize, quick: bool) -> Vec<u8> {
    let mut pose = f.pose;
    pose.yaw = st.yaw;
    pose.pitch = st.pitch;
    pose.head = st.head;
    pose.tall = st.tall;
    light3::draw(&f.parts, &pose, View { x: view.0 as f32, y: view.1 as f32, w: view.2 as f32, h: view.3 as f32 }, w as usize, h as usize, fine, quick)
}
/// the character as straight-alpha RGBA at a pixel size
pub fn render(d: &Def, st: &State, c: Crop, pw: u32, ph: u32) -> Option<Vec<u8>> {
    let view = crop_rect(d, c);
    // how many pixels a head's radius gets
    let big = pw as f64 / view.2 * 104.0;
    render_view(d, st, view, pw, ph, c != Crop::Features, big < 62.0, !st.no_shadow && c == Crop::Full)
}
/// a small picture of one choice, seen from where that part shows best
pub fn part_picture(d: &Def, key: &str, i: usize, px: u32) -> Option<Vec<u8>> {
    let mut d = d.clone();
    // what would hide it goes
    match key {
        "hair" | "hairFlip" | "ears" => d.set("hat", 0.0),
        "eyes" | "brows" | "nose" | "mouth" | "extra" => d.set("glasses", 0.0),
        "bottom" if matches!(d.i("top"), 8 | 9) => d.set("top", 0.0),
        "back" if matches!(d.i("hair"), 12 | 13) => d.set("hair", 11.0),
        "neck" if matches!(d.i("beard"), 4..=6) => d.set("beard", 0.0),
        _ => {}
    }
    if matches!(key, "top" | "pattern") {
        d.set("neck", 0.0);
    }
    if key != "pose" && !matches!(key, "mood" | "bgPattern") {
        d.set("pose", 0.0);
    }
    d.set(key, i as f64);
    let b = Body::new(&d);
    let (hs, hy) = (b.hs as f64 * 104.0, 580.0 - b.head as f64 * 104.0);
    let at = |y: f32| 580.0 - y as f64 * 104.0;
    // the middle, half the size, turned
    let (cx, cy, s, yaw) = match key {
        "eyes" | "brows" | "mouth" => (200.0, hy + 0.10 * hs, 0.84 * hs, 0.0),
        "nose" => (200.0 + 0.12 * hs, hy + 0.14 * hs, 0.76 * hs, 0.55),
        "glasses" => (200.0, hy + 0.02 * hs, 1.10 * hs, 0.25),
        "hair" | "hairFlip" => (200.0, hy + 0.02 * hs, 1.62 * hs, 0.35),
        "hat" => (200.0, hy - 0.52 * hs, 1.78 * hs, 0.35),
        "earrings" => (200.0 - 0.62 * hs, hy + 0.18 * hs, 0.62 * hs, 0.9),
        "top" | "pattern" => (200.0, at(b.sh - 0.40 * b.h), 88.0, 0.22),
        "neck" => (200.0, at(b.sh - 0.20), 66.0, 0.15),
        "back" => (200.0, at(b.sh - 0.42), 150.0, 2.7),
        "bottom" => (200.0, at(b.hip * 0.62), 88.0, 0.35),
        "shoes" => (200.0, 580.0 - 26.0, 56.0, 0.55),
        "pose" => (200.0, 580.0 - (b.head as f64 + 1.1) * 52.0, (b.head as f64 + 1.6) * 54.0, 0.0),
        "mood" | "bgPattern" => (200.0, hy + 12.0, 160.0, 0.12),
        _ => (200.0, hy, 1.42 * hs, 0.25),
    };
    let st = State { mood: if matches!(key, "mood" | "bgPattern") { -1 } else { 0 }, yaw, backdrop: matches!(key, "mood" | "bgPattern"), ..State::new() };
    let body = !matches!(key, "eyes" | "brows" | "mouth" | "nose" | "glasses" | "earrings");
    render_view(&d, &st, (cx - s, cy - s, 2.0 * s, 2.0 * s), px, px, body, true, matches!(key, "shoes" | "bottom" | "pose"))
}
#[allow(clippy::too_many_arguments)]
fn render_view(d: &Def, st: &State, view: (f64, f64, f64, f64), pw: u32, ph: u32, body: bool, small: bool, floor: bool) -> Option<Vec<u8>> {
    let fig = build(d, st, body, small);
    let mut px = shoot(&fig, st, view, pw, ph, if pw.max(ph) < 260 { 3 } else { 2 }, false);
    // what's behind: the backdrop, the shadow on the floor
    if st.backdrop || floor {
        let mut dc = Dc::new();
        let (x, y, w, h) = view;
        let k = (pw as f64 / w).max(ph as f64 / h);
        dc.push_translate(pw as f64 / 2.0, ph as f64 / 2.0);
        dc.push_scale(k, k);
        dc.push_translate(-(x + w / 2.0), -(y + h / 2.0));
        if st.backdrop {
            backdrop(&mut dc, d);
            // light behind the character, darker corners
            let (cx, cy) = (x + w / 2.0, y + h * 0.42);
            let r = w.max(h) * 0.78;
            fe(&mut dc, radial(argb(110, 255, 255, 255), argb(0, 255, 255, 255)), cx, cy, r * 0.8, r * 0.8);
            dc.rect(Some(&Brush::Linear { from: (0.5, 0.45), to: (0.5, 1.0), stops: vec![(0.0, argb(0, 20, 10, 50)), (1.0, argb(60, 20, 10, 50))] }), None, x - 10.0, y - 10.0, w + 20.0, h + 20.0);
        }
        if floor {
            floor_shadow(&mut dc, d);
        }
        let under = svgdc::render(&dc.svg(pw, ph), pw, ph)?;
        for (o, u) in px.chunks_mut(4).zip(under.chunks(4)) {
            let (a, ua) = (o[3] as f32 / 255.0, u[3] as f32 / 255.0);
            let all = a + ua * (1.0 - a);
            if all > 0.0 {
                for i in 0..3 {
                    o[i] = ((o[i] as f32 * a + u[i] as f32 * ua * (1.0 - a)) / all + 0.5) as u8;
                }
            }
            o[3] = (all * 255.0 + 0.5) as u8;
        }
    }
    Some(px)
}
fn floor_shadow(dc: &mut Dc, d: &Def) {
    let bld = d.d("build");
    fe(dc, radial(argb(60, 20, 10, 40), argb(0, 20, 10, 40)), 206.0, 574.0, 84.0 * bld + 26.0, 19.0);
    fe(dc, radial(argb(150, 20, 10, 40), argb(0, 20, 10, 40)), 201.0, 577.0, 44.0 * bld + 14.0, 10.0);
}
/// the round profile picture: head and shoulders over the backdrop, in the character's mood
pub fn portrait(d: &Def, px: u32) -> Option<Vec<u8>> {
    render(d, &State { yaw: 0.16, head: (0.10, 0.02, 0.03), ..State::with_backdrop() }, Crop::Portrait, px, px)
}

// ---------- helpers ----------
fn fp(dc: &mut Dc, br: Brush, d: &str) {
    dc.path(Some(&br), None, d);
}
fn sp(dc: &mut Dc, br: Brush, w: f64, d: &str) {
    dc.path(None, Some(&p(br, w)), d);
}
fn fe(dc: &mut Dc, br: Brush, cx: f64, cy: f64, rx: f64, ry: f64) {
    dc.ellipse(Some(&br), None, cx, cy, rx, ry);
}
fn fr(dc: &mut Dc, br: Brush, x: f64, y: f64, w: f64, h: f64) {
    dc.rect(Some(&br), None, x, y, w, h);
}
fn fblend(x: Rgba, y: Rgba, t: f64) -> Rgba {
    let f = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t) as u8;
    Rgba(f(x.0, y.0), f(x.1, y.1), f(x.2, y.2), 255)
}
fn star(r: f64, inner: f64, points: usize) -> String {
    let mut s = String::new();
    for i in 0..points * 2 {
        let an = -std::f64::consts::PI / 2.0 + i as f64 * std::f64::consts::PI / points as f64;
        let rr = if i % 2 == 0 { r } else { r * inner };
        s += &format!("{} {},{} ", if i == 0 { "M" } else { "L" }, an.cos() * rr, an.sin() * rr);
    }
    s + "Z"
}
fn heart(s: f64) -> String {
    format!("M 0,{0} C {1},{2} {3},{4} 0,{5} C {6},{4} {7},{2} 0,{0} Z", 0.9 * s, -1.4 * s, 0.1 * s, -0.7 * s, -1.0 * s, -0.35 * s, 0.7 * s, 1.4 * s)
}

// ---------- the face ----------
/// the size of the face's picture; it covers 220 x 220 units, 100 is the head's radius, y goes down
const FACE: u32 = 1024;
fn face(d: &Def, mood: usize, blink: bool) -> Arc<Decal> {
    static KEPT: OnceLock<Mutex<HashMap<String, Arc<Decal>>>> = OnceLock::new();
    let keys = ["eyes", "eyeCol", "eyeSize", "eyeSpace", "eyeY", "eyeTilt", "mouth", "lipCol", "mouthSize", "mouthY", "extra", "skin", "beard", "beardCol", "noseY"];
    let text = d.to_text();
    let key = text.split(';').map(|kv| kv.trim_start_matches("v2|")).filter(|kv| keys.iter().any(|k| kv.split('=').next() == Some(k))).collect::<Vec<_>>().join(";") + &format!("|{}|{}", mood, blink);
    let kept = KEPT.get_or_init(Default::default);
    if let Some(f) = kept.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return f.clone();
    }
    let mut dc = Dc::new();
    let k = FACE as f64 / 220.0;
    dc.push_translate(FACE as f64 / 2.0, FACE as f64 / 2.0);
    dc.push_scale(k, k);
    marks(&mut dc, d, mood);
    eyes(&mut dc, d, mood, blink);
    mouth(&mut dc, d, mood);
    let px = svgdc::render(&dc.svg(FACE, FACE), FACE, FACE).unwrap_or_else(|| vec![0; (FACE * FACE * 4) as usize]);
    let f = Arc::new(Decal { px, n: FACE as usize });
    let mut m = kept.lock().unwrap_or_else(|e| e.into_inner());
    if m.len() > 60 {
        m.clear();
    }
    m.insert(key, f.clone());
    f
}
fn dark_skin(d: &Def, k: f64) -> Rgba {
    let s = col(d.c("skin"));
    fblend(shade(s, k), Rgba(120, 30, 40, 255), 0.18)
}
/// cheeks, freckles and what else is on the skin
fn marks(dc: &mut Dc, d: &Def, mood: usize) {
    let e = d.i("extra");
    let blush = if e == 2 { 150 } else if matches!(mood, 1 | 2) { 90 } else { 52 };
    for s in [-1.0, 1.0] {
        fe(dc, radial(argb(blush, 255, 92, 92), argb(0, 255, 92, 92)), s * 52.0, 26.0, 24.0, 17.0);
    }
    let dk = dark_skin(d, 0.62);
    match e {
        1 => {
            for (x, y, r) in [(-58.0, 16.0, 2.0), (-49.0, 21.0, 2.4), (-40.0, 16.0, 1.9), (-53.0, 28.0, 1.8), (-43.0, 27.0, 2.2), (-33.0, 22.0, 1.7)] {
                for s in [-1.0, 1.0] {
                    fe(dc, a(dk, 190), x * s, y, r, r * 0.9);
                }
            }
            for (x, y) in [(-6.0, 9.0), (7.0, 11.0), (1.0, 5.0)] {
                fe(dc, a(dk, 160), x, y, 1.6, 1.5);
            }
        }
        3 => fe(dc, bc(shade(dk, 0.5)), 31.0, 38.0, 2.8, 2.8),
        4 => {
            dc.push_translate(50.0, 24.0);
            dc.push_rotate(-18.0);
            dc.round_rect(Some(&b("#e9b888")), None, -19.0, -7.5, 38.0, 15.0, 7.5, 7.5);
            dc.round_rect(Some(&b("#f6d9b4")), None, -7.0, -7.5, 14.0, 15.0, 2.0, 2.0);
            for x in [-4.0, 0.0, 4.0] {
                for y in [-3.0, 3.0] {
                    fe(dc, b("#c9935f"), x, y, 0.9, 0.9);
                }
            }
            dc.pop();
            dc.pop();
        }
        5 => {
            for s in [-1.0, 1.0] {
                sp(dc, b("#e0344a"), 5.0, &format!("M {},17 L {},21", s * 40.0, s * 66.0));
                sp(dc, b("#ffffff"), 5.0, &format!("M {},27 L {},31", s * 40.0, s * 63.0));
            }
        }
        6 => {
            dc.push_translate(51.0, 25.0);
            dc.push_rotate(12.0);
            fp(dc, b("#d98a00"), &star(12.5, 0.5, 5));
            fp(dc, b("#ffd23f"), &star(10.5, 0.52, 5));
            dc.pop();
            dc.pop();
        }
        7 => {
            for s in [-1.0, 1.0] {
                sp(dc, a(dk, 170), 2.0, &format!("M {},30 Q {},40 {},52", s * 27.0, s * 36.0, s * 33.0));
            }
        }
        _ => {}
    }
    // stubble: a shade along the jaw, and short hairs
    if matches!(d.i("beard"), 1 | 5 | 6) {
        let c = col(d.c("beardCol"));
        for k in 0..900 {
            let (h1, h2) = ((k as f64 * 0.7548776662) % 1.0, (k as f64 * 0.5698402909) % 1.0);
            let (x, y) = ((h1 - 0.5) * 160.0, 24.0 + h2 * 72.0);
            let low = y > 36.0 + 0.0 * x - (x.abs() - 25.0).max(0.0) * 0.62;
            let lips = (x / 23.0).powi(2) + ((y - 45.0) / 9.0).powi(2) < 1.0;
            if low && !lips {
                fe(dc, a(c, 95), x, y, 0.75, 0.75);
            }
        }
    }
}

/// the outline of an eye: half its width and height, how much it's an almond (0 round), how much its outer corner rises
fn eye_path(w: f64, h: f64, almond: f64, up: f64) -> String {
    let k = 0.5523 + (0.40 - 0.5523) * almond;
    let kw = 0.5523 + (0.62 - 0.5523) * almond;
    let (iy, oy) = (h * 0.18 * almond, -h * up);
    format!(
        "M {l},{iy} C {l},{a} {b},{t} 0,{t} C {c},{t} {w},{e} {w},{oy} C {w},{f} {c},{h} 0,{h} C {b},{h} {l},{g} {l},{iy} Z",
        l = -w,
        a = iy - h * k,
        b = -w * kw,
        t = -h,
        c = w * kw,
        e = oy - h * k,
        f = oy + h * k,
        g = iy + h * k
    )
}
struct Eye {
    w: f64,
    h: f64,
    /// the white around the iris
    white: bool,
    iris: f64,
    almond: f64,
    up: f64,
    /// how far the lid comes down (0 to 1), and how much further on the outer side
    lid: f64,
    lid_out: f64,
    lashes: usize,
    line: f64,
}
const EYE: Eye = Eye { w: 15.5, h: 18.5, white: true, iris: 13.2, almond: 0.0, up: 0.0, lid: 0.0, lid_out: 0.0, lashes: 1, line: 3.6 };

fn eyes(dc: &mut Dc, d: &Def, mood: usize, blink: bool) {
    let i = d.i("eyes");
    let (size, gap, y, tilt) = (d.d("eyeSize"), d.d("eyeSpace"), d.d("eyeY"), d.d("eyeTilt"));
    let c = col(d.c("eyeCol"));
    let skin = col(d.c("skin"));
    let line = Rgba(38, 26, 36, 255);
    for (n, s) in [(0, -1.0f64), (1, 1.0)] {
        dc.push_translate(s * (37.0 + gap / 2.0), 3.0 + y);
        dc.push_scale(s * size * 1.12, size * 1.12);
        dc.push_rotate(-tilt);
        // from here +x is outwards
        let arc_up = "M -14,5 Q 0,-13 14,5";
        let happy = matches!(mood, 1) || (mood == 4 && n == 1) || (i == 9 && !matches!(mood, 3 | 7 | 8));
        if blink && !happy && mood != 2 {
            sp(dc, bc(line), 4.2, "M -14,2 Q 0,11 14,1");
            sp(dc, bc(line), 2.6, "M 11,4 L 16.5,7.5");
        } else if happy {
            sp(dc, bc(line), 5.0, arc_up);
            if matches!(i, 11 | 6) {
                sp(dc, bc(line), 2.8, "M 13,4 L 19,1");
            }
        } else if mood == 2 {
            sp(dc, bc(line), 4.8, "M 12,-9 L -9,0 L 12,9");
        } else {
            open_eye(dc, d, i, mood, s, c, skin, line);
        }
        dc.pop();
        dc.pop();
        dc.pop();
    }
}
#[allow(clippy::too_many_arguments)]
fn open_eye(dc: &mut Dc, d: &Def, i: usize, mood: usize, s: f64, c: Rgba, skin: Rgba, line: Rgba) {
    let shine = |dc: &mut Dc, r: f64, y: f64| {
        // the light is up on the viewer's left in both eyes
        fe(dc, b("#ffffff"), -s * r * 0.34, y - r * 0.42, r * 0.33, r * 0.37);
        fe(dc, a(Rgba(255, 255, 255, 255), 215), s * r * 0.36, y + r * 0.40, r * 0.15, r * 0.16);
    };
    match i {
        0 => {
            let (w, h) = if mood == 3 { (9.5, 13.0) } else { (8.0, 11.0) };
            fe(dc, Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, fblend(shade(c, 0.35), line, 0.6)), (1.0, shade(c, 0.75))] }, 0.0, 0.0, w, h);
            fe(dc, b("#ffffff"), -s * 2.6, -4.2, 2.7, 3.1);
            return;
        }
        14 => {
            fe(dc, bc(shade(c, 0.45)), 0.0, 1.2, 15.0, 15.0);
            fe(dc, bc(c), 0.0, 0.0, 15.0, 15.0);
            fe(dc, bc(shade(c, 0.78)), 0.0, 0.0, 11.0, 11.0);
            for (x, y) in [(-3.8, -3.8), (3.8, -3.8), (-3.8, 3.8), (3.8, 3.8)] {
                fe(dc, bc(shade(c, 0.25)), x, y, 1.9, 1.9);
            }
            fe(dc, a(Rgba(255, 255, 255, 255), 150), -s * 6.5, -9.5, 3.2, 2.0);
            return;
        }
        _ => {}
    }
    let mut e = match i {
        1 | 9 => EYE,
        2 => Eye { w: 18.0, h: 13.5, almond: 0.9, up: 0.12, iris: 11.6, ..EYE },
        3 => Eye { w: 18.5, h: 22.5, iris: 16.8, ..EYE },
        4 => Eye { w: 18.0, h: 21.5, iris: 16.8, lashes: 2, ..EYE },
        5 => Eye { lid: 0.46, lid_out: 0.05, ..EYE },
        6 => Eye { w: 18.5, h: 14.5, almond: 1.0, up: 0.42, iris: 12.0, lashes: 1, line: 4.2, ..EYE },
        7 => Eye { w: 18.0, h: 19.0, iris: 9.0, line: 2.8, ..EYE },
        8 => Eye { w: 17.5, h: 9.0, almond: 0.8, up: 0.08, iris: 10.0, ..EYE },
        10 | 15 => Eye { w: 17.5, h: 19.5, iris: 15.5, ..EYE },
        11 => Eye { w: 16.5, h: 19.0, iris: 14.0, lashes: 4, line: 4.4, ..EYE },
        12 => Eye { w: 17.0, h: 15.5, almond: 0.6, up: -0.30, iris: 12.4, lid: 0.12, lid_out: 0.28, ..EYE },
        13 => Eye { w: 18.5, h: 12.0, almond: 1.0, up: 0.40, iris: 11.0, lid: 0.18, lid_out: -0.12, line: 4.6, ..EYE },
        _ => EYE,
    };
    match mood {
        3 => {
            e.h *= 1.12;
            e.w *= 1.06;
            e.iris *= 0.80;
            e.lid = 0.0;
        }
        5 => e.lid = e.lid.max(0.34),
        6 => e.lid = e.lid.max(0.58),
        7 => {
            e.lid = e.lid.max(0.20);
            e.lid_out = -0.42;
        }
        8 => {
            e.lid = e.lid.max(0.14);
            e.lid_out = 0.32;
        }
        _ => {}
    }
    let shape = eye_path(e.w, e.h, e.almond, e.up);
    // a soft shade around it, so it sits in the face
    fe(dc, radial(Rgba(90, 30, 40, 46), Rgba(90, 30, 40, 0)), 0.0, -1.0, e.w * 1.5, e.h * 1.35);
    fp(dc, b("#ffffff"), &shape);
    dc.push_clip(&Geo::Path(shape.clone()));
    if e.white {
        fr(dc, Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, argb(120, 90, 80, 130)), (0.42, argb(12, 150, 150, 190)), (1.0, argb(0, 255, 255, 255))] }, -e.w, -e.h, e.w * 2.0, e.h * 2.0);
    }
    // the iris: dark at the top, lit from below, a darker edge
    let (r, iy) = (e.iris, e.h * 0.06);
    let ry = if e.h > e.w { r * 1.12 } else { r };
    let ix = -r * 0.06;
    fe(dc, bc(fblend(shade(c, 0.35), line, 0.45)), ix, iy, r, ry);
    let bright = fblend(c, Rgba(255, 255, 255, 255), 0.34);
    fe(dc, Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, shade(c, 0.42)), (0.45, c), (1.0, bright)] }, ix, iy, r * 0.88, ry * 0.88);
    match i {
        6 => fe(dc, bc(Rgba(18, 12, 22, 255)), ix, iy, r * 0.20, ry * 0.72),
        10 => {
            dc.push_translate(ix, iy);
            fp(dc, b("#fff3b0"), &star(r * 0.62, 0.5, 5));
            dc.pop();
        }
        15 => {
            dc.push_translate(ix, iy);
            fp(dc, b("#ff4d7a"), &heart(r * 0.60));
            dc.pop();
        }
        _ => {
            fe(dc, bc(Rgba(18, 12, 22, 255)), ix, iy - ry * 0.02, r * 0.50, ry * 0.52);
            // a glow at the bottom of the iris
            fe(dc, radial(argb(150, 255, 255, 255), argb(0, 255, 255, 255)), ix, iy + ry * 0.62, r * 0.62, ry * 0.34);
        }
    }
    // the lid's shadow over the eye
    fr(dc, Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, argb(120, 20, 10, 30)), (1.0, argb(0, 20, 10, 30))] }, -e.w, -e.h + 2.0 * e.h * e.lid, e.w * 2.0, e.h * 0.62);
    if i == 4 {
        fp(dc, b("#ffffff"), &format!("M {0},{1} m 0,-7.6 Q 0.9,-0.9 7.6,0 Q 0.9,0.9 0,7.6 Q -0.9,0.9 -7.6,0 Q -0.9,-0.9 0,-7.6 Z", 0, 0).replace("M 0,0 m 0,-7.6", &format!("M {0},-7.6", 0)));
    }
    shine(dc, r, iy);
    if e.lid > 0.0 {
        let (yi, yo) = (-e.h + 2.0 * e.h * e.lid, -e.h + 2.0 * e.h * (e.lid + e.lid_out).max(0.0));
        let lid = fblend(shade(skin, 0.90), Rgba(190, 90, 90, 255), 0.08);
        fp(dc, bc(lid), &format!("M {0},{1} L {2},{1} L {2},{3} Q 0,{4} {0},{5} Z", -e.w - 3.0, -e.h - 4.0, e.w + 3.0, yo, (yi + yo) / 2.0 - 2.0, yi));
        sp(dc, bc(line), e.line, &format!("M {0},{1} Q 0,{2} {3},{4}", -e.w - 1.0, yi, (yi + yo) / 2.0 - 2.0, e.w + 1.0, yo));
    }
    dc.pop();
    // the line of the lashes: thin inside, thick outside
    let (iy0, oy0) = (e.h * 0.18 * e.almond, -e.h * e.up);
    if e.lid <= 0.0 || e.lid_out < -0.1 {
        let k = 1.0 + e.line / e.h;
        let out = eye_path(e.w + e.line * 0.45, e.h * k, e.almond, e.up);
        // the band between two outlines, only its upper part
        dc.push_clip(&Geo::Path(format!("M {0},{1} L {2},{1} L {2},{3} L 0,{4} L {0},{5} Z", -e.w - 9.0, -e.h - 12.0, e.w + 9.0, oy0 + e.h * 0.12, -e.h * 0.12, iy0 - e.h * 0.32)));
        let body = format!("{} {}", out, shape);
        dc.raw(&format!("<path fill-rule=\"evenodd\" fill=\"rgb({},{},{})\" d=\"{}\"/>", line.0, line.1, line.2, body));
        dc.pop();
    }
    // a faint line under
    sp(dc, a(dark_skin(d, 0.55), 110), 1.5, &format!("M {},{} Q {},{} {},{}", -e.w * 0.45, e.h * 1.0, e.w * 0.2, e.h * 1.16, e.w * 0.78, e.h * 0.68));
    if e.lashes == 1 {
        // one swept corner
        let (w, h) = (e.w, e.h);
        fp(dc, bc(line), &format!("M {},{} Q {},{} {},{} Q {},{} {},{} Z", w * 0.72, oy0 - h * 0.66, w * 1.04, oy0 - h * 0.46, w + 4.4, oy0 - h * 0.42, w + 1.6, oy0 - h * 0.16, w * 0.99, oy0 + h * 0.06));
    }
    for k in 0..if e.lashes == 1 { 0 } else { e.lashes } {
        let t = k as f64 / 3.0;
        let (x, y) = (e.w * (0.98 - 0.26 * t), oy0 - e.h * (0.16 + 0.52 * t));
        let l = 7.2;
        sp(dc, bc(line), 2.5, &format!("M {},{} q {},{} {},{}", x, y, l * 0.6, -l * 0.12 - t * 1.5, l, -l * (0.42 + 0.35 * t)));
    }
    // a fold over the lid
    sp(dc, a(dark_skin(d, 0.60), 120), 1.6, &format!("M {},{} Q {},{} {},{}", -e.w * 0.62, -e.h * 0.98 - 5.0, e.w * 0.1, -e.h - 9.5, e.w * 0.86, oy0 - e.h * 0.62 - 5.5));
}

fn mouth(dc: &mut Dc, d: &Def, mood: usize) {
    let i = match mood {
        1 => 1,
        2 => 3,
        3 => 5,
        4 => 2,
        5 => 7,
        6 => 4,
        7 | 8 => 10,
        _ => d.i("mouth"),
    };
    let lip = col(d.c("lipCol"));
    let skin = col(d.c("skin"));
    // on dark skin a dark line needs to be a little lighter to show
    let dark = (skin.0 as u32 + skin.1 as u32 + skin.2 as u32) < 300;
    let line = if dark { fblend(shade(lip, 0.55), Rgba(20, 6, 10, 255), 0.45) } else { fblend(shade(lip, 0.62), Rgba(60, 20, 30, 255), 0.3) };
    let s = d.d("mouthSize");
    dc.push_translate(0.0, 46.0 + d.d("mouthY"));
    dc.push_scale(s, s);
    let inside = Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, Rgba(70, 12, 26, 255)), (1.0, Rgba(140, 30, 48, 255))] };
    let tongue = || Brush::Linear { from: (0.5, 0.0), to: (0.5, 1.0), stops: vec![(0.0, Rgba(240, 120, 130, 255)), (1.0, Rgba(214, 78, 96, 255))] };
    let open = |dc: &mut Dc, shape: &str, teeth: f64, tongue_y: f64| {
        fp(dc, inside.clone(), shape);
        dc.push_clip(&Geo::Path(shape.to_string()));
        if tongue_y < 50.0 {
            fe(dc, tongue(), 0.0, tongue_y, 11.5, 8.5);
        }
        if teeth > 0.0 {
            fr(dc, b("#ffffff"), -40.0, -20.0, 80.0, 20.0 + teeth);
            fr(dc, a(Rgba(120, 90, 120, 255), 60), -40.0, teeth - 1.4, 80.0, 1.4);
        }
        dc.pop();
        sp(dc, bc(line), 2.4, shape);
    };
    let under = |dc: &mut Dc, y: f64, w: f64| fe(dc, radial(argb(60, 255, 255, 255), argb(0, 255, 255, 255)), 0.0, y, w, 3.0);
    match i {
        0 => {
            sp(dc, bc(line), 3.8, "M -15,-3 Q 0,10 15,-3");
            under(dc, 9.0, 11.0);
        }
        1 => open(dc, "M -19,-6 Q 0,-1 19,-6 C 18,11 9,17 0,17 C -9,17 -18,11 -19,-6 Z", 3.4, 15.5),
        2 => {
            let g = "M -19,-6 Q 0,-1 19,-6 C 18,6 10,11 0,11 C -10,11 -18,6 -19,-6 Z";
            fp(dc, b("#ffffff"), g);
            dc.push_clip(&Geo::Path(g.into()));
            for x in [-12.5, -6.2, 0.0, 6.2, 12.5] {
                sp(dc, a(Rgba(150, 130, 160, 255), 90), 0.9, &format!("M {0},-8 L {0},12", x));
            }
            sp(dc, a(Rgba(150, 130, 160, 255), 120), 1.0, "M -20,3 Q 0,7 20,3");
            dc.pop();
            sp(dc, bc(line), 2.8, g);
        }
        3 => open(dc, "M -21,-9 Q 0,-4 21,-9 C 21,12 11,22 0,22 C -11,22 -21,12 -21,-9 Z", 1.6, 18.5),
        4 => sp(dc, bc(line), 4.0, "M -6,0 Q 0,4 6,0"),
        5 => {
            open(dc, "M 0,-9 C 7,-9 9,-3 9,2 C 9,9 5,13 0,13 C -5,13 -9,9 -9,2 C -9,-3 -7,-9 0,-9 Z", 0.0, 13.0);
        }
        6 => sp(dc, bc(line), 3.8, "M -12,0 L 12,0"),
        7 => {
            sp(dc, bc(line), 3.8, "M -12,2 Q 4,6 16,-6");
            sp(dc, a(line, 120), 2.0, "M 18,-10 Q 21,-6 19,-2");
        }
        8 => sp(dc, bc(line), 3.6, "M -14,-2 Q -12,7 -6,6 Q -1,5 0,-2 Q 1,5 6,6 Q 12,7 14,-2"),
        9 => {
            let t = "M -7,1 L 7,1 L 7,9 C 7,18 -7,18 -7,9 Z";
            sp(dc, bc(line), 2.2, t);
            fp(dc, tongue(), t);
            sp(dc, a(Rgba(150, 40, 60, 255), 130), 1.4, "M 0,3 L 0,11");
            sp(dc, bc(line), 3.8, "M -17,-4 Q 0,7 17,-4");
        }
        10 => sp(dc, bc(line), 3.8, "M -13,5 Q 0,-7 13,5"),
        11 | 13 => {
            // lips with a shape
            let k = if i == 13 { 0.72 } else { 1.0 };
            dc.push_scale(k, if i == 13 { 1.12 } else { 1.0 });
            fp(dc, bc(shade(lip, 0.92)), "M -14,1 C -9,-4 -5,-7.5 -2.5,-7 Q 0,-5.4 2.5,-7 C 5,-7.5 9,-4 14,1 Q 0,3.5 -14,1 Z");
            fp(dc, bc(fblend(lip, Rgba(255, 170, 170, 255), 0.16)), "M -14,1 Q 0,3.5 14,1 C 9,9 5,10.5 0,10.5 C -5,10.5 -9,9 -14,1 Z");
            sp(dc, bc(line), 1.8, "M -14,1 Q 0,3.6 14,1");
            fe(dc, a(Rgba(255, 255, 255, 255), 120), -4.0, 6.0, 3.6, 1.5);
            dc.pop();
        }
        12 => {
            sp(dc, bc(line), 3.8, "M -15,-3 Q 0,10 15,-3");
            fp(dc, b("#ffffff"), "M 5,2.6 L 11.5,0.4 L 9.4,9.6 Z");
            sp(dc, bc(line), 1.2, "M 5,2.6 L 9.4,9.6 L 11.5,0.4");
        }
        _ => {}
    }
    dc.pop();
    dc.pop();
}

// ---------- backdrop ----------
fn backdrop(dc: &mut Dc, d: &Def) {
    let c = col(d.c("bgCol"));
    fr(dc, bc(c), -200.0, -200.0, W + 400.0, H + 400.0);
    let sum = c.0 as u32 + c.1 as u32 + c.2 as u32;
    let mark = bc(shade(c, if sum > 380 { 0.86 } else { 1.25 }));
    match d.i("bgPattern") {
        1 => {
            for y in (-200..800).step_by(40) {
                for x in (-200..600).step_by(40) {
                    fe(dc, mark.clone(), (x + (y / 40 % 2) * 20) as f64, y as f64, 6.0, 6.0);
                }
            }
        }
        2 => {
            for x in (-400..800).step_by(48) {
                fp(dc, mark.clone(), &format!("M {0},-200 L {1},-200 L {2},800 L {3},800 Z", x, x + 22, x + 22 - 500, x - 500));
            }
        }
        3 => {
            for y in (-200..800).step_by(70) {
                for x in (-200..600).step_by(70) {
                    dc.push_translate((x + (y / 70 % 2) * 35) as f64, y as f64);
                    fp(dc, mark.clone(), &star(14.0, 0.45, 5));
                    dc.pop();
                }
            }
        }
        4 => {
            for i in 0..16 {
                dc.push_translate(200.0, 220.0);
                dc.push_rotate(i as f64 * 22.5);
                if i % 2 == 0 {
                    fp(dc, mark.clone(), "M 0,0 L -90,-700 L 90,-700 Z");
                }
                dc.pop();
                dc.pop();
            }
        }
        5 => {
            for y in (-200..800).step_by(40) {
                for x in (-200..600).step_by(40) {
                    if ((x + y) / 40) % 2 == 0 {
                        fr(dc, mark.clone(), x as f64, y as f64, 40.0, 40.0);
                    }
                }
            }
        }
        _ => {}
    }
}


#[cfg(test)]
mod tests {
    #[test]
    fn draws() {
        for seed in 0..12 {
            let d = crate::avatar::Def::random(seed);
            let px = super::portrait(&d, 96).expect("renders");
            assert!(px.chunks(4).filter(|c| c[3] > 0).count() > 96 * 96 / 2, "seed {} mostly empty", seed);
            let full = super::render(&d, &super::State::new(), super::Crop::Full, 100, 140).expect("renders full");
            assert!(full.chunks(4).filter(|c| c[3] > 0).count() > 800);
        }
    }
    /// every choice of every part gives a picture, and a different one from the first choice
    #[test]
    fn every_choice() {
        let d = crate::avatar::Def::default();
        for it in crate::avatar::tabs().iter().flat_map(|t| &t.items).filter(|i| i.kind == crate::avatar::Kind::Part && i.key != "style") {
            let first = super::part_picture(&d, it.key, 0, 72).expect("renders");
            for i in 0..it.names.len() {
                let px = super::part_picture(&d, it.key, i, 72).expect("renders");
                assert!(px.chunks(4).filter(|c| c[3] > 0).count() > 500, "{} {} mostly empty", it.key, it.names[i]);
                assert!(i == 0 || px != first, "{} {} looks like {}", it.key, it.names[i], it.names[0]);
            }
        }
    }
}
