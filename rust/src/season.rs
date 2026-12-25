// The seasons on Home (Seasons.cs), as on a console that dresses up for the time of year: something drifts down over
// Home (behind the games), and in winter and at Halloween the interface sounds get a little extra.
//   winter      1 December to 6 January    snow; a sleigh bell in the open and pick sounds
//   new year    31 December and 1 January  confetti
//   spring      March to May               pink blossom petals
//   summer      July and August            fireflies
//   autumn      October and November       falling leaves
//   halloween   25 to 31 October           leaves in orange and purple; a low, spooky note when something opens
// Settings Seasons=off turns it off; Motion=reduced keeps the things still. -season <name> tests one.
use crate::data::settings;
use crate::sound::{bell, Sfx};
use chrono::Datelike;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
use std::sync::OnceLock;

static TEST: OnceLock<String> = OnceLock::new();
pub fn set_test(s: &str) {
    let _ = TEST.set(s.to_lowercase());
}

/// the season now, or None when it's switched off
pub fn now() -> Option<&'static str> {
    if let Some(t) = TEST.get() {
        return ["winter", "newyear", "spring", "summer", "autumn", "halloween"].into_iter().find(|x| x == t);
    }
    if settings::get("Seasons") == "off" {
        return None;
    }
    let d = chrono::Local::now();
    let (m, day) = (d.month(), d.day());
    if (m == 12 && day == 31) || (m == 1 && day == 1) {
        Some("newyear")
    } else if m == 12 || (m == 1 && day <= 6) {
        Some("winter")
    } else if m == 10 && day >= 25 {
        Some("halloween")
    } else if m == 10 || m == 11 {
        Some("autumn")
    } else if (3..=5).contains(&m) {
        Some("spring")
    } else if m == 7 || m == 8 {
        Some("summer")
    } else {
        None
    }
}

/// the seasonal extra in an interface sound
pub fn dress(s: Sfx, b: &mut [f32]) {
    let Some(now) = now() else { return };
    if now == "winter" && (s == Sfx::Open || s == Sfx::Select) {
        for (at, f) in [(0, 3520.0), (18, 3730.0), (36, 3322.0), (54, 3951.0)] {
            bell(b, at, f, 0.07, 60.0, 0.6);
        }
    }
    if now == "halloween" && s == Sfx::Open {
        bell(b, 0, 98.0, 0.18, 260.0, 0.05);
        bell(b, 40, 103.8, 0.12, 260.0, 0.05);
    }
}

/// a small fixed random generator, so each thing keeps its own path from frame to frame
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) | 1)
    }
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn n(&mut self, max: usize) -> usize {
        ((self.f() * max as f32) as usize).min(max.saturating_sub(1))
    }
}
fn hexc(s: &str) -> Color32 {
    crate::theme::hex(s)
}
fn wave(t: f32, period: f32) -> f32 {
    // a sine going 0..1..0 over a period, as an auto-reversing eased animation does
    0.5 - 0.5 * (t / period * std::f32::consts::TAU).cos()
}

/// the seasonal things drifting over Home, behind the games
pub fn paint(p: &egui::Painter, area: Rect, time: f64, calm: bool) {
    let Some(now) = now() else { return };
    let (w, h) = (area.width(), area.height());
    let count = match now {
        "summer" => 26,
        "newyear" => 70,
        _ => 48,
    };
    let t = time as f32;
    for i in 0..count {
        let mut r = Rng::new(i as u64 * 7919 + 17);
        let x0 = r.f() * w;
        let y0 = r.f() * h;
        let rot0 = r.f() * std::f32::consts::TAU;
        if now == "summer" {
            let size = 4.0 + r.f() * 3.0;
            let (px, py, glow) = if calm {
                (x0, y0, 0.8)
            } else {
                let px_ = 6.0 + r.n(8) as f32;
                let py_ = 7.0 + r.n(9) as f32;
                let (ya, yb) = (h * 0.3 + r.f() * h * 0.6, h * 0.2 + r.f() * h * 0.7);
                let gp = 1.5 + r.f() * 2.0;
                let off = r.f() * 3.0;
                (x0 - 60.0 + 120.0 * wave(t, px_ * 2.0), ya + (yb - ya) * wave(t, py_ * 2.0), 0.1 + 0.9 * wave((t - off).max(0.0), gp * 2.0))
            };
            let c = area.min + Vec2::new(px, py);
            for k in 1..6 {
                p.circle_filled(c, size / 2.0 + k as f32 * 2.2, Color32::from_rgba_unmultiplied(255, 220, 90, (glow * 30.0 / k as f32) as u8));
            }
            p.circle_filled(c, size / 2.0, Color32::from_rgba_unmultiplied(255, 236, 140, (glow * 255.0) as u8));
            continue;
        }
        let secs = match now {
            "winter" => 14.0,
            "newyear" => 9.0,
            _ => 16.0,
        } + r.f() * 10.0;
        let start = r.f() * secs;
        let sway_amp = (30 + r.n(30)) as f32;
        let sway_p = 3.0 + r.f() * 3.0;
        let spin = (4.0 + r.f() * 6.0) * if r.n(2) == 0 { 1.0 } else { -1.0 };
        let (x, y, rot) = if calm {
            (x0, y0, rot0)
        } else {
            let fall = ((t + start) % secs) / secs;
            (x0 - sway_amp + 2.0 * sway_amp * wave(t, sway_p * 2.0), -30.0 + fall * (h + 60.0), rot0 + t / spin * std::f32::consts::TAU)
        };
        let c = area.min + Vec2::new(x, y);
        match now {
            "winter" => {
                let size = 3.0 + r.f() * 6.0;
                let a = 140 + r.n(90) as u8;
                p.circle_filled(c, size / 2.0, Color32::from_rgba_unmultiplied(255, 255, 255, a));
            }
            "spring" => {
                let size = 8.0 + r.f() * 8.0;
                let col = Color32::from_rgba_unmultiplied(255, 170 + r.n(35) as u8, 200 + r.n(25) as u8, 200);
                petal(p, c, size, size * 0.6, rot, col);
            }
            "newyear" => {
                let size = 6.0 + r.f() * 6.0;
                let cols = ["#ff6ec7", "#ffc94d", "#6fb4ff", "#7fe3d6", "#c49cff", "#ff8a1c"];
                let col = hexc(cols[r.n(cols.len())]);
                quad(p, c, size, size * 0.45, rot, col);
            }
            _ => {
                let size = 10.0 + r.f() * 10.0;
                let cols: [&str; 4] = if now == "halloween" { ["#ff8a1c", "#c24d00", "#7b4ce0", "#3d1f6e"] } else { ["#c24d00", "#e8a51c", "#9c5a3c", "#d8323c"] };
                let col = hexc(cols[r.n(4)]).gamma_multiply(0.85);
                leaf(p, c, size, size * 0.6, rot, col);
            }
        }
    }
}
fn rotp(c: Pos2, v: Vec2, rot: f32) -> Pos2 {
    let (s, co) = rot.sin_cos();
    c + Vec2::new(v.x * co - v.y * s, v.x * s + v.y * co)
}
fn quad(p: &egui::Painter, c: Pos2, w: f32, h: f32, rot: f32, col: Color32) {
    let pts = [(-w / 2.0, -h / 2.0), (w / 2.0, -h / 2.0), (w / 2.0, h / 2.0), (-w / 2.0, h / 2.0)].map(|(x, y)| rotp(c, Vec2::new(x, y), rot)).to_vec();
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}
fn petal(p: &egui::Painter, c: Pos2, w: f32, h: f32, rot: f32, col: Color32) {
    let pts: Vec<Pos2> = (0..14).map(|k| {
        let a = k as f32 / 14.0 * std::f32::consts::TAU;
        rotp(c, Vec2::new(a.cos() * w / 2.0, a.sin() * h / 2.0), rot)
    }).collect();
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}
/// "M 0,5 C 3,0 8,0 10,5 C 8,10 3,10 0,5 Z": a pointed oval
fn leaf(p: &egui::Painter, c: Pos2, w: f32, h: f32, rot: f32, col: Color32) {
    let mut pts = vec![];
    for k in 0..=10 {
        let t = k as f32 / 10.0;
        let x = t;
        let y = 0.5 - (t * std::f32::consts::PI).sin() * 0.42;
        pts.push((x, y));
    }
    for k in 1..10 {
        let t = 1.0 - k as f32 / 10.0;
        pts.push((t, 0.5 + (t * std::f32::consts::PI).sin() * 0.42));
    }
    let pts = pts.into_iter().map(|(x, y)| rotp(c, Vec2::new((x - 0.5) * w, (y - 0.5) * h), rot)).collect();
    p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}
