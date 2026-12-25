// The characters, sculpted: each part of a Def (avatar.rs) as a smooth 3D shape. A head's radius is 1, up is +y, the
// viewer is at +z and +x is on the viewer's right. The head, its hair, hat and glasses are made around the head's
// middle (0, 0, 0); the body stands on y = 0. Every shape is kept once it's made, so changing one part is quick.
use crate::avatar::Def;
use crate::light3::{lin, step, Mat, Paint, Part, Pose3};
use crate::mesh3::*;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex, OnceLock};

pub type Rgb = [f32; 3];
pub fn rgb(hex: &str) -> Rgb {
    let c = crate::svgdc::col(hex);
    [lin(c.0), lin(c.1), lin(c.2)]
}
fn mul(c: Rgb, k: f32) -> Rgb {
    c.map(|v| v * k)
}
fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn lum(c: Rgb) -> f32 {
    c[0] * 0.3 + c[1] * 0.6 + c[2] * 0.1
}
/// a second shade that shows on any colour
fn other(c: Rgb) -> Rgb {
    if lum(c) > 0.05 { mul(c, 0.55) } else { blend(c, [1.0; 3], 0.10) }
}
fn hash(n: usize) -> f32 {
    let x = (n as f32 * 12.9898).sin() * 43758.547;
    x - x.floor()
}
fn v(x: f32, y: f32, z: f32) -> V {
    V(x, y, z)
}
fn side(p: V) -> V {
    V(p.0.abs(), p.1, p.2)
}

/// the face as a picture laid over the front of the head (avatar_art.rs draws it): x and y from -1.1 to 1.1
pub struct Decal {
    pub px: Vec<u8>,
    pub n: usize,
}
impl Decal {
    fn at(&self, x: f32, y: f32) -> ([f32; 4], bool) {
        let n = self.n as f32;
        let (fx, fy) = ((x / 2.2 + 0.5) * n - 0.5, (0.5 - y / 2.2) * n - 0.5);
        if fx < 0.0 || fy < 0.0 || fx >= n - 1.0 || fy >= n - 1.0 {
            return ([0.0; 4], false);
        }
        let (ix, iy) = (fx as usize, fy as usize);
        let (tx, ty) = (fx - ix as f32, fy - iy as f32);
        let mut s = [0.0f32; 4];
        for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            let k = ((iy + dy) * self.n + ix + dx) * 4;
            let a = self.px[k + 3] as f32 / 255.0 * w;
            for i in 0..3 {
                s[i] += lin(self.px[k + i]) * a;
            }
            s[3] += a;
        }
        if s[3] > 0.0 {
            for i in 0..3 {
                s[i] /= s[3];
            }
        }
        (s, true)
    }
}

pub struct Body {
    pub h: f32,
    pub b: f32,
    pub hs: f32,
    pub hip: f32,
    pub sh: f32,
    pub head: f32,
}
impl Body {
    pub fn new(d: &Def) -> Body {
        let (h, b, hs) = (d.d("height") as f32, d.d("build") as f32, d.d("headSize") as f32 * 0.93);
        let b = b * 1.10;
        let hip = 0.18 + 0.86 * h;
        let sh = hip + 0.90 * h;
        Body { h, b, hs, hip, sh, head: sh + 0.10 + 0.93 * hs }
    }
}

struct Piece {
    key: String,
    f: Shape,
    lo: V,
    hi: V,
    cell: f32,
    mat: Mat,
    paint: Paint,
    head: bool,
}
struct Out(Vec<Piece>);
impl Out {
    #[allow(clippy::too_many_arguments)]
    fn add(&mut self, key: impl Into<String>, head: bool, mat: Mat, cell: f32, lo: V, hi: V, paint: Paint, f: impl Fn(V) -> f32 + Send + Sync + 'static) {
        self.0.push(Piece { key: key.into(), f: Arc::new(f), lo, hi, cell, mat, paint, head });
    }
}
fn flat(c: Rgb) -> Paint {
    Arc::new(move |_, _| (c, 0.0))
}
fn glossy(c: Rgb, g: f32) -> Paint {
    Arc::new(move |_, _| (c, g))
}

// ---------- the head ----------
/// the bare head, without ears and nose
fn skull(face: usize) -> impl Fn(V) -> f32 + Send + Sync + Copy + 'static {
    // top width and height, the jaw's width, middle and height
    const F: [[f32; 5]; 8] = [
        [0.99, 0.97, 0.72, -0.34, 0.60],
        [0.92, 1.00, 0.62, -0.42, 0.61],
        [1.00, 0.96, 0.46, -0.46, 0.53],
        [0.95, 0.94, 0.84, -0.40, 0.56],
        [0.87, 1.01, 0.63, -0.52, 0.64],
        [1.07, 0.92, 0.84, -0.32, 0.56],
        [0.88, 0.94, 0.88, -0.40, 0.58],
        [1.03, 0.98, 0.48, -0.44, 0.57],
    ];
    let k = F[face.min(7)];
    move |p: V| {
        let q = side(p);
        let top = egg(p, v(0.0, 0.12, -0.05), v(k[0], k[1], 0.94));
        let jaw = egg(p, v(0.0, k[3], 0.12), v(k[2], k[4], 0.72));
        let cheek = egg(q, v(0.40, -0.27, 0.48), v(0.30, 0.27, 0.32));
        join(join(top, jaw, 0.40), cheek, 0.30)
    }
}
/// how far forward a surface is at a place on the face
fn front(f: &dyn Fn(V) -> f32, x: f32, y: f32) -> f32 {
    let mut z = 1.6;
    for _ in 0..40 {
        let d = f(v(x, y, z));
        if d < 0.002 {
            break;
        }
        z -= d.max(0.002);
        if z < -0.4 {
            break;
        }
    }
    z
}
/// a place on the head by its direction: `az` 0 is the front, 90 the viewer's right; `el` 90 is the top
fn on(az: f32, el: f32, r: f32) -> V {
    let (a, e) = (az.to_radians(), el.to_radians());
    v(a.sin() * e.cos() * r, e.sin() * 0.97 * r + 0.08, a.cos() * e.cos() * 0.96 * r - 0.03)
}

fn head(o: &mut Out, d: &Def, face: Arc<Decal>) {
    let fi = d.i("face");
    let sk = skull(fi);
    let skin = rgb(d.c("skin"));
    let (ears, nose) = (d.i("ears"), d.i("nose"));
    let ns = d.d("noseSize") as f32;
    let ny = -0.17 - d.d("noseY") as f32 / 100.0;
    let nz = front(&sk, 0.0, ny);
    let wide = front_x(&sk);
    let paint: Paint = Arc::new(move |p, n| {
        let mut c = skin;
        // blood nearer the surface: ears and the tip of the nose
        let red = step(wide * 0.97, wide * 1.15, p.0.abs()) * 0.35 + step(nz + 0.03, nz + 0.16, p.2) * 0.25 * step(0.35, 0.1, p.0.abs());
        c = [c[0] * (1.0 + 0.10 * red), c[1] * (1.0 - 0.30 * red), c[2] * (1.0 - 0.28 * red)];
        let mut gloss = 0.0;
        let over = step(0.12, 0.35, n.2) * step(0.0, 0.2, p.2);
        if over > 0.0 {
            let (t, ok) = face.at(p.0, p.1);
            if ok && t[3] > 0.002 {
                let a = t[3] * over;
                c = blend(c, [t[0], t[1], t[2]], a);
                if p.1 > -0.28 && p.1 < 0.42 && a > 0.85 {
                    gloss = 0.95;
                }
            }
        }
        (c, gloss)
    });
    let ear = move |p: V| {
        let q = side(p);
        let k = [1.0, 0.76, 1.0, 1.38][ears];
        let c = v(wide + 0.03, -0.05, -0.04);
        if ears == 2 {
            let e = stick(q, v(wide - 0.08, -0.06, -0.02), v(wide + 0.34, 0.30, -0.16), 0.17, 0.02);
            return join(e, -ball(q, v(wide + 0.10, 0.06, 0.16), 0.13), 0.0001).max(e).max(-ball(q, v(wide + 0.10, 0.06, 0.17), 0.12));
        }
        let e = egg(q, c, v(0.13 * k, 0.21 * k, 0.11 * k));
        both(e, -egg(q, c + v(0.05 * k, 0.01, 0.10 * k), v(0.075 * k, 0.13 * k, 0.075 * k)), 0.05)
    };
    let nosef = move |p: V| {
        let at = |x: f32, y: f32, z: f32| v(x * ns, ny + y * ns, nz + z * ns);
        match nose {
            1 => ball(p, at(0.0, 0.0, 0.0), 0.050 * ns),
            2 => egg(p, at(0.0, 0.0, 0.01), v(0.092, 0.078, 0.085) * ns),
            3 => join(egg(p, at(0.0, 0.0, 0.0), v(0.072, 0.056, 0.078) * ns), stick(p, at(0.0, 0.0, -0.01), at(0.0, 0.16, -0.05), 0.045 * ns, 0.02 * ns), 0.08),
            4 => join(stick(p, at(0.0, -0.02, 0.03), at(0.0, 0.24, -0.06), 0.075 * ns, 0.02 * ns), stick(p, at(-0.07, -0.05, -0.02), at(0.07, -0.05, -0.02), 0.05 * ns, 0.05 * ns), 0.05),
            5 => ball(p, at(0.0, 0.0, 0.04), 0.135 * ns),
            6 => join(stick(p, at(0.0, -0.06, 0.05), at(0.0, 0.28, -0.05), 0.075 * ns, 0.035 * ns), ball(p, at(0.0, -0.07, 0.06), 0.08 * ns), 0.06),
            7 => stick(p, at(0.0, 0.03, -0.06), at(0.0, 0.0, 0.26), 0.12 * ns, 0.025 * ns),
            8 => {
                let q = side(p);
                join(egg(p, at(0.0, 0.0, 0.03), v(0.11, 0.08, 0.09) * ns), egg(q, at(0.12, -0.02, -0.01), v(0.075, 0.06, 0.07) * ns), 0.06)
            }
            9 => join(join(ball(p, at(0.0, -0.02, 0.04), 0.085 * ns), ball(p, at(0.0, 0.15, 0.0), 0.065 * ns), 0.12), stick(p, at(0.0, 0.0, 0.0), at(0.0, 0.3, -0.06), 0.05 * ns, 0.02 * ns), 0.08),
            _ => 9.0,
        }
    };
    o.add(format!("head{}|{}|{}|{:.2}|{:.2}", fi, ears, nose, ns, ny), true, Mat::Skin, 0.045, v(-1.6, -1.3, -1.2), v(1.6, 1.3, 1.4), paint, move |p| join(join(sk(p), ear(p), 0.06), nosef(p), 0.07));
}
/// how wide the head is at the ears
fn front_x(f: &dyn Fn(V) -> f32) -> f32 {
    let mut x = 1.5;
    for _ in 0..40 {
        let d = f(v(x, -0.05, -0.04));
        if d < 0.002 {
            break;
        }
        x -= d.max(0.002);
    }
    x
}

// ---------- hair ----------
struct Hair {
    /// the layer on the head: how thick, how deep its strands are, how far down it goes at the back
    cap: f32,
    groove: f32,
    nape: f32,
    /// the bare forehead: its height (0.55 is usual) and half its width
    open: (f32, f32),
    locks: Vec<Tube>,
    puffs: Vec<(V, f32)>,
}
fn lock(l: &mut Vec<Tube>, a: V, b: V, c: V, r: [f32; 3]) {
    let n = (b - v(0.0, -0.1, -0.1)).norm();
    l.push(Tube::new(a, b, c, r, Some((n, 1.55))));
}
fn round_lock(l: &mut Vec<Tube>, a: V, b: V, c: V, r: [f32; 3]) {
    l.push(Tube::new(a, b, c, r, None));
}
/// locks over the forehead: from the crown to a row just over the eyes; `lean` sends their tips sideways
fn fringe(l: &mut Vec<Tube>, n: usize, from: f32, to: f32, tip: f32, lean: f32, r: f32) {
    for k in 0..n {
        let t = k as f32 / (n - 1).max(1) as f32;
        let az = from + (to - from) * t;
        let j = hash(k * 7 + n) - 0.5;
        let end = tip + j * 9.0 - (t - 0.5).abs() * 14.0;
        lock(l, on(az * 0.55, 72.0, 1.0), on(az * 0.95 + lean * 0.35, 44.0, 1.13), on(az + lean, end, 1.07), [r, r * 1.15, 0.02]);
    }
}
/// locks beside the face, down to `len` (the y of their ends)
fn sides(l: &mut Vec<Tube>, len: f32, r: f32, fwd: f32) {
    for s in [-1.0f32, 1.0] {
        for k in 0..3 {
            let az = s * (62.0 + k as f32 * 20.0);
            let end = v(s * (0.95 + 0.03 * k as f32), len - 0.05 * k as f32, 0.36 * fwd - k as f32 * 0.26);
            lock(l, on(az * 0.6, 62.0, 0.99), on(az, 18.0, 1.055), end, [r * 0.7, r * 0.95, 0.015]);
        }
    }
}
/// a curtain of hair behind, down to `len`
fn behind(l: &mut Vec<Tube>, n: usize, len: f32, r: f32, wave: f32) {
    for k in 0..n {
        let t = k as f32 / (n - 1) as f32;
        let az = 82.0 + 196.0 * t;
        let a = on(az, 40.0, 1.0);
        let b = on(az, -6.0, 1.14);
        let x = az.to_radians();
        let end = v(x.sin() * 0.88, len + (hash(k * 3) - 0.5) * 0.14, x.cos() * 0.62 - 0.12);
        let mut pts = vec![];
        for q in 0..=14 {
            let u = q as f32 / 14.0;
            let m = b * 2.0 - (a + end) * 0.5;
            let mut p = a * ((1.0 - u) * (1.0 - u)) + m * (2.0 * u * (1.0 - u)) + end * (u * u);
            let w = (u * 11.0 + k as f32 * 0.9).sin() * wave * u;
            p = p + v(x.cos() * w, 0.0, -x.sin() * w) + v(x.sin(), 0.0, x.cos()) * (w * 0.4);
            pts.push((p, r * (0.75 + 0.5 * (u * PI).sin()) * if u > 0.8 { 1.0 - (u - 0.8) * 3.2 } else { 1.0 }));
        }
        l.push(Tube::along(pts, Some((v(x.sin(), 0.0, x.cos()), 1.4))));
    }
}
/// a tail: a bundle of locks from one place, hanging to another
fn tail(l: &mut Vec<Tube>, a: V, b: V, c: V, r: f32) {
    for k in 0..6 {
        let an = k as f32 / 6.0 * TAU;
        let off = v(an.cos(), 0.0, an.sin()) * r * 0.62;
        round_lock(l, a, b + off, c + off * 0.45 + v(0.0, hash(k + 40) * 0.16, 0.0), [r * 0.42, r * 0.66, 0.03]);
    }
    round_lock(l, a, b, c, [r * 0.5, r * 0.95, 0.05]);
}
fn style(i: usize) -> Option<Hair> {
    let mut h = Hair { cap: 0.075, groove: 0.022, nape: -0.42, open: (0.60, 0.93), locks: vec![], puffs: vec![] };
    let l = &mut h.locks;
    match i {
        1 => {
            h.cap = 0.035;
            h.groove = 0.0;
            h.nape = -0.36;
        }
        2 => {
            fringe(l, 6, -46.0, 46.0, 27.0, 16.0, 0.17);
            sides(l, 0.0, 0.15, 1.0);
        }
        3 => {
            for k in 0..30 {
                let el = 88.0 - (k as f32 / 30.0).powf(0.75) * 78.0;
                let az = k as f32 * 137.5;
                let ff = az.to_radians().cos() * el.to_radians().cos();
                if ff > 0.62 && el < 34.0 {
                    continue;
                }
                let len = 1.42 + hash(k) * 0.16;
                round_lock(l, on(az, el, 0.92), on(az, el + 2.0, 1.16), on(az + 6.0, (el + 13.0).min(100.0), len), [0.24, 0.17, 0.015]);
            }
            for az in [-40.0, -14.0, 14.0, 40.0] {
                lock(l, on(az, 58.0, 1.0), on(az, 42.0, 1.16), on(az * 1.25, 27.0, 1.14), [0.16, 0.16, 0.02]);
            }
        }
        4 => {
            for k in 0..7 {
                let t = k as f32 / 6.0;
                lock(l, on(-52.0 + 22.0 * t, 50.0 + 26.0 * t, 1.02), on(-6.0 + 26.0 * t, 52.0 + 14.0 * t, 1.22), on(58.0 + 10.0 * t, 16.0 + 30.0 * t, 1.10), [0.17, 0.20, 0.03]);
            }
            sides(l, 0.02, 0.14, 1.0);
        }
        5 => {
            for k in 0..5 {
                let t = k as f32 / 4.0;
                lock(l, on(-30.0, 60.0 + 18.0 * t, 1.02), on(16.0 + 6.0 * t, 54.0 + 14.0 * t, 1.18), on(66.0 + 8.0 * t, 14.0 + 26.0 * t, 1.09), [0.13, 0.19, 0.03]);
                lock(l, on(-32.0, 60.0 + 18.0 * t, 1.02), on(-52.0 - 6.0 * t, 46.0 + 10.0 * t, 1.12), on(-80.0 - 8.0 * t, 10.0 + 14.0 * t, 1.08), [0.12, 0.16, 0.03]);
            }
            sides(l, -0.02, 0.13, 1.0);
        }
        6 => {
            h.open = (0.60, 0.80);
            for s in [-1.0, 1.0] {
                for k in 0..5 {
                    let t = k as f32 / 4.0;
                    lock(l, on(s * 3.0, 62.0 + 20.0 * t, 1.03), on(s * (34.0 + 10.0 * t), 50.0 + 8.0 * t, 1.20), on(s * (58.0 + 14.0 * t), 2.0 + 14.0 * t, 1.10), [0.12, 0.19, 0.03]);
                }
            }
            sides(l, -0.12, 0.14, 0.9);
        }
        7 | 8 => {
            h.groove = 0.0;
            h.open = (0.56, 0.80);
            let (n, r, out) = (96, 0.20, 1.05);
            for k in 0..if i == 7 { n } else { 0 } {
                let y = 1.0 - (k as f32 + 0.5) / n as f32 * 1.42;
                let q = (1.0 - y * y).max(0.0).sqrt();
                let a = k as f32 * 2.39996;
                let (x, z) = (a.sin() * q, a.cos() * q);
                // not over the face
                if z > 0.30 && y < 0.40 && x.abs() < 0.80 {
                    continue;
                }
                let rr = out + (hash(k) - 0.5) * 0.08;
                h.puffs.push((v(x * rr, y * rr * 0.97 + 0.10, z * rr * 0.95 - 0.06), r * (0.88 + 0.28 * hash(k + 99))));
            }
            if i == 8 {
                h.cap = 0.50;
                h.nape = -0.55;
            }
        }
        9 => {
            h.cap = 0.03;
            h.groove = 0.0;
            for k in 0..11 {
                let t = k as f32 / 10.0;
                let (az, el) = if t < 0.45 { (0.0, 38.0 + t / 0.45 * 52.0) } else { (180.0, 90.0 - (t - 0.45) / 0.55 * 82.0) };
                for s in [-1.0f32, 1.0] {
                    let off = v(s * 0.07, 0.0, 0.0);
                    let out = 1.62 - (t - 0.35).abs() * 0.35;
                    round_lock(l, on(az, el, 0.94) + off, on(az, el, 1.26) + off, on(az, el - if az > 90.0 { 9.0 } else { -9.0 }, out + hash(k) * 0.08), [0.15, 0.15, 0.02]);
                }
            }
        }
        10 => {
            h.cap = 0.09;
            fringe(l, 7, -50.0, 40.0, 24.0, 24.0, 0.15);
            sides(l, -0.20, 0.13, 1.15);
            for k in 0..5 {
                let az = 140.0 + k as f32 * 20.0;
                lock(l, on(az, 20.0, 1.0), on(az, -8.0, 1.12), on(az, -34.0, 1.02), [0.16, 0.15, 0.02]);
            }
        }
        11 => {
            h.cap = 0.13;
            fringe(l, 8, -48.0, 48.0, 23.0, 0.0, 0.17);
            for k in 0..15 {
                let az = 62.0 + 236.0 * k as f32 / 14.0;
                let a = az.to_radians();
                lock(l, on(az, 45.0, 1.0), on(az, -2.0, 1.21), v(a.sin() * 0.90, -0.66, a.cos() * 0.74 - 0.04), [0.17, 0.24, 0.10]);
            }
        }
        12 | 13 => {
            h.cap = 0.12;
            h.nape = -0.7;
            if i == 12 {
                fringe(l, 7, -46.0, 46.0, 25.0, 12.0, 0.16);
            } else {
                for s in [-1.0, 1.0] {
                    for k in 0..4 {
                        let t = k as f32 / 3.0;
                        lock(l, on(s * 4.0 - 12.0, 64.0 + 16.0 * t, 1.03), on(s * (36.0 + 10.0 * t), 48.0 + 8.0 * t, 1.19), on(s * (64.0 + 10.0 * t), 4.0 + 12.0 * t, 1.12), [0.13, 0.19, 0.05]);
                    }
                }
            }
            let w = if i == 13 { 0.10 } else { 0.0 };
            behind(l, 15, -1.75, 0.19, w);
            for s in [-1.0f32, 1.0] {
                for k in 0..2 {
                    let mut pts = vec![];
                    for q in 0..=14 {
                        let u = q as f32 / 14.0;
                        let a = on(s * (58.0 + 16.0 * k as f32), 40.0, 1.02);
                        let b = v(s * 1.10, -0.35, 0.16 - 0.2 * k as f32);
                        let c = v(s * 0.86, -1.42 + 0.1 * k as f32, 0.22 - 0.16 * k as f32);
                        let m = b * 2.0 - (a + c) * 0.5;
                        let p = a * ((1.0 - u) * (1.0 - u)) + m * (2.0 * u * (1.0 - u)) + c * (u * u);
                        let x = (u * 11.0 + k as f32).sin() * w * u;
                        pts.push((p + v(x * s, 0.0, x * 0.5), 0.17 * (0.8 + 0.4 * (u * PI).sin()) * if u > 0.8 { 1.0 - (u - 0.8) * 3.6 } else { 1.0 }));
                    }
                    l.push(Tube::along(pts, Some((v(s, 0.0, 0.3), 1.3))));
                }
            }
        }
        14 | 15 => {
            h.groove = 0.024;
            fringe(l, 5, -44.0, 30.0, 27.0, 26.0, 0.14);
            for s in [-1.0f32, 1.0] {
                lock(l, on(s * 48.0, 44.0, 1.0), on(s * 66.0, 14.0, 1.10), v(s * 0.90, -0.42, 0.42), [0.09, 0.09, 0.015]);
            }
            if i == 14 {
                h.puffs.push((v(0.0, -0.02, -1.06), 0.17));
                tail(l, v(0.0, -0.02, -1.02), v(0.0, -0.28, -1.52), v(0.0, -1.35, -1.22), 0.27);
            } else {
                h.puffs.push((v(0.0, 0.92, -0.72), 0.19));
                tail(l, v(0.0, 0.92, -0.70), v(0.0, 0.95, -1.46), v(0.0, -0.62, -1.50), 0.33);
            }
        }
        16 => {
            h.groove = 0.022;
            fringe(l, 7, -46.0, 46.0, 25.0, 0.0, 0.155);
            for s in [-1.0f32, 1.0] {
                h.puffs.push((v(s * 0.90, 0.52, -0.22), 0.16));
                tail(l, v(s * 0.88, 0.52, -0.22), v(s * 1.52, 0.30, -0.22), v(s * 1.34, -1.00, -0.06), 0.26);
            }
        }
        17 | 18 => {
            h.groove = 0.024;
            fringe(l, 5, -40.0, 34.0, 29.0, 22.0, 0.135);
            for s in [-1.0f32, 1.0] {
                lock(l, on(s * 50.0, 42.0, 1.0), on(s * 66.0, 12.0, 1.10), v(s * 0.89, -0.38, 0.44), [0.08, 0.08, 0.015]);
            }
            let at: &[(V, f32)] = if i == 17 { &[(V(0.0, 1.22, -0.42), 0.40)] } else { &[(V(-0.70, 0.98, -0.12), 0.35), (V(0.70, 0.98, -0.12), 0.35)] };
            for &(c, r) in at {
                h.puffs.push((c, r * 0.86));
                // wound round: locks from its foot to its top, all turning the same way
                for k in 0..7 {
                    let a = k as f32 / 7.0 * TAU;
                    let pts = (0..=12)
                        .map(|q| {
                            let u = q as f32 / 12.0;
                            let (e, b) = ((-65.0 + 150.0 * u).to_radians(), a + u * 2.6);
                            (c + v(b.cos() * e.cos(), e.sin(), b.sin() * e.cos()) * (r * 0.86), r * 0.30 * (0.35 + (u * PI).sin()))
                        })
                        .collect();
                    l.push(Tube::along(pts, None));
                }
            }
        }
        19 => {
            h.groove = 0.022;
            for s in [-1.0, 1.0] {
                for k in 0..4 {
                    let t = k as f32 / 3.0;
                    lock(l, on(s * 3.0, 62.0 + 18.0 * t, 1.02), on(s * (40.0 + 8.0 * t), 44.0 + 10.0 * t, 1.13), on(s * (74.0 + 8.0 * t), 0.0 + 16.0 * t, 1.07), [0.10, 0.15, 0.05]);
                }
                lock(l, on(s * 96.0, 34.0, 1.0), on(s * 88.0, 4.0, 1.07), v(s * 1.0, -0.30, 0.18), [0.16, 0.17, 0.10]);
                for k in 0..9 {
                    let t = k as f32 / 8.0;
                    let y = -0.24 - 1.34 * t;
                    let c = v(s * (1.00 - 0.05 * t), y, 0.20 + 0.14 * t);
                    let w = 0.125 * (1.05 - 0.35 * t);
                    for q in [-1.0f32, 1.0] {
                        l.push(Tube::new(c + v(q * w * 1.05, 0.09, 0.0), c + v(q * w * 0.55, 0.0, 0.07), c + v(-q * w * 0.2, -0.09, 0.03), [w * 0.7, w * 0.95, w * 0.5], None));
                    }
                }
                l.push(Tube::new(v(s * 0.95, -1.50, 0.34), v(s * 0.95, -1.62, 0.36), v(s * 0.95, -1.76, 0.34), [0.06, 0.10, 0.015], None));
            }
        }
        20 => {
            for k in 0..34 {
                let el = 86.0 - (k as f32 / 34.0).powf(0.8) * 84.0;
                let az = k as f32 * 137.5;
                let ff = az.to_radians().cos() * el.to_radians().cos();
                if ff > 0.35 && el < 48.0 {
                    continue;
                }
                let tw = (hash(k) - 0.5) * 70.0;
                lock(l, on(az, el, 0.98), on(az + tw * 0.4, el - 6.0, 1.24), on(az + tw, el - 24.0 + hash(k + 5) * 20.0, 1.26), [0.19, 0.19, 0.02]);
            }
            fringe(l, 6, -48.0, 48.0, 21.0, 10.0, 0.16);
        }
        21 => {
            h.cap = 0.06;
            for k in 0..9 {
                let t = k as f32 / 8.0 * 2.0 - 1.0;
                lock(l, on(t * 40.0, 40.0, 1.0), on(t * 34.0, 54.0, 1.44 - t * t * 0.10), on(t * 60.0 + 180.0 * 0.0, 88.0, 1.36), [0.19, 0.24, 0.10]);
                round_lock(l, on(t * 36.0, 60.0, 1.04), on(t * 20.0, 80.0, 1.30), v(t * 0.5, 0.98, -0.62), [0.2, 0.22, 0.05]);
            }
        }
        _ => return None,
    }
    Some(h)
}
/// hats that sit over the hair press it down above this line (y, and how much it drops towards the back)
fn pressed(hat: usize) -> Option<(f32, f32)> {
    match hat {
        1 | 2 => Some((0.46, 0.10)),
        3 => Some((0.40, 0.14)),
        7 => Some((0.52, 0.12)),
        8 | 9 => Some((0.56, 0.0)),
        10 => Some((0.50, 0.05)),
        _ => None,
    }
}
fn press_down(p: V, base: f32, press: Option<(f32, f32)>) -> f32 {
    let Some((y, drop)) = press else { return -9.0 };
    // under the hat only the thin layer stays
    (base - 0.055).min(p.1 - y - drop * p.2)
}
fn hair(o: &mut Out, d: &Def) {
    let (i, hat, fi) = (d.i("hair"), d.i("hat"), d.i("face"));
    let Some(h) = style(i) else { return };
    let sk = skull(fi);
    let col = rgb(d.c("hairCol"));
    let flip = if d.i("hairFlip") == 1 { -1.0 } else { 1.0 };
    let press = pressed(hat);
    let short = i == 1 || i == 9;
    let skin = rgb(d.c("skin"));
    let paint: Paint = Arc::new(move |p, _| {
        let a = p.0.atan2(-p.2 + 0.1);
        let s = ((a * 23.0).sin() * 0.5 + (a * 41.0 + 1.3).sin() * 0.3) * 0.08;
        let mut c = mul(col, 0.92 + s + 0.12 * step(-1.2, 1.0, p.1));
        if short && (i == 1 || p.0.abs() > 0.2) && (p - v(0.0, 0.05, 0.0)).len() < 1.16 {
            c = blend(c, skin, 0.22);
        }
        (c, 0.0)
    });
    let f = move |p: V| {
        let p = v(p.0 * flip, p.1, p.2);
        let base = sk(p);
        let mut near = 9.0f32;
        for t in &h.locks {
            near = join(near, t.d(p), 0.035);
        }
        for &(c, r) in &h.puffs {
            near = join(near, ball(p, c, r), 0.05);
        }
        // the layer on the head, with its strands running from the crown
        let mut cap = base - h.cap;
        if h.groove > 0.0 && cap < 0.2 {
            let q = p - v(0.0, 0.08, -0.03);
            let w = q.1 * 0.50 + q.2 * 0.866;
            let a = q.0.atan2(w);
            cap += h.groove * (a * 26.0 + (a * 7.0).sin()).sin() * step(0.10, 0.6, q.0.hypot(w));
        }
        if i == 8 {
            let s = |a: f32, b: f32, c: f32| (a * 15.0 + b * 4.0).sin() * (b * 15.0 + c * 5.0).sin() * (c * 15.0 + a * 3.0).sin();
            let ball = egg(p, v(0.0, 0.36, -0.22), v(1.52, 1.32, 1.30));
            cap = ball.max(-0.6) + 0.030 * s(p.0, p.1, p.2) + 0.014 * s(p.2 * 1.7, p.0 * 1.7, p.1 * 1.7);
            return both(cap, -egg(p, v(0.0, -0.42, 1.00), v(0.94, 0.98, 1.10)), 0.30).min(9.0).max(if press.is_some() { press_down(p, base, press) } else { -9.0 });
        }
        let (top, w) = h.open;
        let face = egg(p, v(0.0, -0.38, 0.98), v(w, top + 0.38, 0.92));
        cap = both(cap, -face, if i == 8 { 0.35 } else { 0.10 });
        // down to the neck behind, only to the ears in front
        cap = both(cap, h.nape - 0.05 * (p.0.atan2(-p.2) * 8.0).cos() - 0.05 * (1.0 - p.0.abs()) - p.1 + ((p.2 + 0.10) * 1.0).clamp(-0.12, 0.42), 0.10);
        let mut all = join(cap, near, 0.05);
        if press.is_some() {
            all = both(all, press_down(p, base, press), 0.06);
        }
        all
    };
    let far = if matches!(i, 8) { 1.95 } else { 1.85 };
    o.add(format!("hair{}|{}|{:?}|{}", i, fi, press, flip), true, if i == 8 { Mat::Knit } else { Mat::Hair }, 0.042, v(-far, -2.05, -2.0), v(far, 1.95, 1.75), paint, f);
}
fn brows(o: &mut Out, d: &Def, mood: usize) {
    let k = d.i("brows");
    if k == 0 {
        return;
    }
    // thickness, how high the middle bows, how much the inner end drops, where it starts and ends, its ends' taper
    const B: [[f32; 6]; 12] = [
        [0.0; 6],
        [0.022, 0.035, 0.00, 0.22, 0.52, 0.6],
        [0.036, 0.040, 0.00, 0.21, 0.52, 0.5],
        [0.052, 0.035, 0.00, 0.20, 0.54, 0.7],
        [0.068, 0.045, 0.01, 0.18, 0.56, 0.8],
        [0.034, 0.085, 0.01, 0.20, 0.54, 0.4],
        [0.040, 0.000, 0.00, 0.21, 0.53, 0.9],
        [0.044, 0.020, 0.075, 0.19, 0.53, 0.5],
        [0.038, 0.020, -0.070, 0.21, 0.52, 0.5],
        [0.050, 0.015, 0.00, 0.28, 0.45, 0.9],
        [0.055, 0.000, 0.00, 0.36, 0.37, 1.0],
        [0.046, 0.030, 0.02, 0.00, 0.54, 0.8],
    ];
    let b = B[k];
    let (dy, tilt) = [(0.0, 0.0), (0.05, 0.0), (0.06, 0.0), (0.12, 0.0), (0.03, 0.0), (0.0, 0.03), (0.02, -0.02), (-0.03, 0.11), (0.02, -0.10)][mood.min(8)];
    let size = d.d("browSize") as f32;
    let gap = d.d("browSpace") as f32 / 100.0;
    let y = 0.33 - d.d("browY") as f32 / 100.0 + dy;
    let turn = (d.d("browTilt") as f32).to_radians() + 0.0;
    let sk = skull(d.i("face"));
    let mk = |s: f32| {
        let pts = (0..=8)
            .map(|q| {
                let u = q as f32 / 8.0;
                let x = b[3] + (b[4] - b[3]) * u;
                let mx = (b[3] + b[4]) / 2.0;
                let mut yy = b[1] * (u * PI).sin() * 1.0 - (b[2] + tilt) * (1.0 - 2.0 * u);
                yy -= (x - mx) * turn.tan();
                let x = (mx + (x - mx) * size + gap).max(0.0);
                let r = b[0] * size * (1.0 - (1.0 - b[5]) * (u - 0.35).max(0.0) / 0.65).max(0.2);
                let wx = if s > 0.0 && mood == 5 { 0.05 } else { 0.0 };
                (v(s * x, y + yy + wx, front(&sk, x, y + yy + wx) - 0.002), r)
            })
            .collect();
        Tube::along(pts, Some((v(s * 0.3, 0.1, 1.0), 1.5)))
    };
    let (l, r) = (mk(-1.0), mk(1.0));
    let c = mul(rgb(d.c("browCol")), 0.85);
    let key = format!("brow{}|{}|{}|{:.2}|{:.3}|{:.3}|{:.3}", k, d.i("face"), mood, size, gap, y, turn);
    o.add(key, true, Mat::Cloth, 0.022, v(-0.9, y - 0.35, 0.2), v(0.9, y + 0.35, 1.15), flat(c), move |p| l.d(p).min(r.d(p)));
}
fn beard(o: &mut Out, d: &Def) {
    let k = d.i("beard");
    if k < 2 {
        return;
    }
    let sk = skull(d.i("face"));
    let my = -0.45 - d.d("mouthY") as f32 / 100.0;
    let c = rgb(d.c("beardCol"));
    let mut t: Vec<Tube> = vec![];
    if matches!(k, 2 | 3 | 4 | 6) {
        let up = my + 0.135;
        for s in [-1.0f32, 1.0] {
            let z = |x: f32, y: f32| front(&sk, x, y) + 0.02;
            let (a, b) = (v(s * 0.02, up, z(0.02, up)), v(s * 0.15, up + 0.005, z(0.15, up)));
            let e = if k == 3 { v(s * 0.40, up + 0.12, z(0.36, up) + 0.03) } else { v(s * 0.30, up - 0.09, z(0.30, up - 0.09)) };
            let r = if k == 4 { [0.055, 0.05, 0.02] } else { [0.075, 0.08, 0.015] };
            t.push(Tube::new(a, b, e, r, Some((v(0.0, 0.0, 1.0), 1.2))));
            if k == 3 {
                t.push(Tube::new(v(s * 0.36, up + 0.04, z(0.36, up) + 0.02), v(s * 0.45, up + 0.10, z(0.40, up) + 0.04), v(s * 0.38, up + 0.17, z(0.36, up) + 0.05), [0.045, 0.04, 0.012], None));
            }
        }
    }
    if k == 8 {
        t.push(Tube::new(v(0.0, my - 0.11, front(&sk, 0.0, my - 0.11)), v(0.0, my - 0.16, front(&sk, 0.0, my - 0.16) + 0.01), v(0.0, my - 0.22, front(&sk, 0.0, my - 0.22)), [0.05, 0.055, 0.02], None));
    }
    if k == 4 {
        for q in 0..5 {
            let x = (q as f32 - 2.0) * 0.062;
            let y = my - 0.14;
            let z = |yy: f32| front(&sk, x, yy);
            let low = my - 0.62 + x.abs() * 0.9;
            t.push(Tube::new(v(x * 0.8, y, z(y)), v(x * 1.25, my - 0.34, z(my - 0.34) + 0.05), v(x * 0.35, low, z(my - 0.40) + 0.06), [0.045, 0.085, 0.015], None));
        }
    }
    let shell = matches!(k, 5..=7);
    let thick = [0.0, 0.0, 0.0, 0.0, 0.08, 0.055, 0.15, 0.05][k.min(7)];
    let paint: Paint = Arc::new(move |p, _| (mul(c, 0.92 + 0.07 * (p.0 * 60.0).sin()), 0.0));
    let f = move |p: V| {
        let mut m = 9.0f32;
        for q in &t {
            m = join(m, q.d(p), 0.03);
        }
        if shell {
            let long = if k == 6 { 0.10 * step(-0.5, -1.0, p.1) } else if k == 4 { 0.06 } else { 0.0 };
            let mut s = sk(p) - thick - long + if k >= 5 { 0.012 * ((p.0 * 30.0).sin() * (p.1 * 9.0).cos()) } else { 0.0 };
            let q = side(p);
            // where it grows: under a line from the ears to the corners of the mouth
            let line = match k {
                4 => q.0 - 0.20,
                7 => {
                    let low = p.1 - (-0.10 - 0.0 * q.0);
                    low.max(-(egg(p, v(0.0, -0.28, 0.9), v(0.74, 0.50, 0.9))))
                }
                _ => p.1 - (my + 0.10 + (q.0 - 0.25).max(0.0) * 0.55),
            };
            s = both(s, line, 0.06);
            s = both(s, if k == 4 { p.1 - (my - 0.11) } else { -0.35 - p.2 }, 0.05);
            if k != 4 {
                s = both(s, -egg(p, v(0.0, my + 0.01, 1.0), v(0.25, 0.115, 0.6)), 0.05);
            }
            m = join(m, s, 0.04);
        }
        m
    };
    o.add(format!("beard{}|{}|{:.3}", k, d.i("face"), my), true, Mat::Hair, 0.036, v(-1.2, -1.45, -0.6), v(1.2, 0.2, 1.4), paint, f);
}

// ---------- hats, glasses, earrings ----------
fn hats(o: &mut Out, d: &Def) {
    let k = d.i("hat");
    let sk = skull(d.i("face"));
    let c = rgb(d.c("hatCol"));
    let c2 = other(c);
    let (lo, hi) = (v(-2.2, -1.0, -2.0), v(2.2, 2.9, 2.2));
    let key = |n: &str| format!("hat{}{}|{}", k, n, d.i("face"));
    // the crown of a cap, down to a line around the head
    let dome = move |p: V, t: f32, y: f32, drop: f32| both(sk(p) - t, y + drop * p.2 - p.1, 0.04);
    match k {
        1 | 2 => {
            let s = if k == 1 { 1.0 } else { -1.0 };
            let drop = if k == 1 { 0.10 } else { 0.10 };
            let paint: Paint = Arc::new(move |p, _| {
                let a = p.0.atan2(p.2);
                let seam = (a * 3.0).sin().abs() < 0.035 && p.1 > 0.4;
                (if seam { mul(c, 0.72) } else { c }, 0.0)
            });
            o.add(key("a"), true, Mat::Cloth, 0.045, lo, hi, paint, move |p| {
                let d1 = dome(p, 0.17, 0.38, drop) - 0.02 * step(0.6, 1.1, p.1);
                let button = egg(p, v(0.0, 1.27, -0.05), v(0.10, 0.05, 0.10));
                join(d1, button, 0.03)
            });
            o.add(key("b"), true, Mat::Cloth, 0.036, lo, hi, flat(c2), move |p| {
                let q = v(p.0, p.1, p.2 * s);
                let bend = 0.42 - 0.20 * q.0 * q.0 - (q.2 - 1.0).max(0.0) * 0.16;
                let shape = egg(v(q.0, 0.0, q.2), v(0.0, 0.0, 0.92), v(0.74, 1.0, 0.82));
                both(both(shape, (q.1 - bend).abs() - 0.035, 0.05), 0.55 - q.2, 0.05)
            });
        }
        3 => {
            let knit: Paint = Arc::new(move |p, _| (mul(c, 0.94 + 0.06 * ((p.0.atan2(p.2) * 40.0).sin())), 0.0));
            o.add(key("a"), true, Mat::Knit, 0.042, lo, hi, knit, move |p| {
                let a = p.0.atan2(p.2);
                let body = dome(p, 0.19 + 0.012 * (a * 26.0).sin() + 0.08 * step(0.7, 1.2, p.1), 0.42, 0.14);
                body
            });
            o.add(key("b"), true, Mat::Knit, 0.036, lo, hi, flat(blend(c, [1.0; 3], 0.14)), move |p| {
                let a = p.0.atan2(p.2);
                let y = p.1 - 0.14 * p.2;
                both(sk(p) - 0.25 - 0.016 * (a * 34.0).sin(), (y - 0.45).abs() - 0.15, 0.08)
            });
            o.add(key("c"), true, Mat::Knit, 0.042, lo, hi, flat(blend(c, [1.0; 3], 0.55)), move |p| {
                let q = p - v(0.0, 1.50, -0.05);
                q.len() - 0.25 - 0.03 * ((q.0 * 26.0).sin() * (q.1 * 26.0).sin() * (q.2 * 26.0).sin())
            });
        }
        4 => {
            o.add(key("a"), true, Mat::Metal, 0.03, lo, hi, flat(c), move |p| {
                let q = p - v(0.0, 0.98, -0.04);
                let a = q.0.atan2(q.2);
                let r = q.0.hypot(q.2);
                let wave = 0.27 + 0.20 * (1.0 - (((a / TAU * 7.0).fract() + 1.0).fract() * 2.0 - 1.0).abs()) * 2.0 - 0.2;
                let wall = (r - (0.62 + q.1 * 0.16)).abs() - 0.035;
                let w = both(wall, (q.1 - wave * 0.5).abs() - (0.15 + wave * 0.5), 0.03);
                let mut b = w;
                for k in 0..7 {
                    let an = (k as f32 + 0.5) / 7.0 * TAU;
                    b = b.min(ball(q, v(an.sin() * 0.72, 0.47, an.cos() * 0.72), 0.065));
                }
                b.min(ring_y(q, v(0.0, -0.13, 0.0), 0.61, 0.05))
            });
            o.add(key("b"), true, Mat::Plastic, 0.03, lo, hi, glossy([0.75, 0.03, 0.09], 0.8), move |p| {
                let q = p - v(0.0, 0.98, -0.04);
                let mut b = 9.0f32;
                for k in 0..7 {
                    let an = k as f32 / 7.0 * TAU;
                    b = b.min(egg(q, v(an.sin() * 0.655, 0.03, an.cos() * 0.655), v(0.065, 0.075, 0.065)));
                }
                b
            });
        }
        5 => o.add(key("a"), true, Mat::Knit, 0.036, lo, hi, flat(c), move |p| {
            let y = p.1 + 0.05 * p.2;
            both(sk(p) - 0.26, (y - 0.58).abs() - 0.13, 0.09)
        }),
        6 => {
            let at = v(0.60, 0.98, 0.18);
            o.add(key("a"), true, Mat::Cloth, 0.034, lo, hi, flat(c), move |p| {
                let q = (p - at).turn(0.0, 0.0, 0.45);
                let w = side(q);
                let wing = egg(w, v(0.30, 0.02, 0.0), v(0.27, 0.23, 0.13));
                let dent = egg(w, v(0.34, 0.0, 0.14), v(0.16, 0.09, 0.09));
                join(both(wing, -dent, 0.05), egg(q, v(0.0, 0.0, 0.05), v(0.11, 0.12, 0.12)), 0.03)
            });
        }
        7 => {
            o.add(key("a"), true, Mat::Knit, 0.045, lo, hi, flat(c), move |p| {
                let q = (p - v(-0.16, 0.86, -0.08)).turn(0.0, 0.10, 0.22);
                let puff = egg(q, v(0.0, 0.10, 0.0), v(1.20, 0.34, 1.12));
                let band = both(sk(p) - 0.13, (p.1 - 0.12 * p.2 - 0.58).abs() - 0.10, 0.05);
                join(join(puff, band, 0.12), stick(q, v(0.0, 0.40, 0.0), v(0.05, 0.60, 0.0), 0.05, 0.035), 0.05)
            });
        }
        8 => {
            let band = other(c);
            let paint: Paint = Arc::new(move |p, _| (if p.1 < 0.80 && p.1 > 0.62 && p.0.hypot(p.2) < 1.22 { band } else { c }, 0.0));
            o.add(key("a"), true, Mat::Cloth, 0.045, lo, hi, paint, move |p| {
                let r = p.0.hypot(p.2 + 0.02);
                let lift = 0.58 + 0.42 * (p.0.abs() - 0.75).max(0.0).powf(1.4) - 0.10 * (p.2.abs() - 0.7).max(0.0);
                let brim = both(egg(v(p.0, 0.0, p.2), v(0.0, 0.0, 0.0), v(1.75, 1.0, 1.62)), (p.1 - lift).abs() - 0.045, 0.05);
                let crown = both(egg(p, v(0.0, 0.70, -0.02), v(1.03, 0.98, 1.0)), 0.52 - p.1, 0.03);
                let dent = egg(p, v(0.0, 1.78, 0.0), v(0.22, 0.30, 0.85));
                let pinch = egg(side(p), v(0.72, 1.50, 0.62), v(0.22, 0.30, 0.34));
                let _ = r;
                join(both(both(crown, -dent, 0.18), -pinch, 0.16), brim, 0.05)
            });
        }
        9 => {
            let band = if lum(c) > 0.35 { [0.02, 0.02, 0.03] } else { [0.70, 0.03, 0.06] };
            let paint: Paint = Arc::new(move |p, _| (if p.1 < 0.92 && p.1 > 0.67 && p.0.hypot(p.2) < 1.0 { band } else { c }, 0.3));
            o.add(key("a"), true, Mat::Cloth, 0.045, lo, hi, paint, move |p| {
                let q = v(p.0, p.1, p.2 + 0.02);
                let r = q.0.hypot(q.2);
                let brim = both(r - 1.36, (q.1 - 0.62 - 0.10 * (r - 0.9).max(0.0)).abs() - 0.04, 0.04);
                let tube = both(r - (0.88 + 0.10 * (q.1 - 1.2).powi(2)), (q.1 - 1.24).abs() - 0.66, 0.06);
                join(brim, tube, 0.04)
            });
        }
        10 => {
            let star = [0.95, 0.72, 0.12];
            let paint: Paint = Arc::new(move |p, _| {
                for (a, y, r) in [(0.2f32, 1.02f32, 0.13f32), (-0.75, 1.42, 0.10), (0.95, 1.55, 0.09), (-0.15, 1.82, 0.075), (-1.6, 1.05, 0.12), (2.4, 1.2, 0.12)] {
                    let w = 0.95 - (p.1 - 0.6) * 0.42;
                    let mut x = p.0.atan2(p.2) - a;
                    if x > PI {
                        x -= TAU;
                    }
                    let (x, y) = (x * w, p.1 - y);
                    let an = x.atan2(y);
                    let k = (an * 5.0).cos() * 0.26 + 0.74;
                    if x.hypot(y) < r * k {
                        return (star, 0.8);
                    }
                }
                (if p.1 < 0.88 && p.1 > 0.68 && p.0.hypot(p.2) < 1.06 { blend(star, c, 0.15) } else { c }, 0.0)
            });
            o.add(key("a"), true, Mat::Cloth, 0.045, lo, hi, paint, move |p| {
                let bend = (p.1 - 1.4).max(0.0).powi(2) * 0.34;
                let q = v(p.0 - bend, p.1, p.2 + 0.03);
                let r = q.0.hypot(q.2);
                let cone = both(stick(q, v(0.0, 0.55, 0.0), v(0.0, 2.55, 0.0), 0.94, 0.05), 0.55 - q.1, 0.03) + 0.018 * ((q.1 * 9.0 + q.0 * 2.0).sin());
                let r2 = p.0.hypot(p.2 + 0.03);
                let brim = both(r2 - 1.62, (p.1 - 0.60 + 0.06 * (p.0 * 2.0).sin()).abs() - 0.045, 0.05);
                let _ = r;
                join(cone, brim, 0.07)
            });
        }
        11 | 12 => {
            let pink = [0.95, 0.42, 0.50];
            let inner = move |p: V| {
                let q = side(p);
                if k == 11 { egg(q.turn(0.0, 0.0, 0.14), v(0.55, 1.42, 0.13), v(0.10, 0.42, 0.05)) } else { stick(q, v(0.56, 0.95, 0.10), v(0.70, 1.28, 0.08), 0.13, 0.02) }
            };
            let paint: Paint = Arc::new(move |p, n| (if inner(p) < 0.03 && n.2 > 0.2 { pink } else { c }, 0.0));
            o.add(key("a"), true, Mat::Knit, 0.038, lo, hi, paint, move |p| {
                let q = side(p);
                let band = both(ring_like(&sk, p), 0.1 - p.1, 0.03);
                let ear = if k == 11 {
                    let w = q.turn(0.0, 0.0, 0.14);
                    both(egg(w, v(0.55, 1.38, 0.0), v(0.21, 0.66, 0.13)), -egg(w, v(0.55, 1.42, 0.17), v(0.12, 0.46, 0.09)), 0.05)
                } else {
                    let e = stick(q, v(0.55, 0.85, 0.0), v(0.76, 1.46, -0.02), 0.29, 0.02);
                    both(e, -stick(q, v(0.55, 0.92, 0.22), v(0.72, 1.32, 0.12), 0.16, 0.02), 0.05)
                };
                join(band, ear, 0.05)
            });
        }
        13 => {
            o.add(key("a"), true, Mat::Plastic, 0.034, lo, hi, glossy(c, 0.5), move |p| {
                let q = side(p);
                let band = both((p.0.hypot((p.1 - 0.02) * 0.93) - 1.215).abs() - 0.045, (p.2 + 0.05).abs() - 0.11, 0.04).max(-0.05 - p.1);
                let cup = stick(q, v(1.05, -0.05, -0.05), v(1.24, -0.05, -0.05), 0.28, 0.25);
                join(band, cup, 0.04)
            });
            o.add(key("b"), true, Mat::Cloth, 0.036, lo, hi, flat([0.02, 0.02, 0.026]), move |p| {
                let q = side(p);
                stick(q, v(0.95, -0.05, -0.05), v(1.08, -0.05, -0.05), 0.31, 0.30)
            });
        }
        14 => {
            let at = v(0.74, 0.72, 0.50);
            let paint: Paint = Arc::new(move |p, _| {
                let q = (p - at).turn(-0.85, 0.45, 0.0);
                (if q.0.hypot(q.1) < 0.115 { [0.98, 0.62, 0.06] } else { mul(c, 0.8 + 0.8 * q.0.hypot(q.1)) }, 0.0)
            });
            o.add(key("a"), true, Mat::Cloth, 0.028, lo, hi, paint, move |p| {
                let q = (p - at).turn(-0.85, 0.45, 0.0);
                let mut b = egg(q, v(0.0, 0.0, 0.05), v(0.12, 0.12, 0.10));
                for k in 0..5 {
                    let a = k as f32 / 5.0 * TAU + 0.3;
                    b = join(b, egg(q, v(a.cos() * 0.20, a.sin() * 0.20, 0.0), v(0.155, 0.155, 0.07)), 0.03);
                }
                b
            });
        }
        _ => {}
    }
}
/// a thin band over the top of the head, ear to ear
fn ring_like(sk: &impl Fn(V) -> f32, p: V) -> f32 {
    both((sk(p) - 0.14).abs() - 0.03, (p.2 + 0.0).abs() - 0.075, 0.04)
}
fn glasses(o: &mut Out, d: &Def) {
    let k = d.i("glasses");
    if k == 0 {
        return;
    }
    let sk = skull(d.i("face"));
    let c = rgb(d.c("glassCol"));
    let z = d.d("glassSize") as f32;
    let y = 0.0 - d.d("glassY") as f32 / 100.0;
    let ex = 0.37 + d.d("eyeSpace") as f32 / 200.0;
    let wide = front_x(&sk);
    // clear of the eyes, the nose's bridge and the cheeks
    let fz = front(&sk, ex, y).max(front(&sk, ex, y - 0.22 * z)).max(front(&sk, 0.12, y)) + 0.06;
    let hs = 0.30f32;
    // the outline of one lens, in its own flat coordinates (minus inside)
    let lens = move |x: f32, y: f32| -> f32 {
        let (x, y) = (x / z, y / z);
        z * match k {
            2 => block(v(x, y, 0.0), V::default(), v(0.28, 0.21, 9.0), 0.08),
            3 => block(v(x, y, 0.0), V::default(), v(0.29, 0.15, 9.0), 0.10),
            4 => {
                let up = (x + 0.05).max(0.0) * 0.42;
                egg(v(x, y - up * 0.6, 0.0), V::default(), v(0.31, 0.19 + up * 0.25, 9.0))
            }
            5 => block(v(x, y + 0.02 - x * 0.05, 0.0), V::default(), v(0.31, 0.20, 9.0), 0.13),
            6 => egg(v(x + (y * 0.25), y + 0.03, 0.0), V::default(), v(0.29 + y * 0.18, 0.25, 9.0)),
            7 => {
                let r = x.hypot(y);
                let a = x.atan2(y);
                let t = ((a / TAU * 5.0 + 1000.0).fract() - 0.5).abs() * 2.0;
                (r - (0.21 + 0.15 * t)) * 0.62
            }
            8 => block(v(x, y, 0.0), V::default(), v(0.40, 0.27, 9.0), 0.20),
            _ => x.hypot(y) - 0.265,
        }
    };
    let one = k == 9;
    let gog = k == 8;
    // each lens curves a little back towards the side
    let bend = move |p: V| -> V {
        let x = p.0.abs();
        v(if one { p.0 - ex } else { x - ex }, p.1 - y, p.2 - fz + (x - 0.1).max(0.0).powi(2) * 0.30)
    };
    let thick = match k { 1 => 0.028, 3 | 6 => 0.018, 5 => 0.032, 8 => 0.06, 9 => 0.024, _ => 0.032 };
    let mat = if matches!(k, 6 | 9 | 3) { Mat::Metal } else { Mat::Plastic };
    let key = format!("glass{}|{}|{:.2}|{:.3}|{:.3}", k, d.i("face"), z, y, ex);
    let (lo, hi) = (v(-1.4, -1.0, -0.6), v(1.4, 0.8, 1.5));
    o.add(format!("{}f", key), true, mat, 0.024, lo, hi, glossy(c, 0.5), move |p| {
        let q = bend(p);
        let edge = lens(q.0, q.1);
        let deep = if gog { q.2 + 0.05 } else { q.2 };
        let mut f = (edge.max(-9.0).powi(2) + if gog { (deep.abs() - 0.10).max(0.0).powi(2) } else { deep * deep }).sqrt() - thick;
        if one {
            if p.0 < 0.0 {
                f = 9.0;
            }
            let ch = (0..7).fold(9.0f32, |m, i| {
                let t = i as f32 / 6.0;
                let x = ex + 0.27 * z + 0.05 * t + 0.10 * (t * PI).sin();
                m.min(ball(p, v(x, y - 0.12 - 0.62 * t, front(&sk, x.min(0.8), (y - 0.12 - 0.62 * t).max(-0.8)) + 0.03), 0.024))
            });
            return f.min(ch);
        }
        let s = side(p);
        let by = y + 0.07 * z;
        let bridge = stick(s, v(0.0, by + 0.02, fz), v(ex - hs * z * 0.82, by - 0.01, fz), thick * 0.9, thick * 0.9);
        let ax = ex + hs * z * 0.96;
        let az = fz - (ax - 0.1).powi(2) * 0.30;
        let arm = if gog {
            both(sk(p) - 0.15, (p.1 - y).abs() - 0.10, 0.04).max(-(0.55 - p.2).max(-9.0)).max(p.2 - 0.62)
        } else {
            stick(s, v(ax, y + 0.06, az), v(wide + 0.05, y + 0.07, 0.10), thick * 0.85, thick * 0.85).min(stick(s, v(wide + 0.05, y + 0.07, 0.10), v(wide + 0.04, y - 0.02, -0.20), thick * 0.85, thick * 0.7))
        };
        join(f, bridge.min(arm), 0.03)
    });
    let (tint, a) = match k {
        5 => ([0.010, 0.011, 0.016], 0.90),
        6 => ([0.10, 0.055, 0.02], 0.72),
        7 => (mul(c, 0.6), 0.55),
        8 => ([0.10, 0.42, 0.55], 0.42),
        _ => ([0.75, 0.88, 1.0], 0.10),
    };
    o.add(format!("{}g", key), true, Mat::Glass, 0.034, lo, hi, glossy(tint, a), move |p| {
        if one && p.0 < 0.0 {
            return 0.5;
        }
        let q = bend(p);
        both(lens(q.0, q.1), q.2.abs() - 0.02, 0.01)
    });
}
fn earrings(o: &mut Out, d: &Def) {
    let k = d.i("earrings");
    if k == 0 {
        return;
    }
    let x = front_x(&skull(d.i("face"))) + 0.05;
    let c = rgb(d.c("earCol"));
    o.add(format!("ring{}|{}", k, d.i("face")), true, Mat::Metal, 0.022, v(-1.5, -0.75, -0.4), v(1.5, 0.0, 0.5), flat(c), move |p| {
        let q = side(p) - v(x, -0.28, 0.02);
        match k {
            1 => ball(q, v(0.0, 0.0, 0.02), 0.055),
            2 => ring_z(q.turn(0.5, 0.0, 0.0), v(0.0, -0.14, 0.0), 0.12, 0.024),
            _ => {
                let w = q - v(0.0, -0.10, 0.05);
                let a = w.0.atan2(w.1);
                let r = w.0.hypot(w.1);
                let t = ((a / TAU * 5.0 + 1000.0).fract() - 0.5).abs() * 2.0;
                both((r - (0.06 + 0.07 * t)) * 0.7, w.2.abs() - 0.03, 0.02)
            }
        }
    });
}

// ---------- the body ----------
/// where the arms go in each pose: shoulder and elbow angles (0 is down, 90 out) and how far forward, left then right
const ARMS: [[[f32; 4]; 2]; 7] = [
    [[20.0, 0.05, 9.0, 0.22], [20.0, 0.05, 9.0, 0.22]],
    [[20.0, 0.05, 9.0, 0.22], [98.0, 0.25, 146.0, 0.35]],
    [[104.0, 0.25, 142.0, 0.35], [104.0, 0.25, 142.0, 0.35]],
    [[54.0, -0.15, -52.0, 0.25], [54.0, -0.15, -52.0, 0.25]],
    [[20.0, 0.05, 9.0, 0.22], [72.0, 0.55, 84.0, 0.75]],
    [[26.0, 0.45, -88.0, 0.60], [30.0, 0.55, -160.0, 0.75]],
    [[34.0, 0.10, 118.0, 0.45], [34.0, 0.10, 118.0, 0.45]],
];
#[derive(Clone, Copy)]
struct Limb {
    sh: V,
    el: V,
    hand: V,
}
fn arms(b: &Body, pose: usize, walk: f32) -> [Limb; 2] {
    let a = ARMS[pose.min(6)];
    std::array::from_fn(|i| {
        let s = if i == 0 { -1.0 } else { 1.0 };
        let dir = |an: f32, fwd: f32| v(s * an.to_radians().sin(), -an.to_radians().cos(), fwd).norm();
        let sw = if walk != 0.0 { s * walk.sin() * 0.55 } else { 0.0 };
        let sh = v(s * 0.33 * b.b, b.sh - 0.20, 0.0);
        let el = sh + dir(a[i][0], a[i][1] + sw) * (0.39 * b.h);
        let hand = el + dir(a[i][2], a[i][3] + sw) * (0.39 * b.h);
        Limb { sh, el, hand }
    })
}
fn legs(b: &Body, walk: f32) -> [(V, V, V); 2] {
    std::array::from_fn(|i| {
        let s = if i == 0 { -1.0 } else { 1.0 };
        let (fz, up) = if walk == 0.0 { (0.0, 0.0) } else { (-s * walk.sin() * 0.26, (s * walk.cos()).max(0.0) * 0.12) };
        let x = s * 0.195 * b.b;
        let foot = v(x + s * 0.015, 0.17 + up, fz);
        let hip = v(x, b.hip, 0.0);
        let mut knee = (hip + foot) * 0.5;
        knee.2 += 0.03 + up * 0.8;
        (hip, knee, foot)
    })
}
fn limb(p: V, a: V, m: V, z: V, r: [f32; 3]) -> f32 {
    join(stick(p, a, m, r[0], r[1]), stick(p, m, z, r[1], r[2]), 0.05)
}
fn torso(b: &Body, p: V, g: f32) -> f32 {
    let q = v(p.0, p.1, p.2 * 1.16);
    let t = stick(q, v(0.0, b.hip + 0.08, 0.0), v(0.0, b.sh - 0.30, 0.0), 0.355 * b.b + g, 0.30 * b.b + g) / 1.08;
    let s = stick(p, v(-0.20 * b.b, b.sh - 0.17, 0.0), v(0.20 * b.b, b.sh - 0.17, 0.0), 0.15 + g, 0.15 + g);
    join(t, s, 0.22)
}
fn star2(x: f32, y: f32, r: f32) -> f32 {
    let a = x.atan2(y);
    let t = ((a / TAU * 5.0 + 1000.0).fract() - 0.5).abs() * 2.0;
    x.hypot(y) - r * (0.48 + 0.52 * t.powf(1.35))
}
fn heart2(x: f32, y: f32, r: f32) -> f32 {
    let (x, y) = (x / r * 1.15, y / r * 1.15 + 0.1);
    (x * x + y * y - 1.0).powi(3) - x * x * y * y * y
}
fn bolt2(x: f32, y: f32, r: f32) -> bool {
    const P: [(f32, f32); 6] = [(0.15, 1.0), (-0.55, -0.1), (-0.05, -0.1), (-0.2, -1.0), (0.55, 0.25), (0.08, 0.25)];
    let (x, y) = (x / r, y / r);
    let mut inside = false;
    for k in 0..6 {
        let ((ax, ay), (bx, by)) = (P[k], P[(k + 5) % 6]);
        if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
            inside = !inside;
        }
    }
    inside
}
/// the pattern of a top, by place
fn pattern(k: usize, a: Rgb, b: Rgb, mid: f32) -> Paint {
    Arc::new(move |p, n| {
        let (x, y) = (p.0, p.1 - mid);
        let hit = match k {
            1 => (y * 6.6).rem_euclid(1.0) < 0.42,
            2 => {
                let (u, w) = (p.0.atan2(p.2 + 0.001) * 0.40, y);
                let r = (w / 0.135).floor();
                let u = u / 0.135 + if r.rem_euclid(2.0) > 0.5 { 0.5 } else { 0.0 };
                ((u - u.floor() - 0.5).powi(2) + (w / 0.135 - r - 0.5).powi(2)).sqrt() < 0.27
            }
            3 => n.2 > 0.1 && star2(x, y - 0.04, 0.19) < 0.0,
            4 => n.2 > 0.1 && heart2(x, y - 0.03, 0.17) < 0.0,
            5 => n.2 > 0.1 && bolt2(x, y - 0.03, 0.20),
            _ => false,
        };
        (if hit { b } else { a }, 0.0)
    })
}

fn clothes(o: &mut Out, d: &Def, pose: usize, walk: f32) {
    let b = Arc::new(Body::new(d));
    let (top, bottom, shoes, neck, back) = (d.i("top"), d.i("bottom"), d.i("shoes"), d.i("neck"), d.i("back"));
    let skin = rgb(d.c("skin"));
    let (tc, tc2, bc, sc) = (rgb(d.c("topCol")), rgb(d.c("topCol2")), rgb(d.c("bottomCol")), rgb(d.c("shoeCol")));
    let ar = arms(&b, pose, walk);
    let lg = legs(&b, walk);
    let size = format!("{:.3}|{:.3}|{}|{:.2}", b.h, b.b, pose, walk);
    let still = format!("{:.3}|{:.3}", b.h, b.b);
    let (lo, hi) = (v(-1.6, -0.02, -0.9), v(1.6, b.sh + 0.95, 1.1));
    let tlo = v(-0.95, 0.1, -0.8);

    // ----- what shows of the body: neck, arms, hands, legs
    let bb = b.clone();
    let bare_legs = matches!(bottom, 1 | 2 | 6) || shoes == 6 || shoes == 3 || top == 8;
    let hands = move |p: V| {
        let mut m = 9.0f32;
        for (i, a) in ar.iter().enumerate() {
            let s = if i == 0 { -1.0 } else { 1.0 };
            let along = (a.hand - a.el).norm();
            // a mitten with a thumb, on the side towards the body (or up)
            let palm = a.hand + along * 0.03;
            let mut h = stick(p, palm, palm + along * 0.10, 0.128, 0.105);
            let mut th = v(-s, 0.25, 0.55);
            th = (th - along * th.dot(along)).norm();
            h = join(h, stick(p, palm + th * 0.05, palm + th * 0.145 + along * 0.06, 0.055, 0.045), 0.04);
            if pose == 4 && i == 1 {
                h = join(h, stick(p, palm + along * 0.08, palm + along * 0.30, 0.050, 0.042), 0.03);
            }
            m = m.min(h);
        }
        m
    };
    o.add(format!("bare{}|{}|{}", bare_legs, shoes == 6 || shoes == 3, size), false, Mat::Skin, 0.034, lo, hi, flat(skin), move |p| {
        let mut m = stick(p, v(0.0, bb.sh - 0.25, -0.02), v(0.0, bb.sh + 0.25, -0.02), 0.17, 0.16);
        m = join(m, torso(&bb, p, -0.02), 0.10);
        for a in &ar {
            m = join(m, limb(p, a.sh, a.el, a.hand, [0.125, 0.105, 0.09]), 0.05);
        }
        m = join(m, hands(p), 0.04);
        if bare_legs {
            for (h, k, f) in &lg {
                m = m.min(limb(p, *h, *k, *f, [0.16, 0.135, 0.105]));
                if shoes == 6 || shoes == 3 {
                    m = join(m, both(egg(p, *f + v(0.0, -0.08, 0.09), v(0.135, 0.11, 0.24)), f.1 - 0.165 - p.1, 0.03), 0.06);
                }
            }
        }
        m
    });

    // ----- the bottoms
    let overalls = top == 9;
    let bcol = if overalls { tc } else { bc };
    let kind = if overalls { 0 } else { bottom };
    if top != 8 {
        let bb = b.clone();
        let hip = b.hip;
        let jeans = kind == 0;
        let stitch = blend(bcol, [0.85, 0.55, 0.22], 0.55);
        let paint: Paint = Arc::new(move |p, n| {
            if jeans && !overalls {
                // a seam down the outside, pockets
                let q = side(p);
                if (n.2.abs() < 0.10 && q.0 > 0.2 && p.1 < hip) || ((p.1 - hip + 0.03 + (q.0 - 0.24) * 0.6).abs() < 0.010 && q.0 > 0.14 && n.2 > 0.0) {
                    return (stitch, 0.0);
                }
            }
            (bcol, 0.0)
        });
        let grow = [0.045, 0.06, 0.0, 0.055, 0.065, 0.012, 0.0][kind];
        o.add(format!("bottom{}|{}", kind, size), false, Mat::Cloth, 0.036, tlo + v(-0.3, -0.1, -0.1), v(1.25, b.hip + 0.45, 0.95), paint, move |p| {
            let hipd = both(egg(p, v(0.0, bb.hip + 0.03, 0.0), v(0.395 * bb.b, 0.30, 0.355 * bb.b)), p.1 - bb.hip - 0.20, 0.05);
            if matches!(kind, 2 | 6) {
                let len = if kind == 2 { 0.50 } else { 0.27 } * bb.h;
                let t = ((bb.hip + 0.18 - p.1) / (len + 0.18)).clamp(0.0, 1.2);
                let a = p.0.atan2(p.2);
                let r = 0.345 * bb.b + t * if kind == 2 { 0.30 } else { 0.27 } + 0.028 * t * (a * 14.0).sin();
                let q = p.0.hypot(p.2 * 1.10);
                let wall = (q - r) * 0.86;
                let solid = both(wall, (p.1 - (bb.hip + 0.18 - (len + 0.18) / 2.0)).abs() - (len + 0.18) / 2.0, 0.03);
                return both(solid, -both(wall + 0.10, p.1 - (bb.hip - 0.05), 0.02), 0.02);
            }
            let mut m = hipd;
            for (h, k, f) in &lg {
                let r = [0.165 + grow, 0.135 + grow, 0.105 + grow + if kind == 4 { 0.015 } else { 0.0 }];
                let leg = match kind {
                    1 => {
                        let e = h.mix(*k, 0.92);
                        both(stick(p, *h, e + v(0.0, -0.1, 0.0), 0.20, 0.215), e.1 - 0.02 - p.1, 0.03)
                    }
                    3 => {
                        let end = *f + v(0.0, 0.04, 0.0);
                        join(limb(p, *h, *k, end, [r[0], r[1] + 0.02, r[2] + 0.01]), both(stick(p, end + v(0.0, 0.03, 0.0), end + v(0.0, -0.05, 0.0), 0.125, 0.125), (p.1 - end.1 + 0.01).abs() - 0.05, 0.02), 0.03)
                    }
                    5 => limb(p, *h, *k, *f, r),
                    _ => {
                        // a straight leg, cut square at the shoe, with a fold there
                        let end = *f + v(0.0, -0.10, 0.0);
                        let l = both(limb(p, *h, *k, end, [r[0], r[1] + 0.01, r[2] + 0.025]), f.1 - 0.065 - p.1, 0.03);
                        l + 0.009 * step(0.22, 0.0, p.1 - f.1) * ((p.1 - f.1) * 38.0 + p.0 * 9.0).sin()
                    }
                };
                m = join(m, leg, 0.13);
                if kind == 4 {
                    let s = k.0.signum();
                    m = join(m, block(p, *k + v(s * 0.14, 0.10, 0.0), v(0.075, 0.12, 0.11), 0.03), 0.015);
                }
            }
            m
        });
    }

    // ----- shoes
    if shoes != 6 {
        let dark = other(sc);
        let sole_c = match shoes { 2 => [0.05, 0.03, 0.02], 3 => mul(sc, 0.6), 5 => mul(sc, 0.55), _ => [0.86, 0.86, 0.84] };
        let lace = [0.9f32; 3];
        let paint: Paint = Arc::new(move |p, n| {
            for (_, _, f) in &lg {
                let q = p - *f;
                if q.0.abs() < 0.2 && matches!(shoes, 0 | 1) {
                    // laces over the tongue
                    let on_top = n.1 > 0.25 && q.0.abs() < 0.075 && q.2 > 0.04 && q.2 < 0.22;
                    if on_top && ((q.2 * 34.0).sin() > 0.1) {
                        return (lace, 0.0);
                    }
                    if q.2 > 0.225 && q.1 < 0.0 {
                        return (blend(sc, lace, if shoes == 1 { 0.9 } else { 0.0 }), 0.0);
                    }
                    if (n.0.abs() > 0.6) && ((q.2 + 0.03).abs() < 0.035 || (q.2 - 0.06).abs() < 0.02) && q.1 < 0.0 {
                        return (if lum(sc) > 0.5 { dark } else { lace }, 0.0);
                    }
                }
            }
            (sc, if shoes == 5 { 1.0 } else { 0.1 })
        });
        let mat = if matches!(shoes, 2 | 5) { Mat::Plastic } else { Mat::Cloth };
        let (flo, fhi) = (v(-0.75, -0.02, -0.75), v(0.75, 0.95, 0.95));
        o.add(format!("shoe{}|{}", shoes, size), false, mat, 0.03, flo, fhi, paint, move |p| {
            let mut m = 9.0f32;
            for (_, k, f) in &lg {
                let q = p - *f;
                let foot = join(egg(q, v(0.0, -0.055, 0.13), v(0.155, 0.115, 0.19)), egg(q, v(0.0, -0.045, -0.02), v(0.135, 0.13, 0.155)), 0.10);
                let s = match shoes {
                    0 => join(foot, both(stick(q, v(0.0, -0.05, -0.03), v(0.0, 0.05, -0.04), 0.125, 0.128), q.1 - 0.045, 0.03), 0.05),
                    1 => join(foot, both(stick(q, v(0.0, -0.05, -0.03), v(0.0, 0.16, -0.03), 0.128, 0.138), q.1 - 0.14, 0.03), 0.06),
                    2 | 5 => {
                        let up = *k - *f;
                        let t = if shoes == 2 { 0.80 } else { 0.95 };
                        let leg = both(stick(q, v(0.0, -0.05, -0.02), up * t, 0.135, 0.175), (q.1 - up.1 * t + 0.02).max(-0.2 - q.1), 0.03);
                        let cuff = both(stick(q, up * (t - 0.12), up * t, 0.185, 0.19), (q.1 - up.1 * t + 0.06).abs() - 0.035, 0.03);
                        join(join(foot, leg, 0.08), cuff, 0.02)
                    }
                    3 => {
                        let strap = |z: f32, y: f32| both((egg(q, v(0.0, -0.08, 0.09), v(0.135, 0.11, 0.24)) - 0.022).abs() - 0.02, (q.2 - z + (q.1 - y) * 0.4).abs() - 0.038, 0.02);
                        strap(0.17, 0.0).min(strap(0.0, 0.0)).max(-0.13 - q.1)
                    }
                    _ => foot,
                };
                m = m.min(both(s, -0.135 - q.1, 0.02));
            }
            m
        });
        o.add(format!("sole{}|{}", shoes, size), false, Mat::Plastic, 0.03, flo, fhi, glossy(sole_c, -0.2), move |p| {
            let mut m = 9.0f32;
            for (_, _, f) in &lg {
                let q = p - *f;
                let t = if shoes == 2 { 0.045 } else { 0.034 };
                let o2 = join(egg(v(q.0, 0.0, q.2), v(0.0, 0.0, 0.13), v(0.170, 1.0, 0.205)), egg(v(q.0, 0.0, q.2), v(0.0, 0.0, -0.03), v(0.150, 1.0, 0.165)), 0.10);
                m = m.min(both(o2, (q.1 + 0.128).abs() - t, 0.03));
            }
            m
        });
    }

    // ----- the top
    let mid = b.sh - 0.42 * b.h;
    let shirt = if top == 9 || top == 3 { tc2 } else { tc };
    let g = [0.035, 0.03, 0.065, 0.055, 0.06, 0.02, 0.04, 0.04, 0.035, 0.03][top];
    let (sleeve, sr) = match top {
        0 | 7 | 8 | 9 => (0.52, 0.055),
        5 => (0.0, 0.0),
        2 | 4 => (1.86, 0.06),
        3 => (1.86, 0.055),
        _ => (1.86, 0.035),
    };
    let pat = if matches!(top, 3 | 9) { 0 } else { d.i("pattern") };
    let inner = pattern(if matches!(top, 3 | 9) { d.i("pattern") } else { pat }, shirt, if top == 3 || top == 9 { other(tc2) } else { tc2 }, mid);
    let (hip, sh) = (b.hip, b.sh);
    let outer = tc;
    let bw = b.b;
    let trim = if lum(tc) > 0.6 && lum(tc2) > 0.6 { mul(tc2, 0.7) } else { tc2 };
    let paint: Paint = {
        let inner = inner.clone();
        Arc::new(move |p, n| {
            let q = side(p);
            let far = q.0 > 0.40 * bw || p.1 > sh + 0.1;
            match top {
                // the cuffs and the hem in the second colour
                4 if p.1 < hip + 0.03 && !far => return (mul(tc, 0.8), 0.0),
                6 => {
                    if n.2 > 0.3 && q.0 < 0.045 && !far {
                        let t = ((p.1 - hip) / 0.17).fract();
                        if ((t - 0.5) * 0.17).hypot(p.0) < 0.022 {
                            return ([0.85; 3], 0.6);
                        }
                        if (q.0 - 0.042).abs() < 0.005 {
                            return (mul(tc, 0.7), 0.0);
                        }
                    }
                }
                7 => {
                    if far && p.1 > hip {
                        return (trim, 0.0);
                    }
                    if n.0.abs() > 0.86 {
                        return (trim, 0.0);
                    }
                    if pat == 0 && n.2 > 0.1 {
                        // a big 7
                        let (x, y) = (p.0 / 0.15, (p.1 - mid - 0.02) / 0.2);
                        if (y < 0.9 && y > 0.52 && x.abs() < 0.85) || (y <= 0.6 && y > -1.0 && (x - (y - 0.6) * 0.45 - 0.42).abs() < 0.30) {
                            return (trim, 0.0);
                        }
                    }
                }
                _ => {}
            }
            inner(p, n)
        })
    };
    let bb = b.clone();
    let sleeve_at = move |p: V, a: &Limb, part: f32, r: f32| -> f32 {
        // the sleeve, `part` of the way (1 the elbow, 2 the wrist), cut square
        if part <= 0.0 {
            return 9.0;
        }
        if part <= 1.0 {
            let e = a.sh.mix(a.el, part + 0.16);
            let along = (a.el - a.sh).norm();
            both(stick(p, a.sh, e, 0.125 + r, 0.135 + r * 1.2), (p - a.sh.mix(a.el, part + 0.04)).dot(along), 0.025)
        } else {
            let along = (a.hand - a.el).norm();
            let end = a.el.mix(a.hand, part - 1.0);
            both(limb(p, a.sh, a.el, end + along * 0.10, [0.125 + r, 0.112 + r, 0.10 + r]), (p - end).dot(along).max(-9.0).min((p - a.el).dot(along).max(0.0) * 9.0 + (p - end).dot(along)), 0.025)
        }
    };
    let long = if top == 8 { 0.55 * b.h } else if matches!(top, 0 | 5 | 6 | 7) { 0.02 } else { -0.05 };
    o.add(format!("top{}|{}", top, size), false, if matches!(top, 2 | 4) { Mat::Knit } else { Mat::Cloth }, 0.034, lo + v(0.0, 0.2, 0.0), hi - v(0.0, 0.3, 0.0), paint, move |p| {
        let mut t = torso(&bb, p, g);
        if top == 8 {
            let k = ((bb.hip + 0.22 - p.1) / 0.75).clamp(0.0, 1.0);
            let a = p.0.atan2(p.2);
            let r = 0.30 * bb.b + k * 0.40 + 0.03 * k * (a * 11.0).sin();
            let wall = (p.0.hypot(p.2 * 1.1) - r) * 0.82;
            let skirt = both(wall, (p.1 - bb.hip - 0.30).max(-9.0), 0.02);
            t = join(t, skirt, 0.10);
            t = both(t, -both(wall + 0.10, p.1 - bb.hip + 0.12, 0.02), 0.02);
        }
        if matches!(top, 2 | 4) {
            // gathered in at the hem
            t += 0.035 * step(bb.hip + 0.10, bb.hip - 0.02, p.1);
            t += 0.007 * step(bb.hip + 0.05, bb.hip + 0.0, p.1) * (p.0.atan2(p.2) * 40.0).sin();
        }
        t = both(t, bb.hip - long - p.1, 0.03);
        if top == 5 {
            // straps: open at the shoulders and the neck
            let q = side(p);
            t = both(t, -stick(q, v(0.44 * bb.b, bb.sh - 0.10, -0.6), v(0.44 * bb.b, bb.sh - 0.10, 0.6), 0.17, 0.17), 0.03);
            t = both(t, -egg(p, v(0.0, bb.sh + 0.05, 0.10), v(0.20, 0.26, 0.5)), 0.03);
        } else {
            // round at the neck
            let low = if top == 6 { 0.02 } else { 0.0 };
            t = both(t, -stick(p, v(0.0, bb.sh + 0.12 - low, 0.02), v(0.0, bb.sh + 0.6, 0.0), 0.17, 0.3), 0.03);
        }
        for a in &ar {
            t = join(t, sleeve_at(p, a, sleeve, sr), 0.07);
        }
        t
    });
    let bb = b.clone();
    match top {
        0 | 1 | 7 | 4 => {
            // the collar's band
            let (w, c) = if top == 4 { (0.052, mul(tc, 0.85)) } else { (0.032, if top == 7 { trim } else { mul(tc, 0.82) }) };
            o.add(format!("collar{}|{}", top, still), false, Mat::Knit, 0.026, v(-0.5, sh - 0.4, -0.5), v(0.5, sh + 0.3, 0.6), flat(c), move |p| ring_y((p - v(0.0, bb.sh + 0.015, 0.01)).turn(0.0, -0.16, 0.0), V::default(), 0.200, w));
        }
        2 => {
            let cc = mul(tc, 0.9);
            o.add(format!("hood{}", still), false, Mat::Knit, 0.036, v(-0.8, sh - 0.6, -0.95), v(0.8, sh + 0.5, 0.7), flat(cc), move |p| {
                let q = p.turn(0.0, 0.28, 0.0);
                let c = q - v(0.0, bb.sh * 0.0 + V(0.0, bb.sh, 0.0).turn(0.0, 0.28, 0.0).1 - 0.02, V(0.0, bb.sh, 0.0).turn(0.0, 0.28, 0.0).2 - 0.05);
                let r = c.0.hypot(c.2);
                let fat = 0.085 + 0.075 * step(0.15, -0.4, c.2);
                let roll = ((r - 0.31).powi(2) + (c.1 * 0.85).powi(2)).sqrt() - fat;
                let bag = egg(c, v(0.0, -0.14, -0.36), v(0.30, 0.26, 0.15));
                join(roll, bag, 0.10)
            });
            let (hip2, b2) = (hip, bw);
            o.add(format!("hoodx{}", still), false, Mat::Cloth, 0.022, v(-0.6, hip - 0.1, 0.0), v(0.6, sh + 0.1, 0.8), flat(blend(tc, [1.0; 3], 0.75)), move |p| {
                let q = side(p);
                stick(q, v(0.10, sh - 0.08, 0.36), v(0.115, sh - 0.34, 0.395 * (0.75 + 0.25 * b2)), 0.017, 0.017).min(ball(q, v(0.115, sh - 0.36, 0.395 * (0.75 + 0.25 * b2)), 0.026))
            });
            let bb = b.clone();
            o.add(format!("pocket{}", still), false, Mat::Knit, 0.028, v(-0.6, hip - 0.1, 0.0), v(0.6, sh, 0.8), flat(mul(tc, 0.93)), move |p| {
                let y = p.1 - hip2 - 0.17;
                let w = 0.25 - (y + 0.02).max(0.0) * 0.55;
                both(torso(&bb, p, 0.095), (p.0.abs() - w).max(y.abs() - 0.13).max(0.1 - p.2), 0.03)
            });
        }
        3 => {
            let paint: Paint = Arc::new(move |p, _| {
                let q = side(p);
                (if p.1 < hip + 0.04 && q.0 < 0.45 * bw { mul(outer, 0.72) } else { outer }, 0.15)
            });
            o.add(format!("jacket{}", size), false, Mat::Cloth, 0.034, lo + v(0.0, 0.2, 0.0), hi - v(0.0, 0.3, 0.0), paint, move |p| {
                let q = side(p);
                let mut t = both(torso(&bb, p, 0.085), bb.hip + 0.0 - p.1, 0.03);
                // open down the front, wider at the top
                let gap = 0.075 + 0.20 * step(bb.hip, bb.sh, p.1);
                t = both(t, -(q.0 - gap).max(-p.2 + 0.05), 0.04);
                t = both(t, -stick(p, v(0.0, bb.sh + 0.02, 0.05), v(0.0, bb.sh + 0.6, 0.0), 0.20, 0.3), 0.03);
                for a in &ar {
                    t = join(t, sleeve_at(p, a, 1.84, 0.075), 0.07);
                }
                // a turned-up collar
                let c = p - v(0.0, bb.sh - 0.01, 0.02);
                let col = both((c.0.hypot(c.2) - 0.255 - c.1 * 0.25).abs() - 0.035, (c.1 - 0.03).abs() - 0.09, 0.03);
                join(t, both(col, -(q.0 - 0.16).max(-p.2), 0.03), 0.03)
            });
            o.add(format!("zip{}", still), false, Mat::Metal, 0.02, v(-0.5, hip - 0.1, 0.0), v(0.5, sh + 0.1, 0.8), flat([0.72, 0.72, 0.75]), move |p| {
                let q = side(p);
                let gap = 0.088 + 0.20 * step(hip, sh, p.1);
                both(both((q.0 - gap).abs() - 0.012, torso(&Body { h: 1.0, b: bw, hs: 1.0, hip, sh, head: 0.0 }, p, 0.10), 0.01), (hip + 0.04 - p.1).max(p.1 - sh + 0.12), 0.01)
            });
        }
        6 => {
            o.add(format!("shirt{}", still), false, Mat::Cloth, 0.024, v(-0.5, sh - 0.35, -0.5), v(0.5, sh + 0.3, 0.6), flat(blend(tc, [1.0; 3], 0.12)), move |p| {
                let c = p - v(0.0, bb.sh - 0.02, 0.03);
                let r = c.0.hypot(c.2);
                let stand = both((r - 0.225 - c.1.abs() * 0.35).abs() - 0.026, (c.1 + 0.005).abs() - 0.062, 0.02);
                let q = side(p);
                // two points at the front
                let e = q - v(0.115, bb.sh - 0.10, 0.285);
                let wing = both(both(e.turn(0.25, -0.5, 0.0).2.abs() - 0.02, (e.0 * 0.86 + e.1 * 0.5).abs() - 0.075, 0.015), (e.1 * 0.86 - e.0 * 0.5).abs() - 0.095, 0.015);
                join(both(stand, -(q.0 - 0.045).max(-p.2), 0.02), wing, 0.03)
            });
        }
        9 => {
            let gold = [0.85, 0.62, 0.20];
            let (b1, b2) = (b.clone(), b.clone());
            let paint: Paint = Arc::new(move |p, n| {
                let y = p.1 - mid + 0.05;
                (if n.2 > 0.3 && (side(p).0 - 0.115).abs() < 0.006 && y.abs() < 0.09 || n.2 > 0.3 && (y + 0.09).abs() < 0.006 && p.0.abs() < 0.115 { blend(outer, gold, 0.6) } else { outer }, 0.0)
            });
            o.add(format!("bib{}", still), false, Mat::Cloth, 0.032, v(-0.8, hip - 0.2, -0.7), v(0.8, sh + 0.25, 0.8), paint, move |p| {
                let q = side(p);
                let y = p.1;
                let skin = torso(&b1, p, 0.065);
                let low = y - hip - 0.24;
                let bib = (q.0 - 0.235 * bw).max(y - sh + 0.30);
                let strap = ((q.0 - 0.19 * bw).abs() - 0.055).max(sh - 0.42 - y);
                both(both(skin, low.min(bib).min(strap), 0.03), hip - 0.05 - y, 0.03)
            });
            o.add(format!("clip{}", still), false, Mat::Metal, 0.02, v(-0.5, hip, 0.0), v(0.5, sh, 0.8), flat(gold), move |p| {
                let q = side(p);
                let c = v(0.19 * bw, sh - 0.36, 0.0);
                both(torso(&b2, p, 0.095), (q.0 - c.0).hypot(q.1 - c.1) - 0.045, 0.02).max(-p.2)
            });
        }
        8 => {
            o.add(format!("sash{}", still), false, Mat::Cloth, 0.03, v(-0.8, hip - 0.1, -0.7), v(0.8, sh, 0.7), flat(tc2), move |p| both(torso(&bb, p, 0.06), (p.1 - hip - 0.24).abs() - 0.045, 0.02));
        }
        _ => {}
    }

    // ----- round the neck
    let nc = rgb(d.c("neckCol"));
    let (nlo, nhi) = (v(-0.75, hip - 0.1, -0.75), v(0.75, sh + 0.45, 0.95));
    let bulge = b.clone();
    let chest = move |x: f32, y: f32| front(&|p: V| torso(&bulge, p, if matches!(top, 2..=4) { 0.115 } else { 0.078 }), x, y);
    match neck {
        1 => {
            let z = chest(0.14, sh - 0.4);
            let paint: Paint = Arc::new(move |p, _| (if ((p.1 - sh) * 9.0 + 0.3).rem_euclid(3.0) < 0.6 && p.1 < sh - 0.18 { blend(nc, [1.0; 3], 0.7) } else { nc }, 0.0));
            o.add(format!("scarf{}|{}", still, top), false, Mat::Knit, 0.036, nlo, nhi, paint, move |p| {
                let q = p - v(0.0, sh + 0.03, 0.03);
                let r = q.0.hypot(q.2);
                let a = q.0.atan2(q.2);
                let roll = (((r - 0.30).powi(2) + (q.1 * 0.75 + 0.02 * (a * 2.0).sin()).powi(2)).sqrt() - 0.115 - 0.012 * (a * 5.0 + q.1 * 18.0).sin()) * 0.9;
                let fall = block(p, v(0.15, sh - 0.33, z + 0.025), v(0.105, 0.30, 0.045), 0.04);
                join(roll, fall, 0.06)
            });
        }
        2 => {
            let z = chest(0.0, sh - 0.12).max(0.27);
            o.add(format!("bow{}|{}", still, top), false, Mat::Cloth, 0.024, nlo, nhi, flat(nc), move |p| {
                let q = side(p) - v(0.0, sh - 0.10, z + 0.03);
                let w = both(egg(q, v(0.15, 0.0, 0.0), v(0.13, 0.055 + 0.42 * (q.0 - 0.03).clamp(0.0, 0.16), 0.055)), q.0 - 0.215, 0.03);
                join(w, block(q, V::default(), v(0.04, 0.05, 0.055), 0.025), 0.015)
            });
        }
        3 => {
            let c1 = chest.clone();
            let c2 = nc;
            let paint: Paint = Arc::new(move |p, _| (if ((p.1 + p.0) * 9.0).rem_euclid(1.0) < 0.28 { other(c2) } else { c2 }, 0.0));
            let zs: Vec<f32> = (0..=10).map(|k| c1(0.0, sh - 0.06 - 0.062 * k as f32)).collect();
            o.add(format!("tie{}|{}", still, top), false, Mat::Cloth, 0.024, nlo, nhi, paint, move |p| {
                let t = ((sh - 0.06 - p.1) / 0.62 * 10.0).clamp(0.0, 9.99);
                let z = zs[t as usize] + (zs[t as usize + 1] - zs[t as usize]) * t.fract();
                let w = if p.1 > sh - 0.15 { 0.05 } else { 0.038 + (sh - 0.15 - p.1) * 0.10 };
                let tip = (sh - 0.62 - p.1) * 0.7 + p.0.abs() * 0.7;
                both(both((p.2 - z - 0.012).abs() - 0.024, p.0.abs() - w, 0.02), tip.max(p.1 - sh + 0.04), 0.02)
            });
        }
        4 => {
            let zc = chest(0.0, sh - 0.27);
            let zz: Vec<V> = (0..=22)
                .map(|k| {
                    let a = (k as f32 / 22.0 - 0.5) * PI;
                    let (x, y) = (a.sin() * 0.20, sh - 0.03 - a.cos() * 0.22);
                    v(x, y, chest(x, y) + 0.01)
                })
                .collect();
            o.add(format!("chain{}|{}", still, top), false, Mat::Metal, 0.02, nlo, nhi, flat(nc), move |p| {
                let m = zz.iter().fold(9.0f32, |m, c| m.min(ball(p, *c, 0.021)));
                m.min(egg(p, v(0.0, sh - 0.31, zc + 0.02), v(0.055, 0.068, 0.03)))
            });
        }
        5 => {
            let b3 = b.clone();
            let paint: Paint = Arc::new(move |p, _| {
                let (u, w) = ((p.0 * 11.0).rem_euclid(1.0) - 0.5, (p.1 * 11.0).rem_euclid(1.0) - 0.5);
                (if u.hypot(w) < 0.17 { [0.92; 3] } else { nc }, 0.0)
            });
            o.add(format!("bandana{}|{}", still, top), false, Mat::Cloth, 0.03, nlo, nhi, paint, move |p| {
                let y = p.1 - sh;
                let tri = both(torso(&b3, p, 0.105), (p.0.abs() * 0.75 - (y + 0.42) * 0.75).max(y + 0.02).max(-p.2), 0.03);
                join(tri, ring_y(p, v(0.0, sh + 0.0, 0.03), 0.25, 0.065), 0.05)
            });
        }
        _ => {}
    }

    // ----- on the back
    let kc = rgb(d.c("backCol"));
    match back {
        1 => {
            let dk = other(kc);
            let y = sh - 0.42;
            let paint: Paint = Arc::new(move |p, _| (if p.2 < -0.62 && p.1 < y - 0.02 && p.1 > y - 0.05 { [0.8; 3] } else { kc }, 0.0));
            let b4 = b.clone();
            o.add(format!("pack{}", still), false, Mat::Cloth, 0.036, v(-0.7, hip - 0.2, -1.0), v(0.7, sh + 0.3, 0.8), paint, move |p| {
                let bag = block(p, v(0.0, y + 0.03, -0.52), v(0.36, 0.42, 0.17), 0.14);
                let pocket = block(p, v(0.0, y - 0.16, -0.68), v(0.24, 0.18, 0.09), 0.08);
                join(bag, pocket, 0.03).min(ring_z(p, v(0.0, y + 0.47, -0.50), 0.07, 0.022)).min(both(torso(&b4, p, 0.10), ((side(p).0 - 0.22).abs() - 0.055).max(sh - 0.62 - p.1), 0.03))
            });
            let _ = dk;
        }
        2 => {
            let paint: Paint = Arc::new(move |_, n| (if n.2 > 0.2 { mul(kc, 0.55) } else { kc }, 0.0));
            o.add(format!("cape{}|{:.2}", still, walk), false, Mat::Cloth, 0.04, v(-1.0, 0.05, -1.2), v(1.0, sh + 0.3, 0.6), paint, move |p| {
                let t = ((sh - 0.02 - p.1) / (sh - 0.30)).clamp(0.0, 1.0);
                let w = 0.36 * bw + 0.36 * t;
                let z = -0.26 - 0.36 * t - 0.03 * t * (p.0 * 17.0).cos() + 0.30 * (p.0 / w).powi(2) * (0.65 - 0.3 * t);
                let sheet = both((p.2 - z).abs() * 0.8 - 0.028, (p.0.abs() - w) * 0.9, 0.03);
                let sheet = both(sheet, (p.1 - sh + 0.02).max(0.24 - p.1), 0.03);
                join(sheet, both(ring_y(p, v(0.0, sh - 0.04, 0.02), 0.29, 0.05), p.2 - 0.30, 0.02), 0.06)
            });
        }
        3 => {
            let paint: Paint = Arc::new(move |p, _| (blend([0.93, 0.93, 0.96], kc, step(0.55, 1.25, p.0.abs()) * 0.8), 0.0));
            let mut f: Vec<Tube> = vec![];
            for s in [-1.0f32, 1.0] {
                for k in 0..7 {
                    let t = k as f32 / 6.0;
                    let a = v(s * 0.10, sh - 0.42, -0.36);
                    let an = (68.0 - 100.0 * t).to_radians();
                    let len = 1.08 - 0.45 * t;
                    let e = a + v(s * an.cos() * len, an.sin() * len, -0.16);
                    let m = a.mix(e, 0.5) + v(s * 0.05, 0.15 * (1.0 - t), -0.06);
                    f.push(Tube::new(a, m, e, [0.07, 0.125, 0.03], Some((v(0.0, 0.0, 1.0), 2.0))));
                }
            }
            o.add(format!("wings{}", still), false, Mat::Cloth, 0.036, v(-1.6, hip - 0.4, -0.95), v(1.6, sh + 1.0, 0.1), paint, move |p| f.iter().fold(9.0f32, |m, t| join(m, t.d(p), 0.02)));
        }
        _ => {}
    }
}

// ---------- put together ----------
type Kept = Mutex<HashMap<String, (Arc<Mesh>, u64)>>;
fn kept() -> &'static Kept {
    static K: OnceLock<Kept> = OnceLock::new();
    K.get_or_init(Default::default)
}
fn mesh_of(p: &Piece) -> Arc<Mesh> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static CLOCK: AtomicU64 = AtomicU64::new(0);
    let now = CLOCK.fetch_add(1, Ordering::Relaxed);
    if let Some(m) = kept().lock().unwrap_or_else(|e| e.into_inner()).get_mut(&p.key) {
        m.1 = now;
        return m.0.clone();
    }
    let m = Arc::new(mesh(&*p.f, p.lo, p.hi, p.cell));
    let mut k = kept().lock().unwrap_or_else(|e| e.into_inner());
    k.insert(p.key.clone(), (m.clone(), now));
    // the oldest go when there are many
    if k.len() > 420 {
        let mut ages: Vec<u64> = k.values().map(|x| x.1).collect();
        ages.sort_unstable();
        let old = ages[ages.len() / 3];
        k.retain(|_, x| x.1 > old);
    }
    m
}
#[derive(Clone)]
pub struct Figure {
    pub parts: Vec<Part>,
    pub pose: Pose3,
}
/// `small`: for a small picture, in coarser shapes that are made much quicker
pub fn build(d: &Def, pose: usize, walk: f32, mood: usize, face: Arc<Decal>, body: bool, small: bool) -> Figure {
    let b = Body::new(d);
    let mut o = Out(vec![]);
    head(&mut o, d, face);
    hair(&mut o, d);
    brows(&mut o, d, mood);
    beard(&mut o, d);
    hats(&mut o, d);
    glasses(&mut o, d);
    earrings(&mut o, d);
    if body {
        clothes(&mut o, d, pose, walk);
    }
    let mut pieces = o.0;
    if small {
        for p in &mut pieces {
            p.cell *= 1.5;
            p.key.push('s');
        }
    }
    let made = spread(pieces.len(), |i| mesh_of(&pieces[i]));
    let head_at = v(0.0, b.head, 0.0);
    // how much light reaches each corner: how near the other surfaces are, a few steps out. Kept too: a new colour
    // or a blink changes no shape
    type Shades = Vec<Arc<Vec<f32>>>;
    static SHADES: Mutex<Vec<(String, Shades)>> = Mutex::new(vec![]);
    let all = pieces.iter().map(|p| p.key.as_str()).collect::<Vec<_>>().join(";") + &format!(";{:.3};{:.3}", b.hs, b.head);
    let known = {
        let mut l = SHADES.lock().unwrap_or_else(|e| e.into_inner());
        l.iter().position(|x| x.0 == all).map(|i| {
            let x = l.remove(i);
            let s = x.1.clone();
            l.push(x);
            s
        })
    };
    let pose3 = Pose3 { yaw: 0.0, pitch: 0.0, head: (0.0, 0.0, 0.0), tall: 1.0, head_at: v(0.0, b.head, 0.0), neck: v(0.0, b.sh + 0.12, 0.0), head_size: b.hs };
    if let Some(open) = known {
        let parts = pieces.into_iter().zip(made).zip(open).map(|((p, mesh), open)| Part { mesh, open, mat: p.mat, paint: p.paint, head: p.head }).collect();
        return Figure { parts, pose: pose3 };
    }
    let place = |p: V, head: bool| if head { p * b.hs + head_at } else { p };
    let boxes: Vec<(V, V)> = pieces.iter().map(|p| (place(p.lo, p.head), place(p.hi, p.head))).collect();
    let mut jobs = vec![];
    for (i, m) in made.iter().enumerate() {
        for k in 0..m.pos.len().div_ceil(1500) {
            jobs.push((i, k * 1500, ((k + 1) * 1500).min(m.pos.len())));
        }
    }
    let done = spread(jobs.len(), |j| {
        let (i, from, to) = jobs[j];
        let (p, m) = (&pieces[i], &made[i]);
        (from..to)
            .map(|k| {
                let (w, n) = (place(m.pos[k], p.head), m.nor[k]);
                let mut shut = 0.0;
                for (s, weight) in [(0.05f32, 1.0f32), (0.13, 0.85), (0.27, 0.62), (0.50, 0.42)] {
                    let q = w + n * s;
                    let mut near = s;
                    for (x, (lo, hi)) in pieces.iter().zip(&boxes) {
                        if x.mat == Mat::Glass || q.0 < lo.0 || q.1 < lo.1 || q.2 < lo.2 || q.0 > hi.0 || q.1 > hi.1 || q.2 > hi.2 {
                            continue;
                        }
                        near = near.min(if x.head { (x.f)((q - head_at) * (1.0 / b.hs)) * b.hs } else { (x.f)(q) });
                    }
                    shut += (s - near.max(-s * 0.2)).max(0.0) / s * weight;
                }
                (1.0 - shut * 0.36).clamp(0.12, 1.0)
            })
            .collect::<Vec<f32>>()
    });
    let mut open: Vec<Vec<f32>> = vec![vec![]; made.len()];
    for ((i, _, _), l) in jobs.iter().zip(done) {
        open[*i].extend(l);
    }
    let open: Shades = open.into_iter().map(Arc::new).collect();
    {
        let mut l = SHADES.lock().unwrap_or_else(|e| e.into_inner());
        l.push((all, open.clone()));
        if l.len() > 90 {
            l.drain(..30);
        }
    }
    let parts = pieces.into_iter().zip(made).zip(open).map(|((p, mesh), open)| Part { mesh, open, mat: p.mat, paint: p.paint, head: p.head }).collect();
    Figure { parts, pose: pose3 }
}
