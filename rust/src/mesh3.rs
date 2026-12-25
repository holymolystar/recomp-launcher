// Smooth 3D shapes made in code: a shape is a function that says how far a point is from its surface (a "distance
// field"), which lets round parts flow into each other. `mesh` turns one into triangles, with every corner pulled
// exactly onto the surface and its normal taken from the function, so the light rolls over it without edges.
use std::ops::{Add, Mul, Neg, Sub};
use std::sync::Arc;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct V(pub f32, pub f32, pub f32);
impl Add for V {
    type Output = V;
    fn add(self, o: V) -> V {
        V(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
}
impl Sub for V {
    type Output = V;
    fn sub(self, o: V) -> V {
        V(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
}
impl Mul<f32> for V {
    type Output = V;
    fn mul(self, k: f32) -> V {
        V(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl Neg for V {
    type Output = V;
    fn neg(self) -> V {
        V(-self.0, -self.1, -self.2)
    }
}
impl V {
    pub fn dot(self, o: V) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    pub fn cross(self, o: V) -> V {
        V(self.1 * o.2 - self.2 * o.1, self.2 * o.0 - self.0 * o.2, self.0 * o.1 - self.1 * o.0)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V {
        self * (1.0 / self.len().max(1e-9))
    }
    pub fn mul(self, o: V) -> V {
        V(self.0 * o.0, self.1 * o.1, self.2 * o.2)
    }
    pub fn mix(self, o: V, t: f32) -> V {
        self + (o - self) * t
    }
    /// turned around the up axis, then tipped forward (radians)
    pub fn turn(self, yaw: f32, pitch: f32, roll: f32) -> V {
        let (s, c) = roll.sin_cos();
        let v = V(self.0 * c - self.1 * s, self.0 * s + self.1 * c, self.2);
        let (s, c) = pitch.sin_cos();
        let v = V(v.0, v.1 * c - v.2 * s, v.1 * s + v.2 * c);
        let (s, c) = yaw.sin_cos();
        V(v.0 * c + v.2 * s, v.1, -v.0 * s + v.2 * c)
    }
}

pub type Shape = Arc<dyn Fn(V) -> f32 + Send + Sync>;

// ---------- the building blocks ----------
pub fn ball(p: V, c: V, r: f32) -> f32 {
    (p - c).len() - r
}
pub fn egg(p: V, c: V, r: V) -> f32 {
    let q = p - c;
    let k0 = V(q.0 / r.0, q.1 / r.1, q.2 / r.2).len();
    let k1 = V(q.0 / (r.0 * r.0), q.1 / (r.1 * r.1), q.2 / (r.2 * r.2)).len();
    if k1 < 1e-6 {
        return -r.0.min(r.1).min(r.2);
    }
    k0 * (k0 - 1.0) / k1
}
/// a stick from a to b, ra thick at one end and rb at the other
pub fn stick(p: V, a: V, b: V, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.dot(ba).max(1e-9)).clamp(0.0, 1.0);
    (pa - ba * h).len() - (ra + (rb - ra) * h)
}
/// a box with round edges
pub fn block(p: V, c: V, half: V, r: f32) -> f32 {
    let q = p - c;
    let d = V(q.0.abs() - half.0 + r, q.1.abs() - half.1 + r, q.2.abs() - half.2 + r);
    V(d.0.max(0.0), d.1.max(0.0), d.2.max(0.0)).len() + d.0.max(d.1).max(d.2).min(0.0) - r
}
/// a ring lying around the y axis
pub fn ring_y(p: V, c: V, big: f32, r: f32) -> f32 {
    let q = p - c;
    let x = (q.0 * q.0 + q.2 * q.2).sqrt() - big;
    (x * x + q.1 * q.1).sqrt() - r
}
/// a ring facing the viewer
pub fn ring_z(p: V, c: V, big: f32, r: f32) -> f32 {
    let q = p - c;
    let x = (q.0 * q.0 + q.1 * q.1).sqrt() - big;
    (x * x + q.2 * q.2).sqrt() - r
}
/// joined, flowing into each other over a width of k
pub fn join(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}
/// what's in both (with a rounded edge)
pub fn both(a: f32, b: f32, k: f32) -> f32 {
    -join(-a, -b, k)
}

/// a lock of hair, a rope, a cord: a soft tube along a curve
pub struct Tube {
    /// each stretch: where it starts, which way it goes, 1 / its length squared, the thickness at both ends
    bits: Vec<(V, V, f32, f32, f32)>,
    mid: V,
    half: V,
    /// pressed flat along this direction
    flat: Option<(V, f32)>,
}
impl Tube {
    pub fn new(a: V, b: V, c: V, r: [f32; 3], flat: Option<(V, f32)>) -> Tube {
        // through b, not just towards it
        let ctl = b * 2.0 - (a + c) * 0.5;
        const N: usize = 13;
        let pts: Vec<(V, f32)> = (0..=N)
            .map(|k| {
                let t = k as f32 / N as f32;
                let u = 1.0 - t;
                let rr = if t < 0.5 { r[0] + (r[1] - r[0]) * (t * 2.0) } else { r[1] + (r[2] - r[1]) * ((t - 0.5) * 2.0).powf(1.4) };
                (a * (u * u) + ctl * (2.0 * u * t) + c * (t * t), rr)
            })
            .collect();
        Tube::along(pts, flat)
    }
    pub fn along(pts: Vec<(V, f32)>, flat: Option<(V, f32)>) -> Tube {
        let (mut lo, mut hi) = (V(9e9, 9e9, 9e9), V(-9e9, -9e9, -9e9));
        for (q, r) in &pts {
            lo = V(lo.0.min(q.0 - r), lo.1.min(q.1 - r), lo.2.min(q.2 - r));
            hi = V(hi.0.max(q.0 + r), hi.1.max(q.1 + r), hi.2.max(q.2 + r));
        }
        let flat = flat.map(|(n, f)| (n.norm(), f));
        let bits = pts
            .windows(2)
            .map(|w| {
                let (a, b) = (wide(w[0].0, flat), wide(w[1].0, flat));
                let ba = b - a;
                (a, ba, 1.0 / ba.dot(ba).max(1e-9), w[0].1, w[1].1 - w[0].1)
            })
            .collect();
        Tube { bits, mid: (lo + hi) * 0.5, half: (hi - lo) * 0.5, flat }
    }
    pub fn d(&self, p: V) -> f32 {
        let q = p - self.mid;
        let out = V((q.0.abs() - self.half.0).max(0.0), (q.1.abs() - self.half.1).max(0.0), (q.2.abs() - self.half.2).max(0.0));
        let far = out.dot(out);
        if far > 0.0144 {
            return far.sqrt();
        }
        let p = wide(p, self.flat);
        let mut best = f32::MAX;
        for &(a, ba, k, ra, rb) in &self.bits {
            let pa = p - a;
            let h = (pa.dot(ba) * k).clamp(0.0, 1.0);
            best = join(best, (pa - ba * h).len() - (ra + rb * h), 0.02);
        }
        best / self.flat.map_or(1.0, |f| f.1)
    }
}
/// pressed flat: everything is stretched along that direction first
fn wide(q: V, flat: Option<(V, f32)>) -> V {
    match flat {
        Some((n, f)) => q + n * (q.dot(n) * (f - 1.0)),
        None => q,
    }
}

// ---------- from a shape to triangles ----------
#[derive(Default)]
pub struct Mesh {
    pub pos: Vec<V>,
    pub nor: Vec<V>,
    pub tri: Vec<[u32; 3]>,
}
/// which way is out at a point, and how steep the function is there
pub fn slope(f: &dyn Fn(V) -> f32, p: V, e: f32) -> V {
    let k = [V(1.0, -1.0, -1.0), V(-1.0, -1.0, 1.0), V(-1.0, 1.0, -1.0), V(1.0, 1.0, 1.0)];
    let mut s = V::default();
    for d in k {
        s = s + d * f(p + d * e);
    }
    s * (0.25 / e)
}
pub fn mesh(f: &dyn Fn(V) -> f32, lo: V, hi: V, cell: f32) -> Mesh {
    const B: usize = 6;
    let size = hi - lo;
    let nb = |s: f32| ((s / cell / B as f32).ceil() as usize).max(1);
    let (bx, by, bz) = (nb(size.0), nb(size.1), nb(size.2));
    let (nx, ny, nz) = (bx * B + 1, by * B + 1, bz * B + 1);
    let at = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let pt = |x: usize, y: usize, z: usize| lo + V(x as f32, y as f32, z as f32) * cell;
    let mut val = vec![f32::NAN; nx * ny * nz];
    let mut live = vec![];
    let half = cell * B as f32 * 0.5;
    // only the blocks the surface can pass through are looked at closely
    for z in 0..bz {
        for y in 0..by {
            for x in 0..bx {
                let c = lo + V(x as f32 * 2.0 + 1.0, y as f32 * 2.0 + 1.0, z as f32 * 2.0 + 1.0) * half;
                if f(c).abs() > half * 1.7321 * 1.35 + cell {
                    continue;
                }
                live.push((x, y, z));
                for k in 0..=B {
                    for j in 0..=B {
                        for i in 0..=B {
                            let (a, b, d) = (x * B + i, y * B + j, z * B + k);
                            let v = &mut val[at(a, b, d)];
                            if v.is_nan() {
                                *v = f(pt(a, b, d));
                            }
                        }
                    }
                }
            }
        }
    }
    let mut m = Mesh::default();
    let mut id = vec![u32::MAX; nx * ny * nz];
    const C: [(usize, usize, usize); 8] = [(0, 0, 0), (1, 0, 0), (0, 1, 0), (1, 1, 0), (0, 0, 1), (1, 0, 1), (0, 1, 1), (1, 1, 1)];
    const E: [(usize, usize); 12] = [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)];
    for &(x, y, z) in &live {
        for k in z * B..(z + 1) * B {
            for j in y * B..(y + 1) * B {
                for i in x * B..(x + 1) * B {
                    let v: [f32; 8] = std::array::from_fn(|n| val[at(i + C[n].0, j + C[n].1, k + C[n].2)]);
                    let neg = v.iter().filter(|x| **x < 0.0).count();
                    if neg == 0 || neg == 8 {
                        continue;
                    }
                    let (mut s, mut n) = (V::default(), 0.0);
                    for (a, b) in E {
                        if (v[a] < 0.0) != (v[b] < 0.0) {
                            let t = v[a] / (v[a] - v[b]);
                            let (pa, pb) = (pt(i + C[a].0, j + C[a].1, k + C[a].2), pt(i + C[b].0, j + C[b].1, k + C[b].2));
                            s = s + pa.mix(pb, t);
                            n += 1.0;
                        }
                    }
                    let start = s * (1.0 / n);
                    let mut p = start;
                    let mut g = V(0.0, 1.0, 0.0);
                    for step in 0..3 {
                        g = slope(f, p, cell * 0.35);
                        if step < 2 {
                            let gg = g.dot(g).max(0.05);
                            p = p - g * (f(p) / gg);
                            // never far out of its own cell
                            let off = p - start;
                            if off.len() > cell * 0.8 {
                                p = start + off.norm() * cell * 0.8;
                            }
                        }
                    }
                    id[at(i, j, k)] = m.pos.len() as u32;
                    m.pos.push(p);
                    // a little wider than the cell's own, so seams between shapes don't sparkle
                    m.nor.push((g.norm() * 0.35 + slope(f, p, cell * 0.95).norm()).norm());
                }
            }
        }
    }
    for &(x, y, z) in &live {
        for k in z * B..(z + 1) * B {
            for j in y * B..(y + 1) * B {
                for i in x * B..(x + 1) * B {
                    let a = val[at(i, j, k)] < 0.0;
                    let mut quad = |other: bool, q: [Option<usize>; 4], flip: bool| {
                        if a == other {
                            return;
                        }
                        let q: Vec<u32> = q.iter().filter_map(|c| c.map(|c| id[c])).filter(|v| *v != u32::MAX).collect();
                        if q.len() < 4 {
                            return;
                        }
                        if a != flip {
                            m.tri.push([q[0], q[1], q[2]]);
                            m.tri.push([q[0], q[2], q[3]]);
                        } else {
                            m.tri.push([q[0], q[2], q[1]]);
                            m.tri.push([q[0], q[3], q[2]]);
                        }
                    };
                    let c = |di: usize, dj: usize, dk: usize| (i >= di && j >= dj && k >= dk).then(|| at(i - di, j - dj, k - dk));
                    quad(val[at(i + 1, j, k)] < 0.0, [c(0, 0, 0), c(0, 1, 0), c(0, 1, 1), c(0, 0, 1)], false);
                    quad(val[at(i, j + 1, k)] < 0.0, [c(0, 0, 0), c(0, 0, 1), c(1, 0, 1), c(1, 0, 0)], false);
                    quad(val[at(i, j, k + 1)] < 0.0, [c(0, 0, 0), c(1, 0, 0), c(1, 1, 0), c(0, 1, 0)], false);
                }
            }
        }
    }
    m
}
/// runs `f` for 0..n over the processor's cores (a few are left alone)
pub fn spread<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map(|c| c.get()).unwrap_or(4);
    let cores = cores.saturating_sub(2).clamp(1, 10).min(n.max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..cores)
            .map(|_| {
                s.spawn(|| {
                    let mut l = vec![];
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if k >= n {
                            return l;
                        }
                        l.push((k, f(k)));
                    }
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}
