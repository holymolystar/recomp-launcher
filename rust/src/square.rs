// The plaza's square, in 3D: paving in rings, a fountain, a trampoline, lamps, benches, hedges, trees, houses and
// hills, by day, at dusk and at night, with snow in winter. It's worked out once (rays walked through the shapes of
// mesh3.rs, on the processor, in the same light as the characters) and kept as a picture in cache\plaza. The camera here
// also says where a place on the square is on the screen, so the characters stand in it.
use crate::light3::{enc, step};
use crate::mesh3::{ball, block, egg, join, ring_y, spread, stick, V};
use std::path::PathBuf;

pub const W: usize = 2400;
pub const H: usize = 1080;
/// the camera: where it is, how far down it looks, and half its view (tangents)
pub const EYE: V = V(0.0, 8.6, 27.0);
pub const DOWN: f32 = 0.2045;
const HALF: f32 = 0.3443;
/// the fountain and the trampoline: middle and how far out they reach
pub const FOUNTAIN: (f32, f32, f32) = (0.0, -4.6, 2.75);
pub const TRAMP: (f32, f32, f32) = (7.4, 0.6, 2.0);
pub const TRAMP_Y: f32 = 0.88;
/// how far the square goes, for the ones walking on it
pub const EDGE: f32 = 11.2;
pub const FRONT: f32 = 8.6;

/// a place in the world on the picture: (across, up) in half picture heights from its middle, and how deep
pub fn seen(p: V) -> (f32, f32, f32) {
    let q = p - EYE;
    let (s, c) = DOWN.sin_cos();
    let deep = -q.2 * c - q.1 * s;
    let up = q.1 * c - q.2 * s;
    let d = deep.max(0.1);
    (q.0 / d / HALF, up / d / HALF, deep)
}
/// how big one measure is that deep, in half picture heights
pub fn big(deep: f32) -> f32 {
    1.0 / deep.max(0.1) / HALF
}
/// the way a point of the picture looks
pub fn ray(x: f32, y: f32) -> V {
    let (s, c) = DOWN.sin_cos();
    let (x, y) = (x * HALF, y * HALF);
    V(x, y * c - s, -c - y * s).norm()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hour {
    Day,
    Dusk,
    Night,
}
impl Hour {
    pub fn now() -> Hour {
        use chrono::{Datelike, Timelike};
        let n = chrono::Local::now();
        let h = n.hour() as f32 + n.minute() as f32 / 60.0;
        // the days are shorter in winter
        let far = ((n.ordinal() as f32 - 172.0) / 365.0 * std::f32::consts::TAU).cos();
        let (up, down) = (7.0 - 1.3 * far, 18.4 + 2.2 * far);
        if h > up + 0.8 && h < down - 0.6 {
            Hour::Day
        } else if h < up - 0.5 || h > down + 0.9 {
            Hour::Night
        } else {
            Hour::Dusk
        }
    }
    /// how the characters look in this light
    pub fn tint(self) -> [u8; 3] {
        match self {
            Hour::Day => [255, 255, 255],
            Hour::Dusk => [255, 226, 214],
            Hour::Night => [176, 184, 226],
        }
    }
}
struct Light {
    sun: V,
    col: [f32; 3],
    sky: [f32; 3],
    ground: [f32; 3],
    top: [f32; 3],
    low: [f32; 3],
    lamps: f32,
}
fn light(h: Hour) -> Light {
    match h {
        Hour::Day => Light { sun: V(-0.52, 0.66, 0.42).norm(), col: [1.16, 1.03, 0.84], sky: [0.42, 0.50, 0.64], ground: [0.22, 0.20, 0.17], top: [0.13, 0.37, 0.80], low: [0.62, 0.80, 0.95], lamps: 0.0 },
        Hour::Dusk => Light { sun: V(-0.80, 0.34, 0.36).norm(), col: [1.12, 0.56, 0.30], sky: [0.36, 0.31, 0.46], ground: [0.20, 0.14, 0.13], top: [0.16, 0.16, 0.40], low: [0.96, 0.50, 0.36], lamps: 0.75 },
        Hour::Night => Light { sun: V(0.45, 0.70, 0.40).norm(), col: [0.15, 0.20, 0.36], sky: [0.09, 0.115, 0.21], ground: [0.04, 0.04, 0.06], top: [0.012, 0.020, 0.065], low: [0.055, 0.085, 0.19], lamps: 1.0 },
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum M {
    Stone,
    Water,
    Wood,
    Bark,
    Leaf(u8),
    Metal,
    Glow,
    Pad,
    Mat,
    Wall(u8),
    Roof(u8),
    Hill,
}
#[derive(Clone, Copy)]
enum What {
    Fountain,
    Tramp,
    Lamp,
    Bench(f32),
    Hedge(f32),
    Tree(f32, u8),
    Fir(f32),
    House(f32, f32, u8),
    Hill(V),
}
/// a thing and the ball it fits in
struct Thing {
    at: V,
    mid: V,
    r: f32,
    what: What,
}
const LAMPS: [(f32, f32); 6] = [(-12.6, -2.2), (-9.6, -8.6), (-3.8, -12.4), (3.8, -12.4), (9.6, -8.6), (12.6, -2.2)];

fn things() -> Vec<Thing> {
    let mut l = vec![];
    let mut add = |at: V, mid: V, r: f32, what: What| l.push(Thing { at, mid: at + mid, r, what });
    add(V(FOUNTAIN.0, 0.0, FOUNTAIN.1), V(0.0, 1.4, 0.0), 3.35, What::Fountain);
    add(V(TRAMP.0, 0.0, TRAMP.1), V(0.0, 0.5, 0.0), 2.25, What::Tramp);
    for (x, z) in LAMPS {
        add(V(x, 0.0, z), V(0.0, 2.6, 0.0), 2.9, What::Lamp);
    }
    for (x, z, t) in [(-6.9, -10.9, 0.55), (6.9, -10.9, -0.55), (-11.7, -5.6, 1.15), (11.7, -5.6, -1.15)] {
        add(V(x, 0.0, z), V(0.0, 0.7, 0.0), 1.7, What::Bench(t));
    }
    // the hedge in pieces along its ring, open in the middle for the path
    for k in 0..26 {
        let a = 182.0 + k as f32 * 7.04;
        if (a - 270.0).abs() < 9.0 {
            continue;
        }
        let a = a.to_radians();
        add(V(a.cos() * 15.0, 0.0, a.sin() * 14.2), V(0.0, 0.7, 0.0), 1.75, What::Hedge(a));
    }
    for (k, (x, z, s)) in [(-17.5, -7.0, 1.0), (-14.8, -14.5, 1.15), (-9.0, -18.5, 1.0), (8.6, -18.2, 1.1), (14.6, -15.0, 1.0), (17.8, -7.6, 1.15), (-23.5, -12.5, 1.25), (23.8, -13.5, 1.2), (-21.0, -1.0, 1.1), (21.2, -0.5, 1.05), (-27.5, -5.0, 1.2), (28.0, -5.5, 1.25)].into_iter().enumerate() {
        let c = V(x, 0.0, z);
        if k % 4 == 1 {
            add(c, V(0.0, 3.6 * s, 0.0), 4.1 * s, What::Fir(s));
        } else {
            add(c, V(0.0, 3.7 * s, 0.0), 4.0 * s, What::Tree(s, (k % 3) as u8));
        }
    }
    for (k, (x, z, w, h)) in [(-20.0, -29.0, 3.3, 5.2), (-11.6, -31.0, 3.0, 6.6), (-4.6, -34.0, 2.7, 5.2), (4.9, -34.0, 2.9, 6.4), (12.4, -31.0, 3.1, 5.0), (20.6, -29.0, 3.2, 6.4), (-29.5, -27.0, 3.4, 6.0), (30.0, -27.0, 3.3, 5.0), (-39.0, -26.0, 3.3, 5.4), (39.5, -26.0, 3.4, 6.2)].into_iter().enumerate() {
        add(V(x, 0.0, z), V(0.0, h * 0.6, 0.0), (w * w * 2.4 + h * h * 0.75f32).sqrt() + 1.0, What::House(w, h, k as u8));
    }
    for (x, z, r) in [(-44.0, -92.0, V(42.0, 15.0, 20.0)), (12.0, -104.0, V(52.0, 19.0, 20.0)), (62.0, -90.0, V(38.0, 13.5, 20.0)), (-90.0, -96.0, V(40.0, 18.0, 20.0)), (104.0, -98.0, V(40.0, 17.0, 20.0))] {
        add(V(x, 0.0, z), V::default(), r.0, What::Hill(r));
    }
    l
}
/// a round plate or wall: across, up and how round its edges are
fn cyl(p: V, y: f32, r: f32, half: f32, round: f32) -> f32 {
    let (a, b) = (p.0.hypot(p.2) - r + round, (p.1 - y).abs() - half + round);
    a.max(b).min(0.0) + a.max(0.0).hypot(b.max(0.0)) - round
}
fn spun(p: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    V(p.0 * c - p.2 * s, p.1, p.0 * s + p.2 * c)
}
fn least(a: (f32, M), b: (f32, M)) -> (f32, M) {
    if b.0 < a.0 { b } else { a }
}
fn shape(t: &Thing, p: V) -> (f32, M) {
    let q = p - t.at;
    match t.what {
        What::Fountain => {
            let r = q.0.hypot(q.2);
            let wall = {
                let (a, b) = ((r - 2.32).abs() - 0.10, (q.1 - 0.42).abs() - 0.30);
                a.max(b).min(0.0) + a.max(0.0).hypot(b.max(0.0)) - 0.12
            };
            let lip = ring_y(q, V(0.0, 0.84, 0.0), 2.34, 0.15);
            let foot = cyl(q, 0.1, 2.72, 0.1, 0.05);
            let stem = stick(q, V(0.0, 0.3, 0.0), V(0.0, 2.1, 0.0), 0.42, 0.20);
            let knot = ring_y(q, V(0.0, 1.25, 0.0), 0.24, 0.13);
            let bowl = {
                let out = egg(q, V(0.0, 2.62, 0.0), V(1.30, 0.62, 1.30));
                let inn = egg(q, V(0.0, 2.68, 0.0), V(1.14, 0.50, 1.14));
                out.max(q.1 - 2.60).max(-inn)
            };
            let tip = join(stick(q, V(0.0, 2.1, 0.0), V(0.0, 2.95, 0.0), 0.15, 0.10), ball(q, V(0.0, 3.05, 0.0), 0.2), 0.06);
            let s = join(wall, lip, 0.05).min(foot).min(join(join(stem, knot, 0.08), bowl, 0.12)).min(tip);
            let water = cyl(q, 0.35, 2.28, 0.28, 0.01).min(cyl(q, 2.44, 1.08, 0.05, 0.01));
            least((s, M::Stone), (water, M::Water))
        }
        What::Tramp => {
            let pad = {
                let (a, b) = ((q.0.hypot(q.2) - 1.74).abs() - 0.14, (q.1 - TRAMP_Y).abs() - 0.02);
                a.max(b).min(0.0) + a.max(0.0).hypot(b.max(0.0)) - 0.09
            };
            let mat = cyl(q, TRAMP_Y - 0.03, 1.64, 0.03, 0.01);
            let a = q.2.atan2(q.0);
            let n = std::f32::consts::TAU / 6.0;
            let k = (a / n).round() * n;
            let leg = spun(q, k);
            let legs = stick(leg, V(1.72, 0.0, 0.0), V(1.72, 0.85, 0.0), 0.07, 0.07).min(ball(leg, V(1.72, 0.05, 0.0), 0.12));
            least(least((pad, M::Pad), (mat, M::Mat)), (legs, M::Metal))
        }
        What::Lamp => {
            let post = join(stick(q, V(0.0, 0.0, 0.0), V(0.0, 4.3, 0.0), 0.10, 0.06), join(cyl(q, 0.15, 0.24, 0.15, 0.06), ball(q, V(0.0, 0.5, 0.0), 0.15), 0.1), 0.12);
            let cap = egg(q, V(0.0, 5.02, 0.0), V(0.34, 0.13, 0.34)).min(ball(q, V(0.0, 5.16, 0.0), 0.08)).min(cyl(q, 4.36, 0.2, 0.05, 0.03));
            least((post.min(cap), M::Metal), (egg(q, V(0.0, 4.70, 0.0), V(0.28, 0.33, 0.28)), M::Glow))
        }
        What::Bench(a) => {
            let q = spun(q, a);
            let wood = [(0.62, 0.30), (0.62, 0.02), (0.62, -0.26)].iter().fold(9.0f32, |m, (y, z)| m.min(block(q, V(0.0, *y, *z), V(1.35, 0.045, 0.11), 0.04)));
            let back = [0.98, 1.26].iter().fold(9.0f32, |m, y| m.min(block(q, V(0.0, *y, -0.47 - (*y - 0.9) * 0.2), V(1.35, 0.11, 0.045), 0.04)));
            let s = V(q.0.abs(), q.1, q.2);
            let legs = block(s, V(1.05, 0.3, 0.0), V(0.05, 0.3, 0.32), 0.04).min(stick(s, V(1.05, 0.5, -0.36), V(1.05, 1.34, -0.60), 0.05, 0.05));
            least((wood.min(back), M::Wood), (legs, M::Metal))
        }
        What::Hedge(a) => {
            let q = spun(q, a - std::f32::consts::FRAC_PI_2);
            let bump = 0.05 * ((q.0 * 5.3 + a * 40.0).sin() * (q.1 * 6.1).cos() + (q.2 * 7.7 + q.0 * 3.1).sin() * 0.7);
            ((block(q, V(0.0, 0.62, 0.0), V(1.0, 0.62, 0.42), 0.34) - bump) * 0.85, M::Leaf(3))
        }
        What::Tree(s, k) => {
            let q = q * (1.0 / s);
            let bark = stick(q, V(0.0, -0.1, 0.0), V(0.08, 3.0, 0.0), 0.40, 0.25).min(ball(q, V(0.0, 0.0, 0.0), 0.5));
            let f = k as f32 * 1.7;
            let mut c = 9.0f32;
            for (x, y, z, r) in [(0.0, 4.9, 0.0, 1.9), (1.35, 4.2, 0.4, 1.35), (-1.4, 4.3, 0.2, 1.4), (0.3, 6.1, -0.1, 1.25), (0.1, 4.0, 1.1, 1.3)] {
                c = join(c, ball(q, V(x * f.cos().signum(), y, z), r), 0.35);
            }
            let bump = 0.10 * ((q.0 * 3.9 + f).sin() * (q.1 * 4.3).sin() + (q.2 * 4.7 + q.0 * 2.0).sin() * (q.1 * 3.1 + f).cos());
            let l = least((bark, M::Bark), ((c - bump) * 0.85, M::Leaf(k)));
            (l.0 * s, l.1)
        }
        What::Fir(s) => {
            let q = q * (1.0 / s);
            let r = q.0.hypot(q.2);
            let a = q.2.atan2(q.0);
            let mut c = 9.0f32;
            for (y, w, h) in [(1.1, 2.0, 2.6), (2.7, 1.6, 2.4), (4.2, 1.15, 2.4)] {
                // a cone with a wavy hem
                let hem = y + 0.12 * (a * 8.0 + y).sin();
                let t = (q.1 - y) / h;
                c = join(c, ((r - w * (1.0 - t)) * 0.76).max((hem - q.1) * 0.9), 0.12);
            }
            let l = least((stick(q, V(0.0, -0.1, 0.0), V(0.0, 1.5, 0.0), 0.34, 0.3), M::Bark), (c - 0.05, M::Leaf(4)));
            (l.0 * s, l.1)
        }
        What::House(w, h, k) => {
            let walls = block(q, V(0.0, h / 2.0, 0.0), V(w, h / 2.0, w * 0.8), 0.1);
            let rise = 0.95 * w;
            let slope = ((q.2.abs() - w * 0.8 - 0.45) * rise + (q.1 - h + 0.25) * (w * 0.8 + 0.45)) / rise.hypot(w * 0.8 + 0.45);
            let roof = slope.max(q.0.abs() - w - 0.35).max(h - 0.25 - q.1) - 0.06;
            let chim = block(q, V(w * 0.55, h + rise * 0.75, 0.4), V(0.32, 0.9, 0.32), 0.05);
            least((walls.min(chim), M::Wall(k)), (roof, M::Roof(k)))
        }
        What::Hill(r) => (egg(q, V::default(), r) * 0.8, M::Hill),
    }
}
struct World {
    all: Vec<Thing>,
    light: Light,
    snow: bool,
}
impl World {
    /// the things a ray can meet
    fn near(&self, o: V, d: V, far: f32) -> u64 {
        let mut m = 0;
        for (k, t) in self.all.iter().enumerate() {
            let c = t.mid - o;
            let along = c.dot(d);
            if along < -t.r || along > far + t.r {
                continue;
            }
            if c.dot(c) - along * along < t.r * t.r {
                m |= 1 << k;
            }
        }
        m
    }
    fn at(&self, p: V, mut m: u64) -> (f32, M, usize) {
        let mut best = (1e9f32, M::Stone, usize::MAX);
        while m != 0 {
            let k = m.trailing_zeros() as usize;
            m &= m - 1;
            let t = &self.all[k];
            let out = (p - t.mid).len() - t.r;
            if out > 0.6 {
                best = if out < best.0 { (out, best.1, best.2) } else { best };
                continue;
            }
            let (d, mat) = shape(t, p);
            if d < best.0 {
                best = (d, mat, k);
            }
        }
        best
    }
    fn walk(&self, o: V, d: V, far: f32, m: u64) -> Option<(f32, M, usize)> {
        let mut t = 0.0;
        for _ in 0..170 {
            let (s, mat, k) = self.at(o + d * t, m);
            if s < 0.0006 * t.max(1.0) && k != usize::MAX {
                return Some((t, mat, k));
            }
            t += s.max(0.001);
            if t > far {
                break;
            }
        }
        None
    }
    /// how much of the sun gets here
    fn sun(&self, p: V) -> f32 {
        let d = self.light.sun;
        let m = self.near(p, d, 40.0);
        if m == 0 {
            return 1.0;
        }
        let (mut t, mut lit) = (0.06f32, 1.0f32);
        for _ in 0..48 {
            let s = self.at(p + d * t, m).0;
            lit = lit.min(0.5 + 0.5 * s * 11.0 / t);
            if lit <= 0.0 || t > 30.0 {
                break;
            }
            t += s.clamp(0.03, 1.2);
        }
        step(0.0, 1.0, lit)
    }
    fn open(&self, p: V, n: V) -> f32 {
        let mut m = 0u64;
        for (k, t) in self.all.iter().enumerate() {
            if (p - t.mid).len() < t.r + 1.3 {
                m |= 1 << k;
            }
        }
        let mut shut = 0.0;
        for (s, w) in [(0.12f32, 0.9f32), (0.35, 0.7), (0.8, 0.5)] {
            let q = p + n * s;
            // (the floor shuts out light too)
            let near = self.at(q, m).0.min(q.1.max(0.0));
            shut += (s - near).max(0.0) / s * w;
        }
        (1.0 - shut * 0.42).clamp(0.15, 1.0)
    }
    fn sky(&self, d: V) -> [f32; 3] {
        let l = &self.light;
        let up = d.1.max(0.0);
        let t = 1.0 - (-up * 5.5).exp();
        let mut c = mix(l.low, l.top, t);
        // clouds: soft heaps in rows
        let (x, y) = (d.0 / (-d.2).max(0.1) * 7.0, up * 24.0);
        let puff = noise(x, y) * 0.55 + noise(x * 2.1 + 5.0, y * 2.2) * 0.28 + noise(x * 4.3, y * 4.5 + 9.0) * 0.17;
        let k = step(0.50, 0.68, puff) * step(0.0, 0.05, up) * 0.85;
        let white = mix(l.low, [l.col[0] * 0.85 + 0.05, l.col[1] * 0.88 + 0.05, l.col[2] * 0.98 + 0.06], 0.72);
        c = mix(c, white, k);
        if l.lamps > 0.9 {
            // stars
            let (sx, sy) = ((d.0 / -d.2 * 90.0), (d.1 / -d.2 * 90.0));
            let h = hash(sx.floor() as i32, sy.floor() as i32);
            let far = (sx.fract().abs() - 0.5).hypot(sy.fract().abs() - 0.5);
            if h > 0.93 && far < 0.16 {
                c = mix(c, [0.8, 0.85, 1.0], (1.0 - k) * (h - 0.93) * 12.0 * step(0.16, 0.02, far) * step(0.02, 0.14, up));
            }
        }
        c
    }
    fn lamps(&self, p: V, n: V) -> f32 {
        if self.light.lamps == 0.0 {
            return 0.0;
        }
        let mut s = 0.0;
        for (x, z) in LAMPS {
            let v = V(x, 4.6, z) - p;
            let d2 = v.dot(v);
            s += (n.dot(v) / d2.sqrt()).max(0.0) * 7.0 / (d2 + 5.0) * 1.6;
        }
        s * self.light.lamps
    }
    /// the light on a surface
    fn lit(&self, c: [f32; 3], p: V, n: V, open: f32) -> [f32; 3] {
        let l = &self.light;
        let nl = n.dot(l.sun).max(0.0);
        let sun = if nl > 0.0 { nl * self.sun(p + n * 0.02) } else { 0.0 };
        let sky = n.1 * 0.5 + 0.5;
        let lamp = self.lamps(p, n);
        let warm = [1.0, 0.60, 0.26];
        let mut o = [0.0; 3];
        for i in 0..3 {
            o[i] = c[i] * (l.col[i] * sun + (l.sky[i] * sky + l.ground[i] * (1.0 - sky)) * open * 1.05 + warm[i] * lamp * (0.4 + 0.6 * open));
        }
        o
    }
    /// the paving in rings, then grass with the path through it
    fn floor(&self, p: V) -> [f32; 3] {
        let r = p.0.hypot(p.2);
        let grain = noise(p.0 * 3.1, p.2 * 3.1);
        let path = p.2 < 0.0 && p.0.abs() < 2.3 && r > 12.0;
        let mut c;
        if r < 13.0 || path {
            let (ring, along) = if path && r > 13.0 { ((p.2.abs() / 1.05).floor(), p.0 / 1.15 + 0.5 * ((p.2.abs() / 1.05).floor() % 2.0)) } else {
                let ring = (r / 1.05).floor();
                let n = (ring * 6.0 + 3.0).max(1.0);
                (ring, (p.2.atan2(p.0) / std::f32::consts::TAU + 0.5) * n + ring * 0.37)
            };
            let across = if path && r > 13.0 { (p.2.abs() / 1.05).fract() } else { (r / 1.05).fract() };
            let u = along.rem_euclid(1.0);
            let wide = if path && r > 13.0 { 1.15 } else { 1.05 };
            // how far from the joint, the corners rounded
            let e = |v: f32| (0.5 - (v - 0.5).abs()) * wide;
            let (ex, ey) = (e(u), e(across));
            let near = if ex < 0.16 && ey < 0.16 { 0.16 - (0.16 - ex).hypot(0.16 - ey) } else { ex.min(ey) };
            let pick = hash(ring as i32 * 7 + 3, along.floor() as i32);
            let tiles = [[0.62, 0.52, 0.42], [0.70, 0.60, 0.48], [0.57, 0.49, 0.42], [0.66, 0.53, 0.44], [0.58, 0.55, 0.50]];
            c = tiles[(pick * 4.99) as usize];
            // every fourth ring is a band of slate or terracotta
            if (ring as i32) % 4 == 3 && r < 13.0 {
                c = if pick > 0.5 { [0.55, 0.24, 0.15] } else { [0.62, 0.30, 0.19] };
            }
            let k = 0.88 + 0.2 * grain + 0.06 * (pick - 0.5);
            c = c.map(|v| v * k);
            c = mix([0.30, 0.25, 0.21], c, step(0.015, 0.055, near));
            // the tile's edge catches the light a little
            c = mix(c, c.map(|v| v * 1.16), step(0.10, 0.06, near) * step(0.04, 0.06, near));
            if self.snow {
                // blown to the edge, and left in the joints
                let s = step(0.52, 0.72, noise(p.0 * 0.42 + 3.0, p.2 * 0.5) + 0.034 * (r - 6.0).max(0.0) + 0.10 * grain).max(0.62 * step(0.05, 0.02, near));
                c = mix(c, [0.86, 0.90, 0.97], s * 0.94);
            }
        } else {
            let far = noise(p.0 * 0.33, p.2 * 0.33);
            c = mix([0.17, 0.40, 0.10], [0.30, 0.54, 0.14], far * 0.8 + grain * 0.3);
            if self.snow {
                c = mix(c, [0.88, 0.92, 0.98], step(0.12, 0.3, far * 0.5 + grain * 0.4 + 0.1));
            }
            // a kerb round the square
            if r < 13.35 {
                c = [0.66, 0.62, 0.57];
            }
        }
        c
    }
    fn paint(&self, m: M, p: V, q: V, n: V) -> ([f32; 3], f32) {
        let grain = noise(p.0 * 2.3 + p.1 * 1.3, p.2 * 2.3 + p.1 * 1.9);
        let k = 0.9 + 0.2 * grain;
        let (c, shine) = match m {
            M::Stone => ([0.74 * k, 0.69 * k, 0.62 * k], 0.15),
            M::Water => ([0.10, 0.42, 0.60], 1.0),
            M::Wood => ([0.52 * k, 0.27 * k, 0.12 * k], 0.12),
            M::Bark => ([0.28 * k, 0.17 * k, 0.10 * k], 0.0),
            M::Leaf(x) => {
                let c = [[0.23, 0.50, 0.12], [0.36, 0.57, 0.12], [0.15, 0.44, 0.17], [0.16, 0.40, 0.13], [0.07, 0.29, 0.17]][x as usize % 5];
                (c.map(|v| v * (0.78 + 0.5 * grain)), 0.05)
            }
            M::Metal => ([0.10, 0.13, 0.15], 0.6),
            M::Glow => ([0.95, 0.90, 0.78], 0.3),
            M::Pad => {
                let a = q.2.atan2(q.0) / std::f32::consts::TAU * 12.0;
                (if a.rem_euclid(2.0) < 1.0 { [0.05, 0.36, 0.86] } else { [0.95, 0.72, 0.10] }, 0.4)
            }
            M::Mat => ([0.035, 0.04, 0.055], 0.25),
            M::Wall(x) => {
                let base = [[0.90, 0.72, 0.44], [0.86, 0.50, 0.42], [0.56, 0.74, 0.78], [0.90, 0.84, 0.72], [0.70, 0.76, 0.52], [0.84, 0.62, 0.66], [0.62, 0.66, 0.84], [0.90, 0.78, 0.52]][x as usize % 8];
                (base.map(|v| v * (0.92 + 0.12 * grain)), 0.0)
            }
            M::Roof(x) => {
                let base = [[0.55, 0.20, 0.13], [0.28, 0.33, 0.42], [0.62, 0.28, 0.15], [0.42, 0.17, 0.15]][x as usize % 4];
                // rows of tiles
                let row = (q.1 * 2.6).fract();
                (base.map(|v| v * (0.72 + 0.36 * step(0.0, 0.25, row)) * k), 0.05)
            }
            M::Hill => ([0.24 * k, 0.46 * k, 0.17 * k], 0.0),
        };
        if self.snow && !matches!(m, M::Water | M::Glow | M::Mat | M::Pad) {
            let s = step(0.42, 0.72, n.1 + (grain - 0.5) * 0.35);
            return (mix(c, [0.88, 0.92, 0.98], s), shine * (1.0 - s));
        }
        (c, shine)
    }
    /// windows and a door on a house's front
    fn front(&self, x: usize, q: V, n: V) -> Option<([f32; 3], f32)> {
        let What::House(w, h, k) = self.all[x].what else { return None };
        if n.2 < 0.7 || q.1 > h - 0.3 {
            return None;
        }
        if q.0.abs() < 0.52 && q.1 < 1.75 {
            return Some((if q.0.abs() > 0.42 || q.1 > 1.65 { [0.9, 0.87, 0.8] } else { [[0.12, 0.26, 0.30], [0.40, 0.10, 0.08], [0.15, 0.24, 0.12]][k as usize % 3] }, 0.0));
        }
        for wy in [1.35f32, 3.55] {
            for wx in [-0.62f32, 0.0, 0.62] {
                if wy < 2.0 && wx == 0.0 {
                    continue;
                }
                let (u, v) = ((q.0 - wx * w).abs(), (q.1 - wy).abs());
                if u < 0.52 && v < 0.72 {
                    if u > 0.42 || v > 0.62 || u < 0.035 || v < 0.035 {
                        return Some(([0.92, 0.90, 0.85], 0.0));
                    }
                    let on = hash(x as i32 * 5 + (wx * 10.0) as i32, (wy * 10.0) as i32) > 0.3;
                    return Some(([0.20, 0.32, 0.42], if on { self.light.lamps } else { 0.0 }));
                }
            }
        }
        None
    }
    /// (colour, which of the two things you can walk behind it is: 1 the fountain, 2 the trampoline)
    fn look(&self, o: V, d: V) -> ([f32; 3], u8) {
        let to_floor = if d.1 < -1e-4 { -o.1 / d.1 } else { 1e9 };
        let far = to_floor.min(190.0);
        let m = self.near(o, d, far);
        let hit = if m == 0 { None } else { self.walk(o, d, far, m) };
        let (mut c, t, id) = match hit {
            Some((t, mat, k)) => {
                let p = o + d * t;
                let e = 0.004 + 0.0004 * t;
                let mm = 1u64 << k;
                let f = |v: V| self.at(p + v, mm).0;
                let n = V(f(V(e, 0.0, 0.0)) - f(V(-e, 0.0, 0.0)), f(V(0.0, e, 0.0)) - f(V(0.0, -e, 0.0)), f(V(0.0, 0.0, e)) - f(V(0.0, 0.0, -e))).norm();
                let q = p - self.all[k].at;
                let (mut c, mut shine) = self.paint(mat, p, q, n);
                let mut own = [0.0; 3];
                let mut n = n;
                match mat {
                    M::Glow => own = [1.0, 0.72, 0.36].map(|v| v * self.light.lamps * 1.4),
                    M::Wall(_) => {
                        if let Some((w, on)) = self.front(k, q, n) {
                            c = w;
                            own = [1.0, 0.66, 0.28].map(|v| v * on * 0.95);
                            shine = 0.3;
                        }
                    }
                    M::Water => {
                        let r = q.0.hypot(q.2);
                        let w = (r * 9.0).sin() * 0.07 + 0.05 * (q.0 * 7.0 + q.2 * 4.0).sin();
                        n = V(w * q.0 / r.max(0.1), 1.0, w * q.2 / r.max(0.1)).norm();
                    }
                    _ => {}
                }
                let open = self.open(p, n);
                let mut o3 = self.lit(c, p, n, open);
                if matches!(mat, M::Leaf(_)) {
                    // light comes through leaves
                    for i in 0..3 {
                        o3[i] += c[i] * self.light.col[i] * 0.10 * open;
                    }
                }
                if shine > 0.0 {
                    let r = d - n * (2.0 * d.dot(n));
                    let f = 0.05 + 0.95 * (1.0 - (-d.dot(n)).clamp(0.0, 1.0)).powi(5);
                    let s = self.sky(V(r.0, r.1.abs().max(0.05), -r.2.abs() - 0.2).norm());
                    let spot = r.dot(self.light.sun).max(0.0).powi(50) * 0.6;
                    for i in 0..3 {
                        o3[i] += shine * (s[i] * (f + if mat == M::Water { 0.22 } else { 0.04 }) + self.light.col[i] * spot) * open;
                    }
                }
                for i in 0..3 {
                    o3[i] += own[i];
                }
                (o3, t, match self.all[k].what { What::Fountain => 1, What::Tramp => 2, _ => 0 })
            }
            None if to_floor < 190.0 => {
                let p = o + d * to_floor;
                let n = V(0.0, 1.0, 0.0);
                (self.lit(self.floor(p), p, n, self.open(p, n)), to_floor, 0)
            }
            None => return (self.sky(d), 0),
        };
        // the air between
        let haze = 1.0 - (-(t - 34.0).max(0.0) / 105.0).exp();
        c = mix(c, mix(self.light.low, self.light.top, 0.18), haze);
        (c, id)
    }
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (u, v) = (step(0.0, 1.0, x - ix), step(0.0, 1.0, y - iy));
    let h = |a: i32, b: i32| hash(ix as i32 + a, iy as i32 + b);
    let (a, b) = (h(0, 0) + (h(1, 0) - h(0, 0)) * u, h(0, 1) + (h(1, 1) - h(0, 1)) * u);
    a + (b - a) * v
}

/// a part of the picture that can be in front of a character
pub struct Cut {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}
pub struct Picture {
    pub px: Vec<u8>,
    pub cuts: [Cut; 2],
}
/// the square as a picture, `w` x `h` (the kept one is W x H)
fn draw(hour: Hour, snow: bool, w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    let world = World { all: things(), light: light(hour), snow };
    let shot = |x: f32, y: f32| world.look(EYE, ray((x - w as f32 / 2.0) / (h as f32 / 2.0), (h as f32 / 2.0 - y) / (h as f32 / 2.0)));
    let tone = |c: [f32; 3]| c.map(|v| enc(if v > 0.7 { 0.7 + 0.3 * (1.0 - (-(v - 0.7) / 0.3).exp()) } else { v }));
    let first = spread(h, |y| (0..w).map(|x| { let (c, id) = shot(x as f32 + 0.5, y as f32 + 0.5); (tone(c), id) }).collect::<Vec<_>>());
    // where neighbours differ, four more looks
    let rows = spread(h, |y| {
        let mut out = Vec::with_capacity(w * 4);
        let mut ids = Vec::with_capacity(w * 2);
        for x in 0..w {
            let (c, id) = first[y][x];
            let edge = [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].iter().any(|&(a, b)| b < h && a < w && (first[b][a].1 != id || (0..3).any(|i| (first[b][a].0[i] - c[i]).abs() > 0.045)));
            let (mut s, mut n, mut own) = (c, 1.0, [0.0f32; 2]);
            if id > 0 {
                own[id as usize - 1] += 1.0;
            }
            if edge {
                for (a, b) in [(0.125, 0.375), (0.625, 0.125), (0.875, 0.625), (0.375, 0.875)] {
                    let (c, id) = shot(x as f32 + a, y as f32 + b);
                    let c = tone(c);
                    for i in 0..3 {
                        s[i] += c[i];
                    }
                    if id > 0 {
                        own[id as usize - 1] += 1.0;
                    }
                    n += 1.0;
                }
            }
            out.extend(s.map(|v| (v / n * 255.0 + 0.5) as u8));
            out.push(255);
            ids.extend(own.map(|v| (v / n * 255.0 + 0.5) as u8));
        }
        (out, ids)
    });
    let (mut px, mut ids) = (vec![], vec![]);
    for (a, b) in rows {
        px.extend(a);
        ids.extend(b);
    }
    (px, ids)
}
fn cut(px: &[u8], ids: &[u8], which: usize) -> Cut {
    let (mut x0, mut y0, mut x1, mut y1) = (W, H, 0, 0);
    for (k, v) in ids.chunks_exact(2).enumerate() {
        if v[which] > 0 {
            let (x, y) = (k % W, k / W);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
        }
    }
    if x1 <= x0 {
        return Cut { x: 0, y: 0, w: 1, h: 1, px: vec![0; 4] };
    }
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        for x in x0..x1 {
            let k = y * W + x;
            out.extend_from_slice(&px[k * 4..k * 4 + 3]);
            out.push(ids[k * 2 + which]);
        }
    }
    Cut { x: x0, y: y0, w: x1 - x0, h: y1 - y0, px: out }
}
fn file(name: &str) -> PathBuf {
    crate::data::paths().root.join("cache").join("plaza").join(name)
}
/// a picture that was kept (the number in its name goes up when it's drawn differently)
pub fn kept(name: &str, w: usize, h: usize, kind: image::ColorType, make: impl FnOnce() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let f = file(name);
    if let Some(i) = std::fs::read(&f).ok().and_then(|b| image::load_from_memory(&b).ok()).filter(|i| i.width() as usize == w && i.height() as usize == h) {
        return Some(if kind == image::ColorType::La8 { i.to_luma_alpha8().into_raw() } else { i.to_rgba8().into_raw() });
    }
    let px = make()?;
    let part = f.with_extension("part");
    let _ = std::fs::create_dir_all(f.parent()?);
    if image::save_buffer_with_format(&part, &px, w as u32, h as u32, kind, image::ImageFormat::Png).is_ok() {
        let _ = std::fs::rename(&part, &f);
    }
    Some(px)
}
fn name(hour: Hour, snow: bool) -> String {
    format!("square1-{:?}{}", hour, if snow { "-snow" } else { "" }).to_lowercase()
}
/// a small one, made in a moment, for as long as the real one isn't there yet
pub fn rough(hour: Hour, snow: bool) -> Option<(Vec<u8>, usize, usize)> {
    if file(&format!("{}.png", name(hour, snow))).exists() {
        return None;
    }
    let (w, h) = (W / 4, H / 4);
    Some((draw(hour, snow, w, h).0, w, h))
}
pub fn picture(hour: Hour, snow: bool) -> Option<Picture> {
    let name = name(hour, snow);
    let mut made = None;
    let px = kept(&format!("{}.png", name), W, H, image::ColorType::Rgba8, || {
        let (a, b) = draw(hour, snow, W, H);
        made = Some(b);
        Some(a)
    })?;
    let ids = match made {
        Some(b) => {
            let _ = std::fs::remove_file(file(&format!("{}-front.png", name)));
            kept(&format!("{}-front.png", name), W, H, image::ColorType::La8, || Some(b))
        }
        None => kept(&format!("{}-front.png", name), W, H, image::ColorType::La8, || Some(draw(hour, snow, W, H).1)),
    }?;
    Some(Picture { cuts: [cut(&px, &ids, 0), cut(&px, &ids, 1)], px })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        // a place on the floor, on the picture, and the ray from there down to the floor again
        for (x, z) in [(0.0, 0.0), (-9.0, 5.0), (6.0, -9.0)] {
            let (a, b, _) = seen(V(x, 0.0, z));
            let d = ray(a, b);
            let p = EYE + d * (-EYE.1 / d.1);
            assert!((p.0 - x).abs() < 0.01 && (p.2 - z).abs() < 0.01, "{:?}", p);
        }
        assert!(things().len() <= 64);
    }
    /// COVE_SQUARE=<folder>: the square in every light, to look at
    #[test]
    fn pictures() {
        let Ok(dir) = std::env::var("COVE_SQUARE") else { return };
        for (h, s) in [(Hour::Day, true), (Hour::Day, false), (Hour::Dusk, false), (Hour::Night, true)] {
            let t = std::time::Instant::now();
            let (w, hh) = (1200, 540);
            let (px, _) = draw(h, s, w, hh);
            println!("{:?} {:?}", h, t.elapsed());
            image::save_buffer(format!("{}/sq-{:?}-{}.png", dir, h, s), &px, w as u32, hh as u32, image::ColorType::Rgba8).unwrap();
        }
    }
}
