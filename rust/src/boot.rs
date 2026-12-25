// The start-up screen (Boot.cs): the logo on the theme's colour from the first frame; then a small pulse with a
// spin, a ring of light around it, a soft chime (Sfx::Boot) and the name fading in under it, and it all fades away to
// Home: about a second and a half. A click or any key skips it. Settings > General > Start-up animation.
use crate::app::App;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke, Vec2};
use std::time::Instant;

pub struct Boot {
    pub start: Instant,
    pub logo: Option<egui::TextureHandle>,
    /// when it was skipped or its time came: the fade away starts there
    pub leaving: Option<Instant>,
}
pub fn wanted() -> bool {
    crate::data::settings::get("StartAnim") != "off"
}
pub fn new(ctx: &egui::Context) -> Boot {
    let root = crate::data::paths().root.clone();
    let logo = std::fs::read(root.join("logo.png")).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|i| {
        let i = i.to_rgba8();
        ctx.load_texture("boot-logo", egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], &i), egui::TextureOptions::LINEAR)
    });
    crate::sound::play(crate::sound::Sfx::Boot);
    Boot { start: Instant::now(), logo, leaving: None }
}
/// WPF's BackEase, eased out
fn back_out(t: f32, a: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - (u * u * u - u * a * (std::f32::consts::PI * u).sin())
}
fn cubic_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
/// 0..1 of an animation from `at` ms lasting `ms`
fn part(now: f32, at: f32, ms: f32) -> f32 {
    ((now - at) / ms).clamp(0.0, 1.0)
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(b) = app.boot.as_mut() else { return };
    let ms = b.start.elapsed().as_secs_f32() * 1000.0;
    // skipped by a click or a key, or its time has come
    let skip = ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
    if b.leaving.is_none() && (skip || ms >= 1150.0) {
        b.leaving = Some(Instant::now());
    }
    let fade = b.leaving.map(|l| 1.0 - (l.elapsed().as_secs_f32() / 0.34).clamp(0.0, 1.0).powi(3)).unwrap_or(1.0);
    if fade <= 0.0 {
        app.boot = None;
        return;
    }
    let pal = app.pal;
    let screen = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("boot")));
    let a = |c: Color32, k: f32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (c.a() as f32 * k * fade) as u8);
    p.rect_filled(screen, 0.0, a(pal.bg, 1.0));
    let c = screen.center();
    // the ring of light
    let rp = part(ms, 120.0, 900.0);
    let ring_op = if ms < 120.0 { 0.0 } else if ms < 180.0 { 0.8 * (ms - 120.0) / 60.0 } else { 0.8 * (1.0 - cubic_out(part(ms, 180.0, 840.0))) };
    let ring_scale = 0.85 + (1.7 - 0.85) * cubic_out(rp);
    p.circle_stroke(c, 85.0 * ring_scale, Stroke::new(3.0_f32, a(pal.accent, ring_op)));
    // the logo: grows with a spin
    let scale = 0.7 + 0.3 * back_out(part(ms, 0.0, 620.0), 0.6);
    let angle = (-14.0 * (1.0 - back_out(part(ms, 0.0, 700.0), 0.5))).to_radians();
    let half = 66.0 * scale;
    if let Some(t) = &b.logo {
        let mut mesh = egui::Mesh::with_texture(t.id());
        mesh.add_rect_with_uv(Rect::from_center_size(c, Vec2::splat(half * 2.0)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), a(Color32::WHITE, 1.0));
        let (s, co) = angle.sin_cos();
        for v in mesh.vertices.iter_mut() {
            let d = v.pos - c;
            v.pos = c + Vec2::new(d.x * co - d.y * s, d.x * s + d.y * co);
        }
        p.add(egui::Shape::mesh(mesh));
    } else {
        p.circle_filled(c, half, a(pal.accent, 1.0));
    }
    let ink = if pal.light { crate::theme::hex("#1a1f24") } else { crate::theme::hex("#f2f5f7") };
    let name_op = 0.9 * cubic_out(part(ms, 150.0, 400.0));
    p.text(c + Vec2::new(0.0, 165.0), Align2::CENTER_CENTER, "C  O  V  E", egui::FontId::proportional(15.0), a(ink, name_op));
    ctx.request_repaint();
}
