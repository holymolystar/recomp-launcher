// The character maker's screen (Creator.cs): what to change down the left, the character on its stage (drag it to turn it
// round), the choices on the right, the button hints along the bottom. The state, the 3D stage's thread and the
// controller are in creator.rs. It has the theme's colours, light or dark.
use super::*;
use crate::avatar::{self, Kind};
use crate::creator::{tab_items, Stop};

/// a picture in a circle
pub(super) fn round_image(p: &egui::Painter, tex: egui::TextureId, c: Pos2, r: f32) {
    let mut m = egui::Mesh::with_texture(tex);
    let n = 48;
    m.vertices.push(egui::epaint::Vertex { pos: c, uv: Pos2::new(0.5, 0.5), color: Color32::WHITE });
    for i in 0..=n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU;
        let (s, co) = a.sin_cos();
        m.vertices.push(egui::epaint::Vertex { pos: c + Vec2::new(co, s) * r, uv: Pos2::new(0.5 + co * 0.5, 0.5 + s * 0.5), color: Color32::WHITE });
        if i > 0 {
            m.indices.extend_from_slice(&[0, i as u32, i as u32 + 1]);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// the maker's own colours, from the theme
struct Look {
    card: Color32,
    tile: Color32,
    over: Color32,
    line: Color32,
    ink: Color32,
    soft: Color32,
    main: Color32,
    /// on the main colour
    on: Color32,
}
fn look(pal: &Palette) -> Look {
    let main = pal.teal();
    let lum = main.r() as u32 * 3 + main.g() as u32 * 6 + main.b() as u32;
    let on = if lum > 1500 { hex("#0C1418") } else { Color32::WHITE };
    if pal.light {
        Look { card: Color32::from_white_alpha(0xD8), tile: Color32::from_rgb(0xEE, 0xF2, 0xF8), over: Color32::from_rgb(0xE2, 0xE9, 0xF4), line: Color32::from_black_alpha(0x16), ink: pal.text(), soft: pal.muted(), main, on }
    } else {
        Look { card: Color32::from_rgba_unmultiplied(0x10, 0x16, 0x1E, 0xC8), tile: Color32::from_white_alpha(0x12), over: Color32::from_white_alpha(0x1E), line: Color32::from_white_alpha(0x1C), ink: pal.text(), soft: pal.muted(), main, on }
    }
}
/// each tab's own colour
const TINTS: [&str; 14] = ["#FFB13D", "#E8743B", "#3D9BF0", "#8A6BE8", "#F0785A", "#EE4F7B", "#A0714A", "#35B58A", "#2F7DF0", "#4A64D8", "#E5533D", "#9A4FD8", "#2AAFC0", "#F08A2A"];
fn tint(i: usize) -> Color32 {
    hex(TINTS[i % TINTS.len()])
}

fn focus_ring(p: &egui::Painter, r: Rect, rad: u8, c: Color32) {
    for (k, a) in [(6.5_f32, 28u8), (4.5, 60), (2.5, 255)] {
        p.rect_stroke(r.expand(k), CornerRadius::same(rad + k as u8), Stroke::new(2.4_f32, alpha(c, a)), StrokeKind::Middle);
    }
}
fn soft_ellipse(p: &egui::Painter, c: Pos2, half: Vec2, col: Color32, a: u8) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, alpha(col, a));
    const N: u32 = 56;
    for (f, s) in [(0.45f32, (a as f32 * 0.62) as u8), (0.75, (a as f32 * 0.20) as u8), (1.0, 0)] {
        for k in 0..N {
            let t = k as f32 * std::f32::consts::TAU / N as f32;
            m.colored_vertex(c + Vec2::new(t.cos() * half.x, t.sin() * half.y) * f, alpha(col, s));
        }
    }
    for k in 0..N {
        let j = (k + 1) % N;
        m.add_triangle(0, 1 + k, 1 + j);
        for ring in 0..2 {
            let (a, b) = (1 + ring * N, 1 + (ring + 1) * N);
            m.add_triangle(a + k, a + j, b + k);
            m.add_triangle(a + j, b + j, b + k);
        }
    }
    p.add(egui::Shape::mesh(m));
}

fn button(ui: &mut egui::Ui, r: Rect, key: &str, glyph: &str, label: &str, fill: Color32, ink: Color32, line: Color32) -> bool {
    let resp = ui.interact(r, ui.id().with(("cr-btn", key)), Sense::click());
    let p = ui.painter();
    let rad = CornerRadius::same((r.height() / 2.0) as u8);
    p.rect_filled(r, rad, fill);
    if resp.hovered() {
        p.rect_filled(r, rad, Color32::from_white_alpha(26));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    p.rect_stroke(r, rad, Stroke::new(1.0_f32, line), StrokeKind::Inside);
    let w = kit::width(p, label, semi(14.0));
    let x = r.center().x - (w + 24.0) / 2.0;
    p.text(Pos2::new(x + 8.0, r.center().y + 0.5), Align2::CENTER_CENTER, glyph, icon(14.0), ink);
    p.text(Pos2::new(x + 24.0, r.center().y), Align2::LEFT_CENTER, label, semi(14.0), ink);
    resp.clicked()
}

fn hint(p: &egui::Painter, right: f32, y: f32, key: &str, label: &str, l: &Look) -> f32 {
    let w = p.layout_no_wrap(label.to_string(), text(13.0), l.soft).size().x;
    let lx = right - w;
    p.text(Pos2::new(lx, y), Align2::LEFT_CENTER, label, text(13.0), l.soft);
    let kw = 24.0_f32.max(key.chars().count() as f32 * 8.0 + 10.0);
    let r = Rect::from_center_size(Pos2::new(lx - 8.0 - kw / 2.0, y), Vec2::new(kw, 24.0));
    p.rect_filled(r, CornerRadius::same(12), l.card);
    p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0_f32, l.line), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, key, semi(if key.chars().count() > 1 { 10.0 } else { 12.0 }), l.ink);
    r.min.x - 16.0
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    let l = look(&pal);
    let mut turn = app.pad_turn;
    let Some(cr) = app.creator.as_mut() else { return };
    // keys of its own: Ctrl+Z undo, Ctrl+S save, Page Up / Page Down / Tab the tabs, Q / E turn
    let (undo, save, prev, next) = if cr.name_edit.is_none() {
        ctx.input_mut(|i| {
            if i.key_down(egui::Key::Q) {
                turn -= 0.8;
            }
            if i.key_down(egui::Key::E) {
                turn += 0.8;
            }
            (
                i.consume_key(egui::Modifiers::CTRL, egui::Key::Z),
                i.consume_key(egui::Modifiers::CTRL, egui::Key::S),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown) || i.consume_key(egui::Modifiers::NONE, egui::Key::Tab),
            )
        })
    } else {
        (false, false, false, false)
    };
    if undo {
        cr.undo();
    }
    if prev || next {
        play_move();
        let t = cr.tab as i64 + if prev { -1 } else { 1 };
        cr.select_tab(t);
    }
    if save {
        app.close_creator(true, ctx);
        return;
    }
    cr.dots = ctx.pixels_per_point();
    cr.tick(ctx, turn);
    let pad = app.nav.pad_used;
    let screen = ctx.content_rect();
    let mut act: Option<&'static str> = None;
    egui::Area::new(egui::Id::new("creator")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        ui.set_min_size(screen.size());
        let full = screen;
        ui.interact(full, ui.id().with("cr-block"), Sense::click());
        let p = ui.painter().clone();
        p.rect_filled(full, CornerRadius::ZERO, pal.bg);
        kit::glow_lights(&p, &pal, full);
        let wide = (full.width() * 0.46).clamp(520.0, 640.0);
        let rail = Rect::from_min_max(Pos2::new(full.min.x + 26.0, full.min.y + 92.0), Pos2::new(full.min.x + 26.0 + 158.0, full.max.y - 58.0));
        let right = Rect::from_min_max(Pos2::new(full.max.x - 26.0 - wide, full.min.y + 92.0), Pos2::new(full.max.x - 26.0, full.max.y - 58.0));
        let stage = Rect::from_min_max(Pos2::new(rail.max.x + 8.0, full.min.y + 70.0), Pos2::new(right.min.x - 8.0, full.max.y - 40.0));
        let Some(cr) = app.creator.as_mut() else { return };
        cr.area = stage;

        // ---------- the character on its stage ----------
        let resp = ui.interact(stage, ui.id().with("cr-stage"), Sense::click_and_drag());
        let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(rail.max.x, full.min.y), Pos2::new(right.min.x, full.max.y)));
        // a light behind it in its backdrop's colour
        let own = hex(cr.def.c("bgCol"));
        let own = if pal.light { mix(own, Color32::WHITE, 0.45) } else { own };
        soft_ellipse(&clip, stage.center() - Vec2::new(0.0, stage.height() * 0.06), Vec2::new(stage.width() * 0.62, stage.height() * 0.56), if pal.light { Color32::WHITE } else { mix(own, Color32::WHITE, 0.2) }, if pal.light { 210 } else { 64 });
        soft_ellipse(&clip, stage.center() + Vec2::new(0.0, stage.height() * 0.10), Vec2::new(stage.width() * 0.52, stage.height() * 0.44), own, if pal.light { 120 } else { 46 });
        // the camera now, for the floor
        let (cx, cy, ch) = cr.cam;
        let k = stage.height() / ch as f32;
        let on_screen = |x: f64, y: f64| Pos2::new(stage.center().x + (x - cx) as f32 * k, stage.center().y + (y - cy) as f32 * k);
        let floor = on_screen(200.0, 577.0);
        if floor.y < full.max.y + 60.0 {
            let half = Vec2::new(148.0, 25.0) * k;
            clip.add(egui::Shape::ellipse_filled(floor + Vec2::new(0.0, 9.0 * k), half, if pal.light { alpha(l.main, 70) } else { alpha(mix(l.main, Color32::BLACK, 0.55), 200) }));
            clip.add(egui::Shape::ellipse_filled(floor, half, if pal.light { hex("#FCFDFF") } else { mix(l.main, hex("#1A222C"), 0.78) }));
            clip.add(egui::Shape::ellipse_stroke(floor, half * 0.90, Stroke::new(2.0_f32, alpha(l.main, if pal.light { 90 } else { 150 }))));
            soft_ellipse(&clip, floor + Vec2::new(4.0 * k, -2.0 * k), Vec2::new(82.0, 17.0) * k, Color32::from_rgb(20, 12, 40), if pal.light { 120 } else { 190 });
        }
        if let Some((tex, v)) = &cr.view {
            // a hop when something changes, and a little breath
            let t = cr.opened.elapsed().as_secs_f32();
            let mut tall = 1.0 + 0.0055 * (t * 2.1).sin();
            let mut lift = 0.0;
            if let Some(h) = cr.hop {
                let s = h.elapsed().as_secs_f32() / 0.42;
                if s < 1.0 {
                    lift = (s * std::f32::consts::PI).sin() * 15.0;
                    tall *= 1.0 + 0.035 * (s * std::f32::consts::TAU).sin();
                    ctx.request_repaint();
                } else {
                    cr.hop = None;
                }
            }
            let mut r = Rect::from_min_max(on_screen(v.0, v.1), on_screen(v.0 + v.2, v.1 + v.3));
            let foot = floor.y;
            r.min.y = foot + (r.min.y - foot) * tall - lift;
            r.max.y = foot + (r.max.y - foot) * tall - lift;
            clip.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            let a = cr.opened.elapsed().as_secs_f32() * 4.0;
            for i in 0..3 {
                let up = ((a - i as f32 * 0.7).sin().max(0.0)) * 8.0;
                clip.circle_filled(stage.center() + Vec2::new((i as f32 - 1.0) * 20.0, -up), 5.0, alpha(l.main, 200));
            }
        }
        // turning it by dragging; twice clicked: to the front again
        if resp.drag_started() {
            cr.dragging = true;
            cr.yaw_to = None;
            cr.spin = 0.0;
        }
        if resp.dragged() {
            cr.yaw += resp.drag_delta().x * 0.0105;
            let speed = ctx.input(|i| i.pointer.velocity().x) * 0.0105;
            cr.spin += (speed - cr.spin) * 0.4;
        } else if cr.dragging {
            cr.dragging = false;
            cr.spin = cr.spin.clamp(-9.0, 9.0);
        }
        if resp.double_clicked() {
            cr.yaw_to = Some(0.0);
            cr.spin = 0.0;
        }
        if resp.hovered() || cr.dragging {
            ctx.set_cursor_icon(if cr.dragging { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        let head = on_screen(200.0, crate::avatar_art::crop_rect(&cr.def, crate::avatar_art::Crop::Portrait).1 + 158.0);
        cr.look_at = if pad || cr.dragging {
            None
        } else {
            ctx.input(|i| i.pointer.hover_pos()).map(|m| (((m.x - head.x) / 900.0).clamp(-0.36, 0.36), ((m.y - head.y) / 1500.0).clamp(-0.13, 0.13)))
        };
        // how to turn it
        let say = if pad { "LT / RT turn" } else { "Drag to turn" };
        let w = kit::width(&p, say, semi(12.5)) + 48.0;
        let r = Rect::from_center_size(Pos2::new(stage.center().x, full.max.y - 32.0), Vec2::new(w, 28.0));
        p.rect_filled(r, CornerRadius::same(14), l.card);
        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(1.0_f32, l.line), StrokeKind::Inside);
        p.text(Pos2::new(r.min.x + 18.0, r.center().y), Align2::CENTER_CENTER, "\u{E7AD}", icon(12.0), l.main);
        p.text(Pos2::new(r.min.x + 32.0, r.center().y), Align2::LEFT_CENTER, say, semi(12.5), l.ink);

        // ---------- top bar ----------
        let tl = Pos2::new(full.min.x + 30.0, full.min.y + 20.0);
        p.text(tl, Align2::LEFT_TOP, "YOUR CHARACTER", semi(11.0), l.main);
        let name = app.profiles.display_name(app.profiles.current);
        let name_pos = tl + Vec2::new(0.0, 16.0);
        if let Some(mut t) = cr.name_edit.take() {
            let r = Rect::from_min_size(name_pos, Vec2::new(300.0, 36.0));
            let resp = ui.put(r, egui::TextEdit::singleline(&mut t).font(semi(20.0)).char_limit(24).hint_text("Your name"));
            resp.request_focus();
            let (enter, esc) = ctx.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
            if enter {
                app.profiles.rename(t.trim());
                app.avatar_pics.clear();
            } else if !esc {
                if let Some(c) = app.creator.as_mut() {
                    c.name_edit = Some(t);
                }
            }
        } else {
            let r = p.text(name_pos, Align2::LEFT_TOP, &name, black(27.0), l.ink);
            let pen = Rect::from_center_size(Pos2::new(r.max.x + 22.0, r.center().y), Vec2::splat(28.0));
            p.circle_filled(pen.center(), 14.0, l.card);
            p.text(pen.center(), Align2::CENTER_CENTER, "\u{E70F}", icon(12.0), l.ink);
            let resp = ui.interact(r.union(pen), ui.id().with("cr-name"), Sense::click()).on_hover_text("Change the name");
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                cr.name_edit = Some(app.profiles.cur().name.clone());
            }
        }
        let Some(cr) = app.creator.as_mut() else { return };
        let mut bx = full.max.x - 26.0;
        for (key, glyph, label, w) in [("save", "\u{E73E}", "Save", 118.0), ("cancel", "\u{E711}", "Cancel", 108.0), ("random", "\u{E8B1}", "Random", 116.0), ("undo", "\u{E7A7}", "Undo", 98.0)] {
            let r = Rect::from_min_size(Pos2::new(bx - w, full.min.y + 26.0), Vec2::new(w, 44.0));
            bx -= w + 10.0;
            let (fill, ink) = if key == "save" { (l.main, l.on) } else { (l.card, l.ink) };
            if button(ui, r, key, glyph, label, fill, ink, l.line) {
                act = Some(key);
            }
        }
        if !cr.msg.is_empty() {
            let w = kit::width(&p, &cr.msg, semi(13.0)) + 32.0;
            let r = Rect::from_center_size(Pos2::new(stage.center().x, stage.min.y + 24.0), Vec2::new(w, 34.0));
            p.rect_filled(r, CornerRadius::same(17), hex("#3A2A12"));
            p.text(r.center(), Align2::CENTER_CENTER, &cr.msg, semi(13.0), hex("#FFD27A"));
        }

        // ---------- what to change ----------
        p.rect_filled(rail, CornerRadius::same(24), l.card);
        p.rect_stroke(rail, CornerRadius::same(24), Stroke::new(1.0_f32, l.line), StrokeKind::Inside);
        let n = avatar::tabs().len();
        let step = ((rail.height() - 16.0) / n as f32).min(52.0);
        let mut tab_click = None;
        for (i, t) in avatar::tabs().iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(rail.min.x + 8.0, rail.min.y + 8.0 + i as f32 * step), Vec2::new(rail.width() - 16.0, step)).shrink2(Vec2::new(0.0, 2.0));
            let resp = ui.interact(r, ui.id().with(("cr-tab", i)), Sense::click());
            let on = i == cr.tab;
            let rad = (r.height() / 2.0).min(20.0) as u8;
            if on {
                p.rect_filled(r, CornerRadius::same(rad), l.main);
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(rad), l.over);
            }
            let c = Pos2::new(r.min.x + r.height() / 2.0 + 1.0, r.center().y);
            p.circle_filled(c, r.height() / 2.0 - 4.0, if on { Color32::from_white_alpha(0xF0) } else { tint(i) });
            let glyph = match t.name {
                // these three aren't in the fonts Cove has
                "Eyebrows" => "\u{1F620}",
                "Beard" => "\u{1F474}",
                "Body" => "\u{1F464}",
                _ => t.glyph,
            };
            p.text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(r.height() * 0.42), if on { mix(tint(i), Color32::BLACK, 0.15) } else { Color32::WHITE });
            p.text(Pos2::new(c.x + r.height() / 2.0 + 5.0, r.center().y), Align2::LEFT_CENTER, t.name, semi(14.0), if on { l.on } else { l.ink });
            if on && cr.in_tabs && pad {
                focus_ring(&p, r, rad, l.main);
            }
            if resp.clicked() {
                tab_click = Some(i);
            }
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        if let Some(i) = tab_click {
            cr.in_tabs = true;
            play_move();
            cr.select_tab(i as i64);
        }

        // on the Pose and Backdrop tabs: the round picture made from it, as Home shows it
        if cr.shows_picture() {
            let c = Pos2::new(stage.max.x - 76.0, stage.min.y + 86.0);
            soft_ellipse(&p, c + Vec2::new(0.0, 6.0), Vec2::splat(84.0), Color32::BLACK, 110);
            if let Some(t) = &cr.picture {
                round_image(&p, t.id(), c, 60.0);
            } else {
                p.circle_filled(c, 60.0, l.tile);
            }
            p.circle_stroke(c, 61.0, Stroke::new(4.0_f32, Color32::WHITE));
            p.text(c + Vec2::new(0.0, 78.0), Align2::CENTER_CENTER, "Your picture", semi(12.0), l.ink);
        }

        // ---------- the choices ----------
        p.rect_filled(right, CornerRadius::same(24), l.card);
        p.rect_stroke(right, CornerRadius::same(24), Stroke::new(1.0_f32, l.line), StrokeKind::Inside);
        let inner = Rect::from_min_max(right.min + Vec2::new(22.0, 16.0), right.max - Vec2::new(10.0, 10.0));
        p.text(inner.min, Align2::LEFT_TOP, cr.tab_name(), black(23.0), l.ink);
        let list = Rect::from_min_max(inner.min + Vec2::new(0.0, 36.0), inner.max);
        let mut stops: Vec<(Stop, Rect)> = vec![];
        let mut clicked: Option<Stop> = None;
        let mut slide: Option<(Stop, f64, bool)> = None;
        let focus_idx = if cr.in_tabs || !pad { None } else { Some(cr.idx) };
        let scroll_now = cr.scroll_to && !cr.in_tabs;
        let top = cr.top;
        let time = ctx.input(|i| i.time) as f32;
        let mut waiting = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            let mut sa = egui::ScrollArea::vertical().id_salt(("cr-list", cr.tab)).auto_shrink([false, false]);
            if top {
                sa = sa.vertical_scroll_offset(0.0);
            }
            sa.show(ui, |ui| {
                let width = ui.available_width() - 14.0;
                ui.set_width(width);
                let mut first = true;
                for it in tab_items(cr.tab) {
                    ui.add_space(if first { 8.0 } else { 18.0 });
                    first = false;
                    let (lr, _) = ui.allocate_exact_size(Vec2::new(width, 18.0), Sense::hover());
                    ui.painter().text(lr.min + Vec2::new(2.0, 0.0), Align2::LEFT_TOP, it.label, semi(13.5), l.soft);
                    ui.add_space(6.0);
                    match it.kind {
                        Kind::Part => {
                            let gap = 10.0;
                            let per = ((width + gap) / 136.0).round().max(1.0) as usize;
                            let tw = (width - gap * (per - 1) as f32) / per as f32;
                            let th = tw + 24.0;
                            let n = it.names.len();
                            let (area, _) = ui.allocate_exact_size(Vec2::new(width, n.div_ceil(per) as f32 * (th + gap) - gap), Sense::hover());
                            for i in 0..n {
                                let r = Rect::from_min_size(area.min + Vec2::new((i % per) as f32 * (tw + gap), (i / per) as f32 * (th + gap)), Vec2::new(tw, th));
                                let stop = Stop::Part(it, i);
                                let resp = ui.interact(r, ui.id().with(("cr-part", it.key, i)), Sense::click());
                                let picked = cr.is_picked(&stop);
                                let p = ui.painter();
                                let rad = CornerRadius::same(18);
                                p.rect_filled(r, rad, if picked { mix(l.tile, l.main, 0.22) } else if resp.hovered() { l.over } else { l.tile });
                                // the picture comes a little nearer under the pointer
                                let near = ui.ctx().animate_bool_with_time(ui.id().with(("cr-near", it.key, i)), resp.hovered(), 0.12);
                                let ir = Rect::from_min_size(r.min, Vec2::splat(tw)).shrink(5.0 - 3.0 * near);
                                if let Some(t) = cr.thumbs.get(&(it.key, i)) {
                                    kit::picture(p, t, ir, 15.0, 1.0, Color32::WHITE);
                                } else {
                                    waiting = true;
                                    p.circle_filled(ir.center(), 9.0 + 3.0 * (time * 4.0 - i as f32 * 0.5).sin(), alpha(l.soft, 60));
                                }
                                p.text(Pos2::new(r.center().x, r.max.y - 14.0), Align2::CENTER_CENTER, elide(it.names[i], 17), semi(12.5), if picked { l.ink } else { l.soft });
                                if picked {
                                    p.rect_stroke(r, rad, Stroke::new(3.0_f32, l.main), StrokeKind::Inside);
                                    let c = Pos2::new(r.max.x - 15.0, r.min.y + 15.0);
                                    p.circle_filled(c, 11.0, l.main);
                                    p.text(c + Vec2::new(0.0, 0.5), Align2::CENTER_CENTER, "\u{E73E}", icon(11.0), l.on);
                                }
                                if focus_idx == Some(stops.len()) {
                                    focus_ring(p, r, 18, l.main);
                                    if scroll_now {
                                        ui.scroll_to_rect(r.expand(14.0), None);
                                    }
                                }
                                if resp.clicked() {
                                    clicked = Some(stop.clone());
                                }
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                stops.push((stop, r));
                            }
                        }
                        Kind::Colour => {
                            let per = (width / 50.0).floor().max(1.0) as usize;
                            let cell = width / per as f32;
                            let n = it.palette.len();
                            let (area, _) = ui.allocate_exact_size(Vec2::new(width, n.div_ceil(per) as f32 * cell), Sense::hover());
                            for (i, hx) in it.palette.iter().enumerate() {
                                let r = Rect::from_min_size(area.min + Vec2::new((i % per) as f32 * cell, (i / per) as f32 * cell), Vec2::splat(cell)).shrink(3.0);
                                let stop = Stop::Colour(it, hx);
                                let resp = ui.interact(r, ui.id().with(("cr-col", it.key, i)), Sense::click());
                                let p = ui.painter();
                                let picked = cr.is_picked(&stop);
                                let col = hex(hx);
                                let rr = r.width() / 2.0 - if picked { 6.0 } else if resp.hovered() { 1.0 } else { 3.0 };
                                p.circle_filled(r.center() + Vec2::new(0.0, 2.0), rr, Color32::from_black_alpha(36));
                                p.circle_filled(r.center(), rr, col);
                                // a round, shiny button
                                soft_ellipse(p, r.center() - Vec2::new(rr * 0.25, rr * 0.35), Vec2::splat(rr * 0.6), Color32::WHITE, 80);
                                p.circle_stroke(r.center(), rr, Stroke::new(1.0_f32, l.line));
                                if picked {
                                    p.circle_stroke(r.center(), r.width() / 2.0 - 1.5, Stroke::new(3.0_f32, l.main));
                                }
                                if focus_idx == Some(stops.len()) {
                                    focus_ring(p, r, (r.width() / 2.0) as u8, l.main);
                                    if scroll_now {
                                        ui.scroll_to_rect(r.expand(14.0), None);
                                    }
                                }
                                if resp.clicked() {
                                    clicked = Some(stop.clone());
                                }
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                stops.push((stop, r));
                            }
                        }
                        Kind::Slider => {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::hover());
                            let stop = Stop::Slider(it);
                            let resp = ui.interact(r, ui.id().with(("cr-slide", it.key)), Sense::click_and_drag());
                            let track = Rect::from_min_max(Pos2::new(r.min.x + 22.0, r.center().y - 5.0), Pos2::new(r.max.x - 78.0, r.center().y + 5.0));
                            let p = ui.painter();
                            p.rect_filled(r, CornerRadius::same(22), l.tile);
                            if focus_idx == Some(stops.len()) {
                                focus_ring(p, r, 22, l.main);
                                if scroll_now {
                                    ui.scroll_to_rect(r.expand(14.0), None);
                                }
                            }
                            let v = cr.def.d(it.key);
                            let f = ((v - it.min) / (it.max - it.min)).clamp(0.0, 1.0) as f32;
                            let zero = ((it.def - it.min) / (it.max - it.min)) as f32;
                            p.rect_filled(track, CornerRadius::same(5), l.line);
                            // filled from its usual place
                            let (a, b) = (track.min.x + zero.min(f) * track.width(), track.min.x + zero.max(f) * track.width());
                            p.rect_filled(Rect::from_min_max(Pos2::new(a - 2.0, track.min.y), Pos2::new(b + 2.0, track.max.y)), CornerRadius::same(5), l.main);
                            let kc = Pos2::new(track.min.x + f * track.width(), track.center().y);
                            p.circle_filled(kc + Vec2::new(0.0, 2.0), 14.0, Color32::from_black_alpha(50));
                            p.circle_filled(kc, 13.0, Color32::WHITE);
                            p.circle_filled(kc, 5.0, l.main);
                            let label = if it.percent { format!("{}%", (v * 100.0).round()) } else { format!("{}{}", if v > 0.0 { "+" } else { "" }, v.round()) };
                            p.text(Pos2::new(r.max.x - 18.0, r.center().y), Align2::RIGHT_CENTER, label, semi(13.5), l.ink);
                            if resp.double_clicked() {
                                slide = Some((stop.clone(), it.def, true));
                            } else if resp.is_pointer_button_down_on() || resp.dragged() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    let x = ((pos.x - track.min.x) / track.width().max(1.0)).clamp(0.0, 1.0) as f64;
                                    slide = Some((stop.clone(), it.min + x * (it.max - it.min), false));
                                }
                            }
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            stops.push((stop, r));
                        }
                    }
                }
                ui.add_space(12.0);
            });
        });
        if waiting {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        let Some(cr) = app.creator.as_mut() else { return };
        let was_empty = cr.stops.is_empty();
        cr.stops = stops;
        cr.top = false;
        if scroll_now {
            cr.scroll_to = false;
        }
        if was_empty && !cr.stops.is_empty() {
            cr.idx = cr.first_picked();
        }
        if let Some(s) = clicked {
            cr.in_tabs = false;
            cr.idx = cr.stops.iter().position(|(x, _)| *x == s).unwrap_or(0);
            cr.pick(&s);
        }
        if let Some((s, v, pop)) = slide {
            cr.in_tabs = false;
            cr.idx = cr.stops.iter().position(|(x, _)| *x == s).unwrap_or(0);
            if let Stop::Slider(it) = s {
                cr.set(it, v, pop);
            }
        }

        // ---------- button hints ----------
        let y = full.max.y - 32.0;
        let mut x = full.max.x - 30.0;
        for (k, t) in [("B", "Back"), ("\u{2261}", "Save"), ("Y", "Undo"), ("X", "Random"), ("A", "Pick"), ("LB RB", "Part")] {
            x = hint(&p, x, y, k, t, &l);
        }
    });
    match act {
        Some("save") => app.close_creator(true, ctx),
        Some("cancel") => {
            if app.creator.as_mut().map(|c| c.wants_leave()).unwrap_or(false) {
                app.close_creator(false, ctx);
            }
        }
        Some("random") => {
            if let Some(c) = app.creator.as_mut() {
                c.random();
            }
        }
        Some("undo") => {
            if let Some(c) = app.creator.as_mut() {
                c.undo();
            }
        }
        _ => {}
    }
}
fn play_move() {
    crate::sound::play(crate::sound::Sfx::Move);
}
