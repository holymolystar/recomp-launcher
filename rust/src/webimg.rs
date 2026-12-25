// Pictures from the internet for TV & Movies (TvApp.TvLoadImage, TvBrowse.TvLoadViaDisk, TvMotion.TvBlurInPlace and
// TvGlowFrom): posters, backdrops, channel logos. Each is fetched once and kept in cache\tvimg (named by the MD5 of its
// link, as Cove.exe names them, so both share them), decoded off the window's thread at the width it's shown at, and
// handed to the page as a texture. A soft (blurred) copy is made once, at a small size, for pictures used as a
// backdrop. Pictures not looked at for a while are let go, so a page with thousands of posters stays light.
use eframe::egui::{self, Color32, ColorImage, TextureHandle};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Want {
    pub url: String,
    pub px: u32,
    pub blur: u32,
}
pub struct Pic {
    pub tex: TextureHandle,
    pub size: [usize; 2],
    /// the picture's own colour (for the glow behind the big preview)
    pub tint: Color32,
    /// when it came (a picture fetched just now fades in)
    pub came: Instant,
    pub from_disk: bool,
}
enum Slot {
    Waiting(Instant),
    Ready(Pic, Instant),
    Failed,
}
struct Done {
    want: Want,
    img: Option<(ColorImage, Color32, bool)>,
}
struct Queue {
    list: Vec<Want>,
    quit: bool,
}
pub struct Images {
    slots: HashMap<Want, Slot>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    rx: Receiver<Done>,
    ctx: Option<egui::Context>,
}
fn dir() -> PathBuf {
    crate::data::paths().root.join("cache").join("tvimg")
}
pub fn file_for(url: &str) -> PathBuf {
    dir().join(format!("{}.img", md5_hex(url.as_bytes()).to_uppercase()))
}
static DISK: Mutex<()> = Mutex::new(());
fn fetch(url: &str) -> Option<(Vec<u8>, bool)> {
    if !url.starts_with("http") {
        return std::fs::read(url).ok().map(|b| (b, true));
    }
    let f = file_for(url);
    if let Ok(b) = std::fs::read(&f) {
        return Some((b, true));
    }
    let b = crate::tv_free::get_bytes(url).ok()?;
    let _g = DISK.lock();
    let _ = std::fs::create_dir_all(dir());
    if !f.exists() {
        let _ = std::fs::write(&f, &b);
    }
    Some((b, false))
}
fn decode(bytes: &[u8], px: u32, blur: u32) -> Option<(ColorImage, Color32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width().max(1), img.height().max(1));
    // decoded at the width it's shown at (a soft one smaller still: it's blurred anyway)
    let tw = if blur > 0 { px.min(480).min(w) } else { px.min(w) };
    let th = ((h as f64) * tw as f64 / w as f64).round().max(1.0) as u32;
    let mut small = if tw < w { img.resize_exact(tw, th, image::imageops::FilterType::Triangle).to_rgba8() } else { img.to_rgba8() };
    if blur > 0 {
        let sigma = (blur as f32) * tw as f32 / 1600.0;
        small = image::imageops::blur(&small, sigma.max(2.0));
    }
    // the average colour, a little brighter (TvGlowFrom)
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for p in small.pixels().step_by(7) {
        r += p[0] as u64;
        g += p[1] as u64;
        b += p[2] as u64;
        n += 1;
    }
    let n = n.max(1);
    let tint = Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
    let size = [small.width() as usize, small.height() as usize];
    Some((ColorImage::from_rgba_unmultiplied(size, small.as_raw()), tint))
}
impl Images {
    pub fn new() -> Images {
        let queue = Arc::new((Mutex::new(Queue { list: vec![], quit: false }), Condvar::new()));
        let (tx, rx): (Sender<Done>, Receiver<Done>) = channel();
        // a few threads of their own: downloads, then decoding
        for _ in 0..6 {
            let q = queue.clone();
            let tx = tx.clone();
            std::thread::Builder::new()
                .name("tvimg".into())
                .spawn(move || loop {
                    let want = {
                        let (m, cv) = &*q;
                        let mut g = m.lock().unwrap();
                        loop {
                            if g.quit {
                                return;
                            }
                            // the newest wish first: what's on screen now
                            if let Some(w) = g.list.pop() {
                                break w;
                            }
                            g = cv.wait(g).unwrap();
                        }
                    };
                    let img = fetch(&want.url).and_then(|(b, disk)| decode(&b, want.px, want.blur).map(|(i, t)| (i, t, disk)));
                    if tx.send(Done { want, img }).is_err() {
                        break;
                    }
                })
                .ok();
        }
        Images { slots: HashMap::new(), queue, rx, ctx: None }
    }
    /// the picture for a link at a width (and blurred, when asked): there, or asked for now
    pub fn get(&mut self, ctx: &egui::Context, url: &str, px: u32, blur: u32) -> Option<&Pic> {
        if url.is_empty() {
            return None;
        }
        self.ctx.get_or_insert_with(|| ctx.clone());
        let want = Want { url: url.to_string(), px, blur };
        let now = Instant::now();
        match self.slots.get_mut(&want) {
            Some(Slot::Ready(_, seen)) => *seen = now,
            Some(Slot::Waiting(_)) | Some(Slot::Failed) => return None,
            None => {
                self.slots.insert(want.clone(), Slot::Waiting(now));
                let (m, cv) = &*self.queue;
                m.lock().unwrap().list.push(want.clone());
                cv.notify_one();
                return None;
            }
        }
        match self.slots.get(&want) {
            Some(Slot::Ready(p, _)) => Some(p),
            _ => None,
        }
    }
    /// whether a picture is still on its way (a page waits a moment for its first pictures)
    pub fn waiting(&self, url: &str, px: u32, blur: u32) -> bool {
        matches!(self.slots.get(&Want { url: url.into(), px, blur }), Some(Slot::Waiting(_)))
    }
    pub fn failed(&self, url: &str, px: u32, blur: u32) -> bool {
        matches!(self.slots.get(&Want { url: url.into(), px, blur }), Some(Slot::Failed))
    }
    /// pictures that came in become textures; ones not looked at for two minutes are let go; wishes for pictures
    /// no longer looked at (a page that was left) are dropped from the queue
    pub fn pump(&mut self, ctx: &egui::Context) {
        let mut any = false;
        while let Ok(d) = self.rx.try_recv() {
            any = true;
            match d.img {
                Some((img, tint, disk)) => {
                    let size = img.size;
                    let tex = ctx.load_texture(format!("tvimg-{}", d.want.url), img, egui::TextureOptions::LINEAR);
                    self.slots.insert(d.want, Slot::Ready(Pic { tex, size, tint, came: Instant::now(), from_disk: disk }, Instant::now()));
                }
                None => {
                    self.slots.insert(d.want, Slot::Failed);
                }
            }
        }
        if any {
            ctx.request_repaint();
        }
        let now = Instant::now();
        if self.slots.len() > 400 {
            self.slots.retain(|_, s| match s {
                Slot::Ready(_, seen) => now.duration_since(*seen).as_secs() < 120,
                Slot::Waiting(t) => now.duration_since(*t).as_secs() < 120,
                Slot::Failed => true,
            });
        }
        // the queue keeps only what was asked for in the last few seconds
        let (m, _) = &*self.queue;
        if let Ok(mut q) = m.lock() {
            if q.list.len() > 60 {
                let stale: Vec<Want> = q.list.iter().filter(|w| matches!(self.slots.get(w), Some(Slot::Waiting(t)) if now.duration_since(*t).as_secs() > 8)).cloned().collect();
                q.list.retain(|w| !stale.contains(w));
                for w in stale {
                    self.slots.remove(&w);
                }
            }
        }
    }
    /// a page was left: what it still waited for goes (TvBrowse's tvImgGen)
    pub fn forget_waiting(&mut self) {
        let (m, _) = &*self.queue;
        if let Ok(mut q) = m.lock() {
            for w in q.list.drain(..) {
                self.slots.remove(&w);
            }
        }
    }
}

impl Drop for Images {
    /// TV & Movies was closed: its picture threads end
    fn drop(&mut self) {
        let (m, cv) = &*self.queue;
        if let Ok(mut q) = m.lock() {
            q.quit = true;
            q.list.clear();
        }
        cv.notify_all();
    }
}

/// MD5, as .NET's MD5 gives it (for the cache's file names)
pub fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4294967296.0) as u32).collect();
    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) = (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
    let mut msg = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = (0..16).map(|i| u32::from_le_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]])).collect();
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f2 = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f2.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    [a0, b0, c0, d0].iter().flat_map(|x| x.to_le_bytes()).map(|b| format!("{:02x}", b)).collect()
}
#[cfg(test)]
mod tests {
    #[test]
    fn md5() {
        assert_eq!(super::md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(super::md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
    }
}
