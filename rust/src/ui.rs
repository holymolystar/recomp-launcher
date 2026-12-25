// The window, drawn in Cove's Glow style (Home.cs, HomePages.cs, Panels.cs, Styles.cs): a soft glow on the
// theme's background; Home with the picked game big at the top, a button bar and the installed games; All games
// with filters, sort and search; the game page; Settings; What's new and Activity; and the dialogs. The layout is
// made for 1280 x 780 and scaled to the window.
use crate::app::{gb, App, Dialog, Fix, NspJob, Page};
use crate::data::{self, playtime, settings, State};
use crate::theme::{self, alpha, hex, mix, Palette};
use crate::{engine, jobs, stores, versions};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::cell::Cell;
use std::sync::Arc;

#[path = "ui_styles.rs"]
mod styles_home;
#[path = "ui_kit.rs"]
mod kit;
#[path = "ui_home.rs"]
mod home_ui;
#[path = "ui_consoles.rs"]
mod consoles_ui;
#[path = "ui_online.rs"]
mod online_ui;
#[path = "ui_creator.rs"]
mod creator_ui;
#[path = "ui_profile.rs"]
mod profile_ui;
#[path = "ui_social.rs"]
mod social_ui;
#[path = "ui_plaza.rs"]
mod plaza_ui;
#[path = "ui_pixel.rs"]
pub(crate) mod pixel_ui;
#[path = "ui_flip.rs"]
pub(crate) mod flip_ui;
#[path = "ui_tv.rs"]
pub(crate) mod tv_ui;
#[path = "ui_padtest.rs"]
mod padtest_ui;
#[path = "ui_system.rs"]
mod system_ui;
#[path = "ui_fx.rs"]
pub(crate) mod fx_ui;

thread_local! {
    static IN_DIALOG: Cell<bool> = const { Cell::new(false) };
}
fn live() -> bool {
    IN_DIALOG.with(|c| c.get())
}

// ---------- fonts and style ----------
pub fn setup_fonts(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let load = |n: &str| std::fs::read(std::path::Path::new(&win).join("Fonts").join(n)).ok();
    let mut add = |key: &str, file: &str, fam: Option<&str>, prop: bool| {
        if let Some(b) = load(file) {
            f.font_data.insert(key.into(), Arc::new(egui::FontData::from_owned(b)));
            if prop {
                f.families.entry(FontFamily::Proportional).or_default().insert(0, key.into());
            }
            if let Some(fam) = fam {
                f.families.entry(FontFamily::Name(fam.into())).or_default().push(key.into());
            }
        }
    };
    add("segoe", "segoeui.ttf", Some("text"), true);
    add("semi", "seguisb.ttf", Some("semi"), false);
    add("black", "seguibl.ttf", Some("black"), false);
    add("bold", "segoeuib.ttf", Some("bold"), false);
    // Segoe MDL2 first, as in Cove.exe; the newer Fluent icons for what it hasn't got
    add("mdl2", "segmdl2.ttf", Some("icons"), false);
    add("icons", "SegoeIcons.ttf", Some("icons"), false);
    // the weather's suns and clouds
    add("symbols", "seguisym.ttf", None, false);
    for fam in ["semi", "black", "bold", "icons", "text"] {
        let e = f.families.entry(FontFamily::Name(fam.into())).or_default();
        if e.is_empty() {
            e.push("Ubuntu-Light".into());
        }
        e.push("segoe".into());
    }
    if f.font_data.contains_key("symbols") {
        for l in f.families.values_mut() {
            let at = l.iter().position(|k| k == "segoe").map(|i| i + 1).unwrap_or(l.len());
            l.insert(at, "symbols".into());
        }
    }
    ctx.set_fonts(f);
}
pub fn apply_style(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = p.bg;
    v.window_fill = p.n(0.08);
    v.extreme_bg_color = p.n(0.06);
    v.override_text_color = Some(p.text());
    v.selection.bg_fill = alpha(p.accent, 0x90);
    v.hyperlink_color = p.accent2;
    v.widgets.inactive.bg_fill = p.n(0.14);
    v.widgets.inactive.weak_bg_fill = p.n(0.14);
    v.widgets.hovered.weak_bg_fill = p.n(0.22);
    v.widgets.active.weak_bg_fill = p.n(0.28);
    v.widgets.inactive.corner_radius = CornerRadius::same(10);
    v.widgets.hovered.corner_radius = CornerRadius::same(10);
    v.widgets.active.corner_radius = CornerRadius::same(10);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(12.0, 6.0);
        s.text_styles.insert(egui::TextStyle::Body, FontId::proportional(14.0));
        s.text_styles.insert(egui::TextStyle::Button, FontId::proportional(14.0));
    });
}
fn semi(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semi".into()))
}
fn black(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("black".into()))
}
fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}
fn text(size: f32) -> FontId {
    FontId::proportional(size)
}

// glyphs from Segoe Fluent Icons / MDL2 (the same ones Cove.exe uses)
const G_PLAY: &str = "\u{E768}";
const G_DOWNLOAD: &str = "\u{E896}";
const G_SETTINGS: &str = "\u{E713}";
const G_POWER: &str = "\u{E7E8}";
const G_LIST: &str = "\u{E8FD}";
const G_INFO: &str = "\u{E946}";
const G_PALETTE: &str = "\u{E790}";
const G_PEOPLE: &str = "\u{E716}";
const G_FOLDER: &str = "\u{E8B7}";
const G_HISTORY: &str = "\u{E81C}";
const G_DELETE: &str = "\u{E74D}";
const G_STAR: &str = "\u{E734}";
const G_STAR_ON: &str = "\u{E735}";
const G_LIBRARY: &str = "\u{E8F1}";
const G_HIDE: &str = "\u{ED1A}";
const G_TEST: &str = "\u{E9D9}";
const G_REFRESH: &str = "\u{E72C}";
const G_MIN: &str = "\u{E921}";
const G_CLOSE: &str = "\u{E8BB}";
const G_SEARCH: &str = "\u{E721}";
const G_SORT: &str = "\u{E8CB}";
const G_NOTES: &str = "\u{E8A5}";
const G_PAD: &str = "\u{E7FC}";
const G_BACK: &str = "\u{E72B}";

// ---------- small pieces ----------
struct Ctl<'a> {
    app: &'a mut App,
}
impl Ctl<'_> {
    /// a control the mouse, the arrow keys and the controller can pick; true when it's pressed
    fn hit(&mut self, ui: &mut egui::Ui, rect: Rect, key: &str) -> (bool, bool) {
        let blocked = self.app.dialog.is_some() && !live();
        if blocked {
            return (false, false);
        }
        let resp = ui.interact(rect, ui.id().with(("ctl", key)), Sense::click());
        self.app.nav.add(key, rect);
        let focused = self.app.nav.is(key);
        if focused && self.app.nav.scroll_to {
            ui.scroll_to_rect(rect.expand(24.0), None);
            self.app.nav.scroll_to = false;
        }
        let hot = focused || (resp.hovered() && !self.app.nav.pad_used);
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let clicked = resp.clicked() || self.app.nav.hit(key);
        if resp.clicked() {
            self.app.nav.focus = Some(key.to_string());
            crate::sound::play(crate::sound::Sfx::Select);
        }
        (clicked, hot)
    }
}
fn ring(p: &egui::Painter, r: Rect, radius: u8, c: Color32) {
    for (i, a) in [(6.0, 0x30u8), (3.5, 0x60), (1.5, 0xFF)] {
        p.rect_stroke(r.expand(i), CornerRadius::same(radius.saturating_add(i as u8)), Stroke::new(if a == 0xFF { 3.0_f32 } else { 2.0 }, alpha(c, a)), StrokeKind::Outside);
    }
}
fn wrap(p: &egui::Painter, pos: Pos2, s: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let g = p.layout(s.to_string(), font, color, width);
    let r = Rect::from_min_size(pos, g.size());
    p.galley(pos, g, color);
    r
}
fn elide(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "\u{2026}"
    }
}

/// a row of buttons kept to the right, only as tall as they are (a right-to-left layout centred on its own takes
/// all the height left: a dialog's Done row stretched the dialog to the window's height)
pub(crate) fn right_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add).inner)
}
/// a pill button with text (and a glyph)
fn pill(c: &mut Ctl, ui: &mut egui::Ui, rect: Rect, key: &str, glyph: Option<&str>, label: &str, fill: Option<Color32>, enabled: bool) -> bool {
    let (clicked, hot) = c.hit(ui, rect, key);
    let pal = c.app.pal;
    let p = ui.painter();
    let base = fill.unwrap_or(if c.app.style == "glow" && pal.light { alpha(mix(pal.bg, pal.accent, 0.14), 0xF0) } else { alpha(pal.n(0.30), 0xB0) });
    let bg = if !enabled { alpha(pal.n(0.2), 0x70) } else if hot { mix(base, pal.ink, 0.18) } else { base };
    p.rect_filled(rect, CornerRadius::same((rect.height() / 2.0) as u8), bg);
    let tc = if !enabled { pal.dim() } else if fill.is_some() { Color32::WHITE } else { pal.text() };
    let font = semi(14.0);
    let tw = p.layout_no_wrap(label.to_string(), font.clone(), tc).size().x;
    let gw = if glyph.is_some() { 24.0 } else { 0.0 };
    let x0 = rect.center().x - (tw + gw) / 2.0;
    if let Some(g) = glyph {
        p.text(Pos2::new(x0 + 8.0, rect.center().y), Align2::CENTER_CENTER, g, icon(15.0), tc);
    }
    p.text(Pos2::new(x0 + gw, rect.center().y), Align2::LEFT_CENTER, label, font, tc);
    if hot && c.app.nav.is(key) {
        ring(p, rect, (rect.height() / 2.0) as u8, pal.accent);
    }
    clicked && enabled
}
/// a square tile button with a glyph over its label (the game page's actions)
fn action_tile(c: &mut Ctl, ui: &mut egui::Ui, rect: Rect, key: &str, glyph: &str, gc: Color32, label: &str) -> bool {
    let (clicked, hot) = c.hit(ui, rect, key);
    let pal = c.app.pal;
    let p = &ui.painter().clone();
    // a long label gets a little smaller instead of running out of its tile
    let fs = (12.5 * (rect.width() - 10.0) / kit::width(p, label, semi(12.5)).max(1.0)).min(12.5);
    if c.app.style == "glow" {
        let up = ui.ctx().animate_bool_with_time(ui.id().with(("act", key)), hot, 0.12);
        let r = rect.expand(2.0 * up);
        kit::drop_shadow(p, r, 16.0, 8.0, 2.0, if pal.light { 0.12 } else { 0.3 });
        p.rect_filled(r, CornerRadius::same(16), if pal.light { Color32::WHITE } else { mix(pal.bg, pal.ink, 0.22 + 0.06 * up) });
        p.rect_stroke(r, CornerRadius::same(16), Stroke::new(1.5_f32, if pal.light { mix(Color32::WHITE, pal.accent, 0.14) } else { Color32::from_white_alpha(0x24) }), StrokeKind::Inside);
        let (a, b) = action_pair(key, gc);
        let at = r.center() - Vec2::new(0.0, 13.0);
        if key == "g:ach" {
            kit::trophy(p, at, 28.0, a, b);
        } else {
            kit::text_grad(p, at, glyph, icon(27.0), a, b, 0.4);
        }
        p.text(r.center() + Vec2::new(0.0, 25.0), Align2::CENTER_CENTER, label, semi(fs), pal.text());
        if hot {
            kit::tile_mark(c.app, p, r, 16.0, if c.app.nav.is(key) { kit::breath(ui) } else { 0.38 });
        }
        return clicked;
    }
    p.rect_filled(rect, CornerRadius::same(18), if hot { alpha(pal.n(0.40), 0xD0) } else { alpha(pal.n(0.28), 0xA8) });
    p.text(rect.center() + Vec2::new(0.0, -12.0), Align2::CENTER_CENTER, glyph, icon(24.0), gc);
    p.text(rect.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, label, semi(fs), pal.text());
    if c.app.nav.is(key) {
        ring(p, rect, 18, pal.accent);
    }
    clicked
}
/// the two colours of an action's icon on Glow
fn action_pair(key: &str, gc: Color32) -> (Color32, Color32) {
    let (a, b) = match key {
        "g:folder" => ("#4FB4FF", "#3E6BFF"),
        "g:backups" => ("#B08CFF", "#7A5CFF"),
        "g:uninstall" => ("#FF7A6B", "#E8344A"),
        "g:fav" => ("#FFD24D", "#FF9A1F"),
        "g:cols" => ("#5FE0C4", "#19A88F"),
        "g:hide" => ("#A9A6C0", "#6E6A86"),
        "g:tests" => ("#7FD86A", "#2FA35A"),
        "g:versions" => ("#6FC8FF", "#5B7CFF"),
        "g:lang" => ("#FF9AD0", "#C45BFF"),
        "g:pixel" => ("#FF7AC8", "#C04DFF"),
        "g:logo" => ("#35D6F2", "#3E8BFF"),
        "g:ach" => ("#FFC94D", "#FF9A1F"),
        "g:online" => ("#4FE0C0", "#1F9FB0"),
        "g:recheck" => ("#6FD0F0", "#3E8BD8"),
        "g:guide" => ("#9B8CFF", "#6D5CFF"),
        _ => return (gc, gc),
    };
    (theme::raw(a), theme::raw(b))
}
fn chip(p: &egui::Painter, pal: &Palette, pos: Pos2, label: Option<&str>, value: &str, dot: Option<Color32>) -> f32 {
    let lf = semi(10.5);
    let vf = text(14.0);
    let lw = label.map(|l| p.layout_no_wrap(l.to_string(), lf.clone(), pal.muted()).size().x + 8.0).unwrap_or(0.0);
    let dw = if dot.is_some() { 16.0 } else { 0.0 };
    let vw = p.layout_no_wrap(value.to_string(), vf.clone(), pal.text()).size().x;
    let r = Rect::from_min_size(pos, Vec2::new(lw + dw + vw + 26.0, 32.0));
    if crate::styles::current_id() == "glow" {
        p.add(kit::bar_shape(pal, r, 16.0));
    } else {
        p.rect_filled(r, CornerRadius::same(16), alpha(pal.n(0.30), 0x90));
        p.rect_stroke(r, CornerRadius::same(16), Stroke::new(1.0_f32, alpha(pal.ink, 0x20)), StrokeKind::Inside);
    }
    let mut x = r.min.x + 13.0;
    if let Some(l) = label {
        p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, l, lf, pal.muted());
        x += lw;
    }
    if let Some(d) = dot {
        p.circle_filled(Pos2::new(x + 4.0, r.center().y), 4.5, d);
        x += dw;
    }
    p.text(Pos2::new(x, r.center().y), Align2::LEFT_CENTER, value, vf, pal.text());
    r.width()
}

fn state_text(app: &App, i: usize) -> (String, Color32) {
    let g = &app.games[i];
    let pal = &app.pal;
    match g.state() {
        State::Missing => ("Not installed".into(), pal.muted()),
        State::Checking => ("Checking...".into(), pal.muted()),
        State::Current => ("Up to date".into(), pal.accent),
        State::Update => (format!("Update: {}", g.latest.as_ref().map(|l| l.tag.clone()).unwrap_or_default()), pal.accent2),
        State::Problem => ("Can't update".into(), pal.red()),
        State::Offline => ("Couldn't check".into(), pal.red()),
        State::Installing => ("Installing...".into(), pal.accent2),
        State::Updating => ("Updating...".into(), pal.accent2),
        State::Uninstalling => ("Uninstalling...".into(), pal.accent2),
        State::Converting => ("Converting...".into(), pal.accent2),
    }
}

fn face(app: &App, p: &egui::Painter, i: usize, r: Rect) {
    let g = &app.games[i];
    match app.faces.get(&g.id) {
        Some(t) => {
            p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            let rad = CornerRadius::same((r.width() * 0.22) as u8);
            p.rect_filled(r.shrink(r.width() * 0.03), rad, mix(hex(&g.accent), hex(&g.accent2), 0.5));
            p.text(r.center(), Align2::CENTER_CENTER, &g.short, black(r.width() * 0.2), Color32::WHITE);
        }
    }
}

// ---------- the window ----------
pub fn draw(app: &mut App, ctx: &egui::Context) {
    // scaled to the window, from 1280 x 780
    // measured in the window's real pixels (egui's own size of it lags a frame behind a zoom change, which made the
    // zoom flip between two values every frame), then in Windows' scale for this screen
    let native = ctx.input(|i| i.viewport().native_pixels_per_point.unwrap_or(1.0)).max(0.5);
    let screen = crate::desk::client_size().map(|(w, h)| Vec2::new(w as f32, h as f32) / native).unwrap_or_else(|| {
        ctx.input(|i| i.viewport().inner_rect.map(|r| r.size() * ctx.zoom_factor()).unwrap_or(Vec2::new(1280.0, 780.0)))
    });
    let want = (screen.y / 780.0).min(screen.x / 1100.0).clamp(0.75, 3.0);
    if std::env::var("COVE_PROFILE").is_ok() {
        crate::hang::cause(&format!("zoom want {:.3} has {:.3} screen {:.0}x{:.0}", want, ctx.zoom_factor(), screen.x, screen.y));
    }
    if screen.x > 50.0 && (want - ctx.zoom_factor()).abs() > 0.01 {
        ctx.set_zoom_factor(want);
    }
    system_ui::tick(app);
    if app.ov.is_some() {
        overlay(app, ctx);
        return;
    }
    crate::boot::draw(app, ctx);
    if app.creator.is_some() {
        creator_ui::draw(app, ctx);
        return;
    }
    if app.plaza.is_some() {
        plaza_ui::draw(app, ctx);
        return;
    }
    if app.pixel.is_some() {
        pixel_ui::draw(app, ctx);
        return;
    }
    if app.flip.is_some() {
        flip_ui::draw(app, ctx);
        return;
    }
    if app.tv.is_some() {
        tv_ui::draw(app, ctx);
        if app.tv.as_ref().map(|t| !t.closing).unwrap_or(false) {
            return;
        }
    }
    // the carousel is Glow's own
    if app.page == Page::Consoles && app.style != "glow" {
        app.page = Page::Home;
    }
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(app.pal.bg)).show(ctx, |ui| {
        let full = ui.max_rect();
        crate::hang::time("d:background", || background(app, ui, full));
        let mut c = Ctl { app };
        // Glow's and Cinema's Home have a picture up to the top edge: the bar goes over it, after the page
        let over = (c.app.page == Page::Home && matches!(c.app.style, "glow" | "cinema")) || (matches!(c.app.page, Page::Game | Page::Consoles) && c.app.style == "glow");
        if !over {
            crate::hang::time("d:top", || top_bar(&mut c, ui, full));
        }
        let body = Rect::from_min_max(Pos2::new(full.min.x, full.min.y + 84.0), Pos2::new(full.max.x, full.max.y - 62.0));
        crate::hang::time("d:page", || match c.app.page {
            Page::Home => match c.app.style {
                "console" => home_ui::console(&mut c, ui, full),
                "channels" => styles_home::channels(&mut c, ui, body, full),
                "cinema" => styles_home::cinema(&mut c, ui, body, full),
                _ => home_ui::glow(&mut c, ui, full),
            },
            Page::Consoles => consoles_ui::consoles(&mut c, ui, body, full),
            Page::All => all_games(&mut c, ui, body),
            Page::Game => game_page(&mut c, ui, body),
            Page::Settings => settings_page(&mut c, ui, body),
            Page::Notes => notes_page(&mut c, ui, body),
        });
        if over {
            crate::hang::time("d:top", || top_bar(&mut c, ui, full));
        }
        crate::hang::time("d:bottom", || bottom_bar(&mut c, ui, full));
    });
    if app.saver.on {
        saver(app, ctx);
        return;
    }
    if app.dialog.is_some() {
        IN_DIALOG.with(|c| c.set(true));
        dialogs(app, ctx);
        IN_DIALOG.with(|c| c.set(false));
    }
    fx_ui::splash(app, ctx);
    fx_ui::pointer(app, ctx);
}

fn background(app: &App, ui: &mut egui::Ui, full: Rect) {
    let p = ui.painter();
    let pal = &app.pal;
    p.rect_filled(full, CornerRadius::ZERO, pal.bg);
    // the game page: the store's wide picture, dimmed
    if app.page == Page::Game && app.style != "glow" {
        if let Some(Some(t)) = app.heroes.get(&app.games[app.sel].id) {
            let s = t.size_vec2();
            let k = (full.width() / s.x).max(full.height() / s.y);
            let r = Rect::from_center_size(full.center(), s * k);
            p.image(t.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), alpha(Color32::WHITE, if pal.light { 0x60 } else { 0x48 }));
        }
    }
    let time = ui.input(|i| i.time) as f32;
    // Channels: a soft gradient under very fine lines; Cinema draws its own picture
    if app.page == Page::Home && app.style == "channels" {
        styles_home::channels_background(pal, p, full);
        crate::season::paint(p, full, time as f64, settings::get("Motion") == "reduced");
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        return;
    }
    // Glow: two big soft lights in the theme's colours. The other styles are flat, as a console's home screen
    if app.style == "glow" {
        kit::glow_lights(p, pal, full);
    }
    if app.page == Page::Home {
        crate::season::paint(p, full, time as f64, settings::get("Motion") == "reduced");
    }
}

fn top_bar(c: &mut Ctl, ui: &mut egui::Ui, full: Rect) {
    let pal = c.app.pal;
    // the bar drags the window (it has no title bar of its own)
    let bar = Rect::from_min_size(full.min, Vec2::new(full.width(), 80.0));
    if c.app.dialog.is_none() {
        let drag = ui.interact(bar, ui.id().with("drag"), Sense::click_and_drag());
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            c.app.toggle_fullscreen(ui.ctx());
        }
    }
    // your picture (a click personalises it) and your name (who's playing)
    let logo_c = full.min + Vec2::new(60.0, 47.0);
    let (clicked, hot) = c.hit(ui, Rect::from_center_size(logo_c, Vec2::splat(48.0)), "top:picture");
    let p = &ui.painter().clone();
    // Glow: everything on the left is on one bar off the screen's edge (drawn once its end is known)
    let glow = c.app.style == "glow";
    let under = p.add(egui::Shape::Noop);
    kit::drop_shadow(p, Rect::from_center_size(logo_c, Vec2::splat(48.0)), 24.0, 8.0, 1.0, 0.25);
    let cur = c.app.profiles.current;
    profile_ui::profile_picture(c.app, ui.ctx(), p, cur, logo_c, 24.0);
    if hot {
        p.circle_stroke(logo_c, 26.0, Stroke::new(3.0_f32, pal.accent));
    }
    if clicked {
        crate::sound::play(crate::sound::Sfx::Open);
        c.app.dialog = Some(Dialog::Personalise);
    }
    let mut x = full.min.x + 84.0;
    let who = if c.app.profiles.all.len() > 1 { c.app.profiles.display_name(cur) } else { c.app.profiles.cur().name.clone() };
    if !who.is_empty() {
        let who = elide(&who, 18);
        let w = kit::width(p, &who, semi(16.0));
        let r = Rect::from_min_size(Pos2::new(x + 6.0, full.min.y + 31.0), Vec2::new(w + 12.0, 32.0));
        let (clicked, hot) = c.hit(ui, r, "top:profile");
        if hot {
            p.rect_stroke(r.expand(1.0), CornerRadius::same(10), Stroke::new(2.5_f32, pal.accent), StrokeKind::Outside);
        }
        p.text(Pos2::new(x + 12.0, full.min.y + 47.0), Align2::LEFT_CENTER, &who, semi(16.0), pal.text());
        if clicked {
            c.app.open_players(None);
        }
        x += 12.0 + w;
    }
    // friends online, with the first four's faces
    {
        let on: Vec<(String, String)> = c.app.online.friends.as_ref().map(|f| f.0.iter().filter(|f| f.online).map(|f| (f.name.clone(), f.look.clone())).collect()).unwrap_or_default();
        let t = format!("{} online", on.len());
        let w = kit::width(p, &t, semi(13.5));
        let faces = on.len().min(4) as f32 * 19.0 + if on.is_empty() { 0.0 } else { 17.0 };
        let r = Rect::from_min_size(Pos2::new(x + if glow { 8.0 } else { 20.0 }, full.min.y + 29.0), Vec2::new(w + 55.0 + faces, 36.0));
        if glow {
            let bar = Rect::from_min_max(Pos2::new(full.min.x - 40.0, full.min.y + 24.0), Pos2::new(r.max.x + 14.0, full.min.y + 71.0));
            p.set(under, kit::bar_shape(&pal, bar, 23.0));
            // LB is who's playing
            kit::key_tag(p, &pal, bar.right_top() + Vec2::new(-4.0, 3.0), "LB");
        }
        if top_pill(c, ui, r, "top:friends", if glow { 0 } else if pal.light { 0xC8 } else { 0x40 }, !pal.light) {
            c.app.open_friends();
        }
        let y = r.center().y;
        p.text(Pos2::new(r.min.x + 16.0, y), Align2::LEFT_CENTER, G_PEOPLE, icon(14.0), hex("#7fe3d6"));
        p.text(Pos2::new(r.min.x + 39.0, y), Align2::LEFT_CENTER, t, semi(13.5), pal.text());
        for (k, (name, _)) in on.iter().take(4).enumerate() {
            let at = Pos2::new(r.min.x + 39.0 + w + 23.0 + 19.0 * k as f32, y);
            p.circle_filled(at, 13.0, pal.bg);
            p.circle_filled(at, 11.0, hex("#33424D"));
            p.text(at, Align2::CENTER_CENTER, name.chars().next().unwrap_or('?').to_string(), text(11.0), Color32::WHITE);
        }
    }
    // the music playing: a click on the song or the middle button plays or pauses it
    if c.app.page == Page::Home {
        let now = if c.app.args.snapshot.is_some() { None } else { crate::online::music::cached() };
        let song = match &now {
            None => "Music".to_string(),
            Some((app, s, _, _)) if s.is_empty() => app.clone(),
            Some((_, s, a, _)) if a.is_empty() => s.clone(),
            Some((_, s, a, _)) => format!("{}  \u{2013}  {}", a, s),
        };
        let playing = now.as_ref().map(|n| !n.3 && !n.1.is_empty()).unwrap_or(false);
        let mut job = egui::text::LayoutJob::simple_singleline(song, semi(13.5), pal.text());
        job.wrap = egui::text::TextWrapping::truncate_at_width(340.0);
        let g = p.layout_job(job);
        let r = Rect::from_center_size(Pos2::new(full.center().x, full.min.y + 47.0), Vec2::new(g.size().x + 136.0, 38.0));
        if glow {
            p.add(kit::bar_shape(&pal, r, 19.0));
        }
        let press = top_pill(c, ui, r, "top:music", if glow { 0 } else if pal.light { 0xB8 } else { 0x26 }, false);
        let y = r.center().y;
        p.text(Pos2::new(r.min.x + 18.0, y), Align2::LEFT_CENTER, "\u{EC4F}", icon(15.0), hex("#1ed760"));
        let gx = r.min.x + 43.0 + g.size().x;
        p.galley(Pos2::new(r.min.x + 43.0, y - g.size().y / 2.0), g, pal.text());
        let mut did = false;
        for (k, glyph) in ["\u{E892}", if playing { "\u{E769}" } else { "\u{E768}" }, "\u{E893}"].into_iter().enumerate() {
            let b = Rect::from_center_size(Pos2::new(gx + 18.5 + 25.0 * k as f32, y), Vec2::new(25.0, 30.0));
            let resp = ui.interact(b, ui.id().with(("music", k)), Sense::click());
            p.text(b.center(), Align2::CENTER_CENTER, glyph, icon(13.0), if resp.hovered() { pal.accent } else { pal.text() });
            if resp.clicked() && c.app.dialog.is_none() {
                did = true;
                [crate::online::music::prev, crate::online::music::toggle, crate::online::music::next][k]();
            }
        }
        if press && !did {
            crate::online::music::toggle();
        }
    }
    // the right: mail, updates, the controller's battery, the weather, the clock and Wi-Fi; Glow has them on one pill
    let n = c.app.updates().len();
    let y = full.min.y + 47.0;
    let clock = chrono::Local::now().format(if c.app.style == "glow" { "%H:%M  |  %d/%m" } else { "%H:%M" }).to_string();
    let cw = kit::width(p, &clock, text(19.0));
    let weather = c.app.online.weather.clone();
    let ww = weather.as_ref().map(|w| kit::width(p, &w.0, text(15.0)) + 18.0).unwrap_or(0.0);
    let batt = crate::overlay::pad_battery().filter(|_| c.app.pad_name.is_some());
    let bw = if batt.is_some() { 34.0 } else { 0.0 };
    let label = if n == 1 { "1 update".to_string() } else { format!("{} updates", n) };
    let uw = if n > 0 { kit::width(p, &label, semi(12.5)) + 26.0 } else { 0.0 };
    let newer = c.app.launcher.as_ref().map(|l| crate::online::launcher_newer(&l.0)).unwrap_or(false);
    let lw = if newer { 124.0 } else { 0.0 };
    let right = full.max.x - 112.0;
    let left = right - 17.0 - 16.0 - cw - ww - bw - if n > 0 { uw + 20.0 } else { 0.0 } - lw - 44.0;
    if c.app.style == "glow" {
        p.add(kit::bar_shape(&pal, Rect::from_min_max(Pos2::new(left - 16.0, y - 23.0), Pos2::new(full.max.x + 40.0, y + 24.0)), 23.0));
    }
    p.text(Pos2::new(right, y + 3.0), Align2::RIGHT_CENTER, "\u{E701}", icon(17.0), pal.text());
    let mut x = right - 17.0 - 16.0;
    p.text(Pos2::new(x, y + 2.0), Align2::RIGHT_CENTER, &clock, text(19.0), pal.text());
    x -= cw + 18.0;
    if let Some((w, tip)) = weather {
        let r = p.text(Pos2::new(x, y + 2.0), Align2::RIGHT_CENTER, &w, text(15.0), pal.text());
        ui.interact(r, ui.id().with("weather"), Sense::hover()).on_hover_text(tip);
        x -= ww;
    }
    if let Some(b) = batt {
        let g = char::from_u32(0xE850 + (b / 10).clamp(0, 9) as u32).unwrap_or(' ').to_string();
        p.text(Pos2::new(x, y + 2.0), Align2::RIGHT_CENTER, g, icon(16.0), if b <= 25 { hex("#e8453c") } else { pal.text() });
        x -= bw;
    }
    if n > 0 {
        let r = Rect::from_min_size(Pos2::new(x - uw - 2.0, y - 11.0), Vec2::new(uw, 24.0));
        let (clicked, hot) = c.hit(ui, r, "top:updates");
        p.rect_filled(r, CornerRadius::same(12), pal.accent2);
        if hot {
            p.rect_stroke(r, CornerRadius::same(12), Stroke::new(2.0_f32, pal.text()), StrokeKind::Outside);
        }
        p.text(r.center(), Align2::CENTER_CENTER, &label, semi(12.5), hex("#0A0E11"));
        if clicked {
            c.app.filter = "updates".into();
            c.app.go(Page::All);
        }
        x -= uw + 20.0;
    }
    if newer {
        let r = Rect::from_min_size(Pos2::new(x - 110.0, y - 11.0), Vec2::new(108.0, 24.0));
        if pill(c, ui, r, "top:launcher", None, "New launcher", Some(pal.teal()), true) {
            c.app.settings_tab = "general";
            c.app.go(Page::Settings);
        }
        x -= lw;
    }
    let unread = crate::online::mail::unread();
    let mr = Rect::from_center_size(Pos2::new(x - 14.0, y + 1.0), Vec2::new(38.0, 32.0));
    let (clicked, hot) = c.hit(ui, mr, "top:mail");
    if hot {
        p.rect_stroke(mr, CornerRadius::same(10), Stroke::new(2.5_f32, pal.accent), StrokeKind::Outside);
    }
    p.text(mr.center(), Align2::CENTER_CENTER, "\u{E715}", icon(20.0), pal.text());
    if unread > 0 {
        let dot = Pos2::new(mr.center().x + 11.0, mr.center().y - 6.0);
        p.circle_filled(dot, 9.0, hex("#e8453c"));
        p.text(dot, Align2::CENTER_CENTER, if unread > 9 { "9+".to_string() } else { unread.to_string() }, semi(10.5), Color32::WHITE);
    }
    if clicked {
        crate::sound::play(crate::sound::Sfx::Open);
        c.app.dialog = Some(Dialog::Mail { open: None });
    }
    if c.app.checking {
        let t = ui.input(|i| i.time) as f32;
        p.text(Pos2::new(left - 34.0, y + 1.0), Align2::CENTER_CENTER, ["\u{E895}", "\u{E72C}"][((t * 4.0) as usize) % 2], icon(14.0), pal.muted());
    }
    for (k, (g, x)) in [(G_MIN, 74.0f32), (G_CLOSE, 34.0)].into_iter().enumerate() {
        let r = Rect::from_center_size(Pos2::new(full.max.x - x, full.min.y + 38.0), Vec2::splat(32.0));
        let resp = ui.interact(r, ui.id().with(("win", k)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(8), alpha(pal.ink, 0x18));
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, g, icon(12.0), pal.text());
        if resp.clicked() {
            if k == 0 {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            } else {
                c.app.quit = true;
            }
        }
    }
}

/// a pill on the top bar: dark or light glass on Glow, the style's own surface on the others
fn top_pill(c: &mut Ctl, ui: &mut egui::Ui, r: Rect, key: &str, a: u8, dark: bool) -> bool {
    let (clicked, hot) = c.hit(ui, r, key);
    let p = ui.painter();
    let rad = CornerRadius::same((r.height() / 2.0) as u8);
    if c.app.style == "glow" {
        p.rect_filled(r.shrink(2.0), rad, if dark { Color32::from_black_alpha(a) } else { Color32::from_white_alpha(a) });
    } else {
        kit::glass(c.app, p, r, r.height() / 2.0, 0x26);
    }
    if hot {
        p.rect_stroke(r, rad, Stroke::new(2.5_f32, c.app.pal.accent), StrokeKind::Inside);
    }
    clicked
}

fn bottom_bar(c: &mut Ctl, ui: &mut egui::Ui, full: Rect) {
    let pal = c.app.pal;
    let y = full.max.y - 34.0;
    let p = ui.painter();
    // a line across (not on Glow, nor Channels' and Cinema's Home, which have their own)
    if c.app.style != "glow" && (c.app.page != Page::Home || c.app.style == "console") {
        p.line_segment([Pos2::new(full.min.x + 26.0, full.max.y - 61.5), Pos2::new(full.max.x - 26.0, full.max.y - 61.5)], Stroke::new(1.0_f32, hex("#33424D")));
    }
    let glow = c.app.style == "glow";
    if glow {
        let w = kit::width(p, &elide(&c.app.step, 90), semi(13.0)).max(if c.app.detail.is_empty() { 0.0 } else { kit::width(p, &elide(&c.app.detail, 110), text(11.5)) });
        p.add(kit::bar_shape(&pal, Rect::from_min_max(Pos2::new(full.min.x - 40.0, y - 21.0), Pos2::new(full.min.x + 98.0 + w + 22.0, y + 21.0)), 21.0));
    }
    p.text(Pos2::new(full.min.x + 58.0, y), Align2::CENTER_CENTER, G_PAD, icon(30.0), alpha(pal.text(), if c.app.pad_name.is_some() { 0xB0 } else { 0x48 }));
    // the status line, with the progress of what's running
    let sx = full.min.x + 98.0;
    let max_w = full.width() * 0.45;
    let step = elide(&c.app.step, 90);
    p.text(Pos2::new(sx, y - if c.app.detail.is_empty() { 0.0 } else { 8.0 }), Align2::LEFT_CENTER, &step, semi(13.0), c.app.step_color);
    if !c.app.detail.is_empty() {
        p.text(Pos2::new(sx, y + 10.0), Align2::LEFT_CENTER, elide(&c.app.detail, 110), text(11.5), pal.muted());
    }
    if c.app.running || c.app.indeterminate {
        let bar = Rect::from_min_size(Pos2::new(sx, full.max.y - 8.0), Vec2::new(max_w, 3.0));
        p.rect_filled(bar, CornerRadius::same(2), alpha(pal.ink, 0x18));
        if c.app.indeterminate {
            let t = (ui.input(|i| i.time) as f32 * 0.6).fract();
            let x = bar.min.x + (bar.width() + 120.0) * t - 120.0;
            let seg = Rect::from_min_max(Pos2::new(x.max(bar.min.x), bar.min.y), Pos2::new((x + 120.0).min(bar.max.x), bar.max.y));
            p.rect_filled(seg, CornerRadius::same(2), pal.accent);
        } else if let Some(f) = c.app.progress {
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f.clamp(0.0, 1.0), 3.0)), CornerRadius::same(2), pal.accent);
        }
    }
    // the button hints
    let f = c.app.focused_game();
    let g = f.map(|i| &c.app.games[i]);
    let start = match (g, c.app.nav.focus.as_deref()) {
        (Some(g), _) => if g.inst.is_none() { "Install" } else { "Start" },
        (None, Some(k)) if k.starts_with("folder") => "Open",
        (None, Some(k)) if k.starts_with("con:") => "Games",
        _ => "OK",
    };
    let fav = if g.map(|g| c.app.profiles.is_fav(&g.id)).unwrap_or(false) { "Unfavourite" } else { "Favourite" };
    let mut hints: Vec<(&str, &str)> = match c.app.page {
        Page::Home => vec![("RS", "Discover"), ("LB", "Profiles"), ("RB", fav), ("\u{2261}", "Settings"), ("X", "Update"), ("Y", "Game page"), ("A", start)],
        Page::Consoles => vec![("LS", "Home"), ("RB", fav), ("X", "Update"), ("Y", "Game page"), ("A", start), ("B", "Back")],
        Page::All => vec![("LB", "Show"), ("LS", "Console"), ("X", "Update"), ("Y", "Game page"), ("A", start), ("B", "Back")],
        _ => vec![("A", "OK"), ("B", "Back")],
    };
    hints.retain(|h| match h.0 {
        "RB" | "Y" => g.is_some(),
        "X" => g.map(|g| g.state() == State::Update).unwrap_or(false),
        _ => true,
    });
    let widths: Vec<f32> = hints.iter().map(|(b, l)| 14.0 + if b.chars().count() == 1 { 24.0 } else { 32.0 } + 7.0 + kit::width(p, l, if glow { semi(13.5) } else { text(12.0) })).collect();
    let mut x = full.max.x - 40.0 - widths.iter().sum::<f32>();
    if glow {
        // on a bar off the screen's edge
        p.add(kit::bar_shape(&pal, Rect::from_min_max(Pos2::new(x - 4.0, y - 21.0), Pos2::new(full.max.x + 40.0, y + 21.0)), 21.0));
    }
    for ((b, label), w) in hints.into_iter().zip(widths) {
        let col = match b {
            "A" => hex("#6cc04a"),
            "B" => hex("#e0524b"),
            "X" => hex("#3e8fe0"),
            "Y" => hex("#e8b730"),
            _ => hex("#8A9AA5"),
        };
        let bw = if b.chars().count() == 1 { 24.0 } else { 32.0 };
        let r = Rect::from_min_size(Pos2::new(x + 14.0, y - 12.0), Vec2::new(bw, 24.0));
        if glow {
            // all in one colour, as printed on a console's shell
            p.rect_stroke(r.shrink(1.0), CornerRadius::same(11), Stroke::new(1.8_f32, pal.text()), StrokeKind::Inside);
            p.text(r.center(), Align2::CENTER_CENTER, b, FontId::new(12.0, FontFamily::Name("bold".into())), pal.text());
            p.text(Pos2::new(r.max.x + 7.0, y), Align2::LEFT_CENTER, label, semi(13.5), pal.text());
            x += w;
            continue;
        }
        p.rect_filled(r, CornerRadius::same(12), hex("#1C252C"));
        p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.5_f32, col), StrokeKind::Inside);
        p.text(r.center(), Align2::CENTER_CENTER, b, FontId::new(11.0, FontFamily::Name("bold".into())), col);
        p.text(Pos2::new(r.max.x + 7.0, y), Align2::LEFT_CENTER, label, text(12.0), hex("#A9B6BE"));
        x += w;
    }
}

// ---------- Home folders (folders.rs) ----------
/// the hero's title and line while a folder (or Back) is focused
fn folder_hero(app: &App) -> Option<(String, String, Option<String>)> {
    let f = app.nav.focus.as_deref()?;
    if f == "folder-back" {
        return Some(("Back".into(), format!("Out of the {} folder", app.home_folder.clone().unwrap_or_default()), None));
    }
    let p = f.strip_prefix("folder:")?;
    let n = app.folder_games(p).len();
    Some((p.to_string(), format!("{} folder  \u{2022}  {} {}", p, n, if n == 1 { "game" } else { "games" }), Some(p.to_string())))
}
fn tile_face_on_card(app: &App, p: &egui::Painter, i: usize, r: Rect, rad: u8) {
    let g = &app.games[i];
    let program_icon = app.faces.contains_key(&g.id) && !g.by_store() && !crate::icons::has_custom(g) && crate::icons::exe_there(g) && !app.args.drawn_icons;
    if program_icon {
        p.rect_filled(r, CornerRadius::same(rad), mix(hex(&g.accent), hex(&g.accent2), 0.5));
        p.rect_filled(Rect::from_min_max(r.min, Pos2::new(r.max.x, r.center().y)), CornerRadius { nw: rad, ne: rad, sw: 0, se: 0 }, alpha(Color32::WHITE, 0x20));
        face(app, p, i, r.shrink(r.width() * 0.16));
    } else {
        face(app, p, i, r);
    }
}
fn sort_name(s: &str) -> &'static str {
    match s {
        "installed" => "Installed first",
        "recent" => "Recently played",
        "played" => "Most played",
        "name" => "A\u{2013}Z",
        _ => "Series",
    }
}
/// a dropdown under one of Discover's pills: up / down move, A picks, B closes, LB / RB the other menus
fn drop_menu(app: &mut App, ctx: &egui::Context, which: usize, at: Pos2, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    // label, count, on, indented, the id
    let items: Vec<(String, String, bool, bool, String)> = match which {
        0 => app
            .filters()
            .into_iter()
            .map(|(id, label)| {
                let n = if id == "all" { String::new() } else { app.games.iter().filter(|g| !g.hidden && app.in_filter(g, &id)).count().to_string() };
                (label, n, app.filter == id, false, id)
            })
            .collect(),
        1 => app.console_choices().into_iter().map(|(id, label, n, sub)| (label, n.to_string(), app.console_filter == id, sub, id)).collect(),
        _ => ["default", "recent", "played", "installed", "name"].iter().map(|id| (sort_name(id).to_string(), String::new(), app.sort == *id, false, id.to_string())).collect(),
    };
    let key0 = |k: usize| format!("d:drop:{}", k);
    if !app.nav.focus.as_deref().map(|f| f.starts_with("d:drop:")).unwrap_or(false) {
        app.nav.focus = Some(key0(items.iter().position(|x| x.2).unwrap_or(0)));
    }
    let mut picked = None;
    let mut close = false;
    let resp = egui::Area::new(egui::Id::new("drop-menu")).order(egui::Order::Foreground).fixed_pos(at).show(ctx, |ui| {
        egui::Frame::NONE
            .fill(pal.n(0.10))
            .stroke(Stroke::new(1.0_f32, pal.n(0.24)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::same(6))
            .shadow(egui::epaint::Shadow { offset: [0, 3], blur: 18, spread: 0, color: Color32::from_black_alpha(110) })
            .show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for (k, (label, n, on, sub, _)) in items.iter().enumerate() {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(250.0, 34.0), Sense::hover());
                        let mut c = Ctl { app: &mut *app };
                        let (clicked, hot) = c.hit(ui, rect, &key0(k));
                        let p = ui.painter();
                        if hot {
                            p.rect_filled(rect, CornerRadius::same(6), if pal.light { Color32::from_black_alpha(0x18) } else { Color32::from_white_alpha(0x24) });
                        }
                        if *on {
                            p.text(Pos2::new(rect.min.x + 14.0, rect.center().y), Align2::CENTER_CENTER, "\u{E73E}", icon(12.0), pal.teal());
                        }
                        p.text(Pos2::new(rect.min.x + 30.0 + if *sub { 18.0 } else { 0.0 }, rect.center().y), Align2::LEFT_CENTER, label, if *on { semi(14.0) } else { text(14.0) }, if *on { pal.teal() } else { pal.text() });
                        p.text(Pos2::new(rect.max.x - 10.0, rect.center().y), Align2::RIGHT_CENTER, n, text(13.0), pal.muted());
                        if clicked {
                            picked = Some(k);
                        }
                    }
                });
            });
    });
    // a click anywhere else closes it
    if ctx.input(|i| i.pointer.any_pressed()) && !resp.response.rect.contains(ctx.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO))) {
        close = true;
    }
    if let Some(k) = picked {
        let id = items[k].4.clone();
        match which {
            0 => app.filter = id,
            1 => app.console_filter = id,
            _ => app.set_sort(&id),
        }
        crate::sound::play(crate::sound::Sfx::Move);
        app.nav.focus = None;
        return;
    }
    if close {
        crate::sound::play(crate::sound::Sfx::Back);
        app.nav.focus = None;
        return;
    }
    for (b, d) in [("lb", 2usize), ("rb", 1)] {
        if app.pad_pressed(b) {
            app.nav.focus = None;
            let w = (which + d) % 3;
            *keep = Some(Dialog::Drop { which: w, at: Pos2::new(at.x + (w as f32 - which as f32) * 180.0, at.y) });
            return;
        }
    }
    *keep = Some(Dialog::Drop { which, at });
}

// ---------- All games ----------
fn all_games(c: &mut Ctl, ui: &mut egui::Ui, body: Rect) {
    let pal = c.app.pal;
    // filters, sort and search
    let mut x = body.min.x + 60.0;
    let y = body.min.y + 6.0;
    // Discover's three dropdowns: Show, the console, the sort
    let show = c.app.filters().into_iter().find(|f| f.0 == c.app.filter).map(|f| f.1).unwrap_or_else(|| "All games".into());
    let n_show = c.app.games.iter().filter(|g| !g.hidden && c.app.in_filter(g, &c.app.filter)).count();
    let con = c.app.console_choices().into_iter().find(|x| x.0 == c.app.console_filter);
    let sort_label = sort_name(&c.app.sort);
    let pills: [(String, &str, bool); 3] = [
        (if c.app.filter == "all" { "All games".to_string() } else { format!("{}  {}", show, n_show) }, "\u{E71C}", c.app.filter != "all"),
        (
            match &con {
                Some((id, label, n, sub)) if id != "all" => format!("{}{}  {}", if *sub { "PC \u{2022} " } else { "" }, label, n),
                _ => "All consoles".to_string(),
            },
            "\u{E7FC}",
            c.app.console_filter != "all",
        ),
        (format!("Sort: {}", sort_label), G_SORT, false),
    ];
    for (k, (label, glyph, on)) in pills.iter().enumerate() {
        let w = 64.0 + 7.4 * label.chars().count() as f32;
        let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 30.0));
        if pill(c, ui, r, &format!("drop:{}", k), Some(glyph), &format!("{}  \u{25BE}", label), if *on { Some(mix(pal.accent, pal.bg, 0.1)) } else { None }, true) {
            crate::sound::play(crate::sound::Sfx::Open);
            c.app.dialog = Some(Dialog::Drop { which: k, at: Pos2::new(r.min.x, r.max.y + 6.0) });
        }
        x += w + 8.0;
        if k == 0 {
            ui.painter().text(Pos2::new(x - 2.0, y + 15.0), Align2::LEFT_CENTER, "LB", text(11.0), pal.dim());
            x += 22.0;
        } else if k == 1 {
            ui.painter().text(Pos2::new(x - 2.0, y + 15.0), Align2::LEFT_CENTER, "LS", text(11.0), pal.dim());
            x += 22.0;
        }
    }
    let search = Rect::from_min_size(Pos2::new(body.max.x - 240.0, y), Vec2::new(180.0, 30.0));
    ui.painter().rect_filled(search, CornerRadius::same(15), alpha(pal.n(0.25), 0xB0));
    ui.painter().text(search.min + Vec2::new(16.0, 15.0), Align2::CENTER_CENTER, G_SEARCH, icon(13.0), pal.muted());
    let mut sui = ui.new_child(egui::UiBuilder::new().max_rect(search.shrink2(Vec2::new(30.0, 4.0)).translate(Vec2::new(10.0, 0.0))));
    sui.add(egui::TextEdit::singleline(&mut c.app.search).hint_text("Search").frame(false).desired_width(140.0));
    let list = c.app.shown_all();
    let count = c.app.games.iter().filter(|g| !g.hidden).count();
    ui.painter().text(
        Pos2::new(body.min.x + 62.0, y + 50.0),
        Align2::LEFT_CENTER,
        if list.len() == count { format!("ALL GAMES  \u{2022}  {} GAMES", count) } else { format!("ALL GAMES  \u{2022}  {} OF {}", list.len(), count) },
        semi(12.0),
        pal.muted(),
    );
    let grid = Rect::from_min_max(Pos2::new(body.min.x + 50.0, y + 70.0), Pos2::new(body.max.x - 50.0, body.max.y));
    if list.is_empty() {
        let q = c.app.search.trim().to_string();
        ui.painter().text(grid.center(), Align2::CENTER_CENTER, if q.is_empty() { "No games here.".to_string() } else { format!("No games match \"{}\".", q) }, text(16.0), pal.muted());
        return;
    }
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(grid));
    egui::ScrollArea::vertical().id_salt("all-grid").show(&mut ui2, |ui| {
        let tile = 110.0;
        let gap = 22.0;
        let label_h = 40.0;
        let cols = (((grid.width() - 20.0 + gap) / (tile + gap)) as usize).max(2);
        let width = cols as f32 * (tile + gap) - gap;
        let ox = grid.min.x + (grid.width() - 20.0 - width) / 2.0;
        let top = ui.min_rect().min.y + 10.0;
        let mut bottom = top;
        for (k, &i) in list.iter().enumerate() {
            let (col, row) = (k % cols, k / cols);
            let x = ox + col as f32 * (tile + gap);
            let y = top + row as f32 * (tile + gap + label_h);
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(tile));
            if !ui.is_rect_visible(rect.expand(200.0)) {
                if c.app.dialog.is_none() {
                    c.app.nav.add(&format!("all:{}", c.app.games[i].id), rect);
                }
                bottom = y + tile + label_h;
                continue;
            }
            let key = format!("all:{}", c.app.games[i].id);
            let clicked = home_ui::tile(c, ui, i, rect, &key, false);
            let g = &c.app.games[i];
            let (st, sc) = state_text(c.app, i);
            let p = ui.painter();
            p.text(Pos2::new(rect.center().x, rect.max.y + 14.0), Align2::CENTER_CENTER, elide(&g.name, 18), semi(12.5), pal.text());
            p.text(Pos2::new(rect.center().x, rect.max.y + 30.0), Align2::CENTER_CENTER, elide(&st, 22), text(11.0), sc);
            if clicked {
                c.app.open_game_page(i);
            }
            bottom = y + tile + label_h;
        }
        ui.allocate_rect(Rect::from_min_max(Pos2::new(grid.min.x, top), Pos2::new(grid.max.x - 30.0, bottom + 20.0)), Sense::hover());
    });
}

// ---------- the game page ----------
/// Glow: how far you are with its achievements, on a card that opens them
fn achievements_card(c: &mut Ctl, ui: &mut egui::Ui, i: usize, r: Rect) {
    let (got, all) = c.app.trophy_count(i);
    let pal = c.app.pal;
    let (clicked, hot) = c.hit(ui, r, "g:achcard");
    let p = &ui.painter().clone();
    p.add(kit::bar_shape(&pal, r, 20.0));
    let (a, b) = (theme::raw("#FFC94D"), theme::raw("#FF9A1F"));
    kit::trophy(p, Pos2::new(r.min.x + 36.0, r.center().y), 32.0, a, b);
    p.text(Pos2::new(r.min.x + 66.0, r.min.y + 26.0), Align2::LEFT_CENTER, "Achievements", semi(14.0), pal.text());
    p.text(Pos2::new(r.max.x - 20.0, r.min.y + 26.0), Align2::RIGHT_CENTER, format!("{} / {}", got, all), semi(14.0), pal.text());
    let bar = Rect::from_min_max(Pos2::new(r.min.x + 66.0, r.min.y + 44.0), Pos2::new(r.max.x - 20.0, r.min.y + 54.0));
    p.rect_filled(bar, CornerRadius::same(5), alpha(pal.ink, 0x1C));
    let part = (got as f32 / all.max(1) as f32).clamp(0.0, 1.0);
    if part > 0.0 {
        kit::shade(p, Rect::from_min_size(bar.min, Vec2::new((bar.width() * part).max(10.0), 10.0)), 5.0, |u, _| mix(a, b, u));
    }
    if hot {
        kit::tile_mark(c.app, p, r, 20.0, if c.app.nav.is("g:achcard") { kit::breath(ui) } else { 0.38 });
    }
    if clicked {
        c.app.open_achievements(i);
    }
}
/// a game's last seven days, oldest first, out of the diary (looked at again every few seconds)
fn game_week(app: &App, ui: &egui::Ui, id: &str) -> [f64; 7] {
    let key = egui::Id::new(("game-week", id));
    type Kept = (std::time::Instant, [f64; 7]);
    if let Some((t, w)) = ui.data(|d| d.get_temp::<Kept>(key)) {
        if t.elapsed().as_secs() < 10 {
            return w;
        }
    }
    let mut w = [0.0; 7];
    let today = chrono::Local::now().date_naive();
    let me = &app.profiles.cur().id;
    for e in crate::online::board::all().iter().filter(|e| e.kind == "play" && e.game == id && &e.profile == me) {
        let ago = (today - e.when.date_naive()).num_days();
        if (0..7).contains(&ago) {
            w[6 - ago as usize] += e.secs;
        }
    }
    ui.data_mut(|d| d.insert_temp(key, (std::time::Instant::now(), w)));
    w
}
/// what the game is about, and beside it what you did with it. Gives back where it ends
fn about_row(c: &mut Ctl, ui: &mut egui::Ui, i: usize, at: Pos2, w: f32) -> f32 {
    let about = c.app.about(i);
    let g = c.app.games[i].clone();
    let pal = c.app.pal;
    let you_w = if w > 700.0 { 268.0 } else { 0.0 };
    let gap = if you_w > 0.0 { 14.0 } else { 0.0 };
    let p = &ui.painter().clone();
    let aw = w - you_w - gap;
    // the words first: they say how tall the row is
    let body = about.as_ref().map(|a| a.text.clone()).unwrap_or_else(|| if g.needs.is_empty() { format!("{} from your {} library.", g.name, g.store_name().unwrap_or("own")) } else { g.needs.clone() });
    let mut job = egui::text::LayoutJob::simple(body, text(14.5), pal.n(0.9), aw - 44.0);
    job.wrap.max_rows = 5;
    let words = p.layout_job(job);
    let h = (words.size().y + 74.0).max(if you_w > 0.0 { 146.0 } else { 96.0 });
    let r = Rect::from_min_size(at, Vec2::new(aw, h));
    page_panel(c.app, p, r);
    p.text(r.min + Vec2::new(22.0, 26.0), Align2::LEFT_CENTER, "About the game", semi(16.0), pal.text());
    p.galley(r.min + Vec2::new(22.0, 50.0), words, pal.n(0.9));
    if let Some(a) = &about {
        // year, maker and kind on small labels at the right of the heading, as many as fit
        let mut x = r.max.x - 18.0;
        let from = r.min.x + 160.0;
        for (t, col) in [(&a.genre, pal.accent), (&a.maker, pal.accent2), (&a.year, hex("#ff9a1f"))] {
            if t.is_empty() {
                continue;
            }
            let tw = kit::width(p, t, semi(12.5)) + 22.0;
            if x - tw < from {
                continue;
            }
            let b = Rect::from_min_size(Pos2::new(x - tw, r.min.y + 13.0), Vec2::new(tw, 26.0));
            p.rect_filled(b, CornerRadius::same(13), alpha(col, 0x2C));
            p.text(b.center(), Align2::CENTER_CENTER, t, semi(12.5), mix(col, pal.ink, 0.55));
            x -= tw + 7.0;
        }
    }
    if you_w > 0.0 {
        let r = Rect::from_min_size(Pos2::new(r.max.x + gap, at.y), Vec2::new(you_w, h));
        page_panel(c.app, p, r);
        let played = App::played_seconds(&g);
        let times = playtime::times(&g.id);
        p.text(r.min + Vec2::new(20.0, 26.0), Align2::LEFT_CENTER, "You and this game", semi(16.0), pal.text());
        if played < 60.0 {
            wrap(p, r.min + Vec2::new(20.0, 50.0), if g.inst.is_some() { "You haven't played it yet. Your hours and your week show up here." } else { "Install it and your hours and your week show up here." }, text(13.5), pal.muted(), you_w - 40.0);
        } else {
            p.text(r.min + Vec2::new(20.0, 57.0), Align2::LEFT_CENTER, playtime::format(played), black(24.0), pal.text());
            let mut l = vec![];
            if times > 1 {
                l.push(format!("{} times", times));
            }
            let last = playtime::when(App::last_played_any(&g));
            if !last.is_empty() {
                l.push(format!("last {}", last));
            }
            p.text(r.min + Vec2::new(20.0, 82.0), Align2::LEFT_CENTER, l.join("  \u{2022}  "), text(13.0), pal.muted());
            // this week, a bar a day
            let week = game_week(c.app, ui, &g.id);
            let top = week.iter().cloned().fold(1800.0, f64::max);
            let (foot, tall) = (r.max.y - 28.0, (r.height() - 126.0).max(14.0));
            let step = (you_w - 40.0) / 7.0;
            for (k, s) in week.iter().enumerate() {
                let x = r.min.x + 20.0 + step * (k as f32 + 0.5);
                let bh = ((*s / top) as f32 * tall).max(3.0);
                let b = Rect::from_min_max(Pos2::new(x - 9.0, foot - bh), Pos2::new(x + 9.0, foot));
                p.rect_filled(b, CornerRadius::same(3), if *s > 0.0 { pal.accent } else { alpha(pal.ink, 0x24) });
                let day = (chrono::Local::now() - chrono::Duration::days(6 - k as i64)).format("%a").to_string();
                p.text(Pos2::new(x, foot + 11.0), Align2::CENTER_CENTER, day.chars().take(2).collect::<String>(), if k == 6 { semi(11.0) } else { text(11.0) }, if k == 6 { pal.text() } else { pal.muted() });
            }
        }
    }
    at.y + h
}
/// Glow: your newest screenshots of it in a row, as many as fit; each opens in the Album
fn shot_strip(c: &mut Ctl, ui: &mut egui::Ui, i: usize, area: Rect) {
    let h = (area.height() - 26.0).min(132.0);
    if h < 70.0 {
        return;
    }
    let shots = c.app.shots_of(i);
    if shots.is_empty() {
        return;
    }
    let pal = c.app.pal;
    ui.painter().text(area.min + Vec2::new(4.0, 8.0), Align2::LEFT_CENTER, "Your screenshots", semi(14.0), pal.text());
    let w = h * 16.0 / 9.0;
    let n = (((area.width() + 14.0) / (w + 14.0)) as usize).max(1);
    for (k, s) in shots.iter().take(n).enumerate() {
        let r = Rect::from_min_size(area.min + Vec2::new(k as f32 * (w + 14.0), 24.0), Vec2::new(w, h));
        shot_tile(c, ui, &s.file, &s.game, k, r, None);
    }
}
/// one screenshot with a frame, which opens in the Album; `words` go on it
fn shot_tile(c: &mut Ctl, ui: &mut egui::Ui, file: &std::path::Path, game: &str, k: usize, r: Rect, words: Option<&str>) {
    let pal = c.app.pal;
    let key = format!("g:shot{}", k);
    let (clicked, hot) = c.hit(ui, r, &key);
    let t = c.app.album_picture(file, 400);
    let p = &ui.painter().clone();
    kit::drop_shadow(p, r, 14.0, 10.0, 3.0, 0.22);
    p.rect_filled(r, CornerRadius::same(14), mix(pal.bg, pal.ink, 0.2));
    if let Some(t) = t {
        kit::picture(p, &t, r, 14.0, 1.0, Color32::WHITE);
    }
    if let Some(s) = words {
        kit::shade(p, r, 14.0, |_, v| Color32::from_black_alpha((((v - 0.3) / 0.7).clamp(0.0, 1.0) * 170.0) as u8));
        p.text(r.left_bottom() + Vec2::new(16.0, -18.0), Align2::LEFT_CENTER, s, semi(14.0), Color32::WHITE);
    }
    kit::pale_frame(p, &pal, r, 14.0);
    if hot {
        kit::tile_mark(c.app, p, r, 14.0, if c.app.nav.is(&key) { kit::breath(ui) } else { 0.38 });
    }
    if clicked {
        crate::sound::play(crate::sound::Sfx::Open);
        c.app.dialog = Some(Dialog::Album { game: Some(game.to_string()), big: Some(k) });
    }
}
fn game_page(c: &mut Ctl, ui: &mut egui::Ui, body: Rect) {
    let pal = c.app.pal;
    let i = c.app.sel;
    let g = c.app.games[i].clone();
    let left = body.min.x + 60.0;
    let icon_r = Rect::from_min_size(Pos2::new(left, body.min.y + 30.0), Vec2::splat(270.0));
    let glow = c.app.style == "glow";
    // Glow: its wide picture (or your newest screenshot) along the top, going out in mist
    let mut logo = None;
    if glow {
        c.app.load_logo(i);
        logo = c.app.logos.get(&g.id).cloned().flatten();
        let wide = c.app.wide_art(i);
        let shot = c.app.heroes.get(&g.id).map(|h| h.is_none()).unwrap_or(true);
        let p = ui.painter();
        let full = ui.ctx().screen_rect();
        let r = Rect::from_min_size(full.min, Vec2::new(full.width(), full.height() * 0.62));
        let mask = |v: f32| ((0.98 - v) / 0.6).clamp(0.0, 1.0);
        if let Some(t) = wide {
            let a = if pal.light { 0.42 } else { 0.55 } * if shot { 0.6 } else { 1.0 };
            // thinner on the left, where the words are
            kit::picture_fade(p, &t, r, |u, v| mask(v) * a * (0.45 + 0.55 * ((u - 0.3) / 0.3).clamp(0.0, 1.0)));
        } else if let Some(t) = c.app.blurs.get(&g.id) {
            let (ca, cb) = (hex(&g.accent), hex(&g.accent2));
            kit::shade(p, r, 0.0, |u, v| alpha(kit::diag(ca, cb, u, v), (mask(v) * if pal.light { 60.0 } else { 80.0 }) as u8));
            kit::picture_fade(p, t, r, |u, v| mask(v) * (u.min(1.0 - u) / 0.2).min(1.0) * 0.3);
        }
        let rad = kit::tile_radius("glow", icon_r.width());
        kit::drop_shadow(p, icon_r, rad, 26.0, 7.0, if pal.light { 0.26 } else { 0.5 });
        kit::game_face(c.app, p, i, icon_r, rad, 1.0);
        kit::gloss(p, icon_r, rad, 0x28, 0x06, 0.45, 0.0, 0);
        kit::pale_frame(p, &pal, icon_r, rad);
    } else {
        let p = ui.painter();
        for k in 1..8 {
            p.rect_filled(icon_r.expand(k as f32 * 4.0), CornerRadius::same(56 + k * 4), alpha(hex(&g.accent), 6));
        }
        tile_face_on_card(c.app, p, i, icon_r, 56);
    }
    // Start / Install
    let busy = g.is_busy();
    let (label, glyph) = if g.by_store() {
        if g.inst.is_some() { ("Start", G_PLAY) } else { ("Install", G_DOWNLOAD) }
    } else if g.inst.is_none() {
        ("Install", G_DOWNLOAD)
    } else if c.app.playing.as_ref().map(|p| p.g == i).unwrap_or(false) {
        ("Playing", G_PLAY)
    } else {
        ("Start", G_PLAY)
    };
    let start = Rect::from_min_size(Pos2::new(left, icon_r.max.y + 28.0), Vec2::new(270.0, 58.0));
    {
        let (clicked, hot) = c.hit(ui, start, "g:start");
        let p = ui.painter();
        let a = if busy { pal.n(0.3) } else { pal.accent };
        let b = if busy { pal.n(0.3) } else { pal.accent2 };
        if glow {
            kit::drop_shadow(p, start, 29.0, 14.0, 4.0, 0.22);
        }
        kit::shade(p, start, 29.0, |u, _| mix(a, b, u));
        p.rect_stroke(start, CornerRadius::same(29), Stroke::new(3.0_f32, alpha(Color32::WHITE, if hot { 0xFF } else { 0xC0 })), StrokeKind::Inside);
        if glow && hot {
            kit::tile_mark(c.app, p, start, 29.0, if c.app.nav.is("g:start") { kit::breath(ui) } else { 0.38 });
        }
        p.text(start.center() - Vec2::new(28.0, 0.0), Align2::CENTER_CENTER, glyph, icon(17.0), Color32::WHITE);
        p.text(start.center() + Vec2::new(10.0, 0.0), Align2::CENTER_CENTER, label, semi(19.0), Color32::WHITE);
        if clicked && !busy {
            c.app.primary_action(i);
        }
    }
    let row2 = start.max.y + 16.0;
    let up_r = Rect::from_min_size(Pos2::new(left, row2), Vec2::new(124.0, 38.0));
    let can_update = g.state() == State::Update;
    let up_label = match g.state() {
        State::Update => "Update",
        _ if g.inst.is_none() => "Not installed",
        _ if g.by_store() => "By the store",
        _ => "Up to date",
    };
    if pill(c, ui, up_r, "g:update", Some(G_DOWNLOAD), up_label, if can_update { Some(mix(pal.accent2, pal.bg, 0.1)) } else { None }, can_update) {
        c.app.start_queue(vec![i]);
    }
    let wn = Rect::from_min_size(Pos2::new(left + 140.0, row2), Vec2::new(130.0, 38.0));
    if pill(c, ui, wn, "g:notes", Some(G_NOTES), "What's new", None, true) {
        c.app.notes_tab = "notes";
        c.app.notes_lookup(i);
        c.app.go(Page::Notes);
    }
    // the right side: where it's from, its name, and what's installed and out
    let rx = left + 330.0;
    if glow {
        achievements_card(c, ui, i, Rect::from_min_size(Pos2::new(left, row2 + 56.0), Vec2::new(270.0, 76.0)));
    }
    let p = ui.painter();
    let src = if g.source.is_empty() { g.store_name().unwrap_or("").to_uppercase() } else { g.source.clone() };
    p.text(Pos2::new(rx, body.min.y + if logo.is_some() { 34.0 } else { 46.0 }), Align2::LEFT_CENTER, src, semi(if glow { 13.0 } else { 11.5 }), mix(pal.accent, pal.ink, if glow && pal.light { 0.6 } else { 0.15 }));
    let mut cx = rx;
    let mut cy = body.min.y + 124.0;
    if let Some(l) = &logo {
        // its logo for its name
        let z = l.tex.size_vec2();
        let k = (440.0 / z.x).min(100.0 / z.y).min(1.0);
        home_ui::logo_at(p, &pal, l, Rect::from_min_size(Pos2::new(rx, body.min.y + 50.0 + (100.0 - z.y * k) / 2.0), z * k), k, 1.0);
        cy = body.min.y + 166.0;
    } else {
        let tf = if g.name.chars().count() > 28 { black(32.0) } else { black(42.0) };
        if !(glow && pal.light) {
            p.text(Pos2::new(rx + 2.0, body.min.y + 88.0), Align2::LEFT_CENTER, elide(&g.name, 38), tf.clone(), Color32::from_black_alpha(100));
        }
        p.text(Pos2::new(rx, body.min.y + 86.0), Align2::LEFT_CENTER, elide(&g.name, 38), tf, pal.text());
    }
    let inst = g.inst.clone();
    let latest = g.latest.clone();
    if let Some(ins) = &inst {
        cx += chip(p, &pal, Pos2::new(cx, cy), Some("INSTALLED"), &if g.by_store() { ins.version.clone() } else { ins.label() }, None) + 8.0;
    }
    if let Some(l) = latest.as_ref().filter(|_| !g.by_store()) {
        cx += chip(p, &pal, Pos2::new(cx, cy), Some("LATEST"), &l.tag, None) + 8.0;
    }
    let (st, sc) = state_text(c.app, i);
    cx += chip(p, &pal, Pos2::new(cx, cy), None, &st, Some(sc)) + 8.0;
    if inst.is_some() {
        let size = c.app.sizes.get(&g.id).map(|s| gb(s.0)).unwrap_or_else(|| "...".into());
        let free = if g.dir.is_empty() { None } else { crate::win::free_space(&g.dir) };
        let drive: String = g.dir.chars().take(2).collect();
        let v = match free {
            Some(f) => format!("{}  \u{2022}  {} free on {}", size, gb(f), drive),
            None => size,
        };
        chip(p, &pal, Pos2::new(cx, cy), Some("SIZE"), &v, None);
    }
    let mut sub_y = cy + 50.0;
    // play time, the version's subtitle, what it needs
    let played = App::played_seconds(&g);
    let mut facts = vec![];
    if let Some(ins) = &inst {
        if !ins.sub.is_empty() {
            facts.push(ins.sub.clone());
        }
    }
    if played > 0.0 && body.width() < 1100.0 {
        facts.push(format!("Played {}  \u{2022}  last {}", playtime::format(played), playtime::when(App::last_played_any(&g))));
    }
    if g.steam.is_some() {
        if let Some(s) = stores::steam::stats_of(&g) {
            if s.ach_total > 0 && !glow {
                facts.push(format!("Achievements {} / {}", s.achieved, s.ach_total));
            }
        }
    }
    if !facts.is_empty() {
        p.text(Pos2::new(rx + 4.0, sub_y), Align2::LEFT_CENTER, facts.join("     "), if glow { semi(13.5) } else { text(13.0) }, if glow { alpha(pal.text(), 0xDC) } else { pal.muted() });
        sub_y += 24.0;
    }
    // (without words of its own, the card below shows these)
    if inst.is_none() && !g.needs.is_empty() && c.app.about(i).is_some() {
        let r = wrap(p, Pos2::new(rx + 4.0, sub_y - 6.0), &g.needs, text(13.0), pal.muted(), body.max.x - rx - 80.0);
        sub_y = r.max.y + 14.0;
    }
    if c.app.needs_files(i) {
        p.text(Pos2::new(rx + 4.0, sub_y), Align2::LEFT_CENTER, "Your game files aren't there yet: Start says what's missing.", semi(13.0), pal.red());
        sub_y += 24.0;
    }
    // what it's about, and you
    sub_y = about_row(c, ui, i, Pos2::new(rx, sub_y - 8.0), body.max.x - rx - 40.0) + if glow { 10.0 } else { 6.0 };
    // the actions
    let fav = c.app.profiles.is_fav(&g.id);
    let tests = engine::test_versions(&g);
    let mut acts: Vec<(&str, &str, Color32, String)> = vec![];
    if inst.is_some() && !g.dir.is_empty() {
        acts.push(("g:folder", G_FOLDER, hex("#4fa8ff"), "Folder".into()));
    }
    if !g.by_store() && g.saves.is_some() {
        acts.push(("g:backups", G_HISTORY, hex("#a678ff"), "Backups".into()));
    }
    if inst.is_some() {
        acts.push(("g:uninstall", G_DELETE, hex("#e5533d"), "Uninstall".into()));
    }
    acts.push(("g:fav", if fav { G_STAR_ON } else { G_STAR }, if fav { pal.accent2 } else { pal.muted() }, if fav { "Favourite".into() } else { "Add favourite".into() }));
    acts.push(("g:cols", G_LIBRARY, pal.muted(), "Collections".into()));
    acts.push(("g:hide", G_HIDE, pal.muted(), "Hide".into()));
    if g.repo.is_some() && !g.by_store() {
        acts.push(("g:tests", G_TEST, if tests { pal.accent } else { pal.muted() }, format!("Tests: {}", if tests { "On" } else { "Off" })));
        acts.push(("g:versions", G_HISTORY, pal.muted(), "Versions".into()));
    }
    if g.steam.is_some() && !g.languages.is_empty() {
        acts.push(("g:lang", "\u{E775}", pal.muted(), "Language".into()));
    }
    acts.push(("g:pixel", "\u{E790}", hex("#ff6ec7"), "Pixel art".into()));
    acts.push(("g:logo", "\u{E8D2}", hex("#35c9e8"), if stores::own_logo(&g).is_file() { "Remove logo".into() } else { "Logo".into() }));
    // (Glow has a card for them)
    if !glow {
        acts.push(("g:ach", "\u{E9F9}", hex("#ffc94d"), "Achievements".into()));
    }
    if g.online.as_deref() == Some("tailscale") {
        acts.push(("g:online", "\u{E774}", hex("#3fb8a0"), "Online play".into()));
    }
    if !g.by_store() && inst.is_some() {
        acts.push(("g:recheck", G_REFRESH, pal.muted(), "Check again".into()));
    }
    // the in-game menu: the Xbox button, or left to the game (View + Menu then)
    if settings::get("PadMenu") != "off" {
        let left = crate::overlay::guide_left_to(&g);
        acts.push(("g:guide", G_PAD, if left { pal.muted() } else { pal.accent }, if left { "Menu: View+Menu".into() } else { "Menu: Xbox".into() }));
    }
    let (mut tw, th, gap) = if glow { (104.0, 90.0, 12.0) } else { (96.0, 86.0, 16.0) };
    let mut per = (((body.max.x - rx - 40.0) + gap) / (tw + gap)).max(1.0) as usize;
    let mut org = Pos2::new(rx, sub_y + 10.0);
    if glow {
        // on a frosted panel, as Home's games, its tiles as wide as fits
        let panel_w = body.max.x - rx - 40.0;
        let room = panel_w - 32.0;
        per = ((room + gap) / (tw + gap)).max(1.0) as usize;
        // not one left over on a row of its own
        if acts.len() == per + 1 {
            per += 1;
        }
        tw = (room + gap) / per as f32 - gap;
        let rows = acts.len().div_ceil(per) as f32;
        let panel = Rect::from_min_size(Pos2::new(rx, sub_y + 4.0), Vec2::new(panel_w, rows * (th + gap) - gap + 32.0));
        page_panel(c.app, ui.painter(), panel);
        org = panel.min + Vec2::splat(16.0);
        let under = Rect::from_min_max(Pos2::new(rx, panel.max.y + 16.0), Pos2::new(panel.max.x, body.max.y - 14.0));
        if under.height() >= 96.0 {
            shot_strip(c, ui, i, under);
        } else {
            // no room for a row in a small window: the newest one under the achievements
            let side = Rect::from_min_max(Pos2::new(left, row2 + 146.0), Pos2::new(left + 270.0, (body.max.y - 8.0).min(row2 + 298.0)));
            let shots = c.app.shots_of(i);
            if let (Some(s), true) = (shots.first(), side.height() > 56.0) {
                let words = if shots.len() == 1 { "Your screenshot".to_string() } else { format!("Your {} screenshots", shots.len()) };
                shot_tile(c, ui, &s.file, &s.game, 0, side, Some(&words));
            }
        }
    }
    for (k, (key, glyph, col, label)) in acts.into_iter().enumerate() {
        let r = Rect::from_min_size(org + Vec2::new((k % per) as f32 * (tw + gap), (k / per) as f32 * (th + gap)), Vec2::new(tw, th));
        if action_tile(c, ui, r, key, glyph, col, &label) {
            match key {
                "g:folder" => {
                    let _ = crate::win::shell_execute("explorer.exe", Some(&engine::q(&g.dir)), None, false);
                }
                "g:backups" => {
                    let _ = std::fs::create_dir_all(&g.backups);
                    let _ = crate::win::shell_execute("explorer.exe", Some(&engine::q(&g.backups)), None, false);
                }
                "g:uninstall" => c.app.open_uninstall(i),
                "g:fav" => c.app.toggle_favourite(i),
                "g:cols" => c.app.dialog = Some(Dialog::Collections { g: i, new_name: String::new() }),
                "g:hide" => c.app.hide_game(i),
                "g:tests" => c.app.toggle_test_versions(i),
                "g:versions" => c.app.open_versions(i),
                "g:lang" => {
                    stores::steam::open("gameproperties", &g);
                    c.app.set_step(
                        format!("In Steam's Properties for {}: General, then Language ({}). Steam downloads that language's voices and text.", g.name, g.languages.join(", ")),
                        pal.accent,
                    );
                }
                "g:recheck" => c.app.check_all(true),
                "g:guide" => c.app.toggle_guide(i),
                "g:logo" => c.app.choose_logo(i),
                "g:ach" => c.app.open_achievements(i),
                "g:online" => {
                    crate::sound::play(crate::sound::Sfx::Open);
                    crate::tailscale::refresh(std::time::Duration::ZERO);
                    c.app.dialog = Some(Dialog::Online { g: i })
                }
                "g:pixel" => c.app.open_pixel_art(i),
                _ => {}
            }
        }
    }
    // back
    let br = Rect::from_min_size(Pos2::new(body.max.x - 120.0, body.min.y + 26.0), Vec2::new(90.0, 32.0));
    if pill(c, ui, br, "g:back", Some(G_BACK), "Back", None, true) {
        c.app.back();
    }
}

// ---------- What's new and Activity ----------
fn markdown(ui: &mut egui::Ui, pal: &Palette, md: &str) {
    let link = regex::Regex::new(r"\[([^\]]*)\]\([^)]*\)").unwrap();
    let img = regex::Regex::new(r"!\[[^\]]*\]\([^)]*\)").unwrap();
    let html = regex::Regex::new(r"<[^>]+>").unwrap();
    for raw in md.lines() {
        let l = img.replace_all(raw, "");
        let l = link.replace_all(&l, "$1");
        let l = html.replace_all(&l, "");
        let l = l.replace("**", "").replace("__", "").replace('`', "");
        let t = l.trim_end();
        if t.trim().is_empty() {
            ui.add_space(4.0);
        } else if let Some(h) = t.trim_start().strip_prefix('#') {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(h.trim_start_matches('#').trim()).font(semi(16.0)).color(pal.text()));
        } else if let Some(b) = t.trim_start().strip_prefix("- ").or_else(|| t.trim_start().strip_prefix("* ")) {
            let indent = (t.len() - t.trim_start().len()) as f32 * 4.0;
            ui.horizontal_wrapped(|ui| {
                ui.add_space(8.0 + indent);
                ui.label(egui::RichText::new("\u{2022}").color(pal.accent));
                ui.label(egui::RichText::new(b).color(pal.text()));
            });
        } else {
            ui.label(egui::RichText::new(t).color(pal.n(0.85)));
        }
    }
}
fn notes_page(c: &mut Ctl, ui: &mut egui::Ui, body: Rect) {
    let pal = c.app.pal;
    let i = c.app.sel;
    let left = body.min.x + 80.0;
    let tabs = [("notes", "What's new"), ("activity", "Activity")];
    for (k, (id, label)) in tabs.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(left + k as f32 * 130.0, body.min.y + 4.0), Vec2::new(120.0, 32.0));
        let on = c.app.notes_tab == *id;
        if pill(c, ui, r, &format!("n:{}", id), None, label, if on { Some(mix(pal.accent, pal.bg, 0.1)) } else { None }, true) {
            c.app.notes_tab = id;
        }
    }
    let br = Rect::from_min_size(Pos2::new(body.max.x - 120.0, body.min.y + 4.0), Vec2::new(90.0, 32.0));
    if pill(c, ui, br, "n:back", Some(G_BACK), "Back", None, true) {
        c.app.back();
    }
    let area = Rect::from_min_max(Pos2::new(left, body.min.y + 56.0), Pos2::new(body.max.x - 80.0, body.max.y - 10.0));
    page_panel(c.app, ui.painter(), area.expand(16.0));
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(area));
    if c.app.notes_tab == "activity" {
        egui::ScrollArea::vertical().id_salt("activity").stick_to_bottom(true).show(&mut ui2, |ui| {
            ui.set_width(area.width());
            if c.app.activity.is_empty() {
                ui.label(egui::RichText::new("Nothing has happened yet: installs, updates and uninstalls show here as they run.").color(pal.muted()));
            }
            for (t, col) in &c.app.activity {
                ui.label(egui::RichText::new(t).color(*col).font(text(13.0)));
            }
        });
        return;
    }
    let g = c.app.games[i].clone();
    egui::ScrollArea::vertical().id_salt(("notes", i)).show(&mut ui2, |ui| {
        ui.set_width(area.width());
        ui.label(egui::RichText::new(&g.name).font(black(26.0)).color(pal.text()));
        let missed = versions::missed(g.latest.as_ref(), g.inst.as_ref());
        if missed.is_empty() {
            ui.label(egui::RichText::new(if g.state() == State::Checking { "Looking up its releases..." } else { "No release notes yet: they're looked up when the game is checked or installed." }).color(pal.muted()));
        }
        if missed.len() > 1 {
            ui.label(egui::RichText::new(format!("{} releases since yours", missed.len())).color(pal.accent2).font(semi(13.0)));
        }
        for r in missed {
            ui.add_space(10.0);
            let when = r.date.as_deref().and_then(data::parse_time).map(|d| d.format("%B %-d, %Y").to_string()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(&r.tag).font(semi(18.0)).color(pal.accent));
                ui.label(egui::RichText::new(when).color(pal.muted()));
            });
            if let Some(p) = &r.problem {
                ui.label(egui::RichText::new(p).color(pal.red()));
            }
            markdown(ui, &pal, r.notes.as_deref().unwrap_or("(no notes)"));
        }
    });
}

// ---------- Settings ----------
/// the panel a page's text is on: frosted on Glow, as Home's grid
fn page_panel(app: &App, p: &egui::Painter, r: Rect) {
    if app.style == "glow" {
        p.add(kit::bar_shape(&app.pal, r, 28.0));
    } else {
        p.rect_filled(r, CornerRadius::same(20), alpha(app.pal.n(0.12), 0xC8));
    }
}
fn choice_row(c: &mut Ctl, ui: &mut egui::Ui, key: &str, label: &str, desc: &str, values: &[(&str, &str)], default: &str) {
    let pal = c.app.pal;
    let cur = {
        let v = settings::get(key);
        if values.iter().any(|x| x.0 == v) { v } else { default.to_string() }
    };
    ui.add_space(6.0);
    ui.label(egui::RichText::new(label).font(semi(14.0)).color(pal.text()));
    if !desc.is_empty() {
        ui.label(egui::RichText::new(desc).font(text(12.0)).color(pal.muted()));
    }
    ui.horizontal(|ui| {
        for (v, name) in values {
            let w = 28.0 + 7.4 * name.chars().count() as f32;
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::hover());
            let on = cur == *v;
            if pill(c, ui, r, &format!("s:{}:{}", key, v), None, name, if on { Some(mix(pal.accent, pal.bg, 0.1)) } else { None }, true) {
                settings::set(key, v);
                settings::save();
            }
        }
    });
}
fn settings_page(c: &mut Ctl, ui: &mut egui::Ui, body: Rect) {
    let pal = c.app.pal;
    let left = body.min.x + 60.0;
    let tabs = [("general", "General"), ("folders", "Game folders"), ("theme", "Theme"), ("library", "Library"), ("profiles", "Profiles"), ("controller", "Controller"), ("online", "Online"), ("tools", "Switch tools")];
    // each section: its icon on a rounded square of its own colour; the picked one a glowing pill in the style's colours (GlowPanels.cs)
    let style = c.app.style;
    let (pa, pb) = crate::styles::accent_pill(style, pal.teal(), pal.gold());
    let pane = Rect::from_min_size(Pos2::new(left - 10.0, body.min.y), Vec2::new(190.0, tabs.len() as f32 * 54.0 + 80.0));
    let kr = crate::styles::kit_radius(style, 26.0) as u8;
    ui.painter().rect_filled(pane, CornerRadius::same(kr), crate::styles::glass_fill(style, pal.light, 0x10));
    ui.painter().rect_stroke(pane, CornerRadius::same(kr), Stroke::new(1.0_f32, crate::styles::glass_rim(style, pal.light, pal.teal())), StrokeKind::Inside);
    for (k, (id, label)) in tabs.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(left, body.min.y + 10.0 + k as f32 * 54.0), Vec2::new(170.0, 46.0));
        let on = c.app.settings_tab == *id;
        let (clicked, hot) = c.hit(ui, r, &format!("st:{}", id));
        let (glyph, col) = match *id {
            "general" => ("\u{E713}", "#6b7380"),
            "folders" => (G_FOLDER, "#e8a51c"),
            "theme" => (G_PALETTE, "#9b6bff"),
            "library" => (G_LIBRARY, "#ff8a1c"),
            "profiles" => (G_PEOPLE, "#ff6ec7"),
            "controller" => ("\u{E7FC}", "#7b4ce0"),
            "tools" => ("\u{E8AB}", "#e8453c"),
            _ => ("\u{E774}", "#1fa6a0"),
        };
        let p = ui.painter();
        let rad = CornerRadius::same(crate::styles::kit_radius(style, 23.0) as u8);
        if on {
            if style != "console" {
                for e in 1..5 {
                    p.rect_filled(r.expand(e as f32 * 3.0), CornerRadius::same(rad.nw + e * 3), alpha(pa, 10));
                }
            }
            styles_home::round_gradient(p, r, rad.nw as f32, pa, pb, false);
            p.rect_stroke(r, rad, Stroke::new(3.0_f32, pal.bg), StrokeKind::Outside);
        } else if hot {
            p.rect_filled(r, rad, alpha(pal.n(0.3), 0xA0));
        }
        let sq = Rect::from_center_size(Pos2::new(r.min.x + 25.0, r.center().y), Vec2::splat(32.0));
        let cc = hex(col);
        styles_home::round_gradient(p, sq, 10.0, mix(cc, Color32::WHITE, 0.25), cc, true);
        p.text(sq.center(), Align2::CENTER_CENTER, glyph, icon(15.0), Color32::WHITE);
        p.text(Pos2::new(sq.max.x + 12.0, r.center().y), Align2::LEFT_CENTER, *label, if on { semi(14.5) } else { text(14.5) }, if on { Color32::WHITE } else { pal.text() });
        if hot && !on {
            ring(p, r, rad.nw, pal.accent);
        }
        if clicked {
            c.app.settings_tab = id;
        }
    }
    let br = Rect::from_min_size(Pos2::new(left + 40.0, body.min.y + 10.0 + tabs.len() as f32 * 54.0 + 20.0), Vec2::new(90.0, 32.0));
    if pill(c, ui, br, "st:back", Some(G_BACK), "Back", None, true) {
        settings::save();
        c.app.back();
    }
    let area = Rect::from_min_max(Pos2::new(left + 220.0, body.min.y + 10.0), Pos2::new(body.max.x - 70.0, body.max.y - 10.0));
    page_panel(c.app, ui.painter(), area.expand(14.0));
    let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(area));
    let tab = c.app.settings_tab;
    egui::ScrollArea::vertical().id_salt(("settings", tab)).show(&mut ui2, |ui| {
        ui.set_width(area.width() - 16.0);
        match tab {
            "tools" => {
                // XCI to NSP (xci.rs)
                ui.label(egui::RichText::new("XCI TO NSP").font(semi(10.5)).color(pal.teal()));
                ui.label(egui::RichText::new("Turn a game card dump (.xci) into a package (.nsp), for emulators or tools that only take NSPs. No keys needed: the game's files are copied over unchanged and checked. The .nsp goes next to the .xci, with the same name; the .xci stays.").font(text(12.0)).color(pal.muted()));
                ui.add_space(8.0);
                let running = crate::xci::running();
                ui.horizontal(|ui| {
                    if dbutton(c.app, ui, "st:xci", "Choose XCI files...", true, !running) && !running {
                        let mut d = rfd::FileDialog::new().set_title("Choose the XCI files to turn into NSPs").add_filter("Switch game card dumps", &["xci"]).add_filter("All files", &["*"]);
                        if let Some(sd) = start_dir(&crate::data::roms::get("_xci").unwrap_or_default()) {
                            d = d.set_directory(sd);
                        }
                        if let Some(l) = d.pick_files() {
                            if let Some(f) = l.first() {
                                crate::data::roms::set("_xci", &f.to_string_lossy());
                            }
                            crate::xci::convert_all(l);
                        }
                    }
                    if running && dbutton(c.app, ui, "st:xci-stop", "Stop", false, true) {
                        crate::xci::stop();
                    }
                });
                let (st, tone) = {
                    let j = crate::xci::JOB.lock().unwrap_or_else(|e| e.into_inner());
                    (j.status.clone(), j.tone)
                };
                if !st.is_empty() {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(st).font(text(12.5)).color(match tone {
                        1 => pal.teal(),
                        2 => pal.gold(),
                        3 => pal.red(),
                        _ => pal.text(),
                    }));
                }
                if running {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                }
            }
            "general" => {
                choice_row(c, ui, "OnPlay", "When a game starts", "Close the launcher, keep it open, or wait in the tray (by the clock) and come back when the game closes.", &[("close", "Close"), ("stay", "Stay open"), ("tray", "Wait in the tray")], &jobs_on_play());
                choice_row(c, ui, "PadMenu", "In-game menu", "The Xbox, PS or Home button (or View and Menu together) opens a menu over the game: resume, go to the launcher, or close the game. Needs the launcher to stay open or wait in the tray.", &[("on", "On"), ("off", "Off")], "on");
                choice_row(c, ui, "GameScreen", "Game windows", "A game that opens on another screen in its first two minutes is moved to the launcher's screen.", &[("on", "Move here"), ("off", "Leave")], "on");
                {
                    let br = crate::browser::installed();
                    if br.len() > 1 {
                        let opts: Vec<(&str, &str)> = br.iter().map(|b| (b.0, b.1)).collect();
                        choice_row(c, ui, "Browser", "Browser", "Where the Browser card's shortcuts open. The controller works it like a mouse and keyboard.", &opts, br[0].0);
                    }
                }
                choice_row(c, ui, "Motion", "Motion", "The bigger moments in motion: a game opening up as it starts, Home's tiles coming up one after another, the picked tile's slow zoom. Reduced keeps things still.", &[("normal", "Full"), ("reduced", "Reduced")], "normal");
                choice_row(c, ui, "TilePreviews", "Tile previews", "The picked tile's picture slowly zooms in and out.", &[("on", "On"), ("off", "Off")], "on");
                choice_row(c, ui, "HomeFolders", "Home folders", "Home's row in folders, one per console (GBA, NDS, Switch...). The favourites stay on their own before them. Not in the Channels and Cinema styles.", &[("on", "On"), ("off", "Off")], "off");
                ui.add_space(10.0);
                ui.label(egui::RichText::new("SOUND AND MUSIC").font(semi(10.5)).color(pal.teal()));
                choice_row(c, ui, "SoundVolume", "Sounds", "The little sounds as you move and pick.", &[("0", "Off"), ("25", "Quiet"), ("50", "Normal"), ("75", "Loud"), ("100", "Loudest")], "50");
                crate::sound::load_volume();
                choice_row(c, ui, "HomeMusicOn", "Home music", "A tune of the launcher's own on Home, made for each style. It waits while a game runs or the launcher is in the background.", &[("on", "On"), ("off", "Off")], if crate::music::music_on() { "on" } else { "off" });
                choice_row(c, ui, "HomeMusicVolume", "Music volume", "", &[("20", "20%"), ("40", "40%"), ("50", "50%"), ("70", "70%"), ("100", "100%")], "50");
                if c.app.style == "console" {
                    choice_row(c, ui, "HomeMusic", "Tune", "By theme: calm with a dark theme, bright with a light one.", &[("theme", "By theme"), ("calm", "Calm"), ("bright", "Bright")], "theme");
                }
                choice_row(c, ui, "GameMusic", "Music on game pages", "A game's page plays a tune of its own, made for it by the launcher. Or your own: put a music file named after the game in the music folder next to the launcher (music\\totk.mp3).", &[("on", "On"), ("off", "Off")], "on");
                ui.add_space(10.0);
                ui.label(egui::RichText::new("AROUND THE GAMES").font(semi(10.5)).color(pal.teal()));
                choice_row(c, ui, "Seasons", "Seasons on Home", "Snow in winter, blossom in spring, fireflies in summer, leaves in autumn, confetti at New Year; a sleigh bell in the sounds in December.", &[("on", "On"), ("off", "Off")], "on");
                choice_row(c, ui, "BreakAfter", "Break reminder", "A gentle note in the corner of the screen after this long playing, and again each time that much more has passed.", &[("off", "Off"), ("30", "30 min"), ("60", "1 h"), ("90", "1 h 30"), ("120", "2 h")], "off");
                choice_row(c, ui, "Screensaver", "Screensaver", "After this long untouched on Home, the screen dims to a clock. Any button wakes it.", &[("off", "Off"), ("3", "3 min"), ("5", "5 min"), ("10", "10 min")], "5");
                choice_row(c, ui, "SaverPictures", "Screensaver shows", "Your screenshots from the Album, one after another (the lights when there are none yet), or the drifting lights.", &[("on", "Your screenshots"), ("off", "Lights")], "on");
                ui.add_space(10.0);
                ui.label(egui::RichText::new("UPDATES AND STORES").font(semi(10.5)).color(pal.teal()));
                choice_row(c, ui, "AutoCheck", "Check for updates", "Every three hours while the launcher is open, and when it starts.", &[("on", "On"), ("off", "Off")], "on");
                choice_row(c, ui, "AskWho", "Ask who's playing", "With more than one profile: ask before a game starts, so each player has their own saves.", &[("game", "Before a game"), ("start", "When the launcher opens"), ("never", "Never")], "game");
                choice_row(c, ui, "SteamLibrary", "Steam games", "Every game in your Steam library, only the installed ones, or only games.json's. Takes effect at the next start.", &[("library", "Whole library"), ("installed", "Installed"), ("listed", "Listed only")], "library");
                choice_row(c, ui, "OtherStores", "Other stores", "Epic Games and GOG. Takes effect at the next start.", &[("on", "On"), ("off", "Off")], "on");
                choice_row(c, ui, "StoreAutoHide", "Store library games", "Hidden until you show them (Library), or all shown.", &[("auto", "Hidden until shown"), ("show", "Show all")], "auto");
                choice_row(c, ui, "StoreWindows", "Store windows", "Steam, Epic and GOG pop up when a game starts through them: minimise them for the first 30 seconds.", &[("hide", "Hide"), ("leave", "Leave")], "hide");
                ui.add_space(12.0);
                ui.label(egui::RichText::new("GitHub token").font(semi(14.0)));
                ui.label(egui::RichText::new("Raises GitHub's limit of 60 checks an hour. It only ever goes to GitHub.").font(text(12.0)).color(pal.muted()));
                let has = !settings::get("GitHubToken").is_empty();
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut c.app.token_edit).password(true).hint_text(if has { "A token is saved (type to replace it)" } else { "Paste a token" }).desired_width(320.0));
                    if ui.button("Save").clicked() && !c.app.token_edit.trim().is_empty() {
                        settings::set("GitHubToken", c.app.token_edit.trim());
                        settings::save();
                        c.app.token_edit.clear();
                        c.app.token_info = None;
                    }
                    if has && ui.button("Remove").clicked() {
                        settings::set("GitHubToken", "");
                        settings::save();
                        c.app.token_info = None;
                    }
                    if has && ui.button("Test").clicked() {
                        let (tx, t) = (c.app.tx.clone(), settings::get("GitHubToken"));
                        std::thread::spawn(move || {
                            let _ = tx.send(crate::app::Msg::Token(engine::token_limit(&t)));
                        });
                    }
                });
                match &c.app.token_info {
                    Some(Ok(Some(s))) => {
                        let (lim, rem) = s.split_once('|').unwrap_or((s, ""));
                        ui.label(egui::RichText::new(format!("GitHub takes it: {} checks an hour, {} left.", lim, rem)).color(pal.accent));
                    }
                    Some(Ok(None)) => {
                        ui.label(egui::RichText::new("GitHub refuses this token: it's wrong or has expired.").color(pal.red()));
                    }
                    Some(Err(e)) => {
                        ui.label(egui::RichText::new(e).color(pal.red()));
                    }
                    None => {}
                }
                // the launcher's own version
                ui.add_space(14.0);
                ui.label(egui::RichText::new(format!("Cove {}", crate::online::LAUNCHER_VERSION)).font(semi(14.0)));
                let newer = c.app.launcher.as_ref().filter(|l| crate::online::launcher_newer(&l.0)).cloned();
                let status = if c.app.launcher_checking {
                    "Checking for a newer launcher...".to_string()
                } else if let Some(s) = crate::selfupdate::says() {
                    s
                } else if let Some(l) = &newer {
                    if crate::selfupdate::installed() {
                        format!("{} is out. Update now installs it and opens Cove again; your settings, profiles and saves are kept.", l.0)
                    } else {
                        format!("{} is out. This copy wasn't installed with the installer: get it from the release page.", l.0)
                    }
                } else if c.app.launcher.is_some() {
                    "This is the newest version.".to_string()
                } else {
                    "Checks for a newer launcher when it starts.".to_string()
                };
                ui.label(egui::RichText::new(status).font(text(12.0)).color(if newer.is_some() { pal.gold() } else { pal.muted() }));
                ui.horizontal(|ui| {
                    if ui.button("Check").clicked() {
                        c.app.check_launcher(true);
                    }
                    if let Some(l) = &newer {
                        if !l.1.is_empty() && ui.button("What's new").clicked() {
                            c.app.launcher_notes = !c.app.launcher_notes;
                        }
                        if let (Some(s), true) = (&l.3, crate::selfupdate::installed()) {
                            if ui.add_enabled(!crate::selfupdate::busy(), egui::Button::new("Update now")).clicked() {
                                if c.app.running || c.app.playing.is_some() {
                                    c.app.set_step("Cove updates itself once your game is closed and the game updates are done.", pal.gold());
                                } else {
                                    crate::selfupdate::start(s.clone(), ui.ctx().clone());
                                }
                            }
                        }
                        if ui.button("Release page").clicked() {
                            crate::stores::open(&l.2);
                        }
                    }
                });
                if let (Some(l), true) = (&newer, c.app.launcher_notes) {
                    ui.label(egui::RichText::new(crate::online::plain_notes(&l.1)).font(text(12.0)));
                }
                choice_row(c, ui, "StartAnim", "Start-up animation", "The logo, a ring of light and a chime as the launcher opens.", &[("on", "On"), ("off", "Off")], "on");
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui.button("Check for updates now").clicked() {
                        c.app.check_all(true);
                    }
                    if ui.button("Open the launcher's folder").clicked() {
                        let _ = crate::win::shell_execute("explorer.exe", Some(&engine::q(&data::paths().root.to_string_lossy())), None, false);
                    }
                    if ui.button(if c.app.fullscreen { "Leave full screen" } else { "Full screen" }).clicked() {
                        c.app.toggle_fullscreen(ui.ctx());
                    }
                });
                if let Some(t) = c.app.last_check {
                    ui.label(egui::RichText::new(format!("Checked {}", t.format("%H:%M"))).color(pal.muted()));
                }
            }
            "online" => online_ui::settings_online(c, ui),
            "folders" => {
                ui.label(egui::RichText::new("Where each game is installed. Changing a folder doesn't move the game.").color(pal.muted()));
                ui.add_space(8.0);
                let mut keys: Vec<(String, String)> = c.app.games.iter().filter(|g| g.settings_key.is_some() && !g.by_store()).map(|g| (g.settings_key.clone().unwrap(), g.settings_label.clone())).collect();
                keys.dedup_by(|a, b| a.0 == b.0);
                keys.insert(0, ("TotkUpdaterDir".into(), "TotK Updater".into()));
                let mut changed = false;
                egui::Grid::new("folders").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (key, label) in keys {
                        ui.label(egui::RichText::new(elide(&label, 30)).font(semi(13.0)));
                        let mut v = settings::get(&key);
                        if ui.add(egui::TextEdit::singleline(&mut v).desired_width(area.width() - 340.0)).changed() {
                            settings::set(&key, &v);
                            changed = true;
                        }
                        if ui.button("Browse").clicked() {
                            let mut d = rfd::FileDialog::new().set_title(format!("Where {} is", label));
                            if std::path::Path::new(&v).is_dir() {
                                d = d.set_directory(&v);
                            }
                            if let Some(p) = d.pick_folder() {
                                settings::set(&key, &p.to_string_lossy());
                                changed = true;
                            }
                        }
                        ui.end_row();
                    }
                });
                if changed {
                    settings::save();
                    c.app.apply_settings();
                    c.app.check_all(false);
                }
            }
            "theme" => {
                // the style cards: a tiny drawing of each home screen
                ui.label(egui::RichText::new("LAUNCHER STYLE").font(semi(10.5)).color(pal.teal()));
                ui.add_space(6.0);
                let mut pick_style = None;
                let (row, _) = ui.allocate_exact_size(Vec2::new(area.width() - 20.0, 104.0), Sense::hover());
                let cw = (row.width() - 30.0) / 4.0;
                for (k, (id, name, desc)) in crate::styles::ALL.iter().enumerate() {
                    let r = Rect::from_min_size(row.min + Vec2::new(k as f32 * (cw + 10.0), 0.0), Vec2::new(cw, 100.0));
                    let key = format!("st:{}", id);
                    let (clicked, hot) = c.hit(ui, r, &key);
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(10), hex("#0D1215"));
                    if c.app.style == *id {
                        p.rect_stroke(r, CornerRadius::same(12), Stroke::new(2.0_f32, pal.text()), StrokeKind::Outside);
                    }
                    if hot {
                        ring(p, r, 12, pal.accent);
                    }
                    p.text(r.min + Vec2::new(12.0, 14.0), Align2::LEFT_CENTER, *name, semi(13.0), Color32::WHITE);
                    let m = Rect::from_center_size(r.center() + Vec2::new(0.0, 10.0), Vec2::new(150.0, 60.0));
                    let bx = |x: f32, y: f32, w: f32, h: f32, rad: u8, col: &str| p.rect_filled(Rect::from_min_size(m.min + Vec2::new(x, y), Vec2::new(w, h)), CornerRadius::same(rad), hex(col));
                    let teal = "#3FB8A0";
                    match *id {
                        "console" => {
                            for i in 0..4 {
                                bx(4.0 + i as f32 * 37.0, 6.0, 33.0, 33.0, 2, if i == 0 { teal } else { "#33424D" });
                            }
                            for i in 0..4 {
                                bx(45.0 + i as f32 * 16.0, 46.0, 11.0, 11.0, 6, "#5F717C");
                            }
                        }
                        "glow" => {
                            bx(0.0, 0.0, 150.0, 60.0, 8, "#11181D");
                            for i in 0..4 {
                                bx(8.0 + i as f32 * 35.0, 8.0, 29.0, 29.0, 8, if i == 0 { teal } else { "#5F717C" });
                            }
                            bx(42.0, 45.0, 66.0, 12.0, 6, "#33424D");
                        }
                        "channels" => {
                            for cc in 0..4 {
                                for rr in 0..3 {
                                    bx(6.0 + cc as f32 * 36.0, 2.0 + rr as f32 * 19.0, 32.0, 16.0, 5, if cc == 0 && rr == 0 { teal } else { "#A9B6BE" });
                                }
                            }
                        }
                        _ => {
                            bx(0.0, 0.0, 150.0, 34.0, 4, "#26333C");
                            for i in 0..3 {
                                bx(6.0 + i as f32 * 48.0, 38.0, 44.0, 22.0, 4, if i == 0 { "#E8E6DF" } else { "#5F717C" });
                            }
                        }
                    }
                    if hot {
                        ui.painter().text(Pos2::new(row.min.x, row.max.y + 4.0), Align2::LEFT_TOP, *desc, text(12.0), pal.muted());
                    }
                    if clicked {
                        pick_style = Some(*id);
                    }
                }
                if let Some(id) = pick_style {
                    c.app.set_style(id, ui.ctx());
                }
                ui.add_space(26.0);
                ui.label(egui::RichText::new("THEME").font(semi(10.5)).color(pal.teal()));
                ui.add_space(6.0);
                let mut pick = None;
                let style = c.app.style;
                for t in theme::ALL.iter().filter(|t| t.style == style) {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(area.width() - 20.0, 54.0), Sense::hover());
                    let key = format!("th:{}", t.id);
                    let (clicked, hot) = c.hit(ui, r, &key);
                    let p = ui.painter();
                    let on = c.app.theme_id == t.id;
                    p.rect_filled(r, CornerRadius::same(14), if hot || on { alpha(pal.n(0.28), 0xC0) } else { alpha(pal.n(0.18), 0x80) });
                    let sw = Rect::from_min_size(r.min + Vec2::new(12.0, 11.0), Vec2::new(56.0, 32.0));
                    p.rect_filled(sw, CornerRadius::same(8), hex(t.bg));
                    p.circle_filled(sw.center() - Vec2::new(10.0, 0.0), 7.0, hex(t.accent));
                    p.circle_filled(sw.center() + Vec2::new(10.0, 0.0), 7.0, hex(t.accent2));
                    p.text(r.min + Vec2::new(84.0, 18.0), Align2::LEFT_CENTER, t.name, semi(14.0), pal.text());
                    p.text(r.min + Vec2::new(84.0, 37.0), Align2::LEFT_CENTER, t.desc, text(12.0), pal.muted());
                    if on {
                        p.text(r.right_center() - Vec2::new(20.0, 0.0), Align2::RIGHT_CENTER, "\u{E73E}", icon(16.0), pal.accent);
                    }
                    if c.app.nav.is(&key) {
                        ring(p, r, 14, pal.accent);
                    }
                    if clicked {
                        pick = Some(t.id);
                    }
                }
                if let Some(id) = pick {
                    c.app.set_theme(id, ui.ctx());
                }
            }
            "library" => {
                ui.label(egui::RichText::new("Hidden games. Nothing is uninstalled by hiding.").color(pal.muted()));
                ui.add_space(6.0);
                let hidden: Vec<usize> = (0..c.app.games.len()).filter(|&i| c.app.games[i].hidden).collect();
                if hidden.is_empty() {
                    ui.label("No hidden games.");
                }
                let mut show = vec![];
                for i in hidden.iter().copied().take(400) {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&c.app.games[i].name).font(semi(13.0)));
                        ui.label(egui::RichText::new(c.app.games[i].store_name().unwrap_or("")).color(pal.muted()));
                        if ui.button("Show").clicked() {
                            show.push(i);
                        }
                    });
                }
                if hidden.len() > 1 && ui.button("Show all").clicked() {
                    show = hidden.clone();
                }
                if !show.is_empty() {
                    for i in show {
                        c.app.games[i].hidden = false;
                    }
                    c.app.save_hidden();
                }
            }
            "profiles" => {
                ui.label(egui::RichText::new("Each profile has its own saves, favourites, collections and play time.").color(pal.muted()));
                ui.add_space(8.0);
                let n = c.app.profiles.all.len();
                let mut act = None;
                for k in 0..n {
                    let name = c.app.profiles.display_name(k);
                    let cur = c.app.profiles.current == k;
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        let p = ui.painter().clone();
                        profile_ui::profile_picture(c.app, ui.ctx(), &p, k, r.center(), 17.0);
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(name.clone()).font(semi(15.0)).color(if cur { pal.accent } else { pal.text() }));
                        let pt = playtime_total_of(c.app, k);
                        if pt > 0.0 {
                            ui.label(egui::RichText::new(playtime::format(pt)).color(pal.muted()));
                        }
                        if !cur && ui.button("Switch to").clicked() {
                            act = Some(("switch", k));
                        }
                        if cur && ui.button("Rename").clicked() {
                            act = Some(("rename", k));
                        }
                        if cur && ui.button("Picture and frame").clicked() {
                            act = Some(("personalise", k));
                        }
                        if cur && ui.button(if c.app.profiles.cur().character.is_empty() { "Make a character" } else { "Edit the character" }).clicked() {
                            act = Some(("creator", k));
                        }
                        if n > 1 && ui.button("Remove").clicked() {
                            act = Some(("remove", k));
                        }
                    });
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Add a profile").clicked() {
                        act = Some(("add", 0));
                    }
                    if ui.button("Play as Guest").clicked() {
                        act = Some(("guest", 0));
                    }
                    if ui.button("Characters").on_hover_text("Everyone's characters on their square").clicked() {
                        act = Some(("plaza", 0));
                    }
                });
                if c.app.profiles.is_guest() {
                    ui.label(egui::RichText::new("Playing as Guest: play time and favourites are forgotten.").color(pal.accent2));
                }
                match act {
                    Some(("switch", k)) => c.app.profiles.switch(k),
                    Some(("rename", _)) => {
                        let name = c.app.profiles.cur().name.clone();
                        c.app.dialog = Some(Dialog::Rename { name })
                    }
                    Some(("personalise", _)) => c.app.dialog = Some(Dialog::Personalise),
                    Some(("plaza", _)) => {
                        let ctx = ui.ctx().clone();
                        c.app.open_plaza(&ctx);
                    }
                    Some(("creator", _)) => {
                        let ctx = ui.ctx().clone();
                        c.app.open_creator(&ctx);
                    }
                    Some(("remove", k)) => c.app.profiles.remove(k),
                    Some(("add", _)) => {
                        let k = c.app.profiles.add();
                        c.app.profiles.switch(k);
                        c.app.dialog = Some(Dialog::Rename { name: String::new() });
                    }
                    Some(("guest", _)) => c.app.profiles.switch(crate::profiles::GUEST),
                    _ => {}
                }
            }
            "controller" => {
                let name = c.app.pad_name.clone();
                ui.label(egui::RichText::new(match &name {
                    Some(n) => format!("Connected: {}", n),
                    None => "No controller found. Xbox, PlayStation and Switch Pro controllers work when Windows sees them.".into(),
                }).font(semi(14.0)).color(if name.is_some() { pal.accent } else { pal.muted() }));
                ui.add_space(6.0);
                for (b, what) in [("A", "Pick, start a game"), ("B", "Back"), ("X", "Update the game"), ("Y", "Game page"), ("LB", "Profiles"), ("RB", "Favourite"), ("LS (press)", "Sort (All games)"), ("RS (press)", "All games"), ("Menu", "Settings"), ("View", "Full screen"), ("D-pad / stick", "Move around")] {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(b).font(semi(13.0)).color(pal.accent2));
                        ui.label(what);
                    });
                }
                choice_row(c, ui, "PadRepeat", "Moving when held", "How fast the selection keeps moving while a direction is held.", &[("slow", "Slow"), ("normal", "Normal"), ("fast", "Fast")], "normal");
                choice_row(c, ui, "PadScummVm", "ScummVM games", "Turn on the controller in games that run in ScummVM each time they start.", &[("on", "On"), ("off", "Off")], "on");
                ui.label(egui::RichText::new("The keyboard works too: arrows move, Enter picks, Esc goes back, F11 is full screen, F5 checks for updates.").color(pal.muted()));
                ui.add_space(10.0);
                padtest_ui::pad_test(ui, &pal);
            }
            _ => {}
        }
    });
}
fn jobs_on_play() -> String {
    App::on_play_mode()
}
fn playtime_total_of(app: &App, k: usize) -> f64 {
    let f = app.profiles.playtime_file(k);
    crate::json::read_file(&f).map(|d| d.values().map(|v| crate::json::num(v.as_object(), "total")).sum()).unwrap_or(0.0)
}

// ---------- dialogs ----------
static DIM_CLICKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn card<R>(ctx: &egui::Context, pal: &Palette, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<R> {
    let screen = ctx.content_rect();
    // the dim behind the dialog: under it (a click on a layer brings that layer to the front, so the dim must not
    // share the dialog's layer), and a click on it closes the dialog, like B
    egui::Area::new(egui::Id::new("dim")).order(egui::Order::Middle).fixed_pos(screen.min).show(ctx, |ui| {
        let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
        ui.painter().rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(170));
        if resp.clicked() || resp.secondary_clicked() {
            DIM_CLICKED.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
    egui::Window::new("dialog")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        // as wide as asked, as tall as what's inside (up to the window's height); a fixed height of 0 squeezed
        // every scrolling part inside a dialog down to its 64-pixel minimum
        .min_width(width)
        .max_width(width)
        .max_height(screen.height() - 48.0)
        .auto_sized()
        .frame(egui::Frame::NONE.fill(pal.n(0.08)).stroke(Stroke::new(1.0_f32, pal.n(0.2))).corner_radius(CornerRadius::same(18)).inner_margin(egui::Margin::same(26)))
        .show(ctx, |ui| add(ui))
        .and_then(|r| r.inner)
}
fn dbutton(app: &mut App, ui: &mut egui::Ui, key: &str, label: &str, primary: bool, enabled: bool) -> bool {
    let w = 34.0 + 7.6 * label.chars().count() as f32;
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 36.0), Sense::hover());
    let pal = app.pal;
    let mut c = Ctl { app };
    pill(&mut c, ui, r, key, None, label, if primary { Some(mix(pal.accent, pal.bg, 0.1)) } else { None }, enabled)
}

fn dialogs(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    let Some(d) = app.dialog.take() else { return };
    let mut keep: Option<Dialog> = None;
    match d {
        Dialog::Menu => styles_home::menu(app, ctx, &mut keep),
        Dialog::Mail { open } => online_ui::mail(app, ctx, open, &mut keep),
        Dialog::Board { day, note } => online_ui::board_page(app, ctx, day, note, &mut keep),
        Dialog::Friends { remove_ask } => social_ui::friends_page(app, ctx, remove_ask, &mut keep),
        Dialog::News => online_ui::news(app, ctx, &mut keep),
        Dialog::Personalise => profile_ui::personalise(app, ctx, &mut keep),
        Dialog::FlipBooks => flip_ui::flip_books(app, ctx, &mut keep),
        Dialog::Controllers => padtest_ui::controllers(app, ctx, &mut keep),
        Dialog::System => system_ui::system_page(app, ctx, &mut keep),
        Dialog::Drop { which, at } => drop_menu(app, ctx, which, at, &mut keep),
        Dialog::Storage { ask } => system_ui::storage(app, ctx, ask, &mut keep),
        Dialog::Streaming => system_ui::streaming(app, ctx, &mut keep),
        Dialog::Online { g } => system_ui::online(app, ctx, g, &mut keep),
        Dialog::Browser { idx } => system_ui::browser_card(app, ctx, idx, &mut keep),
        Dialog::Ask { what, value } => system_ui::ask(app, ctx, what, value, &mut keep),
        Dialog::Achievements { g } => social_ui::achievements(app, ctx, g, &mut keep),
        Dialog::Power { mut armed } => {
            const CHOICES: [(&str, &str); 4] = [("\u{E8BB}", "Close the launcher"), ("\u{E708}", "Sleep"), ("\u{E777}", "Restart"), ("\u{E7E8}", "Shut down")];
            let playing = app.playing.as_ref().map(|p| app.games[p.g].name.clone());
            let r = card(ctx, &pal, 420.0, |ui| {
                ui.label(egui::RichText::new("POWER").font(semi(10.5)).color(pal.teal()));
                ui.add_space(10.0);
                let mut out = None;
                for (k, (g, label)) in CHOICES.iter().enumerate() {
                    let text = if armed == Some(k) { format!("Press again to {}", label.to_lowercase()) } else { label.to_string() };
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(368.0, 54.0), Sense::hover());
                    let mut c = Ctl { app: &mut *app };
                    let (clicked, hot) = c.hit(ui, rect, &format!("d:pw:{}", k));
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(12), if hot { pal.teal() } else { pal.n(0.14) });
                    let fg = if hot { if pal.light { Color32::WHITE } else { hex("#0A0E11") } } else { pal.text() };
                    p.text(rect.left_center() + Vec2::new(22.0, 0.0), Align2::LEFT_CENTER, *g, icon(18.0), fg);
                    p.text(rect.left_center() + Vec2::new(56.0, 0.0), Align2::LEFT_CENTER, text, semi(16.0), fg);
                    if clicked {
                        out = Some(k);
                    }
                    ui.add_space(10.0);
                }
                if let Some(a) = armed {
                    let note = if a == 1 { "The PC goes to sleep; anything open stays as it is.".to_string() } else if let Some(n) = &playing { format!("{} is still running: it closes without saving.", n) } else { "Everything open closes.".to_string() };
                    ui.label(egui::RichText::new(note).size(12.0).color(pal.muted()));
                }
                out
            })
            .flatten();
            match r {
                Some(0) => {
                    crate::sound::play(crate::sound::Sfx::Back);
                    app.quit = true;
                }
                Some(k) if armed != Some(k) => {
                    armed = Some(k);
                    crate::sound::play(crate::sound::Sfx::Bump);
                    keep = Some(Dialog::Power { armed });
                }
                Some(k) => {
                    crate::sound::play(crate::sound::Sfx::Back);
                    if k == 1 {
                        unsafe {
                            windows_sys::Win32::System::Power::SetSuspendState(0, 0, 0);
                        }
                    } else {
                        let _ = crate::win::shell_execute("shutdown", Some(if k == 2 { "/r /t 0" } else { "/s /t 0" }), None, true);
                    }
                }
                None => keep = Some(Dialog::Power { armed }),
            }
        }
        Dialog::Album { mut game, mut big } => {
            crate::album::know(&app.games);
            let all = crate::album::recent();
            let mut games: Vec<String> = vec![];
            for s in all.iter() {
                if !games.contains(&s.game) {
                    games.push(s.game.clone());
                }
            }
            let shots: Vec<crate::album::Shot> = all.iter().filter(|s| game.as_ref().map(|g| &s.game == g).unwrap_or(true)).cloned().collect();
            let mut close = false;
            card(ctx, &pal, 960.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("ALBUM").font(semi(10.5)).color(pal.teal()));
                    right_row(ui, |ui| {
                        if dbutton(app, ui, "d:al:close", "Close", false, true) {
                            close = true;
                        }
                        if dbutton(app, ui, "d:al:folder", "Open folder", false, true) {
                            let d = crate::album::dir();
                            let _ = std::fs::create_dir_all(&d);
                            let _ = crate::win::shell_execute(&d.to_string_lossy(), None, None, false);
                        }
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let names: Vec<Option<String>> = std::iter::once(None).chain(games.iter().cloned().map(Some)).collect();
                    for (k, n) in names.iter().enumerate() {
                        let count = all.iter().filter(|s| n.as_ref().map(|g| &s.game == g).unwrap_or(true)).count();
                        let label = format!("{}  {}", n.clone().unwrap_or_else(|| "All".into()), count);
                        if dbutton(app, ui, &format!("d:al:g{}", k), &label, *n == game, true) {
                            game = n.clone();
                            big = None;
                            crate::sound::play(crate::sound::Sfx::Move);
                        }
                    }
                });
                ui.add_space(12.0);
                let (area, _) = ui.allocate_exact_size(Vec2::new(908.0, 480.0), Sense::hover());
                if let Some(b) = big.filter(|b| *b < shots.len()) {
                    let p = ui.painter();
                    p.rect_filled(area, CornerRadius::same(10), hex("#05080A"));
                    let s = &shots[b];
                    let inner = Rect::from_min_max(area.min + Vec2::splat(10.0), area.max - Vec2::new(10.0, 34.0));
                    if let Some(tex) = app.album_picture(&s.file, 1600) {
                        let sz = tex.size_vec2();
                        let k = (inner.width() / sz.x).min(inner.height() / sz.y);
                        p.image(tex.id(), Rect::from_center_size(inner.center(), sz * k), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                    }
                    let when: chrono::DateTime<chrono::Local> = s.time.into();
                    p.text(Pos2::new(area.center().x, area.max.y - 18.0), Align2::CENTER_CENTER, format!("{}  \u{2022}  {}  \u{2022}  {} of {}", s.game, when.format("%-d %B %Y, %H:%M"), b + 1, shots.len()), text(12.5), pal.muted());
                    let mut c = Ctl { app: &mut *app };
                    if c.hit(ui, area, "d:al:big").0 {
                        big = None;
                    }
                    let (l, r) = ui.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
                    if l && b > 0 {
                        big = Some(b - 1);
                    } else if r && b + 1 < shots.len() {
                        big = Some(b + 1);
                    }
                } else if shots.is_empty() {
                    ui.painter().text(area.left_top() + Vec2::new(4.0, 4.0), Align2::LEFT_TOP, "No screenshots yet. While playing, open the in-game menu (the Xbox / PS / Home button) and pick Take a screenshot.", text(14.0), pal.muted());
                } else {
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                    egui::ScrollArea::vertical().id_salt("album").show(&mut child, |ui| {
                        let (w, h, gap) = (214.0, 121.0, 12.0);
                        let rows = shots.len().div_ceil(4);
                        let (all_r, _) = ui.allocate_exact_size(Vec2::new(908.0, rows as f32 * (h + gap)), Sense::hover());
                        for (k, s) in shots.iter().enumerate() {
                            let r = Rect::from_min_size(all_r.min + Vec2::new((k % 4) as f32 * (w + gap), (k / 4) as f32 * (h + gap)), Vec2::new(w, h));
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let mut c = Ctl { app: &mut *app };
                            let (clicked, hot) = c.hit(ui, r, &format!("d:al:s{}", k));
                            let tex = app.album_picture(&s.file, 240);
                            let p = ui.painter();
                            p.rect_filled(r, CornerRadius::same(6), hex("#05080A"));
                            if let Some(tex) = tex {
                                let sz = tex.size_vec2();
                                let (ra, ta) = (r.width() / r.height(), sz.x / sz.y.max(1.0));
                                let uv = if ta > ra { let f = ra / ta; Rect::from_min_max(Pos2::new((1.0 - f) / 2.0, 0.0), Pos2::new((1.0 + f) / 2.0, 1.0)) } else { let f = ta / ra; Rect::from_min_max(Pos2::new(0.0, (1.0 - f) / 2.0), Pos2::new(1.0, (1.0 + f) / 2.0)) };
                                p.image(tex.id(), r, uv, Color32::WHITE);
                            }
                            if hot {
                                p.rect_stroke(r, CornerRadius::same(6), Stroke::new(3.0_f32, pal.teal()), StrokeKind::Inside);
                            }
                            if clicked {
                                big = Some(k);
                            }
                        }
                    });
                }
            });
            // LB / RB: the next game's pictures
            let (lb, rb) = (app.pad_pressed("lb"), app.pad_pressed("rb"));
            if lb || rb {
                let names: Vec<Option<String>> = std::iter::once(None).chain(games.iter().cloned().map(Some)).collect();
                let i = names.iter().position(|n| *n == game).unwrap_or(0) as i32;
                let n = names.len() as i32;
                game = names[((i + if rb { 1 } else { -1 }) % n + n) as usize % n as usize].clone();
                big = None;
                crate::sound::play(crate::sound::Sfx::Move);
            }
            if !close {
                keep = Some(Dialog::Album { game, big });
            } else {
                crate::sound::play(crate::sound::Sfx::Back);
            }
        }
        Dialog::Message { title, text } => {
            let close = card(ctx, &pal, 460.0, |ui| {
                ui.label(egui::RichText::new(&title).font(semi(18.0)));
                ui.add_space(6.0);
                ui.label(&text);
                ui.add_space(12.0);
                dbutton(app, ui, "d:ok", "OK", true, true)
            })
            .unwrap_or(false);
            if !close {
                keep = Some(Dialog::Message { title, text });
            }
        }
        Dialog::Rename { mut name } => {
            let r = card(ctx, &pal, 420.0, |ui| {
                ui.label(egui::RichText::new("Your name").font(semi(18.0)));
                let resp = ui.add(egui::TextEdit::singleline(&mut name).desired_width(360.0));
                resp.request_focus();
                ui.add_space(10.0);
                let mut out = 0;
                ui.horizontal(|ui| {
                    if dbutton(app, ui, "d:save", "Save", true, true) || resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        out = 1;
                    }
                    if dbutton(app, ui, "d:cancel", "Cancel", false, true) {
                        out = 2;
                    }
                });
                out
            })
            .unwrap_or(0);
            match r {
                1 => app.profiles.rename(name.trim()),
                2 => {}
                _ => keep = Some(Dialog::Rename { name }),
            }
        }
        Dialog::Players { then, card, confirm, note } => profile_ui::players(app, ctx, then, card, confirm, note, &mut keep),
        Dialog::Checks { g, issues } => {
            let name = app.games[g].name.clone();
            let stops = issues.iter().any(|i| i.stops);
            let act = card(ctx, &pal, 560.0, |ui| {
                ui.label(egui::RichText::new("BEFORE YOU PLAY").font(semi(11.0)).color(pal.muted()));
                ui.label(egui::RichText::new(&name).font(semi(22.0)));
                ui.label(egui::RichText::new(if stops { "Something it needs isn't there yet, so it doesn't start." } else { "It may not start, or not run well. You can start it anyway." }).color(pal.muted()));
                ui.add_space(8.0);
                let mut act = None;
                for (k, is) in issues.iter().enumerate() {
                    ui.label(egui::RichText::new(&is.title).font(semi(14.0)).color(if is.stops { pal.red() } else { pal.text() }));
                    ui.label(egui::RichText::new(&is.text).color(pal.muted()));
                    if is.fix.is_some() && dbutton(app, ui, &format!("d:fix:{}", k), "Fix this", false, true) {
                        act = Some(k as i32);
                    }
                    ui.add_space(6.0);
                }
                ui.horizontal(|ui| {
                    if !stops && dbutton(app, ui, "d:anyway", "Start anyway", true, true) {
                        act = Some(-1);
                    }
                    if dbutton(app, ui, "d:cancel", "Not now", false, true) {
                        act = Some(-2);
                    }
                });
                act
            })
            .flatten();
            match act {
                Some(-1) => {
                    app.check_passed = Some(app.games[g].id.clone());
                    app.primary_action(g);
                }
                Some(-2) => {}
                Some(k) => match issues[k as usize].fix.clone() {
                    Some(Fix::PickFiles) => app.open_rom_picker(g),
                    Some(Fix::VcRedist) => stores::open("https://aka.ms/vs/17/release/vc_redist.x64.exe"),
                    Some(Fix::Storage) => {
                        let _ = crate::win::shell_execute("ms-settings:storagesense", None, None, false);
                    }
                    None => {}
                },
                None => keep = Some(Dialog::Checks { g, issues }),
            }
        }
        Dialog::Uninstall { g, keep: mut keep_saves } => {
            let game = app.games[g].clone();
            let size = app.sizes.get(&game.id).map(|s| format!("{:.1} GB in {} files", s.0 as f64 / 1073741824.0, s.1)).unwrap_or_else(|| "Working out the size...".into());
            let saves = game.saves.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
            let act = card(ctx, &pal, 520.0, |ui| {
                ui.label(egui::RichText::new(format!("Uninstall {}?", game.name)).font(semi(20.0)));
                ui.label(egui::RichText::new(&game.dir).color(pal.muted()));
                ui.label(egui::RichText::new(size).color(pal.muted()));
                ui.add_space(6.0);
                if saves {
                    ui.checkbox(&mut keep_saves, "Keep a backup of my saves and settings");
                    let names: Vec<String> = game.saves.as_deref().unwrap_or("").split(';').map(|p| std::path::Path::new(p.trim_end_matches('\\')).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()).collect();
                    ui.label(egui::RichText::new(format!("Kept: {}, copied to {} (the Backups button opens it). Play time is kept too.", names.join(", "), game.backups)).font(text(12.0)).color(pal.muted()));
                } else if game.id == "mkwii" {
                    ui.label(egui::RichText::new("This removes Wheel Wizard. Its data and the Mario Kart Wii it built are kept elsewhere (Wheel Wizard manages them).").font(text(12.0)).color(pal.muted()));
                } else {
                    ui.label(egui::RichText::new("Play time is kept.").font(text(12.0)).color(pal.muted()));
                }
                let warn = if game.dir.to_lowercase().contains(r"\quiver\") {
                    "This folder belongs to Quiver: Quiver will see the game as missing."
                } else if game.id == "totk" {
                    "The TotK Updater and its backups stay; only the game folder goes."
                } else if game.id == "longshot" {
                    "Its builds in LongshotLauncher-data go with it. Your saves in %APPDATA%\\Longshot stay."
                } else {
                    ""
                };
                if !warn.is_empty() {
                    ui.label(egui::RichText::new(warn).color(pal.accent2));
                }
                ui.add_space(10.0);
                let mut act = 0;
                ui.horizontal(|ui| {
                    if dbutton(app, ui, "d:uninst", "Uninstall", true, true) {
                        act = 1;
                    }
                    if dbutton(app, ui, "d:cancel", "Cancel", false, true) {
                        act = 2;
                    }
                });
                act
            })
            .unwrap_or(0);
            match act {
                1 => app.confirm_uninstall(g, keep_saves),
                2 => {}
                _ => keep = Some(Dialog::Uninstall { g, keep: keep_saves }),
            }
        }
        Dialog::Collections { g, mut new_name } => {
            let id = app.games[g].id.clone();
            let name = app.games[g].name.clone();
            let names = app.profiles.collection_names();
            let act = card(ctx, &pal, 460.0, |ui| {
                ui.label(egui::RichText::new(format!("Collections: {}", name)).font(semi(18.0)));
                ui.add_space(6.0);
                let mut act: Option<(String, bool)> = None;
                for n in &names {
                    let mut on = app.profiles.in_collection(n, &id);
                    if ui.checkbox(&mut on, n).changed() {
                        act = Some((n.clone(), on));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut new_name).hint_text("New collection").desired_width(240.0));
                    if ui.button("Add").clicked() && !new_name.trim().is_empty() {
                        act = Some((new_name.trim().to_string(), true));
                    }
                });
                ui.add_space(8.0);
                let done = dbutton(app, ui, "d:done", "Done", true, true);
                (act, done)
            });
            let (act, done) = act.unwrap_or((None, false));
            if let Some((n, on)) = act {
                app.profiles.set_in_collection(&n, &id, on);
                if on {
                    new_name.clear();
                }
            }
            if !done {
                keep = Some(Dialog::Collections { g, new_name });
            }
        }
        Dialog::Versions { g, list } => {
            let game = app.games[g].clone();
            let act = card(ctx, &pal, 560.0, |ui| {
                ui.label(egui::RichText::new(format!("{}: other versions", game.name)).font(semi(18.0)));
                ui.label(egui::RichText::new("Installs the version you pick over the game, like an update. Saves are backed up first.").color(pal.muted()));
                ui.add_space(6.0);
                let mut act: Option<Option<data::Release>> = None;
                match &list {
                    None => {
                        ui.label("Looking up its releases...");
                    }
                    Some(Err(e)) => {
                        ui.label(egui::RichText::new(e).color(pal.red()));
                    }
                    Some(Ok(l)) => {
                        egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                            for r in l {
                                ui.horizontal(|ui| {
                                    let installed = game.inst.as_ref().map(|x| x.tag.as_deref() == Some(r.tag.as_str()) || x.version == r.tag.trim_start_matches('v')).unwrap_or(false);
                                    ui.label(egui::RichText::new(&r.tag).font(semi(14.0)).color(if installed { pal.accent } else { pal.text() }));
                                    ui.label(egui::RichText::new(r.date.as_deref().and_then(data::parse_time).map(|d| d.format("%b %-d, %Y").to_string()).unwrap_or_default()).color(pal.muted()));
                                    if installed {
                                        ui.label(egui::RichText::new("installed").color(pal.accent));
                                    } else if game.inst.is_some() && ui.button("Install this one").clicked() {
                                        act = Some(Some(r.clone()));
                                    }
                                });
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                if dbutton(app, ui, "d:close", "Close", false, true) {
                    act = Some(None);
                }
                act
            })
            .flatten();
            match act {
                Some(Some(r)) => app.install_version(g, r),
                Some(None) => {}
                None => keep = Some(Dialog::Versions { g, list }),
            }
        }
        Dialog::Rom { g, mut path, mut nsp_open, mut nsp } => {
            let game = app.games[g].clone();
            let spec = game.rom.clone();
            let pick = spec.kind != "none";
            let res = if pick { Some(jobs::rom_test(&spec, &path)) } else { None };
            let col = |c: &str| match c {
                "red" => pal.red(),
                "gold" => pal.accent2,
                "teal" => pal.accent,
                _ => pal.muted(),
            };
            let act = card(ctx, &pal, 620.0, |ui| {
                ui.label(egui::RichText::new(format!("{}  \u{2022}  {}", game.name.to_uppercase(), game.latest.as_ref().map(|l| l.tag.clone()).unwrap_or_default())).font(semi(11.5)).color(hex(&game.accent)));
                ui.label(egui::RichText::new(if pick { "Choose your game" } else { "Before you install" }).font(semi(22.0)));
                ui.label(egui::RichText::new(&game.needs).color(pal.n(0.8)));
                if !spec.formats.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        for f in &spec.formats {
                            ui.label(egui::RichText::new(if f.starts_with('.') { f.to_uppercase() } else { f.clone() }).font(semi(12.0)).background_color(alpha(hex(&game.accent), 0x40)));
                        }
                    });
                }
                ui.add_space(6.0);
                let mut act = 0;
                if pick {
                    ui.label(egui::RichText::new("YOUR GAME").font(semi(11.0)).color(pal.muted()));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut path).desired_width(360.0));
                        if (spec.kind == "file" || spec.kind == "both") && ui.button("File...").clicked() {
                            let mut d = rfd::FileDialog::new().set_title(format!("Choose your {} game file", game.name));
                            if !spec.ext.is_empty() {
                                let exts: Vec<String> = spec.ext.iter().map(|e| e.trim_start_matches('.').to_string()).collect();
                                d = d.add_filter("Game files", &exts);
                            }
                            d = d.add_filter("All files", &["*"]);
                            if let Some(p) = start_dir(&path) {
                                d = d.set_directory(p);
                            }
                            if let Some(f) = d.pick_file() {
                                path = f.to_string_lossy().to_string();
                            }
                        }
                        if (spec.kind == "folder" || spec.kind == "both") && ui.button("Folder...").clicked() {
                            let mut d = rfd::FileDialog::new().set_title(format!("Choose the {} folder", game.name));
                            if let Some(p) = start_dir(&path) {
                                d = d.set_directory(p);
                            }
                            if let Some(f) = d.pick_folder() {
                                path = f.to_string_lossy().to_string();
                                let r2 = jobs::rom_test(&spec, &path);
                                if let Some(b) = r2.better {
                                    path = b;
                                }
                            }
                        }
                    });
                    if let Some(r) = &res {
                        ui.label(egui::RichText::new(&r.text).color(col(r.color)));
                    }
                }
                let how = match spec.handoff.as_deref() {
                    Some("tod") => "Your disc then goes straight to its installer.".to_string(),
                    Some("discs") => "Choose Disc 1: Disc 2 is found next to it, so keep both images in one folder. Then the game is built on this PC from them (one to two hours, about 50 GB free).".into(),
                    _ if game.id == "longshot" => "Then the Longshot Launcher opens: Build the game there with your own copy. After that, Play starts the game straight away.".into(),
                    _ if game.id == "sm3dw" => "Then the Super3D launcher opens: in its Game files tab choose the exefs and the romfs folder, set them up once, and press Play there.".into(),
                    _ if game.rebuild.is_some() => "Then its builder opens: choose your game there; Play starts the game from there.".into(),
                    _ if !pick => "Then the game's own setup opens and asks for your game.".into(),
                    _ => "Then the game's setup opens: paste the path there with Ctrl+V (it's copied for you).".into(),
                };
                let where_ = if game.id == "totk" {
                    format!("Install downloads the TotK setup and opens it: choose your files there, and {} as the install folder (or change it in Settings).", game.dir)
                } else {
                    format!("Installs into {} (change it in Settings). The download is checked against its SHA-256 first. {}", game.dir, how)
                };
                ui.add_space(4.0);
                ui.label(egui::RichText::new(where_).font(text(12.0)).color(pal.muted()));
                if spec.has_nsp {
                    ui.add_space(6.0);
                    if ui.button(if nsp_open { "\u{25B4}  Convert an NSP" } else { "\u{25BE}  Have an NSP? Convert it to exefs + romfs" }).clicked() {
                        nsp_open = !nsp_open;
                    }
                    if nsp_open {
                        if let Some(h) = &spec.nsp_hint {
                            ui.label(egui::RichText::new(h).font(text(12.0)).color(pal.muted()));
                        }
                        nsp_field(ui, "BASE GAME (.NSP)", &mut nsp.base, Some(("Switch package", "nsp")), false);
                        if spec.nsp_update || spec.nsp_update_optional {
                            let l = format!("UPDATE (.NSP){}{}", if spec.nsp_update { "" } else { ", OPTIONAL: ONLY 1.2.2" }, spec.nsp_update_id.as_ref().map(|u| format!("  \u{2022}  [{}]", u)).unwrap_or_default());
                            nsp_field(ui, &l, &mut nsp.update, Some(("Switch package", "nsp")), false);
                        }
                        nsp_field(ui, "PROD.KEYS", &mut nsp.keys, Some(("Switch keys", "keys")), false);
                        nsp_field(ui, "SAVE EXEFS + ROMFS IN", &mut nsp.out, None, true);
                        let (bad, warn) = jobs::nsp_check(&game, &nsp);
                        if let Some(b) = &bad {
                            ui.label(egui::RichText::new(b).color(pal.red()));
                        } else if let Some(w) = &warn {
                            ui.label(egui::RichText::new(w).color(pal.accent2));
                        } else {
                            ui.label(egui::RichText::new("\u{2713}  Ready to convert").color(pal.accent));
                        }
                        if dbutton(app, ui, "d:convert", "Convert", false, bad.is_none()) {
                            act = 4;
                        }
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let ok = !pick || res.as_ref().map(|r| r.ok).unwrap_or(false);
                    if dbutton(app, ui, "d:install", "Install", true, ok) {
                        act = 1;
                    }
                    if pick && dbutton(app, ui, "d:skip", "Install without it", false, true) {
                        act = 2;
                    }
                    if dbutton(app, ui, "d:cancel", "Cancel", false, true) {
                        act = 3;
                    }
                });
                act
            })
            .unwrap_or(0);
            match act {
                1 => app.confirm_rom(g, path, false),
                2 => app.confirm_rom(g, path, true),
                3 => {}
                4 => app.start_convert(g, nsp),
                _ => keep = Some(Dialog::Rom { g, path, nsp_open, nsp }),
            }
        }
    }
    if app.dialog.is_none() {
        app.dialog = keep;
    }
    // a click outside the dialog: closed, as B does (what was changed in it is kept)
    if DIM_CLICKED.swap(false, std::sync::atomic::Ordering::Relaxed) && app.dialog.is_some() {
        app.profiles.save();
        settings::save();
        crate::sound::play(crate::sound::Sfx::Back);
        app.dialog = None;
        app.nav.focus = None;
    }
    // a button press the open dialog didn't use doesn't wait for the next one
    app.shoulder = None;
}
fn nsp_field(ui: &mut egui::Ui, label: &str, v: &mut String, filter: Option<(&str, &str)>, folder: bool) {
    ui.label(egui::RichText::new(label).font(semi(11.0)));
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(v).desired_width(420.0));
        if ui.button("Browse").clicked() {
            let mut d = rfd::FileDialog::new();
            if let Some(p) = start_dir(v) {
                d = d.set_directory(p);
            }
            if folder {
                if let Some(f) = d.pick_folder() {
                    *v = f.to_string_lossy().to_string();
                }
            } else {
                if let Some((n, e)) = filter {
                    d = d.add_filter(n, &[e]);
                }
                if let Some(f) = d.add_filter("All files", &["*"]).pick_file() {
                    *v = f.to_string_lossy().to_string();
                }
            }
        }
    });
}
fn start_dir(cur: &str) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(cur.trim().trim_matches('"'));
    if p.is_dir() {
        Some(p.to_path_buf())
    } else if p.is_file() {
        p.parent().map(|x| x.to_path_buf())
    } else {
        None
    }
}
#[allow(dead_code)]
fn unused(_: NspJob) {}

// ---------- the screensaver: a big clock over drifting light, or your screenshots one after another ----------
fn saver(app: &mut App, ctx: &egui::Context) {
    let screen = ctx.content_rect();
    let t0 = app.saver.since.map(|s| s.elapsed().as_secs_f32()).unwrap_or(0.0);
    let fade_in = (t0 / 2.0).min(1.0);
    egui::Area::new(egui::Id::new("saver")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 6, 8, (0xEE as f32 * fade_in) as u8));
        let slides = app.saver.front.is_some();
        if slides {
            p.rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha((255.0 * fade_in) as u8));
            let cover = |tex: &egui::TextureHandle, zoom: f32| {
                let s = tex.size_vec2();
                let k = (r.width() / s.x).max(r.height() / s.y) * zoom;
                Rect::from_center_size(r.center(), s * k)
            };
            if let Some(b) = &app.saver.back {
                let since = app.saver.front.as_ref().map(|f| f.1.elapsed().as_secs_f32()).unwrap_or(9.0);
                let a = 1.0 - ((since - 1.2) / 1.6).clamp(0.0, 1.0);
                if a > 0.0 {
                    p.image(b.id(), cover(b, 1.08), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), alpha(Color32::WHITE, (a * 255.0) as u8));
                }
            }
            if let Some((tex, since, game)) = &app.saver.front {
                let e = since.elapsed().as_secs_f32();
                let a = (e / 1.6).min(1.0);
                let zoom = 1.0 + 0.08 * (e / 11.0).min(1.0);
                p.image(tex.id(), cover(tex, zoom), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), alpha(Color32::WHITE, (a * 255.0) as u8));
                // a shade at the bottom for the words
                let steps = 20;
                for k in 0..steps {
                    let f = k as f32 / steps as f32;
                    let y0 = r.min.y + r.height() * (0.6 + 0.4 * f);
                    let band = Rect::from_min_max(Pos2::new(r.min.x, y0), Pos2::new(r.max.x, y0 + r.height() * 0.4 / steps as f32 + 1.0));
                    p.rect_filled(band, CornerRadius::ZERO, Color32::from_black_alpha((0xB0 as f32 * f) as u8));
                }
                p.text(Pos2::new(r.min.x + 60.0, r.max.y - 52.0), Align2::LEFT_BOTTOM, game, semi(26.0), Color32::from_white_alpha(0xE0));
            }
        } else {
            // three lights drift slowly, each its own way
            let t = t0;
            for (i, c) in ["#3FB8A0", "#2f8fe0", "#D9B45A"].iter().enumerate() {
                let (px, py) = (40.0 + i as f32 * 13.0, 31.0 + i as f32 * 9.0);
                let x = -300.0 + (1200.0 + 100.0 * i as f32) * (0.5 - 0.5 * (t / px * std::f32::consts::PI).cos());
                let y = -250.0 + (550.0 + 60.0 * i as f32) * (0.5 - 0.5 * (t / py * std::f32::consts::PI).cos());
                let center = r.min + Vec2::new(x + 350.0, y + 350.0);
                let col = hex(c);
                for k in 0..24 {
                    let f = 1.0 - k as f32 / 24.0;
                    p.circle_filled(center, 350.0 * f, alpha(col, (0.22 * 255.0 / 24.0 * fade_in) as u8));
                }
            }
        }
        let now = chrono::Local::now();
        let (clock_pos, size, align) = if slides { (Pos2::new(r.max.x - 60.0, r.max.y - 44.0 - 30.0), 54.0, Align2::RIGHT_BOTTOM) } else { (r.center(), 110.0, Align2::CENTER_CENTER) };
        p.text(clock_pos, align, now.format("%H:%M").to_string(), semi(size), Color32::from_white_alpha((0xE0 as f32 * fade_in) as u8));
        let date_pos = if slides { Pos2::new(r.max.x - 60.0, r.max.y - 44.0) } else { r.center() + Vec2::new(0.0, 84.0) };
        p.text(date_pos, if slides { Align2::RIGHT_BOTTOM } else { Align2::CENTER_CENTER }, now.format("%A %-d %B").to_string(), text(if slides { 16.0 } else { 22.0 }), Color32::from_white_alpha((0x99 as f32 * fade_in) as u8));
    });
    ctx.request_repaint_after(std::time::Duration::from_millis(33));
}

// ---------- the in-game menu: a panel on the left of the game's screen ----------
fn overlay(app: &mut App, ctx: &egui::Context) {
    let exclusive = app.ov.as_ref().map(|o| o.exclusive).unwrap_or(false);
    let t = app.ov.as_ref().map(|o| o.since.elapsed().as_secs_f32()).unwrap_or(1.0);
    let ease = 1.0 - (1.0 - (t / 0.32).min(1.0)).powi(3);
    let pal = app.pal;
    let (teal, text_c, muted) = (hex("#3FB8A0"), hex("#F2EFE6"), hex("#8A979F"));
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(if exclusive { hex("#070B0E") } else { Color32::from_black_alpha(0x8C) })).show(ctx, |ui| {
        let full = ui.max_rect();
        let panel = Rect::from_min_size(Pos2::new(full.min.x - 440.0 * (1.0 - ease), full.min.y), Vec2::new(440.0, full.height()));
        // a click beside the panel resumes
        let beside = Rect::from_min_max(Pos2::new(panel.max.x, full.min.y), full.max);
        if ui.interact(beside, ui.id().with("ov-bg"), Sense::click()).clicked() {
            app.resume_game();
            return;
        }
        {
            let p = ui.painter();
            for e in 1..10 {
                p.rect_filled(panel.expand(e as f32 * 5.0), CornerRadius::ZERO, Color32::from_black_alpha(8));
            }
            p.rect_filled(panel, CornerRadius::ZERO, hex("#11181D"));
            p.line_segment([panel.right_top(), panel.right_bottom()], Stroke::new(1.0_f32, hex("#26333C")));
        }
        let ui_panel = Rect::from_min_max(panel.min + Vec2::new(40.0, 36.0), panel.max - Vec2::new(40.0, 30.0));
        let page = app.ov.as_ref().map(|o| o.page).unwrap_or("main");
        let (name, g) = match app.playing.as_ref() {
            Some(p) => (app.games[p.g].name.clone(), Some(p.g)),
            None => (String::new(), None),
        };
        {
            let p = ui.painter();
            // top: the launcher's name, the clock and the batteries
            p.text(ui_panel.min, Align2::LEFT_TOP, "COVE", semi(10.5), teal);
            let mut clock = chrono::Local::now().format("%H:%M").to_string();
            if let Some(b) = crate::overlay::pc_battery() {
                clock += &format!("   {}%", b);
            }
            if let Some(b) = crate::overlay::pad_battery() {
                clock += &format!("   \u{1F3AE} {}%", b);
            }
            p.text(Pos2::new(ui_panel.max.x, ui_panel.min.y - 3.0), Align2::RIGHT_TOP, clock, text(16.0), text_c);
            // the game
            let icon_r = Rect::from_min_size(ui_panel.min + Vec2::new(0.0, 48.0), Vec2::splat(120.0));
            if let Some(g) = g {
                tile_face_on_card(app, p, g, icon_r, 22);
            }
            let title = p.layout(name.clone(), semi(26.0), text_c, ui_panel.width());
            let ty = icon_r.max.y + 18.0;
            let th = title.size().y;
            p.galley(Pos2::new(ui_panel.min.x, ty), title, text_c);
            p.text(Pos2::new(ui_panel.min.x, ty + th + 6.0), Align2::LEFT_TOP, app.overlay_sub(), text(13.5), muted);
        }
        // the choices
        let rows: Vec<(&str, String)> = match page {
            "quick" => {
                let v = crate::audio::level();
                let m = crate::audio::muted();
                let (outs, cur) = crate::audio::outputs();
                let out = outs.iter().find(|o| Some(&o.id) == cur.as_ref()).map(|o| o.name.clone()).unwrap_or_else(|| "Sound: no output".into());
                vec![
                    ("\u{E767}", if v < 0 { "Volume: no output".into() } else if m { "Volume: muted".into() } else { format!("Volume  {}%", v) }),
                    ("\u{E7F5}", out),
                    ("\u{E702}", "Bluetooth devices".into()),
                    ("\u{E962}", if crate::pad_mouse::on() { "Controller as mouse: on".into() } else { "Controller as mouse: off".into() }),
                    ("\u{E72B}", "Back".into()),
                ]
            }
            "power" => {
                let armed = app.ov.as_ref().and_then(|o| o.power_armed);
                let n = ["Sleep", "Restart", "Shut down"];
                let mut r: Vec<(&str, String)> = vec![];
                for (k, (gl, l)) in [("\u{E708}", n[0]), ("\u{E777}", n[1]), ("\u{E7E8}", n[2])].iter().enumerate() {
                    r.push((gl, if armed == Some(k) { format!("Press again to {}", l.to_lowercase()) } else { l.to_string() }));
                }
                r.push(("\u{E72B}", "Back".into()));
                r
            }
            _ => {
                let step = app.ov.as_ref().map(|o| o.close_step).unwrap_or(0);
                vec![
                    ("\u{E768}", "Resume".into()),
                    ("\u{E80F}", "Go to the launcher".into()),
                    ("\u{E711}", match step { 1 => "Press again to close".into(), 2 => "Closing...".into(), 3 => "Force close".into(), _ => "Close the game".into() }),
                    ("\u{E9E9}", "Quick settings".into()),
                    ("\u{E7E8}", "Power".into()),
                    ("\u{E722}", "Take a screenshot".into()),
                ]
            }
        };
        let mut y = ui_panel.min.y + 48.0 + 120.0 + 110.0;
        let mut chosen = None;
        let music = crate::online::music::cached();
        let (row_h, step) = if music.is_some() { (50.0, 58.0) } else { (58.0, 68.0) };
        for (k, (glyph, label)) in rows.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(ui_panel.min.x, y), Vec2::new(ui_panel.width(), row_h));
            let key = format!("ov:{}:{}", page, k);
            let mut c = Ctl { app: &mut *app };
            let (clicked, hot) = c.hit(ui, r, &key);
            let p = ui.painter();
            p.rect_filled(r, CornerRadius::same(12), if hot { teal } else { hex("#1C252C") });
            let fg = if hot { if pal.light { Color32::WHITE } else { hex("#0A0E11") } } else { text_c };
            p.text(r.left_center() + Vec2::new(20.0, 0.0), Align2::LEFT_CENTER, *glyph, icon(18.0), fg);
            p.text(r.left_center() + Vec2::new(54.0, 0.0), Align2::LEFT_CENTER, elide(label, 30), semi(16.0), fg);
            if page == "quick" && k == 0 {
                let v = crate::audio::level();
                let track = Rect::from_min_size(Pos2::new(r.max.x - 140.0, r.center().y - 3.0), Vec2::new(120.0, 6.0));
                p.rect_filled(track, CornerRadius::same(3), hex("#26333C"));
                if v > 0 && !crate::audio::muted() {
                    p.rect_filled(Rect::from_min_size(track.min, Vec2::new(1.2 * v as f32, 6.0)), CornerRadius::same(3), hex("#f2c230"));
                }
            }
            if clicked {
                chosen = Some(k);
            }
            y += step;
        }
        if let Some(note) = app.ov.as_ref().map(|o| o.note.clone()).filter(|n| !n.is_empty()) {
            let g = ui.painter().layout(note, text(12.0), muted, ui_panel.width());
            ui.painter().galley(Pos2::new(ui_panel.min.x, y + 4.0), g, muted);
        }
        // the music playing (Music.cs): the song, and Previous / Play-Pause / Next as the media keys (LB, X, RB)
        if let Some((mapp, song, artist, paused)) = music {
            let card = Rect::from_min_size(Pos2::new(ui_panel.min.x, (y + 2.0).min(ui_panel.max.y - 84.0)), Vec2::new(ui_panel.width(), 56.0));
            let p = ui.painter();
            p.rect_filled(card, CornerRadius::same(14), hex("#1C252C"));
            p.text(card.left_center() + Vec2::new(24.0, 0.0), Align2::CENTER_CENTER, "\u{E8D6}", icon(20.0), hex("#1ed760"));
            let (l1, l2) = if song.is_empty() {
                (if paused { format!("{}: paused", mapp) } else { mapp.clone() }, "Press X to play".to_string())
            } else {
                (song.clone(), format!("{}{}", artist, if paused { "  \u{2022}  paused" } else { "" }))
            };
            p.text(Pos2::new(card.min.x + 48.0, card.center().y - 9.0), Align2::LEFT_CENTER, elide(&l1, 28), semi(14.0), text_c);
            p.text(Pos2::new(card.min.x + 48.0, card.center().y + 11.0), Align2::LEFT_CENTER, elide(&l2, 34), text(12.0), muted);
            let mut act: Option<fn()> = None;
            for (k, (glyph, f)) in [("\u{E892}", crate::online::music::prev as fn()), (if paused { "\u{E768}" } else { "\u{E769}" }, crate::online::music::toggle), ("\u{E893}", crate::online::music::next)].into_iter().enumerate() {
                let c = Pos2::new(card.max.x - 112.0 + k as f32 * 38.0, card.center().y);
                let r = Rect::from_center_size(c, Vec2::splat(34.0));
                let resp = ui.interact(r, ui.id().with(("ov-music", k)), Sense::click());
                let p = ui.painter();
                p.circle_filled(c, 17.0, if resp.hovered() { hex("#33424C") } else { hex("#26333C") });
                p.text(c, Align2::CENTER_CENTER, glyph, icon(15.0), text_c);
                if resp.clicked() {
                    act = Some(f);
                }
            }
            for (b, f) in [("lb", crate::online::music::prev as fn()), ("x", crate::online::music::toggle), ("rb", crate::online::music::next)] {
                if app.pad_pressed(b) {
                    act = Some(f);
                }
            }
            if let Some(f) = act {
                f();
                crate::sound::play(crate::sound::Sfx::Select);
            }
        }
        // the hints at the bottom
        let mut hx = ui_panel.min.x;
        let mut hints: Vec<(&str, &str)> = if page == "quick" { vec![("\u{2194}", "Change"), ("A", "Select"), ("B", "Back")] } else { vec![("A", "Select"), ("B", if page == "main" { "Resume" } else { "Back" })] };
        if crate::online::music::cached().is_some() && page == "main" {
            hints.extend([("LB", "Previous"), ("X", "Play"), ("RB", "Next")]);
        }
        for (k, l) in hints {
            let p = ui.painter();
            p.circle_filled(Pos2::new(hx + 11.0, ui_panel.max.y - 11.0), 11.0, hex("#26333C"));
            p.text(Pos2::new(hx + 11.0, ui_panel.max.y - 11.0), Align2::CENTER_CENTER, k, semi(11.0), text_c);
            let r = p.text(Pos2::new(hx + 28.0, ui_panel.max.y - 11.0), Align2::LEFT_CENTER, l, text(13.0), muted);
            hx = r.max.x + 20.0;
        }
        if let Some(k) = chosen {
            let c = ui.ctx().clone();
            app.overlay_choose(page, k, &c);
        }
    });
    if app.ov.is_some() && app.nav.focus.as_deref().map(|f| !f.starts_with("ov:")).unwrap_or(true) {
        let page = app.ov.as_ref().map(|o| o.page).unwrap_or("main");
        app.nav.focus = Some(format!("ov:{}:0", page));
    }
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}
