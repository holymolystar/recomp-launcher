// The plaza's screen: the square over the whole window, the characters standing in it (who's further away is smaller, and
// goes behind the fountain), their names and what they say, the buttons at the bottom and a character's card.
// What happens on the square is in plaza.rs.
use super::*;
use crate::mesh3::V;
use crate::plaza::{Bit, Mode, Plaza, Who, COLS, FEET, FRAME_H, FRAME_W, ROWS};
use crate::square::{self, Hour, FOUNTAIN, TRAMP, TRAMP_Y};

/// every game a profile played: (id, seconds, last played), most played first
fn games_of(app: &App, k: usize) -> Vec<(String, f64, Option<chrono::DateTime<chrono::Local>>)> {
    let f = app.profiles.playtime_file(k);
    let Some(d) = crate::json::read_file(&f) else { return vec![] };
    let mut v: Vec<_> = d
        .iter()
        .map(|(id, o)| {
            let o = o.as_object();
            let last = crate::json::str_(o, "last").and_then(|s| crate::data::parse_time(&s));
            (id.clone(), crate::json::num(o, "total"), last)
        })
        .filter(|x| x.1 > 0.0)
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v
}

/// where the square's picture lies on the screen: it fills it, and sticks out at the sides
#[derive(Clone, Copy)]
struct Lens {
    mid: Pos2,
    half: f32,
}
impl Lens {
    fn new(full: Rect) -> Lens {
        Lens { mid: full.center(), half: full.height().max(full.width() * square::H as f32 / square::W as f32) / 2.0 }
    }
    fn at(&self, v: V) -> (Pos2, f32) {
        let (x, y, deep) = square::seen(v);
        (self.mid + Vec2::new(x, -y) * self.half, square::big(deep) * self.half)
    }
    fn rect(&self) -> Rect {
        Rect::from_center_size(self.mid, Vec2::new(self.half * 2.0 * square::W as f32 / square::H as f32, self.half * 2.0))
    }
}

/// a round button with its name under it
fn round_button(ui: &egui::Ui, pal: &Palette, c: Pos2, key: &str, glyph: &str, label: &str, tag: Option<&str>, col: (&str, &str)) -> bool {
    let r = Rect::from_center_size(c, Vec2::new(92.0, 78.0));
    let resp = ui.interact(r, egui::Id::new(("pz-btn", key)), Sense::click());
    let p = ui.painter();
    let k = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    if k > 0.0 {
        p.rect_filled(r, CornerRadius::same(22), alpha(pal.ink, (k * 20.0) as u8));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let up = Vec2::new(0.0, -12.0 - 2.0 * k);
    kit::text_grad(p, c + up, glyph, icon(30.0 + 2.0 * k), hex(col.0), hex(col.1), 0.6);
    p.text(c + Vec2::new(0.0, 24.0), Align2::CENTER_CENTER, label, semi(14.0), pal.text());
    if let Some(t) = tag {
        kit::key_tag(p, pal, r.right_top() + Vec2::new(-14.0, 4.0), t);
    }
    resp.clicked()
}
/// what one says: a white balloon with its point at `at`
fn balloon(p: &egui::Painter, full: Rect, at: Pos2, s: &str, a: f32) {
    let ink = Color32::from_rgb(0x2A, 0x27, 0x38).gamma_multiply(a);
    let g = p.layout(s.to_string(), semi(16.0), ink, 230.0);
    let size = g.size() + Vec2::new(26.0, 15.0);
    let x = at.x.clamp(full.min.x + size.x / 2.0 + 8.0, full.max.x - size.x / 2.0 - 8.0);
    let r = Rect::from_center_size(Pos2::new(x, (at.y - 10.0 - size.y / 2.0).max(full.min.y + size.y / 2.0 + 8.0)), size);
    let white = Color32::WHITE.gamma_multiply(a);
    let rad = CornerRadius::same(15);
    p.add(egui::epaint::Shadow { offset: [0, 3], blur: 10, spread: 0, color: Color32::from_black_alpha((60.0 * a) as u8) }.as_shape(r, rad));
    p.rect_filled(r, rad, white);
    let tx = at.x.clamp(r.min.x + 18.0, r.max.x - 18.0);
    p.add(egui::Shape::convex_polygon(vec![Pos2::new(tx - 8.0, r.max.y - 1.0), Pos2::new(tx + 8.0, r.max.y - 1.0), Pos2::new(at.x.clamp(tx - 6.0, tx + 6.0), r.max.y + 9.0)], white, Stroke::NONE));
    p.galley(r.center() - g.size() / 2.0, g, ink);
}
fn star(p: &egui::Painter, c: Pos2, r: f32, turn: f32, col: Color32) {
    let pt = |k: usize, r: f32| c + Vec2::angled(turn + k as f32 * std::f32::consts::TAU / 10.0) * r;
    // five points and the middle, each a piece that's never hollow
    for k in 0..5 {
        p.add(egui::Shape::convex_polygon(vec![c, pt(2 * k + 9, r * 0.45), pt(2 * k, r), pt(2 * k + 1, r * 0.45)], col, Stroke::NONE));
    }
}
/// the fountain's water, always falling
fn water(p: &egui::Painter, l: &Lens, time: f32, hour: Hour) {
    let t = hour.tint();
    let col = |a: f32| Color32::from_rgba_unmultiplied((190.0 * t[0] as f32 / 255.0) as u8, (228.0 * t[1] as f32 / 255.0) as u8, t[2], (a * 255.0) as u8);
    let one = |from: V, vel: V, at: f32, w: f32| {
        let q = |s: f32| from + vel * s + V(0.0, -9.0 * s * s, 0.0);
        let (a, b) = (l.at(q(at)), l.at(q((at - 0.045).max(0.0))));
        p.line_segment([a.0, b.0], Stroke::new(w * a.1, col(0.72)));
    };
    for k in 0..72 {
        let mut r = crate::season::Rng::new(k as u64 * 977 + 5);
        let a = r.f() * std::f32::consts::TAU;
        let off = r.f();
        if k < 26 {
            // up out of the top, down into the bowl
            let s = 0.55 + 0.25 * r.f();
            let life = 0.94;
            one(V(FOUNTAIN.0, 3.2, FOUNTAIN.1), V(a.cos() * s, 7.6, a.sin() * s), (time * 0.9 + off).fract() * life, 0.055);
        } else {
            // over the bowl's edge into the pool
            let a = (k - 26) as f32 / 46.0 * std::f32::consts::TAU;
            one(V(FOUNTAIN.0 + a.cos() * 1.28, 2.56, FOUNTAIN.1 + a.sin() * 1.28), V(a.cos() * 0.7, 0.3, a.sin() * 0.7), (time * 1.1 + off).fract() * 0.46, 0.05);
        }
    }
}
/// snow that falls in front of it all
fn snow(p: &egui::Painter, full: Rect, time: f32) {
    for k in 0..110 {
        let mut r = crate::season::Rng::new(k as u64 * 7919 + 3);
        let (x, y, near) = (r.f(), r.f(), r.f());
        let fall = 0.035 + 0.06 * near;
        let y = (y + time * fall).fract();
        let x = (x + (time * (0.3 + 0.3 * near) + k as f32).sin() * 0.012 + time * 0.006).rem_euclid(1.0);
        p.circle_filled(full.min + Vec2::new(x, y) * full.size(), 1.2 + 2.6 * near * near, Color32::from_white_alpha((110.0 + 110.0 * near) as u8));
    }
}
/// one character: where it's drawn, turned and squashed
fn body(p: &egui::Painter, l: &Lens, pz: &Plaza, i: usize) -> Rect {
    let w = &pz.walkers[i];
    let sag = if pz.sag > 0.02 && (w.at.1 - TRAMP_Y).abs() < 0.5 { pz.sag * 0.25 } else { 0.0 };
    let (feet, s) = l.at(V(w.at.0, w.at.1 - sag, w.at.2));
    let (sx, sy) = (1.0 + w.squash * 0.5, 1.0 - w.squash);
    let r = Rect::from_min_max(feet + Vec2::new(-FRAME_W / 2.0, FEET - FRAME_H) * s, feet + Vec2::new(FRAME_W / 2.0, FEET) * s);
    // the point it turns about: the hand, its middle, or its feet
    let pivot = match w.mode {
        Mode::Held => w.tall * 0.93,
        Mode::Fly => w.tall * 0.5,
        _ => 0.0,
    };
    let o = feet - Vec2::new(0.0, pivot * s);
    let rot = egui::emath::Rot2::from_angle(w.spin);
    let (tex, uv) = match (&w.sheet, &w.quick) {
        (Some(t), _) => {
            let (k, flip) = w.frame(pz.time);
            let (cw, ch) = (1.0 / COLS as f32, 1.0 / ROWS as f32);
            let (x, y) = ((k as u32 % COLS) as f32 * cw, (k as u32 / COLS) as f32 * ch);
            let (a, b) = if flip { (x + cw, x) } else { (x, x + cw) };
            (t, Rect::from_min_max(Pos2::new(a, y), Pos2::new(b, y + ch)))
        }
        (None, Some(t)) => (t, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))),
        _ => return r,
    };
    let t = pz.hour.tint();
    let mut m = egui::Mesh::with_texture(tex.id());
    m.add_rect_with_uv(r, uv, Color32::from_rgb(t[0], t[1], t[2]));
    for v in &mut m.vertices {
        let q = v.pos - feet;
        let q = feet + Vec2::new(q.x * sx, q.y * sy);
        v.pos = o + rot * (q - o);
    }
    p.add(egui::Shape::mesh(m));
    // where the mouse finds it: its body, not the empty air around it
    let (hw, top) = (0.95 * s, w.tall * s);
    let c = o + rot * (feet - Vec2::new(0.0, top * 0.5) - o);
    if w.spin.sin().abs() > 0.7 { Rect::from_center_size(c, Vec2::new(top, 2.0 * hw)) } else { Rect::from_center_size(c, Vec2::new(2.0 * hw, top)) }
}
/// its shadow on what's under it
fn shadow(p: &egui::Painter, l: &Lens, w: &crate::plaza::Walker, night: bool) {
    let over = (w.at.0 - TRAMP.0).hypot(w.at.2 - TRAMP.1) < TRAMP.2 && w.at.1 >= TRAMP_Y - 0.4;
    let y = if over { TRAMP_Y } else { 0.0 };
    let (c, s) = l.at(V(w.at.0, y, w.at.2));
    let up = (w.at.1 - y).max(0.0);
    let (size, dark) = (1.0 + up * 0.09, 1.0 / (1.0 + up * 0.35) * if night { 0.7 } else { 1.0 });
    let flat = 0.42;
    for k in 0..16 {
        let f = 1.15 - k as f32 * 0.066;
        p.add(egui::Shape::ellipse_filled(c + Vec2::new(0.10, 0.02) * s, Vec2::new(1.05, 1.05 * flat) * f * s * size, Color32::from_rgba_unmultiplied(22, 20, 50, (9.0 * dark) as u8)));
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let full = ctx.content_rect();
    // friends come by as they turn up
    if let Some(mut pz) = app.plaza.take() {
        pz.meet(app, ctx);
        pz.tick(ctx);
        app.plaza = Some(pz);
    } else {
        return;
    }
    ctx.request_repaint();
    let mut act: Option<&'static str> = None;
    let calm = settings::get("Motion") == "reduced";
    egui::Area::new(egui::Id::new("plaza")).order(egui::Order::Foreground).fixed_pos(full.min).show(ctx, |ui| {
        ui.set_min_size(full.size());
        ui.interact(full, ui.id().with("pz-field"), Sense::click_and_drag());
        let p = ui.painter().clone();
        let l = Lens::new(full);
        let pal = app.pal;
        let pad = app.nav.pad_used;
        let Some(pz) = app.plaza.as_mut() else { return };
        let unit = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.rect_filled(full, CornerRadius::ZERO, hex(match pz.hour { Hour::Day => "#b9dcf2", Hour::Dusk => "#c99a9c", Hour::Night => "#2a3358" }));
        if let Some(t) = &pz.ground {
            p.image(t.id(), l.rect(), unit, Color32::WHITE);
        }

        // ---------- everything on the square, from far to near ----------
        #[derive(Clone, Copy)]
        enum It {
            One(usize),
            Cut(usize),
        }
        for w in &pz.walkers {
            if !matches!(w.mode, Mode::Ride(_)) {
                shadow(&p, &l, w, pz.hour == Hour::Night);
            }
        }
        let mut all: Vec<(f32, It)> = vec![(FOUNTAIN.1, It::Cut(0)), (TRAMP.1, It::Cut(1))];
        for (i, w) in pz.walkers.iter().enumerate() {
            let on = (w.at.0 - TRAMP.0).hypot(w.at.2 - TRAMP.1) < TRAMP.2 + 0.3 && w.at.1 > TRAMP_Y - 0.3;
            let z = if on { w.at.2.max(TRAMP.1 + 0.01) } else { w.at.2 };
            all.push((z + w.at.1 * 0.002, It::One(i)));
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut hits: Vec<(usize, Rect)> = vec![];
        for (_, it) in &all {
            match *it {
                It::Cut(k) => {
                    if let Some((t, r)) = pz.cuts.get(k) {
                        let q = l.rect();
                        let at = |x: f32, y: f32| q.min + Vec2::new(x, y) * q.size();
                        p.image(t.id(), Rect::from_min_max(at(r[0], r[1]), at(r[2], r[3])), unit, Color32::WHITE);
                    }
                    if k == 0 {
                        water(&p, &l, if calm { 0.3 } else { pz.time }, pz.hour);
                    }
                }
                It::One(i) => hits.push((i, body(&p, &l, pz, i))),
            }
        }
        for s in &pz.specks {
            let (c, k) = l.at(s.at);
            let left = (s.left / s.all).clamp(0.0, 1.0);
            match s.kind {
                Bit::Dust => {
                    let white = if pz.snow { 250 } else { 226 };
                    p.circle_filled(c, (0.55 - 0.35 * left) * k, Color32::from_rgba_unmultiplied(white, white, white, (left * 120.0) as u8));
                }
                Bit::Drop => {
                    p.circle_filled(c, 0.09 * k, Color32::from_rgba_unmultiplied(170, 220, 250, (120.0 + 120.0 * left) as u8));
                }
                Bit::Star => star(&p, c, 0.3 * k * (0.4 + 0.6 * left), s.left * 6.0, Color32::from_rgb(0xFF, 0xD0, 0x3A)),
            }
        }
        // stars around a dizzy head
        for w in pz.walkers.iter().filter(|w| w.mode == Mode::Dizzy) {
            for k in 0..4 {
                let a = pz.time * 4.2 + k as f32 * std::f32::consts::TAU / 4.0;
                let (c, s) = l.at(V(w.at.0 + a.cos() * 1.15 + w.spin * 3.0, w.tall + 0.25 + a.sin() * 0.24, w.at.2));
                star(&p, c, 0.27 * s, a, Color32::from_rgb(0xFF, 0xD0, 0x3A));
            }
        }
        if pz.snow && !calm {
            snow(&p, full, pz.time);
        }

        // ---------- picking up and throwing ----------
        let foot = Rect::from_center_size(Pos2::new(full.center().x, full.max.y - 64.0), Vec2::new(if pad { 640.0 } else { 536.0 }, 96.0));
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let hovered = pointer.filter(|pt| pz.card.is_none() && !foot.contains(*pt)).and_then(|pt| hits.iter().rev().find(|(_, r)| r.contains(pt)).map(|x| x.0));
        if pz.card.is_none() {
            let (pressed, down) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
            if hovered.is_some() || pz.grabbed.is_some() {
                ui.ctx().set_cursor_icon(if pz.grabbed.is_some() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
            }
            if let Some(h) = hovered {
                if pz.grabbed.is_none() && h != pz.idx && !down {
                    pz.mark(h);
                }
                if pressed && pz.grabbed.is_none() {
                    pz.grabbed = Some(h);
                    pz.idx = h;
                    pz.grab_from = pointer.unwrap_or_default();
                    pz.grab_moved = false;
                }
            }
            if let Some(g) = pz.grabbed {
                if let (true, Some(pt)) = (down, pointer) {
                    if !pz.grab_moved && (pt - pz.grab_from).length() > 6.0 {
                        pz.grab_moved = true;
                        pz.lift(g);
                    }
                    if pz.grab_moved {
                        let q = (pt - l.mid) / l.half;
                        pz.reach(q.x, -q.y);
                    }
                } else if pz.grab_moved {
                    pz.let_go(g);
                } else {
                    // only a click: its card
                    pz.grabbed = None;
                    act = Some("card");
                }
            }
        }

        // ---------- names, and what they say ----------
        let mut over: Vec<usize> = all.iter().filter_map(|x| if let It::One(i) = x.1 { Some(i) } else { None }).collect();
        // the picked one's on top
        over.sort_by_key(|&i| i == pz.idx);
        for i in over {
            let w = &pz.walkers[i];
            let on = i == pz.idx && (pad || hovered == Some(i) || pz.grabbed == Some(i));
            let covered = pz.walkers.iter().any(|o| o.mode == Mode::Ride(i));
            let (mut at, _) = l.at(V(w.at.0, w.at.1 + if w.mode == Mode::Held { w.tall * 1.05 } else { w.tall + 0.22 }, w.at.2));
            if (on || !w.ghost()) && !(covered && !on) && !matches!(w.mode, Mode::Fly | Mode::Dizzy) {
                let g = p.layout_no_wrap(w.name.clone(), semi(if on { 16.0 } else { 14.0 }), Color32::WHITE);
                let friend = matches!(w.who, Who::Friend { .. });
                let r = Rect::from_center_size(at - Vec2::new(0.0, 13.0), g.size() + Vec2::new(if friend { 36.0 } else { 20.0 }, 7.0));
                p.rect_filled(r, CornerRadius::same(13), if on { pal.accent } else { Color32::from_rgba_unmultiplied(28, 26, 48, 150) });
                if friend {
                    p.circle_filled(r.left_center() + Vec2::new(14.0, 0.0), 4.5, hex("#48d07a"));
                }
                p.galley(Pos2::new(r.max.x - 10.0 - g.size().x, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
                at.y = r.min.y;
            }
            if let Some((s, left)) = &w.says {
                balloon(&p, full, at - Vec2::new(0.0, 2.0), s, (left / 0.25).clamp(0.0, 1.0));
            }
        }

        // ---------- the title and the buttons ----------
        let top = Rect::from_min_size(full.min + Vec2::new(28.0, 24.0), Vec2::new(if pad { 420.0 } else { 456.0 }, 74.0));
        p.add(kit::bar_shape(&pal, top, 26.0));
        p.text(top.min + Vec2::new(24.0, 26.0), Align2::LEFT_CENTER, "Plaza", black(23.0), pal.text());
        p.text(top.min + Vec2::new(24.0, 53.0), Align2::LEFT_CENTER, if pad { "Pick one with left and right, then throw it with LB." } else { "Grab someone and throw them. Click for their profile." }, text(14.5), pal.muted());
        p.add(kit::bar_shape(&pal, foot, 34.0));
        let mut l: Vec<(&'static str, &str, &str, &str, (&str, &str))> = vec![("whistle", "\u{E767}", "Whistle", "RB", ("#ff9a1f", "#f0622a")), ("new", "\u{E710}", "New", "X", ("#36c26e", "#19b59a")), ("who", "\u{E716}", "Who's playing", "Y", ("#6a5cff", "#4fa0ff")), ("back", "\u{E72B}", "Back", "B", ("#8a86a0", "#6a6680"))];
        l.insert(1, ("toss", "\u{E74A}", "Throw", "LB", ("#ff5c8a", "#c84be0")));
        for (k, (key, glyph, label, tag, col)) in l.iter().enumerate() {
            let step = foot.width() / l.len() as f32;
            let c = Pos2::new(foot.min.x + step * (k as f32 + 0.5), foot.center().y);
            if round_button(ui, &pal, c, key, glyph, label, pad.then_some(*tag), *col) && pz.grabbed.is_none() && pz.card.is_none() {
                act = Some(key);
            }
        }
        if let Some(i) = pz.card {
            if let Some(a) = card(app, ctx, ui, full, i) {
                act = Some(a);
            }
        }
    });
    if let Some(a) = act {
        app.plaza_do(a, ctx);
    }
}
/// a character's card: who it is, what it played, and what you can do with it
fn card(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, full: Rect, i: usize) -> Option<&'static str> {
    let mut act = None;
    let pal = app.pal;
    let (who, name, look, buttons, at) = {
        let pz = app.plaza.as_ref()?;
        let w = pz.walkers.get(i)?;
        let b = pz.card_buttons(i, app.profiles.current);
        let at = pz.card_btn.min(b.len() - 1);
        (w.who.clone(), w.name.clone(), w.look.clone(), b, at)
    };
    ui.painter().rect_filled(full, CornerRadius::ZERO, Color32::from_black_alpha(90));
    let (games, week) = match &who {
        Who::Profile(k) => (games_of(app, *k), app.profiles.all.get(*k).map(|p| crate::online::board::week(&p.id)).unwrap_or_default()),
        _ => (vec![], [0.0; 7]),
    };
    let total: f64 = games.iter().map(|g| g.1).sum();
    let line = match &who {
        Who::Profile(_) if total > 60.0 => format!("{} played in all", playtime::format(total)),
        Who::Profile(_) => "Hasn't played anything yet".into(),
        Who::Friend { playing: Some(g), .. } => format!("Your friend, playing {} now", g),
        Who::Friend { .. } => "Your friend, not playing right now".into(),
        Who::Visitor => "Just visiting today. Keep them, and they move in as a profile.".into(),
    };
    let portrait = app.avatar_picture(ctx, "char", &look);
    egui::Window::new("plaza-card")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .order(egui::Order::Tooltip)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .min_width(580.0)
        .max_width(580.0)
        .auto_sized()
        .frame(egui::Frame::NONE.fill(mix(pal.bg, pal.ink, if pal.light { 0.0 } else { 0.10 })).corner_radius(CornerRadius::same(28)).inner_margin(egui::Margin::symmetric(30, 26)))
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 112.0), Sense::hover());
            if let Some(t) = &portrait {
                creator_ui::round_image(ui.painter(), t.id(), Pos2::new(r.min.x + 54.0, r.center().y), 54.0);
            }
            ui.painter().text(Pos2::new(r.min.x + 128.0, r.center().y - 16.0), Align2::LEFT_CENTER, elide(&name, 24), black(28.0), pal.text());
            wrap(ui.painter(), Pos2::new(r.min.x + 128.0, r.center().y + 6.0), &line, text(15.0), pal.muted(), r.width() - 128.0);
            if matches!(who, Who::Profile(_)) {
                ui.add_space(16.0);
                ui.label(egui::RichText::new(format!("This week: {}", playtime::format(week.iter().sum()))).font(semi(15.0)).color(pal.text()));
                ui.add_space(6.0);
                let (chart, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 78.0), Sense::hover());
                let most = week.iter().cloned().fold(600.0, f64::max);
                let cw = chart.width() / 7.0;
                for (k, s) in week.iter().enumerate() {
                    let x = chart.min.x + cw * (k as f32 + 0.5);
                    let h = (52.0 * s / most).max(4.0) as f32;
                    let b = Rect::from_min_max(Pos2::new(x - 16.0, chart.min.y + 56.0 - h), Pos2::new(x + 16.0, chart.min.y + 56.0));
                    ui.painter().rect_filled(b, CornerRadius::same(5), if *s <= 0.0 { alpha(pal.ink, 0x24) } else if k == 6 { pal.accent } else { alpha(pal.accent, 0x90) });
                    ui.interact(b, ui.id().with(("pz-day", k)), Sense::hover()).on_hover_text(playtime::format(*s));
                    let day = (chrono::Local::now() - chrono::Duration::days(6 - k as i64)).format("%a").to_string();
                    ui.painter().text(Pos2::new(x, chart.min.y + 69.0), Align2::CENTER_CENTER, day, text(12.5), pal.muted());
                }
                ui.add_space(12.0);
                let most = games.first().map(|g| g.1).unwrap_or(1.0);
                egui::ScrollArea::vertical().max_height((full.height() - 480.0).clamp(100.0, 330.0)).show(ui, |ui| {
                    if games.is_empty() {
                        ui.label(egui::RichText::new(format!("Play a game as {} and it shows up here.", name)).size(14.5).color(pal.muted()));
                    }
                    for (id, secs, last) in games.iter().take(10) {
                        let gname = app.games.iter().find(|g| &g.id == id).map(|g| g.name.clone()).unwrap_or_else(|| id.split_once('-').filter(|x| matches!(x.0, "epic" | "steam" | "gog" | "xbox")).map(|x| x.1).unwrap_or(id).to_string());
                        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 24.0, 48.0), Sense::hover());
                        let p = ui.painter();
                        p.text(r.min, Align2::LEFT_TOP, elide(&gname, 40), semi(15.0), pal.text());
                        let track = Rect::from_min_size(r.min + Vec2::new(0.0, 26.0), Vec2::new(360.0, 8.0));
                        p.rect_filled(track, CornerRadius::same(4), alpha(pal.ink, 0x20));
                        p.rect_filled(Rect::from_min_size(track.min, Vec2::new((360.0 * secs / most).max(8.0) as f32, 8.0)), CornerRadius::same(4), pal.accent);
                        p.text(Pos2::new(r.max.x, r.min.y), Align2::RIGHT_TOP, playtime::format(*secs), semi(14.5), pal.text());
                        if last.is_some() {
                            p.text(Pos2::new(r.max.x, r.min.y + 22.0), Align2::RIGHT_TOP, playtime::when(*last), text(12.5), pal.muted());
                        }
                    }
                });
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                for (k, key) in buttons.iter().enumerate() {
                    let label = match *key {
                        "edit" => "Edit character".to_string(),
                        "play" => format!("Play as {}", elide(&name, 14)),
                        "keep" => "Keep this one".into(),
                        _ => "Close".into(),
                    };
                    let main = k == 0 && *key != "close";
                    let focus = app.nav.pad_used && k == at;
                    let b = egui::Button::new(egui::RichText::new(label).font(semi(15.0)).color(if main { Color32::WHITE } else { pal.text() }))
                        .min_size(Vec2::new(120.0, 46.0))
                        .fill(if main { pal.accent } else { alpha(pal.ink, 0x18) })
                        .stroke(if focus { Stroke::new(3.0_f32, pal.accent2) } else { Stroke::NONE })
                        .corner_radius(CornerRadius::same(23));
                    if ui.add(b).clicked() {
                        act = Some(*key);
                    }
                    ui.add_space(4.0);
                }
            });
        });
    act
}
