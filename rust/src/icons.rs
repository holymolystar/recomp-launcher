// Card faces (Icons.cs): the player's own picture (icons\<id>.png/.jpg), else the store's artwork, else the game
// program's icon, else a drawn tile in the game's colours with a white symbol (or its short name). Drawn tiles are
// the same shapes as Cove.exe's, rendered as SVG.
use crate::data::{paths, Game};
use crate::engine;
use std::path::Path;

pub struct Face {
    pub rgba: Vec<u8>,
    pub w: usize,
    pub h: usize,
    pub is_art: bool,
    pub pixel: bool,
    /// the picture without its rounded corners and a bit larger (its side), for the styles' own tile shapes
    pub full: Option<(Vec<u8>, usize)>,
    /// a few blurred pixels of it (premultiplied, width, height), for the soft colours behind things
    pub blur: Option<(Vec<u8>, usize, usize)>,
}
/// a small, softly blurred copy: stretched over the screen it's what a big blur gives
pub fn blurred(rgba: &[u8], w: usize, h: usize) -> Option<(Vec<u8>, usize, usize)> {
    let mut img = image::RgbaImage::from_raw(w as u32, h as u32, rgba.to_vec())?;
    for p in img.pixels_mut() {
        let a = p.0[3] as u32;
        for k in 0..3 {
            p.0[k] = (p.0[k] as u32 * a / 255) as u8;
        }
    }
    let bw = 64u32;
    let bh = ((h as f32 / w.max(1) as f32) * bw as f32).round().max(1.0) as u32;
    let small = image::imageops::resize(&img, bw, bh, image::imageops::FilterType::Triangle);
    let soft = image::imageops::blur(&small, 3.2);
    Some((soft.into_raw(), bw as usize, bh as usize))
}

/// a logo without its empty edges, and its soft shadow at a quarter of its size, 8 more on every side
/// (`is_art`: it's a light one, which needs more shadow on a light theme)
pub fn logo(path: &Path) -> Option<Face> {
    let img = decode(path)?;
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in img.enumerate_pixels() {
        if p.0[3] > 12 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 || x1 - x0 < 8 || y1 - y0 < 8 {
        return None;
    }
    let cut = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let k = (900.0 / cut.width() as f32).min(360.0 / cut.height() as f32).min(1.0);
    let cut = if k < 1.0 { image::imageops::resize(&cut, (cut.width() as f32 * k) as u32, ((cut.height() as f32 * k) as u32).max(1), image::imageops::FilterType::CatmullRom) } else { cut };
    let (w, h) = cut.dimensions();
    let small = image::imageops::resize(&cut, (w / 4).max(1), (h / 4).max(1), image::imageops::FilterType::Triangle);
    let mut sh = image::RgbaImage::new(small.width() + 16, small.height() + 16);
    let (mut sum, mut n) = (0.0f64, 0.0f64);
    for (x, y, p) in small.enumerate_pixels() {
        let a = p.0[3] as f64 / 255.0;
        sum += (0.3 * p.0[0] as f64 + 0.59 * p.0[1] as f64 + 0.11 * p.0[2] as f64) * a;
        n += a;
        sh.put_pixel(x + 8, y + 8, image::Rgba([0, 0, 0, p.0[3]]));
    }
    let sh = image::imageops::blur(&sh, 2.2);
    let (sw, shh) = (sh.width() as usize, sh.height() as usize);
    Some(Face { w: w as usize, h: h as usize, rgba: cut.into_raw(), is_art: sum / n.max(1.0) > 170.0, pixel: false, full: None, blur: Some((sh.into_raw(), sw, shh)) })
}
fn decode(path: &Path) -> Option<image::RgbaImage> {
    Some(image::open(path).ok()?.to_rgba8())
}

/// a picture as a 256 card face: a tall one keeps its top, a wide one its middle, corners rounded
fn square(img: &image::RgbaImage, tall: bool, smooth: bool) -> Face {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let k = (256.0 / w).max(256.0 / h);
    let (dw, dh) = ((w * k).round() as u32, (h * k).round() as u32);
    let filter = if smooth { image::imageops::FilterType::Triangle } else { image::imageops::FilterType::Nearest };
    let scaled = image::imageops::resize(img, dw.max(1), dh.max(1), filter);
    let ox = (dw as i32 - 256) / 2;
    let oy = if tall && h > w { 0 } else { (dh as i32 - 256) / 2 };
    let mut out = vec![0u8; 256 * 256 * 4];
    for y in 0..256i32 {
        for x in 0..256i32 {
            let (sx, sy) = (x + ox, y + oy);
            if sx < 0 || sy < 0 || sx >= dw as i32 || sy >= dh as i32 || !in_round(x, y, 56) {
                continue;
            }
            let p = scaled.get_pixel(sx as u32, sy as u32);
            let i = ((y * 256 + x) * 4) as usize;
            out[i..i + 4].copy_from_slice(&p.0);
        }
    }
    // the whole square, up to 384 across (the big tiles of the Console style)
    let side = if smooth { (w.min(h) as u32).clamp(256, 384) } else { 256 };
    let full = if side == 256 && !(tall && h > w) && dw == 256 && dh == 256 { scaled.into_raw() } else {
        let k = (side as f32 / w).max(side as f32 / h);
        let (fw, fh) = (((w * k).round() as u32).max(side), ((h * k).round() as u32).max(side));
        let big = image::imageops::resize(img, fw, fh, filter);
        let y = if tall && h > w { 0 } else { (fh - side) / 2 };
        image::imageops::crop_imm(&big, (fw - side) / 2, y, side, side).to_image().into_raw()
    };
    Face { rgba: out, w: 256, h: 256, is_art: true, pixel: !smooth, full: Some((full, side as usize)), blur: None }
}
fn in_round(x: i32, y: i32, r: i32) -> bool {
    let cx = if x < r { r } else if x > 255 - r { 255 - r } else { x };
    let cy = if y < r { r } else if y > 255 - r { 255 - r } else { y };
    let (dx, dy) = (x - cx, y - cy);
    dx * dx + dy * dy <= r * r
}

/// a remembered answer for a game, looked at again every 3 seconds (the tiles ask each frame)
fn remembered(cache: &'static std::sync::Mutex<Option<std::collections::HashMap<String, (std::time::Instant, bool)>>>, id: &str, look: impl FnOnce() -> bool) -> bool {
    {
        let c = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, v)) = c.as_ref().and_then(|m| m.get(id)) {
            if t.elapsed() < std::time::Duration::from_secs(3) {
                return *v;
            }
        }
    }
    let v = look();
    cache.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(id.to_string(), (std::time::Instant::now(), v));
    v
}
/// does the game have a picture of your own in icons\? (without reading it)
pub fn has_custom(g: &Game) -> bool {
    static C: std::sync::Mutex<Option<std::collections::HashMap<String, (std::time::Instant, bool)>>> = std::sync::Mutex::new(None);
    remembered(&C, &g.id, || ["png", "jpg", "jpeg"].iter().any(|ext| paths().root.join("icons").join(format!("{}.{}", g.id, ext)).is_file()))
}
/// is the game's program there (its icon can be drawn from it)?
pub fn exe_there(g: &Game) -> bool {
    static C: std::sync::Mutex<Option<std::collections::HashMap<String, (std::time::Instant, bool)>>> = std::sync::Mutex::new(None);
    remembered(&C, &g.id, || {
        let e = crate::engine::resolve_exe(g);
        !e.is_empty() && std::path::Path::new(&e).is_file()
    })
}
pub fn custom(g: &Game) -> Option<Face> {
    for ext in ["png", "jpg", "jpeg"] {
        let p = paths().root.join("icons").join(format!("{}.{}", g.id, ext));
        if !p.is_file() {
            continue;
        }
        let pixel = paths().root.join("icons").join(format!("{}.pixel", g.id)).is_file();
        if let Some(img) = decode(&p) {
            let mut f = square(&img, false, !pixel);
            f.pixel = pixel;
            return Some(f);
        }
    }
    None
}

/// the face for a game; `on_art` is called when store artwork finishes downloading
pub fn load(g: &Game, drawn_only: bool, on_art: impl Fn() + Send + 'static) -> Face {
    if drawn_only {
        return drawn(g);
    }
    if let Some(c) = custom(g) {
        return c;
    }
    if g.by_store() {
        if let Some((f, tall)) = crate::stores::art_file(g, on_art) {
            if let Some(img) = decode(&f) {
                return square(&img, tall, true);
            }
        }
        if g.store.is_some() {
            return drawn(g);
        }
    }
    if !g.dir.is_empty() {
        if let Some((px, w, h)) = crate::win::exe_icon(&engine::resolve_exe(g), 256) {
            return Face { rgba: px, w, h, is_art: false, pixel: false, full: None, blur: None };
        }
    }
    drawn(g)
}

pub fn hero(path: &Path) -> Option<Face> {
    let img = decode(path)?;
    let img = if img.width() > 1600 { image::imageops::resize(&img, 1600, img.height() * 1600 / img.width(), image::imageops::FilterType::Triangle) } else { img };
    let (w, h) = (img.width() as usize, img.height() as usize);
    let rgba = img.into_raw();
    let blur = blurred(&rgba, w, h);
    Some(Face { rgba, w, h, is_art: true, pixel: false, full: None, blur })
}

// ---------- drawn tiles: symbols on a 256 x 256 grid, filled shapes and round-capped lines ----------
enum P {
    F(String),         // filled path
    L(String, f32),    // stroked path
    C(f32, f32, f32),  // filled circle
    LC(f32, f32, f32, f32), // stroked circle
    E(f32, f32, f32, f32),  // filled ellipse
    Cut(String, String),    // filled a minus b (even-odd with a mask)
}
fn circ(x: f32, y: f32, r: f32) -> String {
    format!("M{},{} m-{r},0 a{r},{r} 0 1,0 {d},0 a{r},{r} 0 1,0 -{d},0 Z", x, y, r = r, d = 2.0 * r)
}
fn rays(cx: f32, cy: f32, r1: f32, r2: f32, n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        let a = 2.0 * std::f32::consts::PI * i as f32 / n as f32;
        s += &format!("M{:.1},{:.1} L{:.1},{:.1} ", cx + r1 * a.cos(), cy + r1 * a.sin(), cx + r2 * a.cos(), cy + r2 * a.sin());
    }
    s
}
fn symbol(id: &str) -> Option<Vec<P>> {
    use P::*;
    let s = |x: &str| x.to_string();
    Some(match id {
        "totk" => vec![L(s("M128,58 A70,70 0 1 1 58,128"), 18.0), L(s("M128,96 A32,32 0 1 0 160,128"), 14.0), C(128.0, 128.0, 9.0)],
        "smo" => vec![Cut(circ(122.0, 136.0, 70.0), circ(152.0, 110.0, 60.0)), F(s("M184,52 L192,74 L215,74 L196,88 L203,110 L184,96 L165,110 L172,88 L153,74 L176,74 Z"))],
        "wwhd" => vec![F(s("M130,44 L130,160 L74,160 Z")), F(s("M140,70 L140,160 L188,160 Z")), F(s("M52,170 L204,170 L184,196 L72,196 Z")), L(s("M46,222 Q66,208 86,222 T126,222 T166,222 T206,222"), 10.0)],
        "tod" => vec![L(s("M152,104 L82,174"), 36.0), Cut(circ(166.0, 90.0, 46.0), s("M183.7,93.5 L162.5,72.3 L204.9,30.1 L226.1,51.3 Z"))],
        "acit" => vec![LC(128.0, 132.0, 70.0, 16.0), L(s("M128,132 L128,90"), 12.0), L(s("M128,132 L160,152"), 12.0), C(128.0, 132.0, 10.0), L(s("M172,77 L158,98 L174,110 L162,128"), 8.0)],
        "mp6" => vec![C(98.0, 100.0, 34.0), L(rays(98.0, 100.0, 46.0, 62.0, 8), 10.0), Cut(circ(166.0, 162.0, 50.0), circ(190.0, 140.0, 44.0))],
        "mkwii" => vec![LC(128.0, 128.0, 76.0, 20.0), C(128.0, 128.0, 24.0), L(s("M52,128 L104,128 M152,128 L204,128 M128,152 L128,204"), 18.0)],
        "sms" => vec![C(128.0, 100.0, 36.0), L(rays(128.0, 100.0, 48.0, 64.0, 10), 10.0), L(s("M44,174 Q64,160 86,174 T128,174 T170,174 T212,174"), 11.0), L(s("M64,206 Q84,192 106,206 T148,206 T190,206"), 11.0)],
        "botw" => vec![F(s("M30,212 L96,118 L132,166 L158,134 L226,212 Z")), L(s("M112,62 Q156,30 200,62"), 14.0), L(s("M112,62 L156,100 L200,62"), 4.0), C(156.0, 104.0, 9.0)],
        "nsmbu" | "nsmbw" => vec![F(s("M28,214 Q128,150 228,214 Z")), L(s("M150,184 L150,48"), 12.0), F(s("M156,52 L214,74 L156,98 Z")), C(150.0, 44.0, 11.0)],
        "pkla" | "pokopia" | "pkstadium" | "pkss" | "pkgen" | "pmd" | "pkblack" | "pksnap" | "pklgpe" | "pkswsh" => {
            let mut v = vec![F(s("M128,128 C164,128 196,166 190,190 C184,212 160,204 128,204 C96,204 72,212 66,190 C60,166 92,128 128,128 Z"))];
            for (x, y) in [(66.0, 112.0), (102.0, 76.0), (154.0, 76.0), (190.0, 112.0)] {
                v.push(E(x, y, 20.0, 26.0));
            }
            v
        }
        "pikmin" => vec![L(s("M128,214 C124,176 136,140 128,104"), 14.0), F(s("M128,104 C92,96 72,62 84,34 C114,40 134,70 128,104 Z"))],
        "pikmin2" => {
            let mut petals = String::new();
            for a in [0.0f32, 72.0, 144.0, 216.0, 288.0] {
                let r = a.to_radians();
                petals += &circ(128.0 + 30.0 * r.sin(), 84.0 - 30.0 * r.cos(), 22.0);
            }
            vec![L(s("M128,214 C124,176 136,140 128,112"), 14.0), Cut(petals, circ(128.0, 84.0, 15.0)), C(128.0, 84.0, 9.0)]
        }
        "smg" => vec![F(s("M128,36 L152,100 L220,102 L166,144 L186,210 L128,172 L70,210 L90,144 L36,102 L104,100 Z"))],
        _ => return None,
    })
}
fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn parts_svg(parts: &[P], color: &str, dy: f32, n: &mut usize) -> String {
    let mut s = format!("<g transform=\"translate(0,{})\" fill=\"{c}\" stroke=\"{c}\">", dy, c = color);
    for p in parts {
        match p {
            P::F(d) => s += &format!("<path d=\"{}\" stroke=\"none\"/>", d),
            P::L(d, w) => s += &format!("<path d=\"{}\" fill=\"none\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>", d, w),
            P::C(x, y, r) => s += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" stroke=\"none\"/>", x, y, r),
            P::LC(x, y, r, w) => s += &format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke-width=\"{}\"/>", x, y, r, w),
            P::E(x, y, rx, ry) => s += &format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" stroke=\"none\"/>", x, y, rx, ry),
            P::Cut(a, b) => {
                *n += 1;
                s += &format!(
                    "<mask id=\"m{n}\"><rect width=\"256\" height=\"256\" fill=\"white\"/><path d=\"{b}\" fill=\"black\" transform=\"translate(0,{ndy})\"/></mask><path d=\"{a}\" stroke=\"none\" mask=\"url(#m{n})\"/>",
                    n = n, a = a, b = b, ndy = -dy
                );
            }
        }
    }
    s + "</g>"
}

pub fn drawn(g: &Game) -> Face {
    let body = match symbol(&g.id) {
        Some(parts) => {
            let mut n = 0;
            parts_svg(&parts, "rgba(0,0,0,0.22)", 6.0, &mut n) + &parts_svg(&parts, "#ffffff", 0.0, &mut n)
        }
        None => {
            let size = if g.short.chars().count() > 3 { 58 } else { 92 };
            format!(
                "<text x=\"128\" y=\"128\" dy=\"0.35em\" text-anchor=\"middle\" font-family=\"Segoe UI Black, Segoe UI, Arial\" font-weight=\"900\" font-size=\"{}\" fill=\"#ffffff\">{}</text>",
                size,
                esc(&g.short)
            )
        }
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"256\" height=\"256\" viewBox=\"0 0 256 256\">\
<defs><linearGradient id=\"a\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{a1}\"/><stop offset=\"1\" stop-color=\"{a2}\"/></linearGradient>\
<linearGradient id=\"s\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"0\" stop-color=\"#fff\" stop-opacity=\"0.28\"/><stop offset=\"1\" stop-color=\"#fff\" stop-opacity=\"0\"/></linearGradient></defs>\
<rect x=\"8\" y=\"8\" width=\"240\" height=\"240\" rx=\"56\" fill=\"url(#a)\"/><rect x=\"8\" y=\"8\" width=\"240\" height=\"240\" rx=\"56\" fill=\"url(#s)\"/>{body}</svg>",
        a1 = g.accent,
        a2 = g.accent2,
        body = body
    );
    render_svg(&svg).unwrap_or_else(|| Face { rgba: vec![0; 256 * 256 * 4], w: 256, h: 256, is_art: true, pixel: false, full: None, blur: None })
}

pub fn font_db() -> std::sync::Arc<resvg::usvg::fontdb::Database> {
    fontdb()
}
fn fontdb() -> std::sync::Arc<resvg::usvg::fontdb::Database> {
    use std::sync::OnceLock;
    static DB: OnceLock<std::sync::Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        for f in ["seguibl.ttf", "segoeuib.ttf", "segoeui.ttf", "arialbd.ttf"] {
            let _ = db.load_font_file(Path::new(&win).join("Fonts").join(f));
        }
        std::sync::Arc::new(db)
    })
    .clone()
}

fn render_svg(svg: &str) -> Option<Face> {
    use resvg::{tiny_skia, usvg};
    let mut opt = usvg::Options::default();
    opt.fontdb = fontdb();
    let tree = usvg::Tree::from_str(svg, &opt).ok()?;
    let mut pm = tiny_skia::Pixmap::new(256, 256)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pm.as_mut());
    // tiny-skia keeps premultiplied colour: back to straight alpha
    let mut px = pm.take();
    for c in px.chunks_mut(4) {
        let a = c[3] as u32;
        if a > 0 && a < 255 {
            for i in 0..3 {
                c[i] = ((c[i] as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(Face { rgba: px, w: 256, h: 256, is_art: true, pixel: false, full: None, blur: None })
}
