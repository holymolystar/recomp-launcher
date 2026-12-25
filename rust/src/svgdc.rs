// A stand-in for WPF's DrawingContext that writes SVG (rendered with resvg), so drawing code from the C# launcher
// (AvatarArt.cs and friends) translates line for line: Push* / Pop, DrawGeometry with WPF's path text (the same as
// SVG's), DrawEllipse, DrawRectangle, DrawRoundedRectangle, DrawLine, solid and gradient brushes, round pens.
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);
pub fn col(hex: &str) -> Rgba {
    let h = hex.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    if h.len() == 8 {
        Rgba(v(2), v(4), v(6), v(0))
    } else {
        Rgba(v(0), v(2), v(4), 255)
    }
}
/// darker (k < 1) or lighter (k > 1), as AvatarArt.Shade
pub fn shade(c: Rgba, k: f64) -> Rgba {
    let f = |v: u8| -> u8 {
        let v = v as f64;
        (if k < 1.0 { v * k } else { v + (255.0 - v) * (k - 1.0) }).clamp(0.0, 255.0) as u8
    };
    Rgba(f(c.0), f(c.1), f(c.2), 255)
}
pub fn argb(a: u8, r: u8, g: u8, b: u8) -> Rgba {
    Rgba(r, g, b, a)
}

#[derive(Clone)]
pub enum Brush {
    Solid(Rgba),
    /// start and end in the shape's own box (0..1), as WPF's default
    Linear { from: (f64, f64), to: (f64, f64), stops: Vec<(f64, Rgba)> },
    /// origin, centre and radius in the shape's own box
    Radial { origin: (f64, f64), center: (f64, f64), r: f64, stops: Vec<(f64, Rgba)> },
}
pub fn b(hex: &str) -> Brush {
    Brush::Solid(col(hex))
}
pub fn bc(c: Rgba) -> Brush {
    Brush::Solid(c)
}
pub fn shade_b(hex: &str, k: f64) -> Brush {
    Brush::Solid(shade(col(hex), k))
}
pub fn a(c: Rgba, alpha: u8) -> Brush {
    Brush::Solid(Rgba(c.0, c.1, c.2, alpha))
}
/// WPF's RadialGradientBrush(from, to): the middle to the edge of the box
pub fn radial(from: Rgba, to: Rgba) -> Brush {
    Brush::Radial { origin: (0.5, 0.5), center: (0.5, 0.5), r: 0.5, stops: vec![(0.0, from), (1.0, to)] }
}
#[derive(Clone)]
pub struct Pen {
    pub brush: Brush,
    pub w: f64,
}
pub fn p(brush: Brush, w: f64) -> Pen {
    Pen { brush, w }
}

pub enum Geo {
    Path(String),
    Ellipse(f64, f64, f64, f64),
    Rect(f64, f64, f64, f64, f64, f64),
}

#[derive(Default)]
pub struct Dc {
    body: String,
    defs: String,
    n: usize,
    depth: usize,
}
fn n(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{}", r) }
}
impl Dc {
    pub fn new() -> Dc {
        Dc::default()
    }
    fn paint(&mut self, br: &Brush) -> String {
        match br {
            Brush::Solid(c) => format!("rgb({},{},{})\" {}-opacity=\"{}", c.0, c.1, c.2, "%K%", n(c.3 as f64 / 255.0)),
            Brush::Linear { from, to, stops } => {
                self.n += 1;
                let id = format!("g{}", self.n);
                let _ = write!(self.defs, "<linearGradient id=\"{}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">", id, n(from.0), n(from.1), n(to.0), n(to.1));
                self.stops(stops);
                self.defs.push_str("</linearGradient>");
                format!("url(#{})", id)
            }
            Brush::Radial { origin, center, r, stops } => {
                self.n += 1;
                let id = format!("g{}", self.n);
                let _ = write!(self.defs, "<radialGradient id=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\" fx=\"{}\" fy=\"{}\">", id, n(center.0), n(center.1), n(*r), n(origin.0), n(origin.1));
                self.stops(stops);
                self.defs.push_str("</radialGradient>");
                format!("url(#{})", id)
            }
        }
    }
    fn stops(&mut self, stops: &[(f64, Rgba)]) {
        for (o, c) in stops {
            let _ = write!(self.defs, "<stop offset=\"{}\" stop-color=\"rgb({},{},{})\" stop-opacity=\"{}\"/>", n(*o), c.0, c.1, c.2, n(c.3 as f64 / 255.0));
        }
    }
    fn style(&mut self, fill: Option<&Brush>, pen: Option<&Pen>) -> String {
        let mut s = String::new();
        match fill {
            Some(f) => {
                let pt = self.paint(f).replace("%K%", "fill");
                let _ = write!(s, " fill=\"{}\"", pt);
            }
            None => s.push_str(" fill=\"none\""),
        }
        if let Some(pn) = pen {
            let pt = self.paint(&pn.brush).replace("%K%", "stroke");
            let _ = write!(s, " stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"", pt, n(pn.w));
        }
        s
    }
    fn shape(&mut self, g: &Geo, extra: &str) {
        match g {
            Geo::Path(d) => {
                let _ = write!(self.body, "<path d=\"{}\"{}/>", d, extra);
            }
            Geo::Ellipse(cx, cy, rx, ry) => {
                let _ = write!(self.body, "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\"{}/>", n(*cx), n(*cy), n(rx.abs()), n(ry.abs()), extra);
            }
            Geo::Rect(x, y, w, h, rx, ry) => {
                let _ = write!(self.body, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"{}\" ry=\"{}\"{}/>", n(*x), n(*y), n(w.max(0.0)), n(h.max(0.0)), n(*rx), n(*ry), extra);
            }
        }
    }
    pub fn geometry(&mut self, fill: Option<&Brush>, pen: Option<&Pen>, g: &Geo) {
        let st = self.style(fill, pen);
        self.shape(g, &st);
    }
    pub fn path(&mut self, fill: Option<&Brush>, pen: Option<&Pen>, d: &str) {
        self.geometry(fill, pen, &Geo::Path(d.to_string()));
    }
    pub fn ellipse(&mut self, fill: Option<&Brush>, pen: Option<&Pen>, cx: f64, cy: f64, rx: f64, ry: f64) {
        self.geometry(fill, pen, &Geo::Ellipse(cx, cy, rx, ry));
    }
    pub fn rect(&mut self, fill: Option<&Brush>, pen: Option<&Pen>, x: f64, y: f64, w: f64, h: f64) {
        self.geometry(fill, pen, &Geo::Rect(x, y, w, h, 0.0, 0.0));
    }
    pub fn round_rect(&mut self, fill: Option<&Brush>, pen: Option<&Pen>, x: f64, y: f64, w: f64, h: f64, rx: f64, ry: f64) {
        self.geometry(fill, pen, &Geo::Rect(x, y, w, h, rx, ry));
    }
    pub fn line(&mut self, pen: &Pen, x1: f64, y1: f64, x2: f64, y2: f64) {
        let st = self.style(None, Some(pen));
        let _ = write!(self.body, "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{}/>", n(x1), n(y1), n(x2), n(y2), st);
    }
    /// text centred on x with its top at y
    pub fn text(&mut self, s: &str, x: f64, top: f64, size: f64, family: &str, fill: &Brush) {
        let pt = self.paint(fill).replace("%K%", "fill");
        let _ = write!(self.body, "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" text-anchor=\"middle\" fill=\"{}\">{}</text>", n(x), n(top + size * 0.93), family, n(size), pt, s);
    }
    pub fn push_translate(&mut self, x: f64, y: f64) {
        let _ = write!(self.body, "<g transform=\"translate({} {})\">", n(x), n(y));
        self.depth += 1;
    }
    pub fn push_scale(&mut self, sx: f64, sy: f64) {
        let _ = write!(self.body, "<g transform=\"scale({} {})\">", n(sx), n(sy));
        self.depth += 1;
    }
    pub fn push_rotate(&mut self, deg: f64) {
        let _ = write!(self.body, "<g transform=\"rotate({})\">", n(deg));
        self.depth += 1;
    }
    pub fn push_clip(&mut self, g: &Geo) {
        self.n += 1;
        let id = format!("c{}", self.n);
        let saved = std::mem::take(&mut self.body);
        self.shape(g, "");
        let shape = std::mem::replace(&mut self.body, saved);
        let _ = write!(self.defs, "<clipPath id=\"{}\">{}</clipPath>", id, shape);
        let _ = write!(self.body, "<g clip-path=\"url(#{})\">", id);
        self.depth += 1;
    }
    pub fn push_opacity(&mut self, o: f64) {
        let _ = write!(self.body, "<g opacity=\"{}\">", n(o));
        self.depth += 1;
    }
    pub fn pop(&mut self) {
        if self.depth > 0 {
            self.body.push_str("</g>");
            self.depth -= 1;
        }
    }
    /// what's been drawn so far, taken out (for drawing it again somewhere, or measuring it)
    pub fn take(&mut self) -> String {
        while self.depth > 0 {
            self.pop();
        }
        std::mem::take(&mut self.body)
    }
    /// swaps what's been drawn for `s` without closing anything (to draw a part on its own and put it back)
    pub fn swap_body(&mut self, s: String) -> String {
        std::mem::replace(&mut self.body, s)
    }
    pub fn defs(&self) -> &str {
        &self.defs
    }
    pub fn raw(&mut self, s: &str) {
        self.body.push_str(s);
    }
    /// an id'd group in the defs, drawn later with use_def
    pub fn define(&mut self, id: &str, content: &str) {
        let _ = write!(self.defs, "<g id=\"{}\">{}</g>", id, content);
    }
    pub fn use_def(&mut self, id: &str) {
        let _ = write!(self.body, "<use href=\"#{}\"/>", id);
    }
    /// a rectangle in the given brush, only where the group `id` is (its alpha is the mask)
    pub fn masked_rect(&mut self, id: &str, fill: &Brush, x: f64, y: f64, w: f64, h: f64) {
        self.n += 1;
        let m = format!("m{}", self.n);
        let _ = write!(self.defs, "<mask id=\"{}\" mask-type=\"alpha\" maskUnits=\"userSpaceOnUse\" x=\"-2000\" y=\"-2000\" width=\"4000\" height=\"4000\"><use href=\"#{}\"/></mask>", m, id);
        let st = self.style(Some(fill), None);
        let _ = write!(self.body, "<g mask=\"url(#{})\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{}/></g>", m, n(x), n(y), n(w), n(h), st);
    }
    /// the whole document at a pixel size
    pub fn svg(&mut self, w: u32, h: u32) -> String {
        let body = self.take();
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><defs>{}</defs>{}</svg>", self.defs, body)
    }
}

/// renders an SVG document to straight-alpha RGBA
pub fn render(svg: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    use resvg::{tiny_skia, usvg};
    let mut opt = usvg::Options::default();
    opt.fontdb = crate::icons::font_db();
    let tree = usvg::Tree::from_str(svg, &opt).ok()?;
    let mut pm = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pm.as_mut());
    let mut px = pm.take();
    for c in px.chunks_mut(4) {
        let a = c[3] as u32;
        if a > 0 && a < 255 {
            for i in 0..3 {
                c[i] = ((c[i] as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(px)
}
/// the box an SVG body covers (in its own coordinates)
pub fn bounds(defs_and_body: &str) -> Option<(f64, f64, f64, f64)> {
    use resvg::usvg;
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"10\" height=\"10\">{}</svg>", defs_and_body);
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let r = tree.root().bounding_box();
    (r.width() > 0.0).then(|| (r.x() as f64, r.y() as f64, r.width() as f64, r.height() as f64))
}
