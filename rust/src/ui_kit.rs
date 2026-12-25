// The pieces the home screens are drawn with (StyleKit.cs, Styles.cs): rounded pictures and gradients, soft
// shadows, the picked tile's frame, the glow behind everything. Sizes and colours are Cove.exe's own.
use super::*;

/// a shape cut in bands from top to bottom, its colour asked at each corner (u, v from 0 to 1): any gradient, with
/// round corners
pub fn shade(p: &egui::Painter, r: Rect, rad: f32, col: impl Fn(f32, f32) -> Color32) {
    if r.width() <= 0.0 || r.height() <= 0.0 {
        return;
    }
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    let mut ys: Vec<f32> = (0..=16).map(|k| r.height() * k as f32 / 16.0).collect();
    if rad > 0.5 {
        for k in 0..=10 {
            let y = rad * (1.0 - (k as f32 * std::f32::consts::FRAC_PI_2 / 10.0).cos());
            ys.push(y);
            ys.push(r.height() - y);
        }
    }
    ys.sort_by(|a, b| a.total_cmp(b));
    ys.dedup_by(|a, b| (*a - *b).abs() < 0.05);
    const COLS: usize = 6;
    let mut m = egui::Mesh::default();
    for (n, &y) in ys.iter().enumerate() {
        let d = (rad - y).max(rad - (r.height() - y)).clamp(0.0, rad);
        let inset = rad - (rad * rad - d * d).max(0.0).sqrt();
        for k in 0..=COLS {
            let x = inset + (r.width() - 2.0 * inset) * k as f32 / COLS as f32;
            m.colored_vertex(r.min + Vec2::new(x, y), col(x / r.width(), y / r.height()));
        }
        if n > 0 {
            let w = (COLS + 1) as u32;
            let b = n as u32 * w;
            for k in 0..COLS as u32 {
                m.add_triangle(b - w + k, b - w + k + 1, b + k);
                m.add_triangle(b - w + k + 1, b + k + 1, b + k);
            }
        }
    }
    p.add(egui::Shape::mesh(m));
}
/// colours at places along a gradient
pub fn stops(t: f32, s: &[(f32, Color32)]) -> Color32 {
    if t <= s[0].0 {
        return s[0].1;
    }
    for w in s.windows(2) {
        if t <= w[1].0 {
            let k = (t - w[0].0) / (w[1].0 - w[0].0).max(0.0001);
            let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
            let (a, b) = (w[0].1, w[1].1);
            return Color32::from_rgba_premultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()));
        }
    }
    s[s.len() - 1].1
}
/// two colours from the top left to the bottom right, as WPF's 45 degree gradient (there a little before the corner)
pub fn diag(a: Color32, b: Color32, u: f32, v: f32) -> Color32 {
    mix(a, b, ((u + v) * 0.7071).min(1.0))
}
/// the part of a picture that fills a rectangle, cropped evenly from its middle; zoomed in a little when z > 1
pub fn cover_uv(s: Vec2, r: Rect, z: f32) -> Rect {
    let (ra, ta) = (r.width() / r.height().max(1.0), s.x / s.y.max(1.0));
    let (w, h) = if ta > ra { (ra / ta, 1.0) } else { (1.0, ta / ra) };
    Rect::from_center_size(Pos2::new(0.5, 0.5), Vec2::new(w, h) / z.max(1.0))
}
/// a picture filling a rounded rectangle
pub fn picture(p: &egui::Painter, t: &egui::TextureHandle, r: Rect, rad: f32, z: f32, tint: Color32) {
    p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(rad.round() as u8), tint).with_texture(t.id(), cover_uv(t.size_vec2(), r, z)));
}
/// a picture whose strength is asked at each place (u, v from 0 to 1): WPF's OpacityMask
pub fn picture_fade(p: &egui::Painter, t: &egui::TextureHandle, r: Rect, a: impl Fn(f32, f32) -> f32) {
    let uv = cover_uv(t.size_vec2(), r, 1.0);
    let mut m = egui::Mesh::with_texture(t.id());
    const N: u32 = 24;
    for k in 0..=N {
        for l in 0..=N {
            let (u, v) = (l as f32 / N as f32, k as f32 / N as f32);
            let c = Color32::from_white_alpha((a(u, v).clamp(0.0, 1.0) * 255.0) as u8);
            m.vertices.push(egui::epaint::Vertex { pos: r.min + Vec2::new(r.width() * u, r.height() * v), uv: uv.min + Vec2::new(uv.width() * u, uv.height() * v), color: c });
            if k > 0 && l > 0 {
                let b = k * (N + 1) + l;
                m.add_triangle(b - N - 2, b - N - 1, b - 1);
                m.add_triangle(b - N - 1, b, b - 1);
            }
        }
    }
    p.add(egui::Shape::mesh(m));
}
/// WPF's drop shadow: `depth` down and to the right, `blur` soft
pub fn drop_shadow(p: &egui::Painter, r: Rect, rad: f32, blur: f32, depth: f32, opacity: f32) {
    let o = (depth * 0.7071).round() as i8;
    p.add(egui::epaint::Shadow { offset: [o, o], blur: blur as u8, spread: 0, color: Color32::from_black_alpha((opacity * 255.0) as u8) }.as_shape(r, CornerRadius::same(rad.round() as u8)));
}
fn outline(r: Rect, rad: f32) -> Vec<Pos2> {
    let rad = rad.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    let mut v = vec![];
    for (c, start) in [(r.right_top() + Vec2::new(-rad, rad), -90.0f32), (r.right_bottom() + Vec2::new(-rad, -rad), 0.0), (r.left_bottom() + Vec2::new(rad, -rad), 90.0), (r.left_top() + Vec2::new(rad, rad), 180.0)] {
        for k in 0..=12 {
            let a = (start + k as f32 * 7.5).to_radians();
            v.push(c + Vec2::new(a.cos(), a.sin()) * rad);
        }
    }
    v
}
/// a frame of `w` thick just inside a rounded rectangle, fading between two colours, with smooth edges
pub fn frame(p: &egui::Painter, r: Rect, rad: f32, w: f32, a: Color32, b: Color32, strength: f32) {
    let f = 0.5;
    let rings = [(-f, 0.0f32), (f, 1.0), (w - f, 1.0), (w + f, 0.0)];
    let mut m = egui::Mesh::default();
    let mut n = 0u32;
    for (d, s) in rings {
        let q = r.shrink(d);
        let pts = outline(q, (rad - d).max(0.0));
        n = pts.len() as u32;
        for pt in pts {
            let c = diag(a, b, (pt.x - r.min.x) / r.width(), (pt.y - r.min.y) / r.height());
            m.colored_vertex(pt, alpha(c, (255.0 * strength * s) as u8));
        }
    }
    for k in 0..3u32 {
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(k * n + i, k * n + j, (k + 1) * n + i);
            m.add_triangle(k * n + j, (k + 1) * n + j, (k + 1) * n + i);
        }
    }
    p.add(egui::Shape::mesh(m));
}
/// how strong the picked one's frame is now: it breathes, a second each way
pub fn breath(ui: &egui::Ui) -> f32 {
    if fx_ui::reduced() {
        return 1.0;
    }
    let t = ui.input(|i| i.time) as f32;
    0.775 + 0.225 * (t * std::f32::consts::PI).cos()
}
/// how round a tile is in this style
pub fn tile_radius(style: &str, size: f32) -> f32 {
    if style == "glow" {
        (size * 0.145).round()
    } else {
        2.0
    }
}
/// the frame round the picked tile: Glow's shines in the theme's two colours, the others' is one plain line with a gap
pub fn tile_mark(app: &App, p: &egui::Painter, r: Rect, rad: f32, strength: f32) {
    if strength <= 0.01 {
        return;
    }
    let pal = &app.pal;
    if app.style == "glow" {
        let (a, b) = iisu_pair(app);
        let q = r.expand(5.0);
        for k in 1..=6 {
            let s = 1.0 - k as f32 / 7.0;
            let e = k as f32 * 1.6;
            p.rect_stroke(q.expand(e - 1.6), CornerRadius::same((rad + 5.0 + e) as u8), Stroke::new(1.7_f32, alpha(mix(a, b, 0.5), (90.0 * s * s * strength) as u8)), StrokeKind::Outside);
        }
        frame(p, q, rad + 5.0, 6.5, a, b, strength);
    } else {
        frame(p, r.expand(9.0), rad + 3.0, 5.0, pal.accent, pal.accent, strength);
    }
}
/// Glow's gloss on a card: light from above that's gone by the middle, and a thin light rim
pub fn gloss(p: &egui::Painter, r: Rect, rad: f32, top: u8, mid: u8, at: f32, rim: f32, rim_a: u8) {
    let s = [(0.0, Color32::from_white_alpha(top)), (at, Color32::from_white_alpha(mid)), (0.5, Color32::TRANSPARENT)];
    shade(p, r, rad, |_, v| stops(v, &s));
    p.rect_stroke(r, CornerRadius::same(rad.round() as u8), Stroke::new(rim, Color32::from_white_alpha(rim_a)), StrokeKind::Inside);
}
/// a game's picture on its own colours, in any shape
pub fn game_face(app: &App, p: &egui::Painter, i: usize, r: Rect, rad: f32, z: f32) {
    let g = &app.games[i];
    let (a, b) = (hex(&g.accent), hex(&g.accent2));
    shade(p, r, rad, |u, v| diag(a, b, u, v));
    if let Some(t) = app.arts.get(&g.id) {
        picture(p, t, r, rad, z, Color32::WHITE);
        return;
    }
    match app.faces.get(&g.id) {
        // a program's icon sits in the middle, a drawn tile fills it
        Some(t) if !app.args.drawn_icons && !g.by_store() && crate::icons::exe_there(g) => {
            let s = r.width().min(r.height()) * 0.52 * z;
            picture(p, t, Rect::from_center_size(r.center(), Vec2::splat(s)), 0.0, 1.0, Color32::WHITE);
        }
        Some(t) => picture(p, t, r, rad, z, Color32::WHITE),
        None => {
            p.text(r.center(), Align2::CENTER_CENTER, &g.short, black(r.height() * 0.2), Color32::WHITE);
        }
    }
}
/// Glow's background: two big soft lights in the theme's colours, one from the top left, one from the bottom right
pub fn glow_lights(p: &egui::Painter, pal: &Palette, full: Rect) {
    let blob = |c: Pos2, rx: f32, ry: f32, col: Color32, a: u8| {
        let mut m = egui::Mesh::default();
        m.colored_vertex(c, alpha(col, a));
        const N: u32 = 48;
        for (f, s) in [(0.5f32, a / 3), (1.0, 0)] {
            for k in 0..N {
                let t = k as f32 * std::f32::consts::TAU / N as f32;
                m.colored_vertex(c + Vec2::new(t.cos() * rx, t.sin() * ry) * f, alpha(col, s));
            }
        }
        for k in 0..N {
            let j = (k + 1) % N;
            m.add_triangle(0, 1 + k, 1 + j);
            m.add_triangle(1 + k, 1 + j, 1 + N + k);
            m.add_triangle(1 + j, 1 + N + j, 1 + N + k);
        }
        p.add(egui::Shape::mesh(m));
    };
    let light = pal.light;
    blob(full.min + Vec2::new(230.0, 40.0), 650.0, 500.0, pal.accent, if light { 0x50 } else { 0x78 });
    blob(full.max + Vec2::new(-220.0, 20.0), 700.0, 500.0, pal.accent2, if light { 0x40 } else { 0x60 });
    let end = if light { Color32::from_white_alpha(0x10) } else { Color32::from_black_alpha(0x30) };
    shade(p, full, 0.0, |u, v| stops((u + v) / 2.0, &[(0.0, Color32::TRANSPARENT), (1.0, end)]));
    dots(p, pal, full);
}
/// a frosted surface and its edge, per style (StyleKit.cs: GlassFill and GlassRim)
pub fn glass(app: &App, p: &egui::Painter, r: Rect, rad: f32, a: u8) {
    let (light, cr) = (app.pal.light, CornerRadius::same(rad.round() as u8));
    let (fill, rim, w) = match app.style {
        "console" => (raised(light), if light { theme::raw("#e2e2e2") } else { hex("#26333C") }, 2.0_f32),
        "channels" => (theme::raw(if light { "#fbfbfb" } else { "#2a3038" }), alpha(app.pal.accent, 0x90), 2.0),
        _ => (Color32::from_white_alpha(if light { (a as u16 * 6).min(255) as u8 } else { a }), Color32::from_white_alpha(if light { 255 } else { 0x34 }), 1.2),
    };
    p.rect_filled(r, cr, fill);
    p.rect_stroke(r, cr, Stroke::new(w, rim), StrokeKind::Inside);
}
/// a raised surface: white on a light theme, a lighter shade on a dark one
pub fn raised(light: bool) -> Color32 {
    if light {
        Color32::WHITE
    } else {
        hex("#1C252C")
    }
}
/// how wide a line of text is
pub fn width(p: &egui::Painter, s: &str, f: FontId) -> f32 {
    p.layout_no_wrap(s.to_string(), f, Color32::WHITE).size().x
}

// ---------- Glow, as iiSU's menus ----------
/// the picked one's two colours: cyan into violet, unless the theme has its own pair
pub fn iisu_pair(app: &App) -> (Color32, Color32) {
    match app.theme_id.as_str() {
        "glow-berry" | "glow-ocean" => (app.pal.accent, app.pal.accent2),
        _ => (theme::raw("#35D6F2"), theme::raw("#C45BFF")),
    }
}
/// very fine dots over the whole background, as on dotted paper (one small picture, repeated)
pub fn dots(p: &egui::Painter, pal: &Palette, full: Rect) {
    let id = egui::Id::new("glow-dots");
    let t = p.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        const N: usize = 32;
        let px = (0..N * N)
            .map(|k| {
                let d = Vec2::new((k % N) as f32 - 15.5, (k / N) as f32 - 15.5).length();
                Color32::from_white_alpha(((6.5 - d).clamp(0.0, 1.0) * 255.0) as u8)
            })
            .collect();
        let o = egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let t = p.ctx().load_texture("glow-dots", egui::ColorImage::new([N, N], px), o);
        p.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    let mut m = egui::Mesh::with_texture(t.id());
    m.add_rect_with_uv(full, Rect::from_min_size(Pos2::ZERO, full.size() / 10.0), Color32::from_white_alpha(if pal.light { 0x90 } else { 0x12 }));
    p.add(egui::Shape::mesh(m));
}
/// the colour of iiSU's bars and panels
pub fn bar_fill(pal: &Palette) -> Color32 {
    if pal.light {
        Color32::from_white_alpha(0xE6)
    } else {
        alpha(mix(pal.bg, pal.ink, 0.17), 0xDC)
    }
}
/// a bar as one shape, so it can go under what's drawn on it once its width is known
pub fn bar_shape(pal: &Palette, r: Rect, rad: f32) -> egui::Shape {
    let cr = CornerRadius::same(rad.round() as u8);
    let sh = egui::epaint::Shadow { offset: [1, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(if pal.light { 0x22 } else { 0x60 }) };
    egui::Shape::Vec(vec![
        sh.as_shape(r, cr).into(),
        egui::epaint::RectShape::filled(r, cr, bar_fill(pal)).into(),
        egui::epaint::RectShape::stroke(r, cr, Stroke::new(1.5_f32, Color32::from_white_alpha(if pal.light { 0xFF } else { 0x2E })), StrokeKind::Inside).into(),
    ])
}
/// a small button name on a bar's corner
pub fn key_tag(p: &egui::Painter, pal: &Palette, at: Pos2, s: &str) {
    let r = Rect::from_center_size(at, Vec2::new(30.0, 21.0));
    let (fill, ink) = if pal.light { (Color32::WHITE, theme::raw("#4A4658")) } else { (theme::raw("#ECE9F6"), theme::raw("#2A2738")) };
    p.rect_filled(r, CornerRadius::same(7), fill);
    p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.8_f32, ink), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, s, FontId::new(11.5, FontFamily::Name("bold".into())), ink);
}
/// text (or an icon) in two colours from its top left to its bottom right; `fat` thickens its lines
pub fn text_grad(p: &egui::Painter, at: Pos2, s: &str, f: FontId, a: Color32, b: Color32, fat: f32) {
    let mut g = (*p.layout_no_wrap(s.to_string(), f, Color32::WHITE)).clone();
    let mut bb = Rect::NOTHING;
    for row in &g.rows {
        for v in &row.row.visuals.mesh.vertices {
            bb.extend_with(v.pos + row.pos.to_vec2());
        }
    }
    if !bb.is_positive() {
        return;
    }
    for row in &mut g.rows {
        let o = row.pos.to_vec2();
        for v in &mut std::sync::Arc::make_mut(&mut row.row).visuals.mesh.vertices {
            let q = v.pos + o - bb.min;
            v.color = mix(a, b, (q.x / bb.width() + q.y / bb.height()) / 2.0);
        }
    }
    let pos = at - g.size() / 2.0;
    let g = std::sync::Arc::new(g);
    if fat > 0.0 {
        for o in [Vec2::new(-fat, 0.0), Vec2::new(fat, 0.0), Vec2::new(0.0, -fat), Vec2::new(0.0, fat)] {
            p.galley(pos + o, g.clone(), a);
        }
    }
    p.galley(pos, g, a);
}
/// a cup, in two colours from its top to its foot
pub fn trophy(p: &egui::Painter, at: Pos2, size: f32, a: Color32, b: Color32) {
    let k = size / 28.0;
    let q = |x: f32, y: f32| at + Vec2::new(x, y) * k;
    let band = |y0: f32, y1: f32, w0: f32, w1: f32| {
        let mut m = egui::Mesh::default();
        for (y, w) in [(y0, w0), (y1, w1)] {
            let c = mix(a, b, (y + 13.0) / 26.0);
            m.colored_vertex(q(-w, y), c);
            m.colored_vertex(q(w, y), c);
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 3, 2);
        p.add(egui::Shape::mesh(m));
    };
    // the handles, the cup, its stem and its foot
    let ear = mix(a, b, 0.25);
    for s in [-1.0f32, 1.0] {
        let pts = (0..=10).map(|n| (n as f32 * 18.0 - 90.0).to_radians()).map(|t| q(s * (7.5 + t.cos() * 5.0), -5.5 + t.sin() * 4.8)).collect();
        p.add(egui::Shape::line(pts, Stroke::new(2.6 * k, ear)));
    }
    band(-13.0, -4.0, 8.5, 8.0);
    band(-4.0, 1.0, 8.0, 5.5);
    band(1.0, 4.0, 5.5, 1.8);
    band(4.0, 9.0, 1.8, 1.8);
    p.rect_filled(Rect::from_min_max(q(-7.0, 9.0), q(7.0, 13.0)), CornerRadius::same((1.5 * k) as u8), mix(a, b, 0.95));
}
/// the pale frame round a picture on Glow
pub fn pale_frame(p: &egui::Painter, pal: &Palette, r: Rect, rad: f32) {
    let (a, b) = if pal.light { (Color32::WHITE, theme::raw("#E9E2FB")) } else { (theme::raw("#D9D3EE"), theme::raw("#8F86B4")) };
    frame(p, r, rad, (r.height() * 0.028).clamp(2.5, 5.0), a, b, 1.0);
}
/// a picture turned a little about its middle, with round corners and a white edge: a card in a hand
fn held_card(app: &App, p: &egui::Painter, i: usize, c: Pos2, s: f32, deg: f32) {
    let g = &app.games[i];
    let rot = egui::emath::Rot2::from_angle(deg.to_radians());
    // the corners of a rounded square, in its own space
    let shape = |half: f32, rad: f32| -> Vec<Vec2> {
        let mut l = vec![];
        for (k, (x, y)) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
            for n in 0..=7 {
                let a = (k as f32 * 90.0 + n as f32 * 90.0 / 7.0).to_radians();
                l.push(Vec2::new(x * (half - rad), y * (half - rad)) + Vec2::angled(a) * rad);
            }
        }
        l
    };
    let poly = |half: f32, rad: f32, off: Vec2, col: Color32| {
        p.add(egui::Shape::convex_polygon(shape(half, rad).into_iter().map(|v| c + off + rot * v).collect(), col, Stroke::NONE));
    };
    let (half, rad) = (s / 2.0, s * 0.17);
    for k in 0..4 {
        poly(half + k as f32 * s * 0.014, rad + k as f32 * s * 0.014, Vec2::new(0.0, s * 0.045), Color32::from_black_alpha(16));
    }
    poly(half, rad, Vec2::ZERO, Color32::WHITE);
    let (ih, ir) = (half - s * 0.035, rad - s * 0.03);
    poly(ih, ir, Vec2::ZERO, mix(hex(&g.accent), hex(&g.accent2), 0.5));
    let art = app.arts.get(&g.id);
    if let Some(t) = art.or_else(|| app.faces.get(&g.id)) {
        // a program's own small icon keeps some room around it
        let z = if art.is_some() || g.by_store() || crate::icons::has_custom(g) { 1.0 } else { 0.74 };
        let uv = cover_uv(t.size_vec2(), Rect::from_center_size(c, Vec2::splat(s)), 1.0);
        let mut m = egui::Mesh::with_texture(t.id());
        let pts = shape(ih * z, ir * z);
        m.vertices.push(egui::epaint::Vertex { pos: c, uv: uv.center(), color: Color32::WHITE });
        for v in &pts {
            let q = Vec2::new(v.x / (2.0 * ih * z), v.y / (2.0 * ih * z));
            m.vertices.push(egui::epaint::Vertex { pos: c + rot * *v, uv: uv.center() + q * uv.size(), color: Color32::WHITE });
        }
        let n = pts.len() as u32;
        for k in 0..n {
            m.indices.extend_from_slice(&[0, 1 + k, 1 + (k + 1) % n]);
        }
        p.add(egui::Shape::mesh(m));
    }
}
/// a console's tile: its own colour, its newest games as cards in a hand, and its name. `open` (0 to 1) fans them out
pub fn console_tile(app: &App, p: &egui::Painter, name: &str, r: Rect, rad: f32, open: f32) {
    let (a, b) = crate::folders::colours(name);
    // deep enough for white words on the pale ones too
    let deep = |x: Color32| {
        let bright = (x.r() as f32 * 0.3 + x.g() as f32 * 0.59 + x.b() as f32 * 0.11) / 255.0;
        mix(x, theme::raw("#171426"), (bright - 0.36).max(0.0) * 0.95)
    };
    let (a, b) = (deep(hex(a)), deep(mix(hex(b), hex(a), 0.5)));
    let k = r.width() / 132.0;
    shade(p, r, rad, |u, v| diag(mix(a, Color32::WHITE, 0.10), b, u, v));
    let q = p.with_clip_rect(r.intersect(p.clip_rect()));
    // two soft rings behind the cards
    let mid = Pos2::new(r.center().x, r.min.y + 48.0 * k);
    for (s, w) in [(47.0, 9.0), (66.0, 7.0)] {
        q.circle_stroke(mid, (s + 3.0 * open) * k, Stroke::new(w * k, Color32::from_white_alpha(0x12)));
    }
    let inside = app.folder_games(name);
    let up = -3.0 * open * k;
    let s = 58.0 * k;
    let fan: &[(f32, f32, f32)] = match inside.len() {
        0 => &[],
        1 => &[(0.0, 0.0, -4.0)],
        2 => &[(17.0, 1.0, 9.0), (-15.0, 0.0, -7.0)],
        _ => &[(27.0, 4.0, 14.0), (-27.0, 4.0, -14.0), (0.0, -1.0, 0.0)],
    };
    // the one played last is in front
    for (n, (x, y, turn)) in fan.iter().enumerate() {
        let i = inside[fan.len() - 1 - n];
        let s = if inside.len() == 1 { s * 1.12 } else if n + 1 == fan.len() { s } else { s * 0.9 };
        held_card(app, p, i, mid + Vec2::new(x * k * (1.0 + 0.22 * open), y * k + up), s, turn * (1.0 + 0.25 * open));
    }
    // the name on a darker foot, and how many
    shade(p, r, rad, |_, v| Color32::from_black_alpha((((v - 0.5) / 0.35).clamp(0.0, 1.0) * 84.0) as u8));
    let n = inside.len().to_string();
    let nw = (width(p, &n, semi(12.0 * k)) + 12.0 * k).max(20.0 * k);
    let y = r.max.y - 21.0 * k;
    let room = r.width() - 24.0 * k - nw - 5.0 * k;
    let fs = (room / width(p, name, black(40.0)) * 40.0).min(21.0 * k);
    p.text(Pos2::new(r.min.x + 12.0 * k, y), Align2::LEFT_CENTER, name, black(fs), Color32::WHITE);
    let pill = Rect::from_min_max(Pos2::new(r.max.x - 11.0 * k - nw, y - 10.0 * k), Pos2::new(r.max.x - 11.0 * k, y + 10.0 * k));
    p.rect_filled(pill, CornerRadius::same((10.0 * k) as u8), Color32::from_white_alpha(0x38));
    p.text(pill.center(), Align2::CENTER_CENTER, n, semi(12.0 * k), Color32::WHITE);
    if app.style == "glow" {
        pale_frame(p, &app.pal, r, rad);
    }
}
/// a console's short name, for the corner of its games
pub fn short_console(p: &str) -> Option<&'static str> {
    Some(match p {
        "Switch 2" => "S2",
        "Switch" => "NS",
        "Wii U" => "WiiU",
        "Wii" => "Wii",
        "GameCube" => "GC",
        "N64" => "N64",
        "SNES" => "SNES",
        "NES" => "NES",
        "3DS" => "3DS",
        "NDS" => "DS",
        "GBA" => "GBA",
        "GBC" => "GBC",
        "Game Boy" => "GB",
        "PS5" => "PS5",
        "PS4" => "PS4",
        "PS3" => "PS3",
        "PS2" => "PS2",
        "PS1" => "PS1",
        "PSP" => "PSP",
        "Xbox Series" => "XS",
        "Xbox 360" => "360",
        "Xbox" => "XB",
        _ => return None,
    })
}
