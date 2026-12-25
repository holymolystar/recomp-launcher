// The console carousel (Glow only): a wheel of your consoles on the left, the picked one big in the middle and in its
// own colours, and that console's games on the right. The background is the console's: a wide picture of the game you
// played last on it, or its icon's colours. Every console's background has a fade of its own, so going fast through
// the list never makes one jump.
use super::kit::*;
use super::*;
use crate::app::Dir;

const BIG: f32 = 118.0;
const SMALL: f32 = 86.0;
const BETWEEN: f32 = 14.0;

impl App {
    /// a console's games, played last first (Steam's own times count too)
    fn con_games(&self, p: &str) -> Vec<usize> {
        let mut l = self.folder_games(p);
        l.sort_by_cached_key(|&i| std::cmp::Reverse(App::last_played_any(&self.games[i])));
        l
    }
    pub fn open_consoles(&mut self) {
        let all = self.consoles();
        if all.is_empty() {
            self.set_step("Install a game first: its console shows up here then.".to_string(), self.pal.muted());
            return;
        }
        crate::sound::play(crate::sound::Sfx::Open);
        if !all.contains(&self.con) {
            let of = self.games.get(self.sel).and_then(crate::folders::platform_of).filter(|p| all.contains(p));
            self.con = of.unwrap_or_else(|| all[0].clone());
        }
        self.go(Page::Consoles);
        self.nav.focus = Some(format!("con:{}", self.con));
    }
    /// into the picked console's games: the game picked before, else the one played last
    fn into_console(&mut self) {
        let l = self.con_games(&self.con);
        if let Some(&i) = l.iter().find(|&&i| i == self.sel).or(l.first()) {
            self.sel = i;
            self.nav.focus = Some(format!("tile:{}", self.games[i].id));
        }
    }
    /// the arrows here: up and down turn the wheel, right goes into the games, left comes back.
    /// None: the usual nearest control (to the bar at the top and from it)
    pub fn consoles_move(&mut self, d: Dir) -> Option<bool> {
        let f = self.nav.focus.clone().unwrap_or_default();
        if f.starts_with("con:") {
            let all = self.consoles();
            let k = all.iter().position(|p| *p == self.con)?;
            let to = match d {
                Dir::Up => k.checked_sub(1),
                Dir::Down => Some(k + 1).filter(|&n| n < all.len()),
                Dir::Left => None,
                Dir::Right => {
                    self.into_console();
                    return Some(true);
                }
            };
            let Some(to) = to else { return Some(false) };
            self.con = all[to].clone();
            self.nav.focus = Some(format!("con:{}", self.con));
            return Some(true);
        }
        let l = self.con_games(&self.con);
        let id = f.strip_prefix("tile:")?;
        let k = l.iter().position(|&i| self.games[i].id == id)?;
        let cols = self.con_cols.max(1);
        let to = match d {
            Dir::Left if k % cols == 0 => {
                self.nav.focus = Some(format!("con:{}", self.con));
                return Some(true);
            }
            Dir::Left => Some(k - 1),
            Dir::Right => Some(k + 1).filter(|n| n % cols != 0),
            Dir::Up => Some(k.checked_sub(cols)?),
            // a shorter last row: its last game
            Dir::Down if k / cols < (l.len() - 1) / cols => Some((k + cols).min(l.len() - 1)),
            Dir::Down => None,
        };
        let Some(&i) = to.and_then(|n| l.get(n)) else { return Some(false) };
        self.nav.focus = Some(format!("tile:{}", self.games[i].id));
        Some(true)
    }
}

/// a console's background, `a` strong
fn backdrop(c: &mut Ctl, p: &egui::Painter, full: Rect, con: &str, a: f32) {
    let pal = c.app.pal;
    let light = pal.light;
    let games = c.app.con_games(con);
    let r = Rect::from_min_size(full.min, Vec2::new(full.width(), full.height() * 0.8));
    let (ca, cb) = crate::folders::colours(con);
    let (ca, cb) = (hex(ca), hex(cb));
    let down = |v: f32| ((1.0 - v) / 0.75).clamp(0.0, 1.0);
    shade(p, full, 0.0, |u, v| alpha(diag(ca, cb, u, v), ((0.35 + 0.65 * down(v)) * if light { 74.0 } else { 96.0 } * a) as u8));
    let mut wide = None;
    for &i in games.iter().take(4) {
        wide = c.app.wide_art(i);
        if wide.is_some() {
            break;
        }
    }
    // stronger to the right: the wheel's side stays calm
    let side = |u: f32| 0.25 + 0.75 * ((u - 0.2) / 0.4).clamp(0.0, 1.0);
    let since = p.ctx().animate_bool_with_time(egui::Id::new(("con-art", con)), wide.is_some(), 0.4);
    if let Some(t) = &wide {
        picture_fade(p, t, r, |u, v| down(v) * side(u) * if light { 0.42 } else { 0.6 } * a * since);
    } else if let Some(t) = games.first().and_then(|&i| c.app.blurs.get(&c.app.games[i].id)) {
        picture_fade(p, t, r, |u, v| down(v) * side(u) * 0.35 * a);
    }
}

/// a console on the wheel; `t` is how picked it is (0 to 1)
fn card(c: &mut Ctl, ui: &mut egui::Ui, con: &str, r: Rect, t: f32, seen: f32, sel: bool) -> bool {
    let key = format!("con:{}", con);
    let (clicked, hot) = c.hit(ui, r, &key);
    let pal = c.app.pal;
    let mut p = ui.painter().clone();
    p.multiply_opacity(seen);
    let p = &p;
    let rad = 26.0;
    let (a, b) = crate::folders::colours(con);
    let (a, b) = (hex(a), mix(hex(b), hex(a), 0.45));
    drop_shadow(p, r, rad, 10.0 + 10.0 * t, 2.0 + 3.0 * t, if pal.light { 0.16 + 0.1 * t } else { 0.4 });
    // plain while it waits, in its colours when it's picked (a little darker, so white reads well on the pale ones)
    let deep = |x: Color32| {
        let bright = (x.r() as f32 * 0.3 + x.g() as f32 * 0.59 + x.b() as f32 * 0.11) / 255.0;
        mix(x, Color32::BLACK, (bright - 0.42).max(0.0) * 0.9)
    };
    let (rest_a, rest_b) = if pal.light { (Color32::WHITE, mix(Color32::WHITE, a, 0.14)) } else { (mix(pal.bg, pal.ink, 0.2), mix(mix(pal.bg, pal.ink, 0.16), a, 0.3)) };
    let (fa, fb) = (mix(rest_a, deep(a), t), mix(rest_b, deep(b), t));
    shade(p, r, rad, |u, v| diag(fa, fb, u, v));
    // its games, a few small pictures at the right
    let games = c.app.con_games(con);
    let s = r.height() * 0.5;
    let n = games.len().min(3);
    let step = s * 0.62;
    let x0 = r.max.x - 20.0 - s - step * (n as f32 - 1.0);
    for (k, &i) in games.iter().take(3).enumerate().rev() {
        let q = Rect::from_min_size(Pos2::new(x0 + step * k as f32, r.center().y - s / 2.0), Vec2::splat(s));
        drop_shadow(p, q, s * 0.24, 6.0, 2.0, 0.25);
        game_face(c.app, p, i, q, s * 0.24, 1.0);
        p.rect_stroke(q, CornerRadius::same((s * 0.24) as u8), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
    }
    // the name, as big as fits
    let x = r.min.x + 24.0;
    let fs = ((x0 - 14.0 - x) / width(p, con, black(40.0)) * 40.0).min(26.0 + 10.0 * t);
    let ink = if pal.light { mix(a, theme::raw("#2A2738"), 0.35) } else { mix(a, Color32::WHITE, 0.72) };
    p.text(Pos2::new(x, r.center().y - 9.0 - 3.0 * t), Align2::LEFT_CENTER, con, black(fs), mix(ink, Color32::WHITE, t));
    let count = format!("{} {}", games.len(), if games.len() == 1 { "game" } else { "games" });
    p.text(Pos2::new(x + 1.0, r.center().y + 17.0 + 7.0 * t), Align2::LEFT_CENTER, count, semi(13.0 + 1.5 * t), mix(pal.muted(), Color32::from_white_alpha(0xE0), t));
    pale_frame(p, &pal, r, rad);
    let on = c.app.dialog.is_none() && c.app.nav.focus.as_deref() == Some(&key);
    if on || hot {
        tile_mark(c.app, p, r, rad, if on { breath(ui) } else { 0.38 });
    } else if sel {
        // the games are being picked: this one stays marked, quietly
        tile_mark(c.app, p, r, rad, 0.3);
    }
    clicked
}

pub fn consoles(c: &mut Ctl, ui: &mut egui::Ui, body: Rect, full: Rect) {
    let pal = c.app.pal;
    let light = pal.light;
    let quick = |s: f32| if fx_ui::reduced() { 0.0 } else { s };
    let all = c.app.consoles();
    if all.is_empty() {
        c.app.go(Page::Home);
        return;
    }
    if !all.contains(&c.app.con) {
        // its last game was uninstalled or hidden
        c.app.con = all[0].clone();
        c.app.nav.focus = None;
    }
    // coming down from the bar at the top: to the picked console, whichever was nearest
    if c.app.nav.focus.as_deref().map(|f| f.starts_with("con:")).unwrap_or(false) {
        c.app.nav.focus = Some(format!("con:{}", c.app.con));
    }
    let games = c.app.con_games(&c.app.con);
    if let Some(i) = c.app.focused_game().filter(|i| games.contains(i)) {
        c.app.sel = i;
    } else if c.app.nav.focus.is_none() && c.app.dialog.is_none() {
        // back from a game's page: on that game
        c.app.nav.focus = Some(if games.contains(&c.app.sel) { format!("tile:{}", c.app.games[c.app.sel].id) } else { format!("con:{}", c.app.con) });
    }

    let back = ui.painter().clone();
    for con in &all {
        let a = ui.ctx().animate_bool_with_time(egui::Id::new(("con-back", con)), *con == c.app.con, quick(0.35));
        if a > 0.004 {
            backdrop(c, &back, full, con, a);
        }
    }

    // ----- the wheel: whole cards only
    let now = all.iter().position(|p| *p == c.app.con).unwrap_or(0);
    let list = Rect::from_min_max(Pos2::new(full.min.x + 40.0, body.min.y), Pos2::new(full.min.x + 410.0, body.max.y));
    let mid = list.center().y;
    let each = SMALL + BETWEEN;
    let around = ((list.height() / 2.0 - 8.0 - BIG / 2.0) / each).floor().max(1.0);
    let at = ui.ctx().animate_value_with_time(egui::Id::new("con-wheel"), now as f32, quick(0.2));
    let mut press = None;
    for (k, con) in all.iter().enumerate() {
        let d = k as f32 - at;
        let seen = (around + 1.0 - d.abs()).clamp(0.0, 1.0);
        if seen <= 0.0 {
            continue;
        }
        let t = (1.0 - d.abs()).max(0.0);
        let y = mid + d * each + d.clamp(-1.0, 1.0) * (BIG - SMALL) / 2.0;
        let r = Rect::from_center_size(Pos2::new(list.min.x + (310.0 + 50.0 * t) / 2.0, y), Vec2::new(310.0 + 50.0 * t, SMALL + (BIG - SMALL) * t));
        if card(c, ui, con, r, t, seen, k == now) {
            press = Some(k);
        }
    }
    let id = egui::Id::new("con-scroll");
    let mut wheel = 0.0f32;
    if c.app.dialog.is_none() {
        wheel = ui.input(|i| i.raw_scroll_delta.y);
    }
    if wheel != 0.0 && ui.rect_contains_pointer(list) {
        let acc = ui.data(|d| d.get_temp::<f32>(id.with("list"))).unwrap_or(0.0) + wheel;
        let go = acc.abs() >= 40.0;
        ui.data_mut(|d| d.insert_temp(id.with("list"), if go { 0.0 } else { acc }));
        if go {
            let to = if acc < 0.0 { (now + 1).min(all.len() - 1) } else { now.saturating_sub(1) };
            if to != now {
                c.app.con = all[to].clone();
                c.app.nav.focus = Some(format!("con:{}", c.app.con));
                crate::sound::play(crate::sound::Sfx::Move);
            }
        }
        wheel = 0.0;
    }

    // ----- the picked console's name and what you did on it
    let left = list.max.x + 30.0;
    let right = full.max.x - 60.0;
    let p = ui.painter().clone();
    let con = all[now].clone();
    let head = Pos2::new(left + 4.0, body.min.y + 44.0);
    if !light {
        p.text(head + Vec2::new(0.0, 2.0), Align2::LEFT_CENTER, &con, black(46.0), Color32::from_black_alpha(110));
    }
    p.text(head, Align2::LEFT_CENTER, &con, black(46.0), pal.text());
    let secs: f64 = games.iter().map(|&i| App::played_seconds(&c.app.games[i])).sum();
    let mut facts = vec![format!("{} {}", games.len(), if games.len() == 1 { "game" } else { "games" })];
    if secs >= 60.0 {
        let m = (secs / 60.0) as u64;
        facts.push(if m >= 60 { format!("{} h {} min played", m / 60, m % 60) } else { format!("{} min played", m) });
    }
    if let Some(&i) = games.iter().filter(|&&i| App::last_played_any(&c.app.games[i]).is_some()).max_by_key(|&&i| App::last_played_any(&c.app.games[i])) {
        facts.push(format!("Last played: {}", elide(&c.app.games[i].name, 48)));
    }
    p.text(head + Vec2::new(2.0, 40.0), Align2::LEFT_CENTER, facts.join("   \u{2022}   "), semi(14.0), alpha(pal.text(), 0xD0));

    // ----- its games, big, with their names
    const GAP: f32 = 22.0;
    const PAD: f32 = 22.0;
    const NAME: f32 = 30.0;
    let top = head.y + 66.0;
    let room = Vec2::new(right - left - 2.0 * PAD, body.max.y - 14.0 - top - 2.0 * PAD);
    let cols = (((room.x + GAP) / (160.0 + GAP)) as usize).max(1);
    let tile = ((room.x + GAP) / cols as f32 - GAP).min(room.y - NAME);
    let (px, py) = ((room.x + GAP) / cols as f32, tile + NAME + 14.0);
    let seen = (((room.y + 14.0) / py) as usize).max(1);
    let rows = games.len().div_ceil(cols).max(seen);
    c.app.con_cols = cols;
    let area = Rect::from_min_size(Pos2::new(left, top), Vec2::new(right - left, seen as f32 * py - 14.0 + 2.0 * PAD));
    p.add(bar_shape(&pal, area, 34.0));

    let focus = c.app.nav.focus.clone();
    let (mut first, mut acc, was, of) = ui.data(|d| d.get_temp::<(usize, f32, Option<String>, String)>(id)).unwrap_or_default();
    let fresh = of != con;
    if fresh {
        (first, acc) = (0, 0.0);
    }
    if focus != was || fresh {
        if let Some(k) = focus.as_ref().and_then(|f| f.strip_prefix("tile:")).and_then(|f| games.iter().position(|&i| c.app.games[i].id == f)) {
            let r = k / cols;
            first = first.min(r).max((r + 1).saturating_sub(seen));
        }
    }
    if wheel != 0.0 && ui.rect_contains_pointer(area) {
        acc += wheel;
        if acc.abs() >= 40.0 {
            first = if acc < 0.0 { first + 1 } else { first.saturating_sub(1) };
            acc = 0.0;
        }
    }
    first = first.min(rows - seen);
    ui.data_mut(|d| d.insert_temp(id, (first, acc, focus, con.clone())));
    // another console starts at its own place, without rolling there
    let off = ui.ctx().animate_value_with_time(id.with(("off", &con)), first as f32 * py, if fresh { 0.0 } else { quick(0.18) });

    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(area));
    inner.set_clip_rect(area.shrink(1.0));
    let ui2 = &mut inner;
    let place = |k: usize| Rect::from_min_size(Pos2::new(area.min.x + PAD + (k % cols) as f32 * px + (px - GAP - tile) / 2.0, area.min.y + PAD + (k / cols) as f32 * py - off), Vec2::splat(tile));
    for (k, &i) in games.iter().enumerate() {
        let r = place(k);
        if r.max.y + NAME < area.min.y || r.min.y > area.max.y {
            continue;
        }
        let key = format!("tile:{}", c.app.games[i].id);
        if home_ui::tile(c, ui2, i, r, &key, false) {
            c.app.primary_action(i);
        }
        let mut job = egui::text::LayoutJob::simple_singleline(c.app.games[i].name.clone(), semi(14.0), pal.text());
        job.wrap = egui::text::TextWrapping::truncate_at_width(tile);
        let g = ui2.painter().layout_job(job);
        ui2.painter().galley(Pos2::new(r.center().x - g.size().x / 2.0, r.max.y + 11.0), g, pal.text());
    }
    // dots in the free places, as on Home
    for k in games.len()..rows * cols {
        let at = place(k).center();
        if area.contains(at) {
            ui2.painter().circle(at, 5.0, alpha(pal.ink, 0x12), Stroke::new(1.6_f32, alpha(pal.ink, 0x50)));
        }
    }
    if rows > seen {
        let n = rows - seen + 1;
        let shown = n.min(9);
        let bar = Rect::from_center_size(Pos2::new(area.max.x + 24.0, area.center().y), Vec2::new(24.0, shown as f32 * 18.0 + 12.0));
        p.add(bar_shape(&pal, bar, 12.0));
        let on = if n <= 9 { first } else { (first as f32 / (n - 1) as f32 * 8.0).round() as usize };
        for k in 0..shown {
            let dot = Pos2::new(bar.center().x, bar.min.y + 15.0 + k as f32 * 18.0);
            p.circle_filled(dot, if k == on { 5.0 } else { 4.0 }, if k == on { iisu_pair(c.app).0 } else { alpha(pal.ink, 0x48) });
        }
    }

    if let Some(k) = press {
        if k == now {
            c.app.into_console();
        } else {
            c.app.con = all[k].clone();
            c.app.nav.focus = Some(format!("con:{}", c.app.con));
        }
    }
}
