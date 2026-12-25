// Two of the home screens (Styles.cs); Glow's and Console's are in ui_home.rs.
//   Channels  pages of rounded channel tiles, four across and three down, on a softly striped background, with a
//             curved bar at the bottom (the clock, Menu and Mail); a game opens its channel page first
//   Cinema    a big picture of the picked game filling the screen, its name big at the left, a frosted dock of
//             wide icons and the picked one's name under it
use super::*;

/// a rectangle with a colour fading from top to bottom (or left to right)
pub fn gradient(p: &egui::Painter, r: Rect, a: Color32, b: Color32, vertical: bool) {
    let mut m = egui::Mesh::default();
    let (c0, c1, c2, c3) = if vertical { (a, a, b, b) } else { (a, b, b, a) };
    m.colored_vertex(r.left_top(), c0);
    m.colored_vertex(r.right_top(), c1);
    m.colored_vertex(r.right_bottom(), c2);
    m.colored_vertex(r.left_bottom(), c3);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}
/// a rounded rectangle with a colour fading across it (left to right, or top to bottom)
pub fn round_gradient(p: &egui::Painter, r: Rect, radius: f32, a: Color32, b: Color32, vertical: bool) {
    let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0);
    let mut pts: Vec<Pos2> = vec![];
    let corners = [(r.right_top() + Vec2::new(-rad, rad), -90.0f32), (r.right_bottom() + Vec2::new(-rad, -rad), 0.0), (r.left_bottom() + Vec2::new(rad, -rad), 90.0), (r.left_top() + Vec2::new(rad, rad), 180.0)];
    for (c, start) in corners {
        for k in 0..=8 {
            let ang = (start + k as f32 * 90.0 / 8.0).to_radians();
            pts.push(c + Vec2::new(ang.cos(), ang.sin()) * rad);
        }
    }
    let col = |q: Pos2| {
        let t = if vertical { (q.y - r.min.y) / r.height().max(1.0) } else { (q.x - r.min.x) / r.width().max(1.0) };
        crate::theme::mix(a, b, t.clamp(0.0, 1.0))
    };
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.center(), col(r.center()));
    for q in &pts {
        m.colored_vertex(*q, col(*q));
    }
    let n = pts.len() as u32;
    for k in 0..n {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
}
/// a picture filling a rectangle, cropped evenly from its middle
pub fn cover(p: &egui::Painter, tex: &egui::TextureHandle, r: Rect, tint: Color32) {
    let s = tex.size_vec2();
    let (ra, ta) = (r.width() / r.height().max(1.0), s.x / s.y.max(1.0));
    let uv = if ta > ra {
        let f = ra / ta;
        Rect::from_min_max(Pos2::new((1.0 - f) / 2.0, 0.0), Pos2::new((1.0 + f) / 2.0, 1.0))
    } else {
        let f = ta / ra;
        Rect::from_min_max(Pos2::new(0.0, (1.0 - f) / 2.0), Pos2::new(1.0, (1.0 + f) / 2.0))
    };
    p.image(tex.id(), r, uv, tint);
}

/// Home's nine buttons, the same in every style. TV & Movies and More have the places Cove.exe gives Pixel art and
/// Flip book (those two are in More, with everything else)
pub fn home_actions(app: &App) -> Vec<(&'static str, &'static str, Color32, String)> {
    let n_up = app.updates().len();
    vec![
        ("hb:all", "\u{E71D}", hex("#6fb4ff"), "Discover".into()),
        ("hb:ach", "\u{E9F9}", hex("#ffc94d"), "Achievements".into()),
        ("hb:friends", "\u{E716}", hex("#7fe3d6"), "Friends".into()),
        ("hb:tv", "\u{E7F4}", hex("#ff6ec7"), "TV & Movies".into()),
        ("hb:info", G_INFO, hex("#c49cff"), "Game page".into()),
        ("hb:update", G_DOWNLOAD, hex("#ff8a1c"), if n_up > 0 { format!("Update all ({})", n_up) } else { "Check for updates".into() }),
        ("hb:menu", "\u{E712}", hex("#ffb81c"), "More".into()),
        ("hb:settings", G_SETTINGS, hex("#a3a3b8"), "Settings".into()),
        ("hb:power", G_POWER, hex("#a3a3b8"), "Power".into()),
    ]
}
/// everything Home can open: More's card (and the Channels style's Menu)
pub fn all_actions(app: &App) -> Vec<(&'static str, &'static str, &'static str, &'static str, String, String)> {
    let n = app.updates().len();
    vec![
        ("hb:all", "\u{E71D}", "#2f8fe0", "#57cbde", "Discover".into(), "Every game, to find and install more".into()),
        ("hb:info", G_INFO, "#8a5cf0", "#c49cff", "Game page".into(), app.games.get(app.sel).map(|g| format!("Of {}", g.name)).unwrap_or_default()),
        ("hb:notes", "\u{E8A5}", "#e0a020", "#f2c86b", "What's new".into(), "Each game's latest changes".into()),
        ("hb:update", G_DOWNLOAD, "#f4a312", "#f2d24b", if n > 0 { format!("Update all ({})", n) } else { "Check for updates".into() }, "Your games' new versions".into()),
        ("hb:tv", "\u{E7F4}", "#e0301a", "#ff7a50", "TV & Movies".into(), "Live TV, films and series".into()),
        ("hb:album", "\u{E91B}", "#2f9f88", "#8fd3b8", "Album".into(), "Your screenshots".into()),
        ("hb:ach", "\u{E9F9}", "#e8a51c", "#ffc94d", "Achievements".into(), "Of all your games".into()),
        ("hb:pixel", "\u{E790}", "#d63fa0", "#ff6ec7", "Pixel art".into(), "Draw the picked game's icon".into()),
        ("hb:flip", "\u{E70F}", "#d0409a", "#ff8ed0", "Flip book".into(), "Draw a little animation".into()),
        ("hb:board", "\u{E70B}", "#c9a420", "#f2d24b", "Message board".into(), "Notes for everyone at home".into()),
        ("hb:friends", "\u{E716}", "#2fa89a", "#7fe3d6", "Friends".into(), "Who's online and what they play".into()),
        ("hb:plaza", "\u{E716}", "#e0672a", "#ffb84d", "Plaza".into(), "Everyone's characters: grab one!".into()),
        ("hb:news", "\u{E12A}", "#4f74d0", "#8fb4ff", "News".into(), "From your games' makers".into()),
        ("hb:browser", "\u{E774}", "#3f7fe0", "#6ea8ff", "Browser".into(), "YouTube, Twitch... with the controller".into()),
        ("hb:profiles", "\u{E77B}", "#2fa878", "#5ed6a8", "Profiles".into(), "Who's playing, pictures, characters".into()),
        ("hb:theme", "\u{E790}", "#d04a8a", "#ff7ab6", "Theme".into(), "Colours and Home's style".into()),
        ("hb:system", "\u{E770}", "#5b6670", "#8a959e", "System".into(), "Wi-Fi, sound, screens, storage".into()),
        ("hb:settings", G_SETTINGS, "#5b6670", "#8a959e", "Settings".into(), "The launcher's own".into()),
        ("hb:power", G_POWER, "#5b6670", "#8a959e", "Power".into(), "Close, sleep, restart or shut down".into()),
    ]
}
pub fn do_home_action(app: &mut App, key: &str, shown: usize) {
    let open = |app: &mut App, d: Dialog| {
        crate::sound::play(crate::sound::Sfx::Open);
        app.dialog = Some(d)
    };
    match key {
        "hb:all" => app.go(Page::All),
        "hb:consoles" => app.open_consoles(),
        "hb:info" => app.open_game_page(shown),
        "hb:ach" => app.open_achievements(shown),
        "hb:pixel" => app.open_pixel_art(shown),
        "hb:notes" => {
            app.notes_tab = "notes";
            app.notes_lookup(shown);
            app.go(Page::Notes)
        }
        "hb:profiles" => {
            app.settings_tab = "profiles";
            app.go(Page::Settings)
        }
        "hb:theme" => {
            app.settings_tab = "theme";
            app.go(Page::Settings)
        }
        "hb:update" => {
            let u = app.updates();
            if !u.is_empty() {
                app.start_queue(u)
            } else {
                app.check_all(true)
            }
        }
        "hb:tv" => app.open_tv(),
        "hb:album" => open(app, Dialog::Album { game: None, big: None }),
        "hb:flip" => open(app, Dialog::FlipBooks),
        "hb:board" => open(app, Dialog::Board { day: 0, note: None }),
        "hb:friends" => app.open_friends(),
        "hb:plaza" => {
            let ctx = app.ctx.clone();
            app.open_plaza(&ctx)
        }
        "hb:news" => open(app, Dialog::News),
        "hb:browser" => open(app, Dialog::Browser { idx: 0 }),
        "hb:system" => {
            super::system_ui::open_system();
            open(app, Dialog::System)
        }
        "hb:settings" => app.go(Page::Settings),
        "hb:power" => open(app, Dialog::Power { armed: None }),
        "hb:menu" => open(app, Dialog::Menu),
        _ => {}
    }
}
fn picked(c: &mut Ctl, row: &[usize]) -> usize {
    if !row.contains(&c.app.sel) {
        if let Some(&f) = row.first() {
            c.app.sel = f;
        }
    }
    let f = c.app.focused_game().filter(|i| row.contains(i));
    if let Some(f) = f {
        c.app.sel = f;
    }
    c.app.sel
}
fn subtitle(app: &App, i: usize) -> String {
    let g = &app.games[i];
    let (st, _) = state_text(app, i);
    let mut parts = vec![];
    if let Some(pl) = g.platform.clone().or_else(|| g.store_name().map(String::from)) {
        parts.push(pl);
    }
    parts.push(st);
    if let Some(v) = g.inst.as_ref().map(|x| x.label()).filter(|v| !v.is_empty() && !g.by_store()) {
        parts.push(v);
    }
    let t = playtime::total(&g.id);
    if t > 60.0 {
        parts.push(format!("{} played", playtime::format(t)));
    }
    parts.join("   \u{2022}   ")
}

// ---------- Channels ----------
const CH_W: f32 = 190.0;
const CH_H: f32 = 108.0;
const CH_GAP: f32 = 14.0;
const CH_COLS: usize = 4;

pub fn channels_background(pal: &Palette, p: &egui::Painter, full: Rect) {
    let bg = hex("#090C0F");
    let (top, bottom) = if pal.light { (mix(bg, Color32::WHITE, 0.7), mix(bg, Color32::BLACK, 0.04)) } else { (mix(bg, Color32::WHITE, 0.06), mix(bg, Color32::BLACK, 0.25)) };
    gradient(p, full, top, bottom, true);
    let line = if pal.light { Color32::from_black_alpha(11) } else { Color32::from_white_alpha(9) };
    let mut y = full.min.y;
    while y < full.max.y {
        p.line_segment([Pos2::new(full.min.x, y), Pos2::new(full.max.x, y)], Stroke::new(1.0_f32, line));
        y += 4.0;
    }
}
fn channel_tile(c: &mut Ctl, ui: &mut egui::Ui, i: usize, r: Rect, key: &str) -> bool {
    let (clicked, hot) = c.hit(ui, r, key);
    let light = c.app.pal.light;
    let teal = c.app.pal.teal();
    let p = ui.painter();
    let rad = CornerRadius::same(16);
    p.rect_filled(r, rad, if light { hex("#fbfbfb") } else { hex("#2a3038") });
    p.rect_stroke(r, rad, Stroke::new(2.0_f32, if light { hex("#c4c7cb") } else { hex("#47505a") }), StrokeKind::Inside);
    let inner = r.shrink(7.0);
    match c.app.faces.get(&c.app.games[i].id) {
        Some(t) => {
            let t = t.clone();
            let g = &c.app.games[i];
            p.rect_filled(inner, CornerRadius::same(10), mix(hex(&g.accent), hex(&g.accent2), 0.5));
            if crate::icons::has_custom(g) || g.by_store() {
                cover(p, &t, inner, Color32::WHITE);
            } else {
                let s = inner.height() * 0.8;
                p.image(t.id(), Rect::from_center_size(inner.center(), Vec2::splat(s)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
        }
        None => {
            let g = &c.app.games[i];
            gradient(p, inner, hex(&g.accent), hex(&g.accent2), false);
            p.text(inner.center(), Align2::CENTER_CENTER, &g.short, black(20.0), Color32::WHITE);
        }
    }
    // the name along the bottom, on a shade
    let g = &c.app.games[i];
    let cap = Rect::from_min_max(Pos2::new(inner.min.x, inner.max.y - 24.0), inner.max);
    p.rect_filled(cap, CornerRadius { nw: 0, ne: 0, sw: 10, se: 10 }, Color32::from_black_alpha(120));
    p.text(cap.center(), Align2::CENTER_CENTER, elide(&g.name, 24), semi(11.5), Color32::WHITE);
    if g.state() == State::Update {
        p.circle_filled(inner.right_top() + Vec2::new(-10.0, 10.0), 6.0, c.app.pal.accent2);
    }
    if hot {
        for (e, a) in [(9.0, 0x30u8), (6.0, 0x70), (4.0, 0xFF)] {
            p.rect_stroke(r.expand(e - 3.0), CornerRadius::same(16 + e as u8), Stroke::new(if a == 0xFF { 4.0_f32 } else { 2.0 }, alpha(teal, a)), StrokeKind::Outside);
        }
    }
    clicked
}
pub fn channels(c: &mut Ctl, ui: &mut egui::Ui, body: Rect, full: Rect) {
    let pal = c.app.pal;
    let light = pal.light;
    let teal = pal.teal();
    if let Some(g) = c.app.chan_prev {
        channel_page(c, ui, full, g);
        return;
    }
    let row: Vec<usize> = c.app.home_row();
    let shown = picked(c, &row);
    let per_page = CH_COLS * 3;
    let pages = row.len().div_ceil(per_page).max(1);
    let at = row.iter().position(|&i| i == shown).unwrap_or(0);
    let page = at / per_page;
    let page_w = CH_COLS as f32 * (CH_W + CH_GAP);
    let grid_w = page_w - CH_GAP;
    let grid = Rect::from_min_size(Pos2::new(body.center().x - grid_w / 2.0, body.min.y + 6.0), Vec2::new(grid_w, 3.0 * (CH_H + CH_GAP) - CH_GAP));
    let off = ui.ctx().animate_value_with_time(ui.id().with("chan-off"), page as f32 * page_w, 0.22);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(grid.expand(14.0)));
    child.set_clip_rect(grid.expand(14.0));
    // the grid runs down each column of three, then on to the next column
    for (k, &i) in row.iter().enumerate() {
        let (pg, inpg) = (k / per_page, k % per_page);
        let (col, rr) = (inpg / 3, inpg % 3);
        let r = Rect::from_min_size(Pos2::new(grid.min.x + pg as f32 * page_w + col as f32 * (CH_W + CH_GAP) - off, grid.min.y + rr as f32 * (CH_H + CH_GAP)), Vec2::new(CH_W, CH_H));
        let key = format!("tile:{}", c.app.games[i].id);
        if channel_tile(c, &mut child, i, r, &key) {
            crate::sound::play(crate::sound::Sfx::Open);
            c.app.chan_prev = Some(i);
            c.app.nav.focus = Some("chp:1:1".into());
        }
    }
    // empty channels fill the rest of the page
    {
        let p = ui.painter();
        for k in row.len()..(pages * per_page) {
            let (pg, inpg) = (k / per_page, k % per_page);
            if pg != page {
                continue;
            }
            let (col, rr) = (inpg / 3, inpg % 3);
            let r = Rect::from_min_size(Pos2::new(grid.min.x + col as f32 * (CH_W + CH_GAP), grid.min.y + rr as f32 * (CH_H + CH_GAP)), Vec2::new(CH_W, CH_H));
            p.rect_filled(r, CornerRadius::same(16), if light { alpha(hex("#e9eaec"), 0xC0) } else { alpha(hex("#20252b"), 0xC0) });
            p.rect_stroke(r, CornerRadius::same(16), Stroke::new(2.0_f32, if light { hex("#d4d6d9") } else { hex("#363d45") }), StrokeKind::Inside);
        }
    }
    // the page arrows
    for (right, show) in [(false, page > 0), (true, page + 1 < pages)] {
        if !show {
            continue;
        }
        let x = if right { grid.max.x + 40.0 } else { grid.min.x - 40.0 };
        let r = Rect::from_center_size(Pos2::new(x, grid.center().y), Vec2::new(26.0, 44.0));
        let resp = ui.interact(r, ui.id().with(("chan-arrow", right)), Sense::click());
        let pts = if right { vec![r.left_top(), r.right_center(), r.left_bottom()] } else { vec![r.right_top(), r.left_center(), r.right_bottom()] };
        ui.painter().add(egui::Shape::convex_polygon(pts, mix(hex("#7fd6f5"), teal, 0.5), Stroke::new(2.5_f32, Color32::WHITE)));
        if resp.clicked() {
            let np = if right { page + 1 } else { page - 1 };
            if let Some(&g) = row.get(np * per_page) {
                crate::sound::play(crate::sound::Sfx::Move);
                c.app.sel = g;
                c.app.nav.focus = Some(format!("tile:{}", c.app.games[g].id));
            }
        }
    }
    // the bar at the bottom: a curve up in the middle for the clock, Menu on the left and Mail on the right
    let bar = Rect::from_min_max(Pos2::new(full.min.x, full.max.y - 200.0), full.max);
    let fill_top = if light { hex("#ececee") } else { hex("#262b31") };
    let fill_bottom = if light { hex("#d9dadd") } else { hex("#1b1f24") };
    let sx = bar.width() / 1200.0;
    let y = |v: f32| bar.min.y + v;
    let x = |v: f32| bar.min.x + v * sx;
    let mut top: Vec<Pos2> = vec![Pos2::new(x(0.0), y(52.0)), Pos2::new(x(360.0), y(52.0))];
    let curve = |a: Pos2, c1: Pos2, c2: Pos2, b: Pos2, out: &mut Vec<Pos2>| {
        for k in 1..=16 {
            let t = k as f32 / 16.0;
            let u = 1.0 - t;
            out.push(Pos2::new(
                u * u * u * a.x + 3.0 * u * u * t * c1.x + 3.0 * u * t * t * c2.x + t * t * t * b.x,
                u * u * u * a.y + 3.0 * u * u * t * c1.y + 3.0 * u * t * t * c2.y + t * t * t * b.y,
            ));
        }
    };
    curve(Pos2::new(x(360.0), y(52.0)), Pos2::new(x(420.0), y(52.0)), Pos2::new(x(440.0), y(12.0)), Pos2::new(x(500.0), y(12.0)), &mut top);
    top.push(Pos2::new(x(700.0), y(12.0)));
    curve(Pos2::new(x(700.0), y(12.0)), Pos2::new(x(760.0), y(12.0)), Pos2::new(x(780.0), y(52.0)), Pos2::new(x(840.0), y(52.0)), &mut top);
    top.push(Pos2::new(x(1200.0), y(52.0)));
    {
        let p = ui.painter();
        // filled as vertical strips from the curve down
        let mut m = egui::Mesh::default();
        for (k, pt) in top.iter().enumerate() {
            m.colored_vertex(*pt, fill_top);
            m.colored_vertex(Pos2::new(pt.x, bar.max.y), fill_bottom);
            if k > 0 {
                let b = (k * 2) as u32;
                m.add_triangle(b - 2, b - 1, b);
                m.add_triangle(b - 1, b + 1, b);
            }
        }
        for k in 1..8 {
            let e = k as f32 * 2.0;
            let shadow: Vec<Pos2> = top.iter().map(|p| *p - Vec2::new(0.0, e)).collect();
            p.add(egui::Shape::line(shadow, Stroke::new(2.0_f32, Color32::from_black_alpha(if light { 4 } else { 12 }))));
        }
        p.add(egui::Shape::mesh(m));
        let rim: Vec<Pos2> = top.iter().map(|p| *p + Vec2::new(0.0, 9.0)).collect();
        p.add(egui::Shape::line(rim, Stroke::new(3.0_f32, teal)));
        let now = chrono::Local::now();
        p.text(Pos2::new(bar.center().x, y(58.0)), Align2::CENTER_CENTER, now.format("%-H:%M").to_string(), FontId::new(50.0, FontFamily::Proportional), if light { hex("#8a8e93") } else { hex("#b5bcc3") });
        p.text(Pos2::new(bar.center().x, y(96.0)), Align2::CENTER_CENTER, now.format("%a %-d/%-m").to_string(), semi(19.0), if light { hex("#8a8e93") } else { hex("#8f979f") });
    }
    for (right, key, glyph, label) in [(false, "hb:menu", "\u{E700}", "Menu"), (true, "hb:album", "\u{E91B}", "Album")] {
        let center = Pos2::new(if right { bar.max.x - 46.0 - 48.0 } else { bar.min.x + 46.0 + 48.0 }, y(40.0 + 48.0));
        let r = Rect::from_center_size(center, Vec2::splat(96.0));
        let (clicked, hot) = c.hit(ui, r, key);
        let p = ui.painter();
        p.circle_filled(center, 46.0, if light { hex("#f4f5f6") } else { hex("#22272d") });
        p.circle_stroke(center, 46.0, Stroke::new(3.0_f32, alpha(teal, if hot { 0xFF } else { 0x90 })));
        let inner = Rect::from_center_size(center, Vec2::splat(78.0));
        p.circle_filled(center, 39.0, if light { Color32::WHITE } else { hex("#3a424b") });
        let _ = inner;
        p.text(center, Align2::CENTER_CENTER, glyph, icon(26.0), teal);
        if hot {
            p.circle_stroke(center, 50.0, Stroke::new(3.0_f32, teal));
            p.text(center + Vec2::new(0.0, 62.0), Align2::CENTER_CENTER, label, semi(13.0), pal.text());
        }
        if clicked {
            do_home_action(c.app, key, shown);
        }
    }
    if c.app.nav.focus.is_none() && c.app.dialog.is_none() && !row.is_empty() {
        c.app.nav.focus = Some(format!("tile:{}", c.app.games[shown].id));
    }
}
/// a game's channel page: its name big, its picture in a frame, and big rounded buttons
fn channel_page(c: &mut Ctl, ui: &mut egui::Ui, full: Rect, g: usize) {
    let pal = c.app.pal;
    let light = pal.light;
    let teal = pal.teal();
    let stage = Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + full.height() * 0.64));
    {
        let p = ui.painter();
        channels_background(&pal, p, full);
        if let Some(t) = c.app.faces.get(&c.app.games[g].id) {
            cover(p, t, stage, alpha(Color32::WHITE, 0x40));
        }
        let bg = hex("#090C0F");
        gradient(p, Rect::from_min_max(stage.min, Pos2::new(stage.max.x, stage.center().y)), alpha(bg, if light { 0x60 } else { 0xD8 }), alpha(bg, if light { 0x20 } else { 0x70 }), true);
        gradient(p, Rect::from_min_max(Pos2::new(stage.min.x, stage.center().y), stage.max), alpha(bg, if light { 0x20 } else { 0x70 }), alpha(bg, if light { 0x08 } else { 0x30 }), true);
        p.line_segment([Pos2::new(full.min.x, stage.max.y), Pos2::new(full.max.x, stage.max.y)], Stroke::new(3.0_f32, if light { hex("#4a4f55") } else { hex("#0b0d10") }));
        // the name: a big rounded outline
        let name = c.app.games[g].name.clone();
        let size = if name.chars().count() > 22 { 50.0 } else { 70.0 };
        let pos = Pos2::new(stage.center().x, stage.min.y + 100.0);
        let edge = mix(teal, Color32::BLACK, 0.35);
        for k in 0..16 {
            let a = k as f32 / 16.0 * std::f32::consts::TAU;
            p.text(pos + Vec2::new(a.cos(), a.sin()) * 4.0, Align2::CENTER_CENTER, &name, black(size), edge);
        }
        p.text(pos, Align2::CENTER_CENTER, &name, black(size), if light { Color32::WHITE } else { hex("#f4fbff") });
        p.text(pos + Vec2::new(0.0, size * 0.62 + 10.0), Align2::CENTER_CENTER, subtitle(c.app, g), semi(17.0), if light { hex("#6b7076") } else { hex("#b5bcc3") });
        // the framed picture
        let frame = Rect::from_center_size(Pos2::new(stage.center().x, pos.y + size * 0.62 + 140.0), Vec2::splat(190.0));
        for e in 1..6 {
            p.rect_filled(frame.translate(Vec2::new(0.0, 6.0)).expand(e as f32 * 4.0), CornerRadius::same(24 + e * 4), Color32::from_black_alpha(10));
        }
        p.rect_filled(frame, CornerRadius::same(24), if light { Color32::WHITE } else { hex("#2a3038") });
        p.rect_stroke(frame, CornerRadius::same(24), Stroke::new(2.0_f32, if light { hex("#c4c7cb") } else { hex("#47505a") }), StrokeKind::Inside);
        tile_face_on_card(c.app, p, g, frame.shrink(9.0), 19);
    }
    // the channel before and after
    for right in [false, true] {
        let r = Rect::from_center_size(Pos2::new(if right { full.max.x - 57.0 } else { full.min.x + 57.0 }, stage.center().y), Vec2::new(34.0, 58.0));
        let resp = ui.interact(r, ui.id().with(("chp-arrow", right)), Sense::click());
        let pts = if right { vec![r.left_top(), r.right_center(), r.left_bottom()] } else { vec![r.right_top(), r.left_center(), r.right_bottom()] };
        ui.painter().add(egui::Shape::convex_polygon(pts, mix(hex("#7fd6f5"), teal, 0.5), Stroke::new(2.5_f32, Color32::WHITE)));
        if resp.clicked() {
            c.app.chan_step(if right { 1 } else { -1 });
        }
    }
    // the buttons: the smaller ones, then the big two
    let gm = &c.app.games[g];
    let missing = gm.state() == State::Missing;
    let mut small: Vec<(&str, String)> = vec![];
    if gm.state() == State::Update {
        small.push(("update", "Update".into()));
    }
    small.push(("notes", "What's new".into()));
    small.push(("fav", if c.app.profiles.is_fav(&gm.id) { "Unfavourite".into() } else { "Favourite".into() }));
    if !gm.dir.is_empty() && std::path::Path::new(&gm.dir).is_dir() {
        small.push(("folder", "Game folder".into()));
    }
    small.push(("more", "More".into()));
    let start = match gm.state() {
        State::Installing => "Installing...",
        _ if missing => "Install",
        _ => "Start",
    };
    let big: [(&str, &str); 2] = [("home", "Home Menu"), ("start", start)];
    let ytop = stage.max.y + 22.0;
    let mut chosen: Option<&str> = None;
    let sw = small.len() as f32 * (170.0 + 36.0);
    for (k, (id, label)) in small.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(full.center().x - sw / 2.0 + 18.0 + k as f32 * 206.0, ytop), Vec2::new(170.0, 46.0));
        if chan_pill(c, ui, r, &format!("chp:0:{}", k), label, 17.0) {
            chosen = Some(id);
        }
    }
    for (k, (id, label)) in big.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(full.center().x - 366.0 + 18.0 + k as f32 * 366.0, ytop + 60.0), Vec2::new(330.0, 86.0));
        if chan_pill(c, ui, r, &format!("chp:1:{}", k), label, 30.0) {
            chosen = Some(id);
        }
    }
    let _ = light;
    if let Some(id) = chosen {
        match id {
            "home" => c.app.close_channel(),
            "start" => {
                c.app.close_channel();
                c.app.primary_action(g);
            }
            "update" => c.app.start_queue(vec![g]),
            "notes" => {
                c.app.close_channel();
                c.app.sel = g;
                c.app.notes_tab = "notes";
                c.app.notes_lookup(g);
                c.app.go(Page::Notes)
            }
            "fav" => c.app.toggle_favourite(g),
            "folder" => {
                let d = c.app.games[g].dir.clone();
                let _ = crate::win::shell_execute(&d, None, None, false);
            }
            "more" => {
                c.app.close_channel();
                c.app.open_game_page(g)
            }
            _ => {}
        }
    }
    if c.app.nav.focus.as_deref().map(|f| !f.starts_with("chp:")).unwrap_or(true) && c.app.dialog.is_none() {
        c.app.nav.focus = Some("chp:1:1".into());
    }
}
fn chan_pill(c: &mut Ctl, ui: &mut egui::Ui, r: Rect, key: &str, label: &str, size: f32) -> bool {
    let (clicked, hot) = c.hit(ui, r, key);
    let pal = c.app.pal;
    let light = pal.light;
    let t = ui.ctx().animate_bool_with_time(ui.id().with(("chp", key)), hot, 0.14);
    let r = r.expand2(r.size() * 0.03 * t);
    let p = ui.painter();
    let rad = CornerRadius::same((r.height() / 2.0) as u8);
    p.rect_filled(r.translate(Vec2::new(0.0, 2.0)).expand(2.0), rad, Color32::from_black_alpha(20));
    p.rect_filled(r, rad, if light { Color32::WHITE } else { hex("#3a424b") });
    gradient(p, Rect::from_min_max(Pos2::new(r.min.x + r.height() / 2.0, r.center().y), Pos2::new(r.max.x - r.height() / 2.0, r.max.y - 3.0)), alpha(if light { hex("#e4e6e9") } else { hex("#2a3038") }, 0), if light { hex("#e4e6e9") } else { hex("#2a3038") }, true);
    p.rect_stroke(r, rad, Stroke::new(if hot { 5.0_f32 } else { 3.0 }, alpha(pal.teal(), if hot { 0xFF } else { 0x70 })), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, label, semi(size), if light { hex("#4a4f55") } else { hex("#e9edf0") });
    clicked
}

// ---------- Cinema ----------
const CI_W: f32 = 176.0;
const CI_H: f32 = 104.0;
pub fn cinema(c: &mut Ctl, ui: &mut egui::Ui, body: Rect, full: Rect) {
    let pal = c.app.pal;
    let light = pal.light;
    let row = c.app.home_row();
    let shown = picked(c, &row);
    let bg = hex("#090C0F");
    let since = ui.ctx().animate_value_with_time(ui.id().with(("cin-pick", shown)), 1.0, 0.45);
    {
        let p = ui.painter();
        if !row.is_empty() {
            let id = &c.app.games[shown].id;
            // its colours filling the screen, softly
            if let Some(t) = c.app.blurs.get(id) {
                kit::picture_fade(p, t, full.expand(80.0), |_, _| 0.31 * since);
            }
            p.rect_filled(full, CornerRadius::ZERO, alpha(bg, 0x88));
            // its picture, sharp, at the top right, fading out on its left and bottom edges
            if let Some(t) = c.app.arts.get(id).or_else(|| c.app.faces.get(id)) {
                let art = Rect::from_min_size(Pos2::new(full.max.x - 640.0, full.min.y), Vec2::new(640.0, 560.0));
                let is_art = crate::icons::has_custom(&c.app.games[shown]) || c.app.games[shown].by_store();
                let a = if is_art { 1.0 } else { 0.5 } * since;
                kit::picture_fade(p, t, art, |u, v| a * (u / 0.45).min(1.0) * ((1.0 - v) / 0.45).min(1.0));
            }
        }
        gradient(p, Rect::from_min_max(Pos2::new(full.min.x, full.min.y + full.height() * 0.45), full.max), alpha(bg, 0), alpha(bg, 0xC8), true);
        // the name, big, on the left
        let dock_y = body.min.y + body.height() * 0.5;
        if row.is_empty() {
            p.text(Pos2::new(full.min.x + 70.0, dock_y - 30.0), Align2::LEFT_BOTTOM, "Welcome to Cove", black(56.0), pal.text());
        } else {
            let g = &c.app.games[shown];
            let (st, _) = state_text(c.app, shown);
            let sub = [g.platform.clone(), Some(st)].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  \u{2022}  ").to_uppercase();
            let name = elide(&g.name, 26);
            for k in 1..5 {
                p.text(Pos2::new(full.min.x + 70.0, dock_y - 22.0 + k as f32), Align2::LEFT_BOTTOM, &name, black(56.0), Color32::from_black_alpha(30));
            }
            p.text(Pos2::new(full.min.x + 70.0, dock_y - 22.0), Align2::LEFT_BOTTOM, &name, black(56.0), alpha(pal.text(), (255.0 * since) as u8));
            p.text(Pos2::new(full.min.x + 72.0, dock_y - 96.0), Align2::LEFT_BOTTOM, sub, semi(14.0), hex("#C9CCC8"));
        }
    }
    // the dock: frosted glass round the row of icons
    let dock = Rect::from_min_size(Pos2::new(full.min.x + 44.0, body.min.y + body.height() * 0.5), Vec2::new(full.width() - 88.0, CI_H + 40.0));
    {
        let p = ui.painter();
        p.rect_filled(dock, CornerRadius::same(30), if light { Color32::from_white_alpha(0x7A) } else { Color32::from_white_alpha(0x30) });
        p.rect_stroke(dock, CornerRadius::same(30), Stroke::new(1.2_f32, if light { Color32::from_white_alpha(0xA0) } else { Color32::from_white_alpha(0x38) }), StrokeKind::Inside);
    }
    let gap = 18.0;
    let at = row.iter().position(|&i| i == shown).unwrap_or(0) as f32;
    let per = ((dock.width() - 104.0 + gap) / (CI_W + gap)).floor().max(1.0);
    let first = (at - per + 1.0).max(0.0).min(at);
    let off = ui.ctx().animate_value_with_time(ui.id().with("cin-off"), first * (CI_W + gap), 0.18);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(dock));
    child.set_clip_rect(dock.expand2(Vec2::new(0.0, 30.0)));
    let mut name_x = None;
    let mut draw_last = None;
    for (k, &i) in row.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(dock.min.x + 34.0 + k as f32 * (CI_W + gap) - off, dock.min.y + 20.0), Vec2::new(CI_W, CI_H));
        let key = format!("tile:{}", c.app.games[i].id);
        let (clicked, hot) = c.hit(&mut child, r, &key);
        if hot {
            name_x = Some(r.center().x);
            draw_last = Some((i, r, key.clone()));
        } else {
            cinema_tile(c, &child, i, r, 0.0);
        }
        if clicked {
            c.app.primary_action(i);
        }
    }
    // the picked one lifts and shines, over the rest
    if let Some((i, r, key)) = draw_last {
        let t = ui.ctx().animate_bool_with_time(ui.id().with(("cin-lift", key)), true, 0.22);
        cinema_tile(c, &child, i, r, t);
    }
    if let (Some(x), false) = (name_x, row.is_empty()) {
        let x = ui.ctx().animate_value_with_time(ui.id().with("cin-name"), x, 0.16);
        let p = ui.painter();
        let name = c.app.games[shown].name.clone();
        p.text(Pos2::new(x + 1.0, dock.max.y + 23.0), Align2::CENTER_CENTER, &name, semi(16.0), Color32::from_black_alpha(150));
        p.text(Pos2::new(x, dock.max.y + 22.0), Align2::CENTER_CENTER, &name, semi(16.0), pal.text());
    }
    home_ui::buttons(c, ui, Pos2::new(body.center().x, dock.max.y + 90.0), shown);
    if c.app.nav.focus.is_none() && c.app.dialog.is_none() && !row.is_empty() {
        c.app.nav.focus = Some(format!("tile:{}", c.app.games[shown].id));
    }
}
fn cinema_tile(c: &Ctl, ui: &egui::Ui, i: usize, r: Rect, lift: f32) {
    let r = Rect::from_center_size(r.center(), r.size() * (1.0 + 0.16 * lift));
    let p = ui.painter();
    for e in 1..6 {
        p.rect_filled(r.translate(Vec2::new(0.0, 4.0)).expand(e as f32 * 3.0), CornerRadius::same(18 + e * 3), Color32::from_black_alpha(14));
    }
    let g = &c.app.games[i];
    match c.app.faces.get(&g.id) {
        Some(t) if crate::icons::has_custom(g) || g.by_store() => {
            let mut child = p.clone();
            child.set_clip_rect(r);
            p.rect_filled(r, CornerRadius::same(18), Color32::BLACK);
            cover(&child, t, r, Color32::WHITE);
        }
        Some(t) => {
            gradient(p, r, hex(&g.accent), hex(&g.accent2), false);
            let s = r.height() * 0.7;
            p.image(t.id(), Rect::from_center_size(r.center(), Vec2::splat(s)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            p.rect_filled(r, CornerRadius::same(18), mix(hex(&g.accent), hex(&g.accent2), 0.5));
            p.text(r.center(), Align2::CENTER_CENTER, &g.short, black(22.0), Color32::WHITE);
        }
    }
    if lift > 0.0 {
        gradient(p, Rect::from_min_max(r.min, r.center()), alpha(Color32::WHITE, (60.0 * lift) as u8), alpha(Color32::WHITE, 0), true);
        p.rect_stroke(r, CornerRadius::same(18), Stroke::new(1.5_f32, alpha(Color32::WHITE, (0x60 as f32 * lift) as u8)), StrokeKind::Inside);
    }
    if g.state() == State::Update {
        p.circle_filled(r.right_top() + Vec2::new(-12.0, 12.0), 6.0, c.app.pal.accent2);
    }
}

// ---------- the Menu (Channels' Menu button: what the round buttons do on the other styles) ----------
pub fn menu(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let rows = all_actions(app);
    let mut picked = None;
    let mut close = false;
    let screen = ctx.content_rect();
    // three across where it fits, else two; each a big coloured square with its name and a line under it
    let cols = if screen.width() >= 1000.0 { 3 } else { 2 };
    let cell = Vec2::new(300.0, 76.0);
    let width = cols as f32 * cell.x + (cols - 1) as f32 * 10.0;
    card(ctx, &pal, width, |ui| {
        ui.label(egui::RichText::new("MORE").font(semi(11.5)).color(pal.teal()));
        ui.label(egui::RichText::new("Everything on Home").font(semi(24.0)));
        ui.add_space(12.0);
        egui::ScrollArea::vertical().max_height((screen.height() - 230.0).max(200.0)).show(ui, |ui| {
            egui::Grid::new("more-grid").spacing(Vec2::splat(10.0)).show(ui, |ui| {
                for (n, (key, glyph, c1, c2, title, sub)) in rows.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(cell, Sense::hover());
                    let mut c = Ctl { app: &mut *app };
                    let (clicked, hot) = c.hit(ui, r, &format!("d:menu:{}", key));
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(14), if hot { pal.n(0.20) } else { pal.n(0.12) });
                    if hot {
                        p.rect_stroke(r, CornerRadius::same(14), Stroke::new(2.5_f32, pal.accent), StrokeKind::Inside);
                    }
                    let pic = Rect::from_min_size(r.min + Vec2::new(12.0, 12.0), Vec2::splat(52.0));
                    round_gradient(p, pic, 12.0, hex(c1), hex(c2), false);
                    p.text(pic.center(), Align2::CENTER_CENTER, *glyph, icon(24.0), Color32::WHITE);
                    let x = pic.max.x + 14.0;
                    p.text(Pos2::new(x, r.center().y - 10.0), Align2::LEFT_CENTER, title, semi(16.5), pal.text());
                    p.text(Pos2::new(x, r.center().y + 12.0), Align2::LEFT_CENTER, super::elide(sub, 30), text(12.5), pal.muted());
                    if clicked {
                        picked = Some(*key);
                    }
                    if (n + 1) % cols == 0 {
                        ui.end_row();
                    }
                }
            });
        });
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
            if dbutton(app, ui, "d:menu:close", "Close", false, true) {
                close = true;
            }
        });
    });
    if let Some(k) = picked {
        let s = app.sel;
        do_home_action(app, k, s);
    } else if !close {
        *keep = Some(Dialog::Menu);
    } else {
        crate::sound::play(crate::sound::Sfx::Back);
    }
}
