// Draws the characters' 3D models (mesh3.rs) to a picture, on the processor, so it works the same on any thread and on
// any graphics card: which triangle is in front at each point, then the light there. One warm key light with soft
// shadows, light from the sky and the floor, a cool light from behind for the edges, and a finish per material: skin
// lets a little red through, hair has a bright band, cloth is soft, plastic, metal and glass shine.
use crate::mesh3::{spread, Mesh, V};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mat {
    Skin,
    Hair,
    Cloth,
    Knit,
    Plastic,
    Metal,
    Glass,
}
/// a colour (linear light) and how glossy it is, at a place on the part (its own coordinates and normal)
pub type Paint = Arc<dyn Fn(V, V) -> ([f32; 3], f32) + Send + Sync>;
#[derive(Clone)]
pub struct Part {
    pub mesh: Arc<Mesh>,
    /// how open each corner is to the light around it (0 to 1)
    pub open: Arc<Vec<f32>>,
    pub mat: Mat,
    pub paint: Paint,
    /// on the head: it turns and nods with it
    pub head: bool,
}
#[derive(Clone, Copy)]
pub struct Pose3 {
    /// turning the whole character, and looking down on it
    pub yaw: f32,
    pub pitch: f32,
    /// the head: left/right, up/down, tilted
    pub head: (f32, f32, f32),
    /// 1 = as made; a little less when it lands, a little more when it breathes in
    pub tall: f32,
    pub head_at: V,
    pub neck: V,
    pub head_size: f32,
}
/// the piece of the canvas to draw (units: 104 to a head's radius, the floor at y = 580, the middle at x = 200)
#[derive(Clone, Copy)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const K: f32 = 104.0;
pub const FLOOR: f32 = 580.0;
const FAR: f32 = 15.0;

pub fn lin(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
pub fn enc(c: f32) -> f32 {
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}
pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// corners put in place: where in the world, which way they face
struct Placed {
    pos: Vec<V>,
    nor: Vec<V>,
    /// on the picture (x, y) and how near (z)
    scr: Vec<V>,
}
fn raster(tris: &[(u16, u32)], placed: &[Placed], parts: &[Part], w: usize, y0: usize, y1: usize, depth: &mut [f32], id: &mut [(u16, u32)]) {
    for &(pi, ti) in tris {
        let t = parts[pi as usize].mesh.tri[ti as usize];
        let s = &placed[pi as usize].scr;
        let (a, b, c) = (s[t[0] as usize], s[t[1] as usize], s[t[2] as usize]);
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        if area.abs() < 1e-9 {
            continue;
        }
        let inv = 1.0 / area;
        let (xa, xb) = (a.0.min(b.0).min(c.0), a.0.max(b.0).max(c.0));
        let (ya, yb) = (a.1.min(b.1).min(c.1), a.1.max(b.1).max(c.1));
        let (xs, xe) = ((xa - 0.5).ceil().max(0.0) as usize, (xb - 0.5).floor().min(w as f32 - 1.0));
        let (ys, ye) = ((ya - 0.5).ceil().max(y0 as f32) as usize, (yb - 0.5).floor().min(y1 as f32 - 1.0));
        if xe < 0.0 || ye < 0.0 {
            continue;
        }
        for y in ys..(ye as usize + 1) {
            let py = y as f32 + 0.5;
            for x in xs..(xe as usize + 1) {
                let px = x as f32 + 0.5;
                let u = ((c.0 - b.0) * (py - b.1) - (c.1 - b.1) * (px - b.0)) * inv;
                let v = ((a.0 - c.0) * (py - c.1) - (a.1 - c.1) * (px - c.0)) * inv;
                let q = 1.0 - u - v;
                if u < -1e-4 || v < -1e-4 || q < -1e-4 {
                    continue;
                }
                let z = a.2 * u + b.2 * v + c.2 * q;
                let k = (y - y0) * w + x;
                if z > depth[k] {
                    depth[k] = z;
                    id[k] = (pi, ti);
                }
            }
        }
    }
}
/// the triangles sorted into bands of rows
fn bands(parts: &[Part], placed: &[Placed], which: impl Fn(&Part) -> bool, h: usize, band: usize, cull: bool) -> Vec<Vec<(u16, u32)>> {
    let n = h.div_ceil(band);
    let mut out = vec![vec![]; n];
    for (pi, p) in parts.iter().enumerate() {
        if !which(p) {
            continue;
        }
        let pl = &placed[pi];
        for (ti, t) in p.mesh.tri.iter().enumerate() {
            let [a, b, c] = t.map(|k| k as usize);
            if cull && pl.nor[a].2 < -0.3 && pl.nor[b].2 < -0.3 && pl.nor[c].2 < -0.3 {
                continue;
            }
            let (ya, yb, yc) = (pl.scr[a].1, pl.scr[b].1, pl.scr[c].1);
            let (lo, hi) = (ya.min(yb).min(yc), ya.max(yb).max(yc));
            if hi < 0.0 || lo >= h as f32 {
                continue;
            }
            for k in (lo.max(0.0) as usize / band)..=((hi as usize).min(h - 1) / band) {
                out[k].push((pi as u16, ti as u32));
            }
        }
    }
    out
}

const SUN: V = V(-0.47, 0.62, 0.63);
struct Shadow {
    n: usize,
    d: Vec<f32>,
    r: V,
    u: V,
    mid: V,
    k: f32,
}
impl Shadow {
    fn new(parts: &[Part], placed: &[Placed]) -> Shadow {
        const N: usize = 1024;
        let l = SUN.norm();
        let r = V(0.0, 1.0, 0.0).cross(l).norm();
        let u = l.cross(r);
        let mid = V(0.0, 2.0, 0.0);
        let k = N as f32 / 5.4;
        let seen: Vec<Placed> = placed
            .iter()
            .map(|p| Placed {
                pos: vec![],
                nor: vec![],
                scr: p.pos.iter().map(|&w| { let q = w - mid; V(q.dot(r) * k + N as f32 / 2.0, q.dot(u) * k + N as f32 / 2.0, q.dot(l)) }).collect(),
            })
            .collect();
        let band = 64;
        let b = bands(parts, &seen, |p| p.mat != Mat::Glass, N, band, false);
        let rows = spread(b.len(), |i| {
            let (y0, y1) = (i * band, ((i + 1) * band).min(N));
            let mut d = vec![f32::MIN; (y1 - y0) * N];
            let mut id = vec![(0, 0); d.len()];
            raster(&b[i], &seen, parts, N, y0, y1, &mut d, &mut id);
            d
        });
        Shadow { n: N, d: rows.concat(), r, u, mid, k }
    }
    /// 1 in the light, 0 in the shadow, soft at the edges
    fn at(&self, w: V, n: V) -> f32 {
        let q = w + n * 0.045 - self.mid;
        let (x, y) = (q.dot(self.r) * self.k + self.n as f32 / 2.0, q.dot(self.u) * self.k + self.n as f32 / 2.0);
        let z = q.dot(SUN.norm()) + 0.012;
        const S: [(f32, f32); 16] = [
            (-0.94, -0.4), (0.95, -0.77), (-0.09, -0.93), (0.34, 0.29), (-0.92, 0.46), (-0.82, -0.88), (-0.38, 0.28), (0.97, 0.76), (0.44, -0.98), (0.54, -0.47), (-0.26, -0.42), (0.79, 0.19), (-0.24, 1.0), (-0.81, 0.91), (0.2, 0.79), (0.14, -0.14),
        ];
        let mut lit = 0.0;
        for (dx, dy) in S {
            let (a, b) = (x + dx * 7.0, y + dy * 7.0);
            if a < 0.0 || b < 0.0 || a >= self.n as f32 || b >= self.n as f32 || self.d[b as usize * self.n + a as usize] < z {
                lit += 1.0;
            }
        }
        lit / 16.0
    }
}

#[allow(clippy::too_many_arguments)]
fn light(mat: Mat, c: [f32; 3], gloss: f32, n: V, obj: V, open: f32, sun: f32) -> [f32; 3] {
    let l = SUN.norm();
    let nl = n.dot(l);
    let nv = n.2.clamp(0.0, 1.0);
    let edge = 1.0 - nv;
    let h = (l + V(0.0, 0.0, 1.0)).norm();
    let nh = n.dot(h).max(0.0);
    let wrap = match mat {
        Mat::Skin => [0.42, 0.22, 0.16],
        Mat::Hair => [0.25; 3],
        Mat::Cloth | Mat::Knit => [0.2; 3],
        _ => [0.08; 3],
    };
    // where the surface turns away from the light the shading does it, not the shadow (its edge would show)
    let sun = 1.0 + (sun - 1.0) * step(0.02, 0.38, nl);
    let sky = n.1 * 0.5 + 0.5;
    let back = V(0.78, 0.32, -0.54);
    let rim = edge.powi(3) * (n.dot(back) + 0.45).clamp(0.0, 1.0) * open;
    let rim2 = edge.powi(4) * (n.dot(V(-0.85, 0.2, -0.5)) + 0.3).clamp(0.0, 1.0) * open;
    let mut o = [0.0; 3];
    for i in 0..3 {
        let sh = if mat == Mat::Skin { sun + (sun.sqrt() - sun) * [0.55, 0.2, 0.1][i] } else { sun };
        let d = ((nl + wrap[i]) / (1.0 + wrap[i])).max(0.0);
        let key = d * sh * [1.02, 0.97, 0.9][i];
        let ao = if mat == Mat::Skin { open.powf([0.75, 1.05, 1.15][i]) } else { open };
        let around = ([0.40, 0.34, 0.36][i] * (1.0 - sky) + [0.50, 0.54, 0.64][i] * sky) * ao;
        let front = 0.13 * nv * ao;
        o[i] = c[i] * (key * 0.80 + around * 0.62 + front);
        o[i] += (c[i] * 0.6 + 0.16) * rim * [0.8, 0.9, 1.1][i] * match mat { Mat::Metal => 0.4, Mat::Hair => 0.36, _ => 0.62 };
        o[i] += (c[i] * 0.7 + 0.08) * rim2 * 0.35;
    }
    // what shines: a window up on the left, mirrored
    let r = V(2.0 * n.2 * n.0, 2.0 * n.2 * n.1, 2.0 * n.2 * n.2 - 1.0);
    let win = r.dot(V(-0.52, 0.6, 0.6).norm());
    let f = 0.04 + 0.96 * edge.powi(5);
    let lit = 0.35 + 0.65 * sun;
    match mat {
        Mat::Skin => {
            // `gloss` is where the face is drawn on: that has its own highlights
            let s = (nh.powi(28) * 0.075 * lit + f * 0.05 * open) * (1.0 - gloss);
            for v in o.iter_mut() {
                *v += s;
            }
        }
        Mat::Hair => {
            // light runs around hair in a band: along the strands it's spread, across them it's sharp
            let down = (obj - V(0.0, 1.35, -0.25)).norm();
            let t = (down - n * down.dot(n)).norm();
            let strand = obj.0.atan2(0.25 - obj.2);
            let th = t.dot((l + V(0.0, 0.25, 1.0)).norm()) + 0.045 * (strand * 47.0).sin() + 0.03 * (strand * 113.0 + 1.0).sin();
            let band = (1.0 - th * th).max(0.0).sqrt();
            let s = (band.powi(60) * 0.34 + band.powi(14) * 0.10) * step(0.0, 0.5, nv) * lit * open;
            for (i, v) in o.iter_mut().enumerate() {
                *v += s * (0.16 * [1.0, 0.95, 0.9][i] + 1.15 * c[i].powf(0.6)) + f * 0.03 * open;
            }
        }
        Mat::Cloth | Mat::Knit => {
            let s = edge.powi(3) * 0.2 * open;
            for (i, v) in o.iter_mut().enumerate() {
                *v += s * (c[i] * 0.8 + 0.12) + gloss * nh.powi(40) * 0.25 * lit;
            }
        }
        Mat::Plastic => {
            let s = nh.powi(70) * 0.35 * lit + step(0.9, 0.97, win) * 0.2 * (0.4 + f) * open + f * 0.18 * open;
            for v in o.iter_mut() {
                *v += s * (0.4 + gloss);
            }
        }
        Mat::Metal => {
            let mir = 0.25 + 0.75 * step(-0.25, 0.75, r.1) + step(0.82, 0.95, win) * 1.6;
            for (i, v) in o.iter_mut().enumerate() {
                *v = *v * 0.35 + c[i] * mir * 0.72 * open + nh.powi(90) * 0.8 * lit;
            }
        }
        Mat::Glass => {
            for (i, v) in o.iter_mut().enumerate() {
                // two slanted streaks, as on a window
                let s = (obj.0.abs() - 0.36) * 1.6 * obj.0.signum() - obj.1;
                let streak = step(0.10, 0.12, s) * step(0.24, 0.22, s) + step(0.28, 0.29, s) * step(0.33, 0.32, s);
                *v = c[i] * 0.55 * gloss + streak * 0.13 + f * 0.10;
            }
        }
    }
    o
}

/// the character as straight-alpha RGBA, `w` x `h`, `fine` samples across each pixel
/// `quick`: the light is worked out once for a pixel that's all one part (for a character that's moving)
pub fn draw(parts: &[Part], pose: &Pose3, view: View, w: usize, h: usize, fine: usize, quick: bool) -> Vec<u8> {
    let (sw, sh) = (w * fine, h * fine);
    let k = (sw as f32 / view.w).max(sh as f32 / view.h);
    let (cx, cy) = (view.x + view.w / 2.0, view.y + view.h / 2.0);
    let mid = V((cx - 200.0) / K, (FLOOR - cy) / K, 0.0);
    let turn = |v: V| v.turn(pose.yaw, 0.0, 0.0).turn(0.0, pose.pitch, 0.0);
    let waist = V(0.0, 1.9, 0.0);
    let hd = pose.head;
    let placed: Vec<Placed> = spread(parts.len(), |i| {
        let p = &parts[i];
        let place = |v: V| {
            let mut v = v;
            if p.head {
                v = v * pose.head_size + pose.head_at;
                v = (v - pose.neck).turn(hd.0, hd.1, hd.2) + pose.neck;
            }
            // squashed or stretched, keeping its volume
            let fat = 1.0 / pose.tall.sqrt();
            v = V(v.0 * fat, v.1 * pose.tall, v.2 * fat);
            turn(v - waist) + waist
        };
        let pos: Vec<V> = p.mesh.pos.iter().map(|&v| place(v)).collect();
        let nor = p.mesh.nor.iter().map(|&n| turn(if p.head { n.turn(hd.0, hd.1, hd.2) } else { n })).collect();
        let scr = pos
            .iter()
            .map(|&v| {
                let s = FAR / (FAR - v.2);
                V((v.0 - mid.0) * s * K * k + sw as f32 / 2.0, sh as f32 / 2.0 - (v.1 - mid.1) * s * K * k, v.2)
            })
            .collect();
        Placed { pos, nor, scr }
    });
    let shadow = Shadow::new(parts, &placed);
    let band = 16 * fine;
    let solid = bands(parts, &placed, |p| p.mat != Mat::Glass, sh, band, true);
    let glass = bands(parts, &placed, |p| p.mat == Mat::Glass, sh, band, true);
    let rows = spread(solid.len(), |bi| {
        let (y0, y1) = (bi * band, ((bi + 1) * band).min(sh));
        let n = (y1 - y0) * sw;
        const NONE: (u16, u32) = (u16::MAX, 0);
        let (mut depth, mut id) = (vec![f32::MIN; n], vec![NONE; n]);
        raster(&solid[bi], &placed, parts, sw, y0, y1, &mut depth, &mut id);
        let mut gid = vec![];
        if !glass[bi].is_empty() {
            gid = vec![NONE; n];
            let mut gd = depth.clone();
            raster(&glass[bi], &placed, parts, sw, y0, y1, &mut gd, &mut gid);
        }
        let look = |(pi, ti): (u16, u32), x: usize, y: usize| -> [f32; 3] {
            let (p, pl) = (&parts[pi as usize], &placed[pi as usize]);
            let t = p.mesh.tri[ti as usize].map(|k| k as usize);
            let (a, b, c) = (pl.scr[t[0]], pl.scr[t[1]], pl.scr[t[2]]);
            let inv = 1.0 / ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0));
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let u = ((c.0 - b.0) * (py - b.1) - (c.1 - b.1) * (px - b.0)) * inv;
            let v = ((a.0 - c.0) * (py - c.1) - (a.1 - c.1) * (px - c.0)) * inv;
            let q = 1.0 - u - v;
            let m3 = |l: &[V]| l[t[0]] * u + l[t[1]] * v + l[t[2]] * q;
            let nor = m3(&pl.nor).norm();
            let obj = m3(&p.mesh.pos);
            let open = p.open[t[0]] * u + p.open[t[1]] * v + p.open[t[2]] * q;
            let (col, gloss) = (p.paint)(obj, m3(&p.mesh.nor));
            let sun = if nor.dot(SUN) < -0.3 { 0.0 } else { shadow.at(m3(&pl.pos), nor) };
            light(p.mat, col, gloss, nor, obj, open, sun)
        };
        let mut out = vec![0u8; w * (y1 - y0) / fine * 4];
        for y in 0..(y1 - y0) / fine {
            for x in 0..w {
                let (mut s, mut al) = ([0.0f32; 3], 0.0f32);
                let same = quick && {
                    let one = id[y * fine * sw + x * fine].0;
                    (0..fine * fine).all(|k| {
                        let at = (y * fine + k / fine) * sw + x * fine + k % fine;
                        id[at].0 == one && (gid.is_empty() || gid[at] == NONE)
                    })
                };
                let steps = if same { 1 } else { fine };
                for sy in 0..steps {
                    for sx in 0..steps {
                        let (gx, gy) = (x * fine + sx, y * fine + sy);
                        let at = gy * sw + gx;
                        let mut c = [0.0; 3];
                        let mut o = 0.0;
                        if id[at] != NONE {
                            c = look(id[at], gx, gy + y0);
                            o = 1.0;
                        }
                        if !gid.is_empty() && gid[at] != NONE {
                            let g = look(gid[at], gx, gy + y0);
                            let ga = (parts[gid[at].0 as usize].paint)(V::default(), V::default()).1;
                            for i in 0..3 {
                                c[i] = c[i] * o * (1.0 - ga) + g[i];
                            }
                            o = o + (1.0 - o) * ga;
                            for v in c.iter_mut() {
                                *v /= o.max(0.01);
                            }
                        }
                        if o > 0.0 {
                            for i in 0..3 {
                                // very bright light rolls off softly
                                let v = c[i];
                                let v = if v > 0.7 { 0.7 + 0.3 * (1.0 - (-(v - 0.7) / 0.3).exp()) } else { v };
                                s[i] += enc(v) * o;
                            }
                            al += o;
                        }
                    }
                }
                if al > 0.0 {
                    let k = (y * w + x) * 4;
                    for i in 0..3 {
                        out[k + i] = (s[i] / al * 255.0 + 0.5) as u8;
                    }
                    out[k + 3] = (al / (steps * steps) as f32 * 255.0 + 0.5) as u8;
                }
            }
        }
        out
    });
    rows.concat()
}
