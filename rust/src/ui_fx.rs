// Cove's moments in motion (Motion.cs, HomeFx.cs, MouseFeel.cs), all of it off with Settings > Motion: Reduced:
//   - Starting a game: from the picked tile, the game's colours open up over the screen in a circle; its picture
//     springs in with its name and "Starting", a light passes over it, then it gives way to the game.
//   - Home's tiles come up one after another when the launcher opens.
//   - The picked tile's picture slowly zooms in and out (Settings > General > Tile previews).
//   - The mouse: a game under the pointer gets a tag with its name and what a click does; the pointer hides while
//     the controller is used, and comes back when the mouse moves.
// FrameLoop.cs isn't needed here: egui draws every frame and its animations already go by the real time.
use super::*;
use std::time::Instant;

pub fn reduced() -> bool {
    settings::get("Motion") == "reduced"
}

pub struct Splash {
    pub g: usize,
    pub since: Instant,
    pub from: Pos2,
    pub fired: bool,
}
#[derive(Default)]
pub struct Fx {
    pub splash: Option<Splash>,
    /// when Home first showed (its tiles come up one after another)
    pub cascade: Option<Instant>,
    /// the picked tile and since when (its slow zoom)
    picked: Option<(String, Instant)>,
}
// ---------- starting a game ----------
/// true when the splash runs (the start follows when it has opened up)
pub fn splash_begin(app: &mut App, i: usize) -> bool {
    if reduced() || app.in_tray || app.fx.splash.is_some() {
        return false;
    }
    let from = app.nav.rect_of(&format!("tile:{}", app.games[i].id)).map(|r| r.center()).unwrap_or(Pos2::new(640.0, 390.0));
    crate::hang::mark("the start splash");
    app.fx.splash = Some(Splash { g: i, since: Instant::now(), from, fired: false });
    true
}
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}
fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}
fn back_out(t: f32, amp: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    let s = amp * 2.0 + 1.0;
    1.0 + t * t * ((s + 1.0) * t + s)
}
/// the splash over everything; the start itself at 1.5 s, then it fades
pub fn splash(app: &mut App, ctx: &egui::Context) {
    let Some(sp) = &app.fx.splash else { return };
    let (g, from, ms) = (sp.g, sp.from, sp.since.elapsed().as_secs_f32() * 1000.0);
    if ms >= 1500.0 && !sp.fired {
        app.fx.splash.as_mut().unwrap().fired = true;
        app.start_now(g);
    }
    if ms > 1920.0 {
        app.fx.splash = None;
        return;
    }
    ctx.request_repaint();
    let full = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("splash")));
    let game = &app.games[g];
    let (a, b) = (hex(&game.accent), hex(&game.accent2));
    let fade = if ms > 1500.0 { 1.0 - ease_out((ms - 1500.0) / 420.0) } else { 1.0 };
    let o = |c: Color32| c.gamma_multiply(fade);
    // the colours, opening in a circle
    let far = [full.left_top(), full.right_top(), full.left_bottom(), full.right_bottom()].iter().map(|c| c.distance(from)).fold(0.0, f32::max) + 40.0;
    let r = far * ease_in_out(ms / 520.0);
    if r >= far - 1.0 {
        super::styles_home::gradient(&p, full, o(a), o(b), false);
    } else {
        p.circle_filled(from, r, o(mix(a, b, 0.5)));
    }
    p.rect_filled(full, CornerRadius::ZERO, o(Color32::from_black_alpha((70.0 * (r / far)) as u8)));
    // the picture, its name and "Starting"
    let show = ease_out((ms - 260.0) / 260.0) * fade;
    if show <= 0.0 {
        return;
    }
    let grow = if ms > 1500.0 { 1.0 + 0.15 * ((ms - 1500.0) / 420.0).powi(2) } else { 0.55 + 0.45 * back_out((ms - 260.0) / 620.0, 0.6) };
    let c = full.center() - Vec2::new(0.0, 50.0);
    let pic = Rect::from_center_size(c, Vec2::splat(190.0 * grow));
    let pal = app.pal;
    p.rect_filled(pic.translate(Vec2::new(0.0, 14.0)).shrink(6.0), CornerRadius::same(42), Color32::from_black_alpha((110.0 * show) as u8));
    p.rect_filled(pic, CornerRadius::same((42.0 * grow) as u8), mix(a, b, 0.5).gamma_multiply(show));
    match app.faces.get(&game.id) {
        Some(t) => {
            let art = game.by_store() || crate::icons::has_custom(game);
            let ir = if art { pic } else { pic.shrink(30.0 * grow) };
            p.image(t.id(), ir, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE.gamma_multiply(show));
        }
        None => {
            p.text(pic.center(), Align2::CENTER_CENTER, elide(&game.short, 8), semi(54.0 * grow), Color32::WHITE.gamma_multiply(show));
        }
    }
    p.rect_stroke(pic, CornerRadius::same((42.0 * grow) as u8), Stroke::new(2.0_f32, Color32::from_white_alpha((90.0 * show) as u8)), StrokeKind::Inside);
    // a light passing over it
    let sweep = (ms - 700.0) / 750.0;
    if (0.0..1.0).contains(&sweep) {
        let x = pic.min.x - 90.0 + ease_in_out(sweep) * (pic.width() + 180.0);
        let clip = p.with_clip_rect(pic.shrink(4.0));
        for k in 0..12 {
            let d = (k as f32 - 5.5) / 6.0;
            let w = 1.0 - d.abs();
            let xx = x + k as f32 * 7.5;
            clip.line_segment([Pos2::new(xx + 30.0, pic.min.y), Pos2::new(xx - 30.0, pic.max.y)], Stroke::new(7.5_f32, Color32::from_white_alpha((52.0 * w * show) as u8)));
        }
    }
    let ny = pic.max.y + 44.0 + 14.0 * (1.0 - ease_out((ms - 360.0) / 450.0));
    p.text(Pos2::new(c.x, ny), Align2::CENTER_CENTER, elide(&game.name, 48), semi(34.0), Color32::WHITE.gamma_multiply(show));
    let dy = ny + 42.0;
    p.text(Pos2::new(c.x - 22.0, dy), Align2::RIGHT_CENTER, "Starting", text(16.0), Color32::from_white_alpha((210.0 * show) as u8));
    for k in 0..3 {
        let t = ((ms - k as f32 * 150.0) / 900.0).rem_euclid(1.0);
        let lit = if t < 0.3 { 0.3 + 0.7 * t / 0.3 } else if t < 0.8 { 1.0 - 0.7 * (t - 0.3) / 0.5 } else { 0.3 };
        p.circle_filled(Pos2::new(c.x - 6.0 + k as f32 * 13.0, dy + 1.0), 3.5, Color32::from_white_alpha((255.0 * lit * show) as u8));
    }
    let _ = pal;
}

// ---------- Home's tiles, one after another ----------
/// how far below its place tile k still is (0 once it has come up)
pub fn cascade(app: &mut App, k: usize) -> f32 {
    if reduced() || k >= 10 {
        return 0.0;
    }
    let since = *app.fx.cascade.get_or_insert_with(Instant::now);
    let ms = since.elapsed().as_secs_f32() * 1000.0 - 300.0 - k as f32 * 55.0;
    if ms > 600.0 {
        return 0.0;
    }
    46.0 * (1.0 - back_out(ms / 560.0, 0.4))
}

// ---------- the picked tile: a slow zoom ----------
/// the zoom of the picked tile's picture (1 to 1.09 and back, over 18 s)
pub fn tile_zoom(app: &mut App, id: &str, picked: bool) -> f32 {
    if !picked || reduced() || settings::get("TilePreviews") == "off" {
        return 1.0;
    }
    if app.fx.picked.as_ref().map(|p| p.0 != id).unwrap_or(true) {
        app.fx.picked = Some((id.to_string(), Instant::now()));
    }
    let t = app.fx.picked.as_ref().unwrap().1.elapsed().as_secs_f32();
    1.0 + 0.045 * (1.0 - (t * std::f32::consts::PI / 9.0).cos())
}

// ---------- the mouse ----------
/// a game under the pointer: a tag over it with its name and what a click does
pub fn hover_tag(ctx: &egui::Context, app: &App, i: usize, r: Rect) {
    let g = &app.games[i];
    let pal = app.pal;
    let what = format!("Click to {}  \u{00B7}  right-click: its page", if g.inst.is_some() { "play" } else { "get it" });
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("hover-tag")));
    let w = (g.name.chars().count().max(what.chars().count()) as f32 * 6.6 + 26.0).min(360.0);
    let tag = Rect::from_center_size(Pos2::new(r.center().x, r.min.y - 34.0), Vec2::new(w, 44.0));
    p.rect_filled(tag.translate(Vec2::new(0.0, 3.0)), CornerRadius::same(10), Color32::from_black_alpha(60));
    p.rect_filled(tag, CornerRadius::same(10), if pal.light { Color32::from_rgba_unmultiplied(255, 255, 255, 0xF2) } else { Color32::from_rgba_unmultiplied(0x1A, 0x22, 0x28, 0xF0) });
    p.rect_stroke(tag, CornerRadius::same(10), Stroke::new(1.0_f32, if pal.light { Color32::from_black_alpha(0x22) } else { Color32::from_white_alpha(0x33) }), StrokeKind::Inside);
    p.text(Pos2::new(tag.min.x + 12.0, tag.min.y + 14.0), Align2::LEFT_CENTER, elide(&g.name, 48), semi(13.5), if pal.light { hex("#111111") } else { pal.text() });
    p.text(Pos2::new(tag.min.x + 12.0, tag.min.y + 31.0), Align2::LEFT_CENTER, what, text(11.5), if pal.light { hex("#555555") } else { hex("#A9B6BE") });
}
/// the pointer hides while the controller is used (it comes back when the mouse moves)
pub fn pointer(app: &App, ctx: &egui::Context) {
    if app.nav.pad_used && app.tv.is_none() {
        ctx.set_cursor_icon(egui::CursorIcon::None);
    }
}
