// Home in its two main looks (Home.cs, Styles.cs):
//   Glow     as on a dual-screen handheld: the picked game big over its own colours, a frosted tab bar, and under it
//            the games as a grid of rounded icons starting with "Jump back in!"; dots mark the free places
//   Console  a flat screen with one row of big square games, the picked one's name over it, round buttons under it
use super::kit::*;
use super::*;

fn picked(c: &mut Ctl, row: &[usize]) -> usize {
    let jump = c.app.nav.focus.as_deref().map(|f| f.starts_with("jump:") || f.starts_with("while:")).unwrap_or(false);
    if let Some(f) = c.app.focused_game().filter(|i| jump || row.contains(i)) {
        c.app.sel = f;
    } else if !row.contains(&c.app.sel) {
        if let Some(&f) = row.first() {
            c.app.sel = f;
        }
    }
    c.app.sel
}
/// is the focus on this one? (with the mouse in use too: the picked game keeps its frame)
fn on_it(app: &App, key: &str) -> bool {
    app.dialog.is_none() && app.nav.focus.as_deref() == Some(key)
}

// ---------- a game's tile ----------
/// a game's square in the current style: its picture, name (`named`), badge, star and the frame when it's picked
pub fn tile(c: &mut Ctl, ui: &mut egui::Ui, i: usize, rect: Rect, key: &str, named: bool) -> bool {
    let (clicked, hot) = c.hit(ui, rect, key);
    let on = on_it(c.app, key) || (hot && c.app.nav.pad_used);
    let hover = hot && !on;
    let glow = c.app.style == "glow";
    let grow = ui.ctx().animate_value_with_time(ui.id().with(("grow", key)), if on && glow { 1.06 } else if hover { 1.04 } else { 1.0 }, 0.16);
    let r = Rect::from_center_size(rect.center(), rect.size() * grow);
    let rad = tile_radius(c.app.style, rect.width()) * grow;
    let gid = c.app.games[i].id.clone();
    let z = fx_ui::tile_zoom(c.app, &gid, on);
    let light = c.app.pal.light;
    let p = &ui.painter().clone();
    if glow {
        let big = rect.width() > 120.0;
        drop_shadow(p, r, rad, if big { 14.0 } else { 9.0 }, if big { 4.0 } else { 2.0 }, if light { 0.2 } else { 0.5 });
    } else {
        drop_shadow(p, r, rad, 10.0, 2.0, if light { 0.2 } else { 0.4 });
    }
    game_face(c.app, p, i, r, rad, z);
    if named {
        name_on(p, r, &c.app.games[i].name);
    }
    if glow {
        gloss(p, r, rad, 0x30, 0x08, 0.42, 0.0, 0);
    }
    // games that aren't installed are a little faded
    if c.app.games[i].inst.is_none() && !on {
        let a = if light { 0.35 } else { 0.45 } * if hover { 0.4 } else { 1.0 };
        p.rect_filled(r, CornerRadius::same(rad as u8), alpha(c.app.pal.bg, (a * 255.0) as u8));
    }
    if glow {
        pale_frame(p, &c.app.pal, r, rad);
    }
    let needs = c.app.needs_files(i);
    marks(c.app, p, i, r, rad, needs);
    let s = ui.ctx().animate_value_with_time(ui.id().with(("mark", key)), if on { 1.0 } else if hover { 0.38 } else { 0.0 }, 0.12);
    tile_mark(c.app, p, r, rad, if on { s * breath(ui) } else { s });
    if hover && c.app.dialog.is_none() {
        fx_ui::hover_tag(ui.ctx(), c.app, i, r);
    }
    if !c.app.nav.pad_used && c.app.dialog.is_none() && ui.rect_contains_pointer(rect) && ui.input(|x| x.pointer.secondary_clicked()) {
        c.app.open_game_page(i);
    }
    clicked
}
/// the name along a tile's bottom, over a dark fade
fn name_on(p: &egui::Painter, r: Rect, name: &str) {
    let size = r.width();
    let fs = (size * 0.07).max(10.5);
    let mut job = egui::text::LayoutJob::simple(name.to_string(), semi(fs), Color32::WHITE, size * 0.9);
    job.wrap.max_rows = 2;
    let g = p.layout_job(job);
    let h = fs * 1.6 + g.size().y + size * 0.045;
    let cap = Rect::from_min_max(Pos2::new(r.min.x, r.max.y - h), r.max);
    let s = [(0.0, Color32::TRANSPARENT), (0.55, Color32::from_black_alpha(0xB8)), (1.0, Color32::from_black_alpha(0xD0))];
    shade(p, cap, 0.0, |_, v| stops(v, &s));
    p.galley(Pos2::new(r.min.x + size * 0.05, cap.min.y + fs * 1.6), g, Color32::WHITE);
}
/// a tile's badge (an update, what's happening to it) and the favourites' star
fn marks(app: &App, p: &egui::Painter, i: usize, r: Rect, rad: f32, needs: bool) {
    let g = &app.games[i];
    let pal = &app.pal;
    let glow = app.style == "glow";
    let dark = hex("#0A0E11");
    let badge = match g.state() {
        State::Update => Some(("UPDATE", pal.accent2, dark)),
        State::Installing => Some(("INSTALLING", pal.accent2, dark)),
        State::Updating => Some(("UPDATING", pal.accent2, dark)),
        State::Converting => Some(("CONVERTING", pal.accent2, dark)),
        State::Uninstalling => Some(("UNINSTALLING", pal.accent2, dark)),
        _ if app.playing.as_ref().map(|x| x.g == i).unwrap_or(false) => Some(("SUSPENDED", pal.accent, dark)),
        _ if needs => Some(("NEEDS FILES", hex("#e8453c"), Color32::WHITE)),
        _ => None,
    };
    if let Some((s, fill, ink)) = badge {
        let f = FontId::new(10.5, FontFamily::Name("bold".into()));
        let w = width(p, s, f.clone());
        let m = if glow { 9.0 } else { 8.0 };
        let b = Rect::from_min_size(r.min + Vec2::splat(m), Vec2::new(w + 14.0, 19.0));
        p.rect_filled(b, CornerRadius::same(if glow { 9 } else { 3 }), fill);
        p.text(b.center(), Align2::CENTER_CENTER, s, f, ink);
    }
    // its console, on the corner
    if let Some(s) = crate::folders::platform_of(g).filter(|_| glow && badge.is_none() && r.width() > 100.0).as_deref().and_then(|x| short_console(x).map(|s| (s, crate::folders::colours(x).0))) {
        let f = FontId::new(11.5, FontFamily::Name("bold".into()));
        let w = width(p, s.0, f.clone()) + 16.0;
        let b = Rect::from_min_size(r.min + Vec2::splat(2.0), Vec2::new(w.max(32.0), 24.0));
        p.rect_filled(b, CornerRadius { nw: (rad - 2.0) as u8, ne: 0, sw: 0, se: 11 }, theme::raw(s.1));
        p.text(b.center(), Align2::CENTER_CENTER, s.0, f, Color32::WHITE);
    }
    if app.profiles.is_fav(&g.id) {
        let s = r.width() * 0.16;
        let m = if glow { 8.0 } else { r.width() * 0.04 };
        let at = Pos2::new(r.max.x - m - s / 2.0, r.min.y + m + s / 2.0);
        p.circle_filled(at, s / 2.0, hex("#f2c230"));
        p.text(at, Align2::CENTER_CENTER, G_STAR_ON, icon(s * 0.55), theme::raw("#0A0E11"));
    }
}
/// the frame and growth of a tile that isn't a game (a folder, Back): where it's drawn, how round, pressed
fn other_tile(c: &mut Ctl, ui: &mut egui::Ui, rect: Rect, key: &str, draw: impl FnOnce(&App, &egui::Painter, Rect, u8, f32)) -> bool {
    let (clicked, hot) = c.hit(ui, rect, key);
    let on = on_it(c.app, key) || (hot && c.app.nav.pad_used);
    let glow = c.app.style == "glow";
    let grow = ui.ctx().animate_value_with_time(ui.id().with(("grow", key)), if on && glow { 1.06 } else if hot && !on { 1.04 } else { 1.0 }, 0.16);
    let r = Rect::from_center_size(rect.center(), rect.size() * grow);
    let rad = tile_radius(c.app.style, rect.width()) * grow;
    let p = ui.painter();
    drop_shadow(p, r, rad, if glow { 14.0 } else { 10.0 }, if glow { 4.0 } else { 2.0 }, if c.app.pal.light { 0.22 } else { 0.45 });
    let fan = ui.ctx().animate_bool_with_time(ui.id().with(("fan", key)), on || hot, 0.18);
    draw(c.app, p, r, rad as u8, fan);
    let s = ui.ctx().animate_value_with_time(ui.id().with(("mark", key)), if on { 1.0 } else if hot { 0.38 } else { 0.0 }, 0.12);
    tile_mark(c.app, p, r, rad, if on { s * breath(ui) } else { s });
    clicked
}
fn folder(c: &mut Ctl, ui: &mut egui::Ui, name: &str, rect: Rect) -> bool {
    other_tile(c, ui, rect, &format!("folder:{}", name), |app, p, r, rad, open| console_tile(app, p, name, r, rad as f32, open))
}
fn folder_back(c: &mut Ctl, ui: &mut egui::Ui, rect: Rect) -> bool {
    other_tile(c, ui, rect, "folder-back", |_, p, r, rad, _| {
        let (a, b) = (hex("#5b6670"), hex("#8a959e"));
        shade(p, r, rad as f32, |u, v| diag(a, b, u, v));
        p.text(r.center() - Vec2::new(0.0, r.height() * 0.06), Align2::CENTER_CENTER, "\u{E72B}", icon(r.width() * 0.36), Color32::WHITE);
        p.text(Pos2::new(r.center().x, r.max.y - r.height() * 0.16), Align2::CENTER_CENTER, "Back", semi(r.width() * 0.11), Color32::WHITE);
    })
}
/// what the big title says: the folder or game picked, or a welcome when there's nothing
fn words(app: &App, row: &[usize], shown: usize) -> (String, String) {
    if let Some((t, s, _)) = folder_hero(app) {
        return (t, s);
    }
    if row.is_empty() {
        return if app.folders_on() { ("Your folders".into(), "Each console has a folder: A opens it.".into()) } else { ("Welcome to Cove".into(), "No games installed yet: Discover has them all.".into()) };
    }
    let g = &app.games[shown];
    let mut parts: Vec<String> = vec![];
    match app.nav.focus.as_deref() {
        Some(f) if f.starts_with("jump:") => parts.push("Jump back in!".into()),
        Some(f) if f.starts_with("while:") => {
            let days = App::last_played_any(g).map(|t| (chrono::Local::now() - t).num_days()).unwrap_or(0);
            parts.push(format!("Last played {} days ago", days));
        }
        _ => {}
    }
    parts.extend(g.platform.clone().or_else(|| g.store_name().map(String::from)));
    parts.push(state_text(app, shown).0);
    parts.extend(g.inst.as_ref().map(|x| x.label()).filter(|v| !v.is_empty()));
    let t = App::played_seconds(g);
    if t > 60.0 {
        parts.push(format!("{} played", playtime::format(t)));
    }
    let mut said = std::collections::HashSet::new();
    parts.retain(|s| !s.is_empty() && said.insert(s.clone()));
    (g.name.clone(), parts.join("   \u{2022}   "))
}
fn first_focus(c: &mut Ctl, row: &[usize], shown: usize) {
    if c.app.nav.focus.is_some() || c.app.dialog.is_some() {
        return;
    }
    c.app.nav.focus = if row.is_empty() {
        if c.app.home_folder.is_some() { Some("folder-back".into()) } else { c.app.folder_tiles().first().map(|f| format!("folder:{}", f)) }
    } else {
        Some(format!("tile:{}", c.app.games[shown].id))
    };
}

// ---------- Glow ----------
pub fn glow(c: &mut Ctl, ui: &mut egui::Ui, full: Rect) {
    let pal = c.app.pal;
    let light = pal.light;
    let row = c.app.home_row();
    let shown = picked(c, &row);
    const TILE: f32 = 132.0;
    const GAP: f32 = 24.0;
    const PITCH: f32 = TILE + GAP;
    const PAD: f32 = 22.0;
    // the grid shows whole rows only, never a cut-off one; the top half has the rest
    let spare = full.height() - 84.0 - 92.0 - 62.0;
    let seen = (((spare * 1.45 / 2.25 + GAP - 2.0 * PAD) / PITCH) as usize).max(1);
    let area_h = seen as f32 * PITCH - GAP + 2.0 * PAD;
    let hero_h = full.height() - 66.0 - area_h - 92.0;
    let hero = Rect::from_min_size(full.min, Vec2::new(full.width(), hero_h));
    if !row.is_empty() && folder_hero(c.app).is_none() {
        c.app.load_hero(shown);
    }
    crate::hang::time("g:hero", || top_half(c, ui, hero, &row, shown));
    tab_bar(c, ui, Pos2::new(full.center().x, hero.max.y + 44.0), shown);

    // what's in the grid, in order
    enum Cell {
        Jump(usize),
        Back,
        Game(usize, usize),
        While(usize),
        Folder(String),
    }
    let mut cells = vec![];
    if c.app.home_folder.is_none() {
        let (last, old) = to_play(c.app, ui);
        cells.extend(last.map(Cell::Jump));
        cells.extend(row.iter().enumerate().map(|(k, &i)| Cell::Game(k, i)));
        cells.extend(old.map(Cell::While));
        cells.extend(c.app.folder_tiles().into_iter().map(Cell::Folder));
    } else {
        cells.push(Cell::Back);
        cells.extend(row.iter().enumerate().map(|(k, &i)| Cell::Game(k, i)));
    }
    let cols = (((full.width() - 120.0) / PITCH) as usize).clamp(3, 9);
    // a wide card that has no room at a row's end lets the next one go first
    let mut at = vec![];
    let mut n = 0usize;
    let mut k = 0;
    while k < cells.len() {
        let wide = matches!(cells[k], Cell::Jump(_) | Cell::While(_));
        if wide && n % cols == cols - 1 {
            if k + 1 < cells.len() && !matches!(cells[k + 1], Cell::While(_)) {
                cells.swap(k, k + 1);
                at.push(n);
                n += 1;
                k += 1;
                continue;
            }
            n += 1;
        }
        at.push(n);
        n += 1 + wide as usize;
        k += 1;
    }
    let key_of = |app: &App, cell: &Cell| match cell {
        Cell::Jump(i) => format!("jump:{}", app.games[*i].id),
        Cell::While(i) => format!("while:{}", app.games[*i].id),
        Cell::Game(_, i) => format!("tile:{}", app.games[*i].id),
        Cell::Folder(f) => format!("folder:{}", f),
        Cell::Back => "folder-back".to_string(),
    };
    let rows = n.div_ceil(cols).max(seen);

    // which row is on top: it follows the picked one, or the wheel, a whole row at a time
    let x0 = full.center().x - (cols as f32 * PITCH - GAP) / 2.0;
    let area = Rect::from_min_size(Pos2::new(x0 - PAD, hero.max.y + 92.0), Vec2::new(cols as f32 * PITCH - GAP + 2.0 * PAD, area_h));
    let id = egui::Id::new("glow-scroll");
    let (mut first, mut wheel, was) = ui.data(|d| d.get_temp::<(usize, f32, Option<String>)>(id)).unwrap_or_default();
    let focus = c.app.nav.focus.clone();
    if focus != was {
        if let Some(k) = focus.as_ref().and_then(|f| cells.iter().position(|x| key_of(c.app, x) == *f)) {
            let r = at[k] / cols;
            first = first.min(r).max((r + 1).saturating_sub(seen));
        }
    }
    if c.app.dialog.is_none() && ui.rect_contains_pointer(area) {
        wheel += ui.input(|i| i.raw_scroll_delta.y);
        while wheel.abs() >= 40.0 {
            first = if wheel < 0.0 { first + 1 } else { first.saturating_sub(1) };
            wheel -= 40.0 * wheel.signum();
            // one notch is one row
            if wheel.abs() < 120.0 {
                wheel = 0.0;
            }
        }
    }
    first = first.min(rows - seen);
    ui.data_mut(|d| d.insert_temp(id, (first, wheel, focus)));
    let off = ui.ctx().animate_value_with_time(id.with("off"), first as f32 * PITCH, if fx_ui::reduced() { 0.0 } else { 0.18 });

    // the frosted panel
    let p = ui.painter();
    drop_shadow(p, area, 34.0, 18.0, 3.0, if light { 0.10 } else { 0.35 });
    let (a, b) = if light { (Color32::from_white_alpha(0xB8), Color32::from_white_alpha(0x70)) } else { (alpha(mix(pal.bg, pal.ink, 0.15), 0xD0), alpha(mix(pal.bg, pal.accent, 0.22), 0xD0)) };
    shade(p, area, 34.0, |_, v| stops(v, &[(0.0, a), (1.0, b)]));
    p.rect_stroke(area, CornerRadius::same(34), Stroke::new(1.5_f32, Color32::from_white_alpha(if light { 0xFF } else { 0x2A })), StrokeKind::Inside);

    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(area));
    inner.set_clip_rect(area.shrink(1.0));
    let ui2 = &mut inner;
    let place = |n: usize| Pos2::new(x0 + (n % cols) as f32 * PITCH, area.min.y + PAD + (n / cols) as f32 * PITCH - off);
    let mut full_at = vec![false; rows * cols];
    for (cell, &n) in cells.iter().zip(&at) {
        let key = key_of(c.app, cell);
        let wide = matches!(cell, Cell::Jump(_) | Cell::While(_));
        full_at[n] = true;
        if wide {
            full_at[n + 1] = true;
        }
        let lift = if let Cell::Game(k, _) = cell { fx_ui::cascade(c.app, *k) } else { 0.0 };
        let r = Rect::from_min_size(place(n) + Vec2::new(0.0, lift), Vec2::new(if wide { TILE + PITCH } else { TILE }, TILE));
        if !r.intersects(area) {
            // out of sight, but the arrows can go there
            if c.app.dialog.is_none() {
                c.app.nav.add(&key, r);
            }
            continue;
        }
        match cell {
            Cell::Jump(i) | Cell::While(i) => {
                if wide_card(c, ui2, *i, r, &key, matches!(cell, Cell::Jump(_))) {
                    c.app.primary_action(*i);
                }
            }
            Cell::Game(_, i) => {
                if tile(c, ui2, *i, r, &key, false) {
                    c.app.primary_action(*i);
                }
            }
            Cell::Folder(f) => {
                if folder(c, ui2, f, r) {
                    c.app.open_folder(f);
                }
            }
            Cell::Back => {
                if folder_back(c, ui2, r) {
                    c.app.close_folder();
                }
            }
        }
    }
    // dots in the free places
    for k in (0..rows * cols).filter(|&k| !full_at[k]) {
        ui2.painter().circle(place(k) + Vec2::splat(TILE / 2.0), 5.0, alpha(pal.ink, 0x12), Stroke::new(1.6_f32, alpha(pal.ink, 0x50)));
    }
    // more rows than fit: a small pill of dots beside the panel says where you are; a click goes there
    if rows > seen {
        let stops_n = rows - seen + 1;
        let shown_n = stops_n.min(9);
        let h = shown_n as f32 * 18.0 + 12.0;
        let bar = Rect::from_center_size(Pos2::new(area.max.x + 22.0, area.center().y), Vec2::new(24.0, h));
        let p = ui.painter();
        p.add(bar_shape(&pal, bar, 12.0));
        let now = if stops_n <= 9 { first } else { (first as f32 / (stops_n - 1) as f32 * 8.0).round() as usize };
        for k in 0..shown_n {
            let dot = Pos2::new(bar.center().x, bar.min.y + 15.0 + k as f32 * 18.0);
            p.circle_filled(dot, if k == now { 5.0 } else { 4.0 }, if k == now { iisu_pair(c.app).0 } else { alpha(pal.ink, 0x48) });
            let hit = ui.interact(Rect::from_center_size(dot, Vec2::new(24.0, 18.0)), id.with(("dot", k)), Sense::click());
            if hit.clicked() && c.app.dialog.is_none() {
                let to = if stops_n <= 9 { k } else { k * (stops_n - 1) / 8 };
                ui.data_mut(|d| d.insert_temp(id, (to, 0.0f32, c.app.nav.focus.clone())));
            }
        }
    }
    first_focus(c, &row, shown);
}
/// two games to go on with, of every installed one: the one played last, and one you liked that's been left for a
/// month (another one each day). Looked up once a second
fn to_play(app: &App, ui: &egui::Ui) -> (Option<usize>, Option<usize>) {
    let id = egui::Id::new("glow-to-play");
    let now = ui.input(|i| i.time);
    if let Some((at, n, l)) = ui.data(|d| d.get_temp::<(f64, usize, (Option<usize>, Option<usize>))>(id)) {
        if now - at < 1.0 && n == app.games.len() {
            return l;
        }
    }
    let played: Vec<_> = (0..app.games.len()).filter(|&i| !app.games[i].hidden && app.games[i].inst.is_some()).filter_map(|i| App::last_played_any(&app.games[i]).map(|t| (t, i))).collect();
    let last = played.iter().max_by_key(|x| x.0).map(|x| x.1);
    let today = chrono::Local::now();
    let mut old: Vec<usize> = played.iter().filter(|x| (today - x.0).num_days() >= 30 && Some(x.1) != last).map(|x| x.1).collect();
    old.sort_by(|&a, &b| playtime::total(&app.games[b].id).total_cmp(&playtime::total(&app.games[a].id)));
    old.truncate(7);
    let old = if old.is_empty() { None } else { Some(old[chrono::Datelike::ordinal(&today) as usize % old.len()]) };
    ui.data_mut(|d| d.insert_temp(id, (now, app.games.len(), (last, old))));
    (last, old)
}
/// the picked game, big: its wide picture (or its icon's colours) behind, fading into the background
fn top_half(c: &mut Ctl, ui: &mut egui::Ui, r: Rect, row: &[usize], shown: usize) {
    let pal = c.app.pal;
    let light = pal.light;
    let fh = folder_hero(c.app);
    let p = &ui.painter().with_clip_rect(r);
    let mask = |v: f32| ((0.98 - v) / 0.48).clamp(0.0, 1.0);
    if fh.is_none() && !row.is_empty() {
        let wide = c.app.wide_art(shown);
        let id = &c.app.games[shown].id;
        let since = ui.ctx().animate_value_with_time(ui.id().with(("hero-in", id, wide.is_some())), 1.0, 0.4);
        if let Some(t) = c.app.blurs.get(id) {
            let a = if wide.is_some() { 0.3 } else if light { 0.45 } else { 0.6 };
            // blurred out at its sides too, as a soft patch of colour
            let side = |u: f32| (u.min(1.0 - u) / 0.18).clamp(0.0, 1.0);
            // its own colours under it: many icons are see-through
            let g = &c.app.games[shown];
            let (ca, cb) = (hex(&g.accent), hex(&g.accent2));
            shade(p, r, 0.0, |u, v| alpha(diag(ca, cb, u, v), (mask(v) * a * 0.6 * since * 255.0) as u8));
            picture_fade(p, t, r, |u, v| mask(v) * side(u) * a * since);
        }
        if let Some(t) = &wide {
            // a screenshot is busier than a store's picture: softer, so the name stays easy to read
            let shot = c.app.heroes.get(id).map(|h| h.is_none()).unwrap_or(true);
            let a = if light { 0.55 } else { 0.8 } * if shot { 0.55 } else { 1.0 };
            // soft at its sides, as a picture behind mist
            let side = |u: f32| (u.min(1.0 - u) / 0.24).clamp(0.0, 1.0);
            picture_fade(p, t, r, |u, v| mask(v) * (0.25 + 0.75 * side(u)) * a * since);
        }
        // darker (or lighter) at the top, behind the bars
        let bg = pal.bg;
        shade(p, r, 0.0, |_, v| {
            let a = if v < 0.3 { 144.0 - 128.0 * v / 0.3 } else { 16.0 + 16.0 * (v - 0.3) / 0.7 };
            alpha(bg, (a * mask(v)) as u8)
        });
    }
    let (title, sub) = words(c.app, row, shown);
    let game = fh.is_none() && !row.is_empty();
    if game {
        shot_stack(c, ui, r, shown);
        c.app.load_logo(shown);
        achievements(c.app, &ui.painter().with_clip_rect(r), r, shown);
        if let Some(l) = c.app.logos.get(&c.app.games[shown].id).cloned().flatten() {
            logo_title(c.app, ui, r, &l, &c.app.games[shown].id, &sub);
            return;
        }
    }
    // the glossy card with the name beside it, together in the middle
    let mut job = egui::text::LayoutJob::simple(title, black(40.0), pal.text(), 600.0);
    job.wrap.max_rows = 2;
    let name = p.layout_job(job);
    let line = p.layout_no_wrap(sub, semi(14.0), alpha(pal.text(), if light { 0x90 } else { 0x86 }));
    let w = name.size().x.max(line.size().x);
    let y = r.min.y + (r.height() + 64.0) / 2.0;
    let card = Rect::from_min_size(Pos2::new(r.center().x - (184.0 + w) / 2.0, y - 75.0), Vec2::splat(150.0));
    drop_shadow(p, card, 22.0, 22.0, 6.0, if light { 0.28 } else { 0.5 });
    match &fh {
        Some((_, _, Some(f))) => console_tile(c.app, p, f, card, 22.0, 1.0),
        Some(_) | None if fh.is_some() || row.is_empty() => {
            p.rect_filled(card, CornerRadius::same(22), mix(hex("#5b6670"), hex("#8a959e"), 0.5));
            p.text(card.center(), Align2::CENTER_CENTER, if fh.is_some() { "\u{E72B}" } else { G_LIBRARY }, icon(56.0), Color32::WHITE);
        }
        _ => game_face(c.app, p, shown, card, 22.0, 1.0),
    }
    if !matches!(fh, Some((_, _, Some(_)))) {
        gloss(p, card, 22.0, 0x30, 0x08, 0.45, 0.0, 0);
        pale_frame(p, &pal, card, 22.0);
    }
    let h = name.size().y + 6.0 + line.size().y;
    let at = Pos2::new(card.max.x + 34.0, y - h / 2.0);
    if !light {
        for (d, a) in [(3.0, 40), (2.0, 60), (1.0, 80)] {
            p.galley_with_override_text_color(at + Vec2::new(0.0, d), name.clone(), Color32::from_black_alpha(a));
        }
    }
    let nh = name.size().y;
    p.galley(at, name, pal.text());
    p.galley(at + Vec2::new(2.0, nh + 6.0), line, pal.text());
}
/// a logo (drawn at `k` of its size) with its shadow under it
pub fn logo_at(p: &egui::Painter, pal: &Palette, l: &crate::app::Logo, at: Rect, k: f32, since: f32) {
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    // a white logo on a light theme needs a darker shadow to stand out
    let times = if pal.light && l.bright { 3 } else { 1 };
    for _ in 0..times {
        p.image(l.shadow.id(), at.expand(32.0 * k).translate(Vec2::new(0.0, 4.0)), whole, Color32::from_white_alpha((if pal.light { 150.0 } else { 220.0 } * since) as u8));
    }
    p.image(l.tex.id(), at, whole, Color32::from_white_alpha((255.0 * since) as u8));
}
/// the picked game's name as its logo, in the middle, with the line about it on a small bar under it
fn logo_title(app: &App, ui: &egui::Ui, r: Rect, l: &crate::app::Logo, id: &str, sub: &str) {
    let p = &ui.painter().with_clip_rect(r);
    let pal = &app.pal;
    let s = l.tex.size_vec2();
    let k = (460.0 / s.x).min(132.0 / s.y).min(1.0);
    let since = ui.ctx().animate_value_with_time(ui.id().with(("logo-in", id)), 1.0, 0.3);
    let mid = Pos2::new(r.center().x, r.min.y + 80.0 + (r.height() - 80.0 - 44.0) / 2.0);
    let at = Rect::from_center_size(mid, s * k);
    logo_at(p, pal, l, at, k, since);
    let w = width(p, sub, semi(14.0));
    let bar = Rect::from_center_size(Pos2::new(r.center().x, r.max.y - 22.0), Vec2::new(w + 36.0, 30.0));
    p.add(bar_shape(pal, bar, 15.0));
    p.text(bar.center(), Align2::CENTER_CENTER, sub, semi(14.0), pal.text());
}
/// your newest screenshots of the game, in a small pile at the bottom left: they open in the Album
fn shot_stack(c: &mut Ctl, ui: &mut egui::Ui, r: Rect, shown: usize) {
    let shots = c.app.shots_of(shown);
    let Some(first) = shots.first() else { return };
    let tex = c.app.album_picture(&first.file, 400);
    let pal = c.app.pal;
    let at = Rect::from_min_size(Pos2::new(r.min.x + 28.0, r.max.y - 124.0), Vec2::new(190.0, 107.0));
    let (clicked, hot) = c.hit(ui, at, "hero:shots");
    let up = ui.ctx().animate_bool_with_time(ui.id().with("shots-up"), hot, 0.14);
    let p = &ui.painter().clone();
    let top = at.translate(Vec2::new(-2.0 * up, -4.0 * up));
    // a sheet behind it for the second and third one
    for k in (1..shots.len().min(3)).rev() {
        let d = k as f32 * (6.0 + 2.0 * up);
        let sheet = top.translate(Vec2::new(d, d));
        drop_shadow(p, sheet, 13.0, 8.0, 2.0, 0.18);
        p.rect_filled(sheet, CornerRadius::same(13), if pal.light { mix(Color32::WHITE, pal.accent, 0.05 * k as f32) } else { mix(pal.bg, pal.ink, 0.42 - 0.12 * k as f32) });
        p.rect_stroke(sheet, CornerRadius::same(13), Stroke::new(1.2_f32, alpha(pal.ink, 0x30)), StrokeKind::Inside);
    }
    drop_shadow(p, top, 13.0, 10.0, 3.0, 0.25);
    p.rect_filled(top, CornerRadius::same(13), mix(pal.bg, pal.ink, 0.2));
    if let Some(t) = tex {
        picture(p, &t, top, 13.0, 1.0, Color32::WHITE);
    }
    pale_frame(p, &pal, top, 13.0);
    let label = if shots.len() == 1 { "1 screenshot".to_string() } else { format!("{} screenshots", shots.len()) };
    let w = width(p, &label, semi(13.0)) + 44.0;
    let b = Rect::from_min_max(top.max - Vec2::new(w + 9.0, 35.0), top.max - Vec2::splat(9.0));
    let (fill, ink) = if pal.light { (Color32::from_white_alpha(0xE8), theme::raw("#3A3648")) } else { (Color32::from_black_alpha(0xB0), Color32::WHITE) };
    p.rect_filled(b, CornerRadius::same(13), fill);
    p.text(Pos2::new(b.min.x + 18.0, b.center().y), Align2::CENTER_CENTER, "\u{E722}", icon(14.0), ink);
    p.text(Pos2::new(b.min.x + 32.0, b.center().y), Align2::LEFT_CENTER, label, semi(13.0), ink);
    if hot {
        tile_mark(c.app, p, top, 13.0, if on_it(c.app, "hero:shots") { breath(ui) } else { 0.38 });
    }
    if clicked {
        crate::sound::play(crate::sound::Sfx::Open);
        c.app.dialog = Some(Dialog::Album { game: Some(first.game.clone()), big: None });
    }
}
/// how many achievements you have, on a card off the screen's edge
fn achievements(app: &mut App, p: &egui::Painter, r: Rect, shown: usize) {
    let pal = app.pal;
    let (got, all) = app.trophy_count(shown);
    let app = &*app;
    if got > 0 {
        // a card with its icon, off the screen's edge
        let t = format!("{} / {}", got, all);
        let w = width(p, "Achievements", semi(14.0)).max(width(p, &t, semi(16.0)) + 26.0);
        let b = Rect::from_min_max(Pos2::new(r.max.x - 24.0 - w - 84.0, r.max.y - 72.0), Pos2::new(r.max.x + 40.0, r.max.y - 8.0));
        p.add(bar_shape(&pal, b, 16.0));
        let i = Rect::from_min_size(b.min + Vec2::splat(8.0), Vec2::splat(48.0));
        game_face(app, p, shown, i, 10.0, 1.0);
        trophy(p, Pos2::new(i.max.x + 22.0, b.min.y + 21.0), 19.0, theme::raw("#FFC94D"), theme::raw("#FF9A1F"));
        p.text(Pos2::new(i.max.x + 38.0, b.min.y + 21.0), Align2::LEFT_CENTER, t, semi(16.0), pal.text());
        p.text(Pos2::new(i.max.x + 12.0, b.min.y + 44.0), Align2::LEFT_CENTER, "Achievements", semi(14.0), alpha(pal.text(), 0xB0));
    }
}
/// the second colour of a button's icon
fn mate(key: &str) -> Color32 {
    theme::raw(match key {
        "hb:all" => "#7A5CFF",
        "hb:consoles" => "#2F6BFF",
        "hb:ach" => "#FF9A1F",
        "hb:friends" => "#19B59A",
        "hb:plaza" => "#F0622A",
        "hb:tv" => "#A04DFF",
        "hb:info" => "#5B8CFF",
        "hb:update" => "#FF3F5E",
        "hb:menu" => "#FF7A1C",
        _ => "#6E6A86",
    })
}
/// the plaza: someone jumping, arms up, on a round square
fn plaza_sign(p: &egui::Painter, at: Pos2, size: f32, a: Color32, b: Color32) {
    let k = size / 28.0;
    let q = |x: f32, y: f32| at + Vec2::new(x, y) * k;
    p.circle_filled(q(0.0, -8.0), 4.9 * k, a);
    let s = |c| Stroke::new(3.4 * k, c);
    p.add(egui::Shape::line(vec![q(-9.0, -8.0), q(-4.5, 0.0), q(4.5, 0.0), q(9.0, -8.0)], s(mix(a, b, 0.35))));
    p.add(egui::Shape::line(vec![q(-5.0, 8.5), q(-1.8, 2.0), q(1.8, 2.0), q(5.0, 8.5)], s(mix(a, b, 0.6))));
    for (x, y) in [(-9.0, -8.0), (9.0, -8.0), (-5.0, 8.5), (5.0, 8.5)] {
        p.circle_filled(q(x, y), 1.7 * k, mix(a, b, 0.4));
    }
    p.add(egui::Shape::ellipse_stroke(q(0.0, 11.0), Vec2::new(11.5, 2.9) * k, Stroke::new(2.0 * k, b)));
}
/// one frosted pill of big icons in two colours each; the picked one says its name
fn tab_bar(c: &mut Ctl, ui: &mut egui::Ui, at: Pos2, shown: usize) {
    const CELL: f32 = 62.0;
    let pal = c.app.pal;
    let light = pal.light;
    let mut acts = styles_home::home_actions(c.app);
    acts.insert(1, ("hb:consoles", G_PAD, hex("#4fd0ff"), "Consoles".into()));
    if let Some(k) = acts.iter().position(|a| a.0 == "hb:friends") {
        acts.insert(k + 1, ("hb:plaza", "\u{E716}", hex("#ffb84d"), "Plaza".into()));
    }
    let p = &ui.painter().clone();
    let open: Vec<f32> = acts
        .iter()
        .map(|(key, _, _, label)| {
            let on = on_it(c.app, key) || (!c.app.nav.pad_used && c.app.nav.rect_of(key).map(|r| ui.rect_contains_pointer(r)).unwrap_or(false) && c.app.dialog.is_none());
            ui.ctx().animate_bool_with_time(ui.id().with(("tab", *key)), on, 0.14) * (width(p, label, semi(16.0)) + 16.0)
        })
        .collect();
    let w = acts.len() as f32 * CELL + open.iter().sum::<f32>() + 28.0;
    let bar = Rect::from_center_size(at, Vec2::new(w, 68.0));
    p.add(bar_shape(&pal, bar, 34.0));
    let mut x = bar.min.x + 14.0;
    for ((key, g, col, label), more) in acts.iter().zip(open) {
        let r = Rect::from_min_size(Pos2::new(x + 3.0, at.y - 27.0), Vec2::new(CELL - 6.0 + more, 54.0));
        let (clicked, hot) = c.hit(ui, r, key);
        if hot || on_it(c.app, key) {
            let (a, b) = iisu_pair(c.app);
            p.rect_filled(r, CornerRadius::same(27), if light { Color32::WHITE } else { Color32::from_white_alpha(0x1C) });
            frame(p, r, 27.0, 3.5, a, b, 1.0);
        }
        // a light grey is hard to see on white
        let (a, b) = if light { (mix(*col, mate(key), 0.25), mate(key)) } else { (mix(*col, Color32::WHITE, 0.15), mix(*col, mate(key), 0.6)) };
        let mid = Pos2::new(x + CELL / 2.0, at.y);
        if *key == "hb:ach" {
            trophy(p, mid, 28.0, a, b);
        } else if *key == "hb:plaza" {
            plaza_sign(p, mid, 28.0, a, b);
        } else {
            text_grad(p, mid, g, icon(28.0), a, b, 0.55);
        }
        if more > 8.0 {
            p.with_clip_rect(r).text(Pos2::new(x + CELL - 2.0, at.y), Align2::LEFT_CENTER, label, semi(16.0), pal.text());
        }
        if *key == "hb:consoles" {
            key_tag(p, &pal, Pos2::new(r.max.x - 6.0, r.min.y - 2.0), "LS");
        }
        x += CELL + more;
        if clicked {
            styles_home::do_home_action(c.app, key, shown);
        }
    }
}
/// a game over two places, on its own wide picture: the one played last (`jump`), or one that's been left a while
fn wide_card(c: &mut Ctl, ui: &mut egui::Ui, i: usize, rect: Rect, key: &str, jump: bool) -> bool {
    let (clicked, hot) = c.hit(ui, rect, key);
    let on = on_it(c.app, key) || (hot && c.app.nav.pad_used);
    if hot || on {
        c.app.load_hero(i);
    }
    let k = ui.ctx().animate_value_with_time(ui.id().with(("wide-grow", key)), if on { 1.04 } else if hot { 1.02 } else { 1.0 }, 0.18);
    let r = Rect::from_center_size(rect.center(), rect.size() * k);
    let rad = tile_radius("glow", rect.height()) * k;
    let says = if jump { "Jump back in!" } else { "Been a while..." };
    let p = &ui.painter().clone();
    drop_shadow(p, r, rad, 14.0, 4.0, if c.app.pal.light { 0.2 } else { 0.5 });
    let wide = c.app.wide_art(i);
    let g = &c.app.games[i];
    let (a, b) = (hex(&g.accent), hex(&g.accent2));
    shade(p, r, rad, |u, v| diag(a, b, u, v));
    match (wide, c.app.blurs.get(&g.id)) {
        (Some(t), _) => picture(p, &t, r, rad, 1.0, Color32::WHITE),
        (None, Some(t)) => picture(p, t, r, rad, 1.0, Color32::from_white_alpha(0x99)),
        _ => {}
    }
    let dark = [(0.0, Color32::from_black_alpha(0x10)), (1.0, Color32::from_black_alpha(0xB0))];
    shade(p, r, rad, |_, v| stops(v, &dark));
    // its icon, small, at the bottom left
    let s = 55.4;
    let small = Rect::from_min_size(Pos2::new(r.min.x + 14.0, r.max.y - 14.0 - s), Vec2::splat(s));
    game_face(c.app, p, i, small, 10.0, 1.0);
    p.rect_stroke(small, CornerRadius::same(10), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
    let mut job = egui::text::LayoutJob::simple_singleline(g.name.clone(), semi(14.0), Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 40.0);
    let name = p.layout_job(job);
    p.galley(r.min + Vec2::new(16.0, 12.0), name, Color32::WHITE);
    let w = width(p, says, semi(14.0)) + if jump { 54.0 } else { 28.0 };
    let go = Rect::from_min_max(Pos2::new(r.max.x - 14.0 - w, r.max.y - 46.0), Pos2::new(r.max.x - 14.0, r.max.y - 15.0));
    let (fill, ink) = if c.app.pal.light { (Color32::from_white_alpha(0xE0), theme::raw("#3A3648")) } else { (Color32::from_black_alpha(0xA0), Color32::WHITE) };
    p.rect_filled(go, CornerRadius::same(15), fill);
    p.rect_stroke(go, CornerRadius::same(15), Stroke::new(1.4_f32, Color32::from_white_alpha(0xA0)), StrokeKind::Inside);
    if jump {
        let dot = Pos2::new(go.min.x + 18.0, go.center().y);
        p.circle_stroke(dot, 9.5, Stroke::new(1.8_f32, ink));
        p.text(dot, Align2::CENTER_CENTER, "A", semi(12.0), ink);
    }
    p.text(Pos2::new(go.max.x - 14.0, go.center().y), Align2::RIGHT_CENTER, says, semi(14.0), ink);
    pale_frame(p, &c.app.pal, r, rad);
    let m = ui.ctx().animate_value_with_time(ui.id().with(("wide-mark", key)), if on { 1.0 } else if hot { 0.38 } else { 0.0 }, 0.12);
    tile_mark(c.app, p, r, rad, if on { m * breath(ui) } else { m });
    clicked
}

// ---------- Console ----------
pub fn console(c: &mut Ctl, ui: &mut egui::Ui, full: Rect) {
    let pal = c.app.pal;
    let row = c.app.home_row();
    let shown = picked(c, &row);
    const SIZE: f32 = 244.0;
    const PITCH: f32 = 253.0;
    // the heights: 84 for the top bar, the row 294, 46 between, the buttons 89, 62 at the bottom; the rest shared out
    let spare = (full.height() - 84.0 - 294.0 - 46.0 - 89.0 - 62.0).max(0.0);
    let y = full.min.y + 84.0 + spare * 0.55 / 1.55 + 36.0;
    let back = c.app.folders_on() && c.app.home_folder.is_some();
    let folders = c.app.folder_tiles();
    let lead = back as usize;
    let count = lead + row.len() + folders.len();
    let at = match c.app.nav.focus.as_deref() {
        Some("folder-back") => 0,
        Some(f) if f.starts_with("folder:") => lead + row.len() + folders.iter().position(|t| Some(t.as_str()) == f.strip_prefix("folder:")).unwrap_or(0),
        _ => lead + row.iter().position(|&i| i == shown).unwrap_or(0),
    };
    // the row slides only as far as it has to: part of the next one shows on each side
    let id = ui.id().with("console-to");
    let mut to = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
    let (x, pad) = (60.0 + at as f32 * PITCH, SIZE * 0.45);
    if x - pad < to {
        to = x - pad;
    } else if x + SIZE + pad > to + full.width() {
        to = x + SIZE + pad - full.width();
    }
    to = to.min(120.0 + (count + 3) as f32 * PITCH - full.width()).max(0.0);
    ui.data_mut(|d| d.insert_temp(id, to));
    let off = ui.ctx().animate_value_with_time(ui.id().with("console-off"), to, 0.2);
    let slot = |k: usize| Rect::from_min_size(Pos2::new(full.min.x + 60.0 + k as f32 * PITCH - off, y), Vec2::splat(SIZE));
    let seen = |r: Rect| r.max.x > full.min.x - 60.0 && r.min.x < full.max.x + 60.0;
    // three empty places after the last one
    for k in count..count + 3 {
        ui.painter().rect_filled(slot(k), CornerRadius::same(2), alpha(if pal.light { theme::raw("#f7f7f7") } else { hex("#11181D") }, 0xBF));
    }
    let mut title: Option<(Rect, String)> = None;
    if back {
        if folder_back(c, ui, slot(0)) {
            c.app.close_folder();
        }
    }
    for (k, &i) in row.iter().enumerate() {
        let r = slot(lead + k);
        let key = format!("tile:{}", c.app.games[i].id);
        if on_it(c.app, &key) {
            title = Some((r, c.app.games[i].name.clone()));
        }
        if !seen(r) {
            if c.app.dialog.is_none() {
                c.app.nav.add(&key, r);
            }
            continue;
        }
        if tile(c, ui, i, r, &key, true) {
            c.app.primary_action(i);
        }
    }
    for (k, f) in folders.iter().enumerate() {
        let r = slot(lead + row.len() + k);
        if on_it(c.app, &format!("folder:{}", f)) {
            title = Some((r, f.clone()));
        }
        if folder(c, ui, f, r) {
            c.app.open_folder(f);
        }
    }
    if let Some((r, name)) = title {
        ui.painter().text(Pos2::new(r.min.x + 4.0, r.min.y - 22.0), Align2::LEFT_CENTER, name, text(17.0), pal.accent);
    }
    if count == 0 {
        let (t, s) = words(c.app, &row, shown);
        ui.painter().text(Pos2::new(full.min.x + 64.0, y - 50.0), Align2::LEFT_CENTER, format!("{}  \u{2022}  {}", t, s), text(17.0), pal.accent);
    }
    buttons(c, ui, Pos2::new(full.center().x, y + SIZE + 90.0), shown);
    first_focus(c, &row, shown);
}
/// the round buttons, each icon in its own colour; the picked one's name shows under it
pub fn buttons(c: &mut Ctl, ui: &mut egui::Ui, at: Pos2, shown: usize) {
    let pal = c.app.pal;
    let acts = styles_home::home_actions(c.app);
    const PITCH: f32 = 86.0;
    let x0 = at.x - PITCH * (acts.len() as f32 - 1.0) / 2.0;
    for (k, (key, g, col, label)) in acts.iter().enumerate() {
        let ct = Pos2::new(x0 + PITCH * k as f32, at.y);
        let r = Rect::from_center_size(ct, Vec2::splat(60.0));
        let (clicked, hot) = c.hit(ui, r, key);
        let on = on_it(c.app, key);
        let p = ui.painter();
        drop_shadow(p, r.shrink(3.0), 27.0, 10.0, 1.5, if pal.light { 0.18 } else { 0.35 });
        p.circle_filled(ct, 27.0, raised(pal.light));
        if on {
            p.circle_stroke(ct, 28.5, Stroke::new(3.0_f32, pal.accent));
        }
        p.text(ct, Align2::CENTER_CENTER, *g, icon(21.0), *col);
        if hot || on {
            p.text(ct + Vec2::new(0.0, 50.0), Align2::CENTER_CENTER, label, text(14.0), pal.accent);
        }
        if clicked {
            styles_home::do_home_action(c.app, key, shown);
        }
    }
}
