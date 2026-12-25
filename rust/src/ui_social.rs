// Achievements (trophies.rs) and Friends (online.rs): two wide pages over Home.
// Achievements: your games on the left with how far you are, the picked game's list on the right, from Steam,
// RetroAchievements or Cove itself. Friends: your code and a box for theirs side by side at the top, then who's asking,
// who's playing what, and who's away, each as a card with its character and plain buttons.
use super::creator_ui::round_image;
use super::kit::*;
use super::*;
use crate::app::Dialog;
use crate::online::{Achievement, Friend};
use crate::trophies::From;

const GOLD: (&str, &str) = ("#FFC94D", "#FF9A1F");

/// a panel inside a page
fn panel(p: &egui::Painter, pal: &Palette, r: Rect, rad: u8) {
    p.rect_filled(r, CornerRadius::same(rad), if pal.light { Color32::from_black_alpha(0x0A) } else { Color32::from_white_alpha(0x0D) });
}
fn bar(p: &egui::Painter, pal: &Palette, r: Rect, part: f32, a: Color32, b: Color32) {
    let rad = r.height() / 2.0;
    p.rect_filled(r, CornerRadius::same(rad as u8), alpha(pal.ink, 0x1E));
    if part > 0.0 {
        shade(p, Rect::from_min_size(r.min, Vec2::new((r.width() * part.min(1.0)).max(r.height()), r.height())), rad, |u, _| mix(a, b, u));
    }
}
/// text cut off at a width
fn line(p: &egui::Painter, at: Pos2, s: &str, f: FontId, c: Color32, w: f32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(s.to_string(), f, c);
    job.wrap = egui::text::TextWrapping::truncate_at_width(w.max(10.0));
    let g = p.layout_job(job);
    let used = g.size().x;
    p.galley(at - Vec2::new(0.0, g.size().y / 2.0), g, c);
    used
}
/// the page's own space: (its size)
fn room(ctx: &egui::Context, w: f32, h: f32) -> Vec2 {
    let s = ctx.content_rect().size();
    Vec2::new((s.x - 130.0).min(w), (s.y - 110.0).min(h))
}

// ---------- achievements ----------
fn trophy_card(app: &mut App, ui: &mut egui::Ui, r: Rect, k: usize, a: &Achievement) {
    let pal = app.pal;
    let key = format!("d:tr:{}", k);
    let hot = Ctl { app: &mut *app }.hit(ui, r, &key).1;
    let secret = a.hidden && !a.done;
    let p = &ui.painter().clone();
    let (g1, g2) = (theme::raw(GOLD.0), theme::raw(GOLD.1));
    panel(p, &pal, r, 14);
    if a.done {
        shade(p, r, 14.0, |u, _| alpha(g1, (46.0 * (1.0 - u)) as u8));
    }
    let ic = Rect::from_min_size(r.min + Vec2::splat(11.0), Vec2::splat(52.0));
    if let Some(g) = a.icon.strip_prefix("glyph:") {
        if a.done {
            shade(p, ic, 13.0, |u, v| diag(g1, g2, u, v));
        } else {
            p.rect_filled(ic, CornerRadius::same(13), alpha(pal.ink, 0x18));
        }
        p.text(ic.center(), Align2::CENTER_CENTER, g, icon(23.0), if a.done { Color32::WHITE } else { alpha(pal.ink, 0x70) });
    } else {
        p.rect_filled(ic, CornerRadius::same(10), alpha(pal.ink, 0x18));
        let ctx = ui.ctx().clone();
        let t = if secret { None } else { app.web_pics.get_or_insert_with(crate::webimg::Images::new).get(&ctx, &a.icon, 104, 0).map(|p| p.tex.clone()) };
        match t {
            Some(t) => picture(p, &t, ic, 10.0, 1.0, if a.done { Color32::WHITE } else { Color32::from_rgba_unmultiplied(120, 120, 130, 130) }),
            None => trophy(p, ic.center(), 26.0, alpha(pal.ink, 0x50), alpha(pal.ink, 0x50)),
        }
        if !a.done {
            let at = ic.max - Vec2::splat(7.0);
            p.circle_filled(at, 11.0, mix(pal.bg, pal.ink, 0.2));
            p.text(at, Align2::CENTER_CENTER, "\u{E72E}", icon(11.0), pal.text());
        }
    }
    let x = ic.max.x + 13.0;
    let w = r.max.x - 14.0 - x;
    let right = if a.done {
        a.when.map(|d| d.format("%-d %b %Y").to_string()).unwrap_or_default()
    } else if a.rare >= 0.0 {
        format!("{:.0}% have it", a.rare.max(1.0))
    } else {
        String::new()
    };
    let rw = if right.is_empty() { 0.0 } else { width(p, &right, semi(11.5)) + 10.0 };
    line(p, Pos2::new(x, r.min.y + 20.0), if secret { "Hidden achievement" } else { &a.name }, semi(14.5), if a.done { pal.text() } else { pal.n(0.72) }, w - rw);
    if !right.is_empty() {
        // few players have it: say so in gold
        let rare = a.done && (0.0..10.0).contains(&a.rare);
        p.text(Pos2::new(r.max.x - 13.0, r.min.y + 20.0), Align2::RIGHT_CENTER, right, semi(11.5), if rare { mix(g2, pal.ink, 0.25) } else { pal.muted() });
    }
    let desc = if secret { "Keep playing to find out what this one is." } else { a.desc.as_str() };
    let mut job = egui::text::LayoutJob::simple(desc.to_string(), text(12.5), pal.muted(), w);
    job.wrap.max_rows = 2;
    let g = p.layout_job(job);
    p.galley(Pos2::new(x, r.min.y + 32.0), g, pal.muted());
    if hot {
        tile_mark(app, p, r, 14.0, if app.nav.is(&key) { breath(ui) } else { 0.3 });
    }
}
pub fn achievements(app: &mut App, ctx: &egui::Context, g: usize, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let size = room(ctx, 1180.0, 720.0);
    let (g1, g2) = (theme::raw(GOLD.0), theme::raw(GOLD.1));
    if let Some(i) = app.web_pics.as_mut() {
        i.pump(ctx);
    }
    // the picked game, then the ones played last, then the rest that's installed
    let mut games: Vec<usize> = (0..app.games.len()).filter(|&i| !app.games[i].hidden && (app.games[i].inst.is_some() || App::played_seconds(&app.games[i]) > 60.0)).collect();
    games.sort_by_cached_key(|&i| std::cmp::Reverse(App::last_played_any(&app.games[i])));
    if !games.contains(&g) {
        games.insert(0, g);
    }
    let places = app.trophy_places(g);
    let from = app.trophy.from.filter(|f| places.contains(f)).unwrap_or(places[0]);
    let list = app.trophies(g, from);
    let (mut close, mut pick, mut place, mut setup) = (false, None, None, false);
    card(ctx, &pal, size.x + 52.0, |ui| {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter().clone();
        // ----- your games
        let left = Rect::from_min_size(all.min, Vec2::new(290.0_f32.min(all.width() * 0.34), all.height()));
        trophy(&p, left.min + Vec2::new(18.0, 17.0), 30.0, g1, g2);
        p.text(left.min + Vec2::new(44.0, 17.0), Align2::LEFT_CENTER, "Achievements", semi(21.0), pal.text());
        let area = Rect::from_min_max(left.min + Vec2::new(0.0, 48.0), left.max);
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(area));
        ui2.set_clip_rect(area.expand(4.0));
        egui::ScrollArea::vertical().id_salt("tr-games").max_height(area.height()).auto_shrink(false).show(&mut ui2, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            for &i in &games {
                let (r, _) = ui.allocate_exact_size(Vec2::new(area.width() - 14.0, 60.0), Sense::hover());
                if !ui.is_rect_visible(r) {
                    app.nav.add(&format!("d:tg:{}", app.games[i].id), r);
                    if app.nav.is(&format!("d:tg:{}", app.games[i].id)) && app.nav.scroll_to {
                        ui.scroll_to_rect(r.expand(20.0), None);
                    }
                    continue;
                }
                let key = format!("d:tg:{}", app.games[i].id);
                let (clicked, hot) = Ctl { app: &mut *app }.hit(ui, r, &key);
                let (got, total) = app.trophy_count(i);
                let p = ui.painter().clone();
                if i == g {
                    p.rect_filled(r, CornerRadius::same(14), alpha(pal.accent, 0x30));
                } else if hot {
                    panel(&p, &pal, r, 14);
                }
                let ic = Rect::from_min_size(r.min + Vec2::splat(8.0), Vec2::splat(44.0));
                game_face(app, &p, i, ic, 11.0, 1.0);
                let count = format!("{}/{}", got, total);
                let cw = width(&p, &count, semi(12.5));
                let x = ic.max.x + 12.0;
                line(&p, Pos2::new(x, r.min.y + 21.0), &app.games[i].name, semi(14.0), pal.text(), r.max.x - 12.0 - cw - 10.0 - x);
                p.text(Pos2::new(r.max.x - 12.0, r.min.y + 21.0), Align2::RIGHT_CENTER, count, semi(12.5), pal.muted());
                bar(&p, &pal, Rect::from_min_max(Pos2::new(x, r.min.y + 39.0), Pos2::new(r.max.x - 12.0, r.min.y + 45.0)), got as f32 / total.max(1) as f32, g1, g2);
                if hot && app.nav.is(&key) {
                    tile_mark(app, &p, r, 14.0, breath(ui));
                }
                if clicked {
                    pick = Some(i);
                }
            }
        });
        // ----- the picked one
        let r = Rect::from_min_max(Pos2::new(left.max.x + 24.0, all.min.y), all.max);
        let ic = Rect::from_min_size(r.min, Vec2::splat(76.0));
        game_face(app, &p, g, ic, 18.0, 1.0);
        pale_frame(&p, &pal, ic, 18.0);
        let x = ic.max.x + 18.0;
        let cb = Rect::from_min_size(Pos2::new(r.max.x - 84.0, r.min.y), Vec2::new(84.0, 34.0));
        if pill(&mut Ctl { app: &mut *app }, ui, cb, "d:tr:close", None, "Close", None, true) {
            close = true;
        }
        line(&p, Pos2::new(x, r.min.y + 16.0), &app.games[g].name.clone(), semi(24.0), pal.text(), cb.min.x - 16.0 - x);
        let (got, total) = (list.got(), list.items.len());
        let says = if total == 0 { if list.loading { "Looking...".to_string() } else { "None to show here".into() } } else if got == total { format!("All {} of them. Well done!", total) } else { format!("{} of {}  \u{2022}  {}%", got, total, 100 * got / total) };
        p.text(Pos2::new(x, r.min.y + 43.0), Align2::LEFT_CENTER, says, semi(14.0), pal.muted());
        bar(&p, &pal, Rect::from_min_max(Pos2::new(x, r.min.y + 59.0), Pos2::new(r.max.x, r.min.y + 69.0)), got as f32 / total.max(1) as f32, g1, g2);
        let mut y = r.min.y + 90.0;
        // where they're from, when there's more than one place
        if places.len() > 1 {
            let mut bx = r.min.x;
            for f in &places {
                let w = width(&p, f.name(), semi(14.0)) + 34.0;
                let b = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(w, 32.0));
                if pill(&mut Ctl { app: &mut *app }, ui, b, &format!("d:tr:from{}", f.name()), None, f.name(), if *f == from { Some(mix(pal.accent, pal.bg, 0.1)) } else { None }, true) {
                    place = Some(*f);
                }
                bx += w + 8.0;
            }
            y += 44.0;
        }
        if from == From::Retro && !crate::trophies::retro_set_up() {
            let b = Rect::from_min_size(Pos2::new(r.min.x, y), Vec2::new(r.width(), 150.0));
            panel(&p, &pal, b, 16);
            p.text(b.min + Vec2::new(22.0, 26.0), Align2::LEFT_CENTER, "Free achievements, made by players", semi(17.0), pal.text());
            wrap(&p, b.min + Vec2::new(22.0, 44.0), "RetroAchievements has lists for thousands of old console games. With your user name and key there (free), this game's list and what you have of it show up here. They unlock while you play in an emulator that supports them; the PC version can't unlock them.", text(13.0), pal.muted(), b.width() - 44.0);
            if pill(&mut Ctl { app: &mut *app }, ui, Rect::from_min_size(Pos2::new(b.min.x + 22.0, b.max.y - 48.0), Vec2::new(150.0, 34.0)), "d:tr:setup", Some(G_SETTINGS), "Set it up", Some(mix(pal.accent, pal.bg, 0.1)), true) {
                setup = true;
            }
            return;
        }
        if let Some(n) = &list.note {
            let q = wrap(&p, Pos2::new(r.min.x + 2.0, y), n, text(13.0), pal.muted(), r.width() - 4.0);
            y = q.max.y + 12.0;
        }
        let mut done: Vec<&Achievement> = list.items.iter().filter(|a| a.done).collect();
        done.sort_by(|a, b| b.when.cmp(&a.when));
        let mut locked: Vec<&Achievement> = list.items.iter().filter(|a| !a.done).collect();
        locked.sort_by(|a, b| (a.hidden, b.rare).partial_cmp(&(b.hidden, a.rare)).unwrap_or(std::cmp::Ordering::Equal));
        let area = Rect::from_min_max(Pos2::new(r.min.x, y), r.max);
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(area));
        ui2.set_clip_rect(area.expand(4.0));
        egui::ScrollArea::vertical().id_salt(("tr-list", g, from.name())).max_height(area.height()).auto_shrink(false).show(&mut ui2, |ui| {
            const H: f32 = 74.0;
            const GAP: f32 = 10.0;
            let cols = if area.width() > 620.0 { 2 } else { 1 };
            let w = (area.width() - 14.0 - GAP * (cols - 1) as f32) / cols as f32;
            let mut k = 0;
            for (head, l) in [("Unlocked", done), ("Still to get", locked)] {
                if l.is_empty() {
                    continue;
                }
                let (h, _) = ui.allocate_exact_size(Vec2::new(area.width() - 14.0, 24.0), Sense::hover());
                ui.painter().text(h.left_center() + Vec2::new(2.0, 0.0), Align2::LEFT_CENTER, format!("{}  {}", head, l.len()), semi(13.0), pal.muted());
                let rows = l.len().div_ceil(cols);
                let (b, _) = ui.allocate_exact_size(Vec2::new(area.width() - 14.0, rows as f32 * (H + GAP)), Sense::hover());
                for (n, a) in l.into_iter().enumerate() {
                    let q = Rect::from_min_size(b.min + Vec2::new((n % cols) as f32 * (w + GAP), (n / cols) as f32 * (H + GAP)), Vec2::new(w, H));
                    // (one row beyond the edge stays reachable with the controller)
                    if ui.clip_rect().expand(H * 1.5).intersects(q) {
                        trophy_card(app, ui, q, k, a);
                    }
                    k += 1;
                }
            }
        });
    });
    if let Some(f) = place {
        app.trophy.from = Some(f);
    }
    if setup {
        app.settings_tab = "online";
        app.go(crate::app::Page::Settings);
        return;
    }
    if close {
        crate::sound::play(crate::sound::Sfx::Back);
        return;
    }
    if pick.is_some() {
        app.trophy.from = None;
    }
    *keep = Some(Dialog::Achievements { g: pick.unwrap_or(g) });
}

// ---------- friends ----------
/// "RL-AB12-CD34" out of whatever was pasted (a whole message too)
pub fn code_in(s: &str) -> Option<String> {
    let up = s.to_uppercase();
    regex::Regex::new(r"RL-?([A-Z0-9]{4})-?([A-Z0-9]{4})\b").unwrap().captures(&up).or_else(|| regex::Regex::new(r"^\s*([A-Z0-9]{4})-?([A-Z0-9]{4})\s*$").unwrap().captures(&up)).map(|c| format!("RL-{}-{}", &c[1], &c[2]))
}
fn since(t: chrono::DateTime<chrono::Local>) -> String {
    let m = (chrono::Local::now() - t).num_minutes().max(0);
    if m < 1 { "just now".into() } else if m < 60 { format!("for {} min", m) } else { format!("for {} h {} min", m / 60, m % 60) }
}
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Asks,
    Friend,
    Asked,
}
enum Do {
    Accept(String, String),
    Remove(String, String, &'static str),
    AskRemove(Option<String>),
    Game(usize),
}
fn friend_card(app: &mut App, ui: &mut egui::Ui, r: Rect, f: &Friend, kind: Kind, asking: bool) -> Option<Do> {
    let pal = app.pal;
    let mut out = None;
    let ctx = ui.ctx().clone();
    let key = format!("d:fr:{}", f.id);
    let on = kind == Kind::Friend && (f.online || f.playing.is_some());
    let p = &ui.painter().clone();
    panel(p, &pal, r, 18);
    let green = theme::raw("#3DBE6B");
    if on {
        shade(p, r, 18.0, |u, _| alpha(green, (38.0 * (1.0 - u)) as u8));
    }
    let hot = Ctl { app: &mut *app }.hit(ui, r, &key).1;
    // its character
    let c = Pos2::new(r.min.x + 46.0, r.center().y);
    p.circle_filled(c, 34.0, alpha(pal.ink, 0x20));
    match app.look_picture(&ctx, &f.look) {
        Some(t) => round_image(p, t.id(), c, 32.0),
        None => {
            p.text(c, Align2::CENTER_CENTER, f.name.chars().next().unwrap_or('?').to_uppercase().to_string(), semi(26.0), pal.text());
        }
    }
    if kind == Kind::Friend {
        let d = c + Vec2::new(24.0, 24.0);
        p.circle_filled(d, 10.0, mix(pal.bg, pal.ink, 0.1));
        p.circle_filled(d, 7.0, if on { green } else { theme::raw("#9AA3AB") });
    }
    let x = r.min.x + 94.0;
    // the buttons first: the words keep clear of them
    let theirs = f.playing.as_ref().and_then(|n| app.games.iter().position(|g| &g.name == n));
    let mut btns: Vec<(&str, String, bool)> = vec![];
    if asking {
        btns.push(("yes", "Remove".into(), true));
        btns.push(("no", "Keep".into(), false));
    } else {
        match kind {
            Kind::Asks => {
                btns.push(("accept", "Accept".into(), true));
                btns.push(("decline", "No thanks".into(), false));
            }
            Kind::Asked => btns.push(("cancel", "Cancel".into(), false)),
            Kind::Friend => {
                if let Some(i) = theirs {
                    btns.push(("game", if app.games[i].inst.is_some() { "Play it too".into() } else { "See the game".into() }, true));
                }
                if hot || app.nav.focus.as_deref().map(|k| k.starts_with(&format!("{}:", key))).unwrap_or(false) || ui.rect_contains_pointer(r) {
                    btns.push(("remove", "Remove".into(), false));
                }
            }
        }
    }
    let mut bx = r.max.x - 14.0;
    for (what, label, main) in btns.iter().rev() {
        let w = width(p, label, semi(14.0)) + 30.0;
        let b = Rect::from_min_size(Pos2::new(bx - w, r.center().y - 17.0), Vec2::new(w, 34.0));
        let fill = if *what == "yes" { Some(pal.red()) } else if *main { Some(mix(pal.accent, pal.bg, 0.1)) } else { None };
        if pill(&mut Ctl { app: &mut *app }, ui, b, &format!("{}:{}", key, what), None, label, fill, true) {
            out = Some(match *what {
                "accept" => Do::Accept(f.id.clone(), f.name.clone()),
                "decline" => Do::Remove(f.id.clone(), f.name.clone(), "in"),
                "cancel" => Do::Remove(f.id.clone(), f.name.clone(), "out"),
                "yes" => Do::Remove(f.id.clone(), f.name.clone(), "friend"),
                "game" => Do::Game(theirs.unwrap_or(0)),
                "no" => Do::AskRemove(None),
                _ => Do::AskRemove(Some(f.id.clone())),
            });
        }
        bx -= w + 8.0;
    }
    let w = bx - 6.0 - x;
    line(p, Pos2::new(x, r.center().y - 12.0), &f.name, semi(17.0), pal.text(), w);
    let says = if asking {
        "Take them off your list?".to_string()
    } else {
        match (kind, &f.playing) {
            (Kind::Asks, _) => "wants to be friends".into(),
            (Kind::Asked, _) => "hasn't answered yet".into(),
            (_, Some(g)) => format!("Playing {}{}", g, f.since.map(|s| format!(" {}", since(s))).unwrap_or_default()),
            (_, None) if f.online => "Online, not in a game".into(),
            _ => f.seen.map(|s| format!("Last here {}", playtime::when(Some(s)))).unwrap_or_else(|| "Away".into()),
        }
    };
    line(p, Pos2::new(x, r.center().y + 13.0), &says, text(13.0), if on { mix(green, pal.ink, if pal.light { 0.45 } else { 0.2 }) } else { pal.muted() }, w);
    if hot && app.nav.is(&key) {
        tile_mark(app, p, r, 18.0, breath(ui));
    }
    out
}
pub fn friends_page(app: &mut App, ctx: &egui::Context, mut remove_ask: Option<String>, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let size = room(ctx, 1040.0, 700.0);
    // who's online changes while you look
    if app.online.friends_at.map(|t| t.elapsed().as_secs() >= 20).unwrap_or(true) {
        app.refresh_friends();
    }
    ctx.request_repaint_after(std::time::Duration::from_secs(5));
    let me = app.friends_me();
    let code = me.as_ref().and_then(|m| crate::online::friends::my_code(&m.profile));
    let (mut close, mut plaza, mut act, mut add, mut players) = (false, false, None, None, false);
    card(ctx, &pal, size.x + 52.0, |ui| {
        let (all, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter().clone();
        p.text(all.min + Vec2::new(2.0, 17.0), Align2::LEFT_CENTER, "Friends", semi(24.0), pal.text());
        let cb = Rect::from_min_size(Pos2::new(all.max.x - 84.0, all.min.y), Vec2::new(84.0, 34.0));
        if pill(&mut Ctl { app: &mut *app }, ui, cb, "d:fr:close", None, "Close", None, true) {
            close = true;
        }
        let pb = Rect::from_min_size(Pos2::new(cb.min.x - 218.0, all.min.y), Vec2::new(210.0, 34.0));
        if pill(&mut Ctl { app: &mut *app }, ui, pb, "d:fr:plaza", Some(G_PEOPLE), "See them on the Plaza", None, true) {
            plaza = true;
        }
        let y = all.min.y + 54.0;
        let Some(me) = &me else {
            p.text(Pos2::new(all.center().x, all.center().y - 30.0), Align2::CENTER_CENTER, "You're playing as Guest", semi(20.0), pal.text());
            p.text(Pos2::new(all.center().x, all.center().y), Align2::CENTER_CENTER, "Pick your own profile and your friends are here.", text(14.0), pal.muted());
            let b = Rect::from_center_size(Pos2::new(all.center().x, all.center().y + 44.0), Vec2::new(170.0, 38.0));
            players = pill(&mut Ctl { app: &mut *app }, ui, b, "d:fr:who", None, "Who's playing?", Some(mix(pal.accent, pal.bg, 0.1)), true);
            return;
        };
        // ----- your code, and theirs
        let half = (all.width() - 16.0) / 2.0;
        let (a, b) = (Rect::from_min_size(Pos2::new(all.min.x, y), Vec2::new(half, 128.0)), Rect::from_min_size(Pos2::new(all.min.x + half + 16.0, y), Vec2::new(half, 128.0)));
        shade(&p, a, 20.0, |u, v| alpha(diag(pal.accent, pal.accent2, u, v), if pal.light { 0x38 } else { 0x50 }));
        panel(&p, &pal, b, 20);
        let c = Pos2::new(a.min.x + 62.0, a.center().y);
        p.circle_filled(c, 48.0, alpha(Color32::WHITE, 0x90));
        if let Some(t) = app.look_picture(ctx, &me.look) {
            round_image(&p, t.id(), c, 45.0);
        }
        let x = a.min.x + 126.0;
        line(&p, Pos2::new(x, a.min.y + 24.0), &format!("{}, this is your code", me.name), semi(14.0), pal.text(), a.max.x - 14.0 - x);
        p.text(Pos2::new(x, a.min.y + 54.0), Align2::LEFT_CENTER, code.as_deref().unwrap_or("Getting it..."), black(24.0), pal.text());
        let copied: Option<std::time::Instant> = ui.data(|d| d.get_temp(egui::Id::new("fr-copied")));
        let fresh = copied.map(|t| t.elapsed().as_secs() < 3).unwrap_or(false);
        if pill(&mut Ctl { app: &mut *app }, ui, Rect::from_min_size(Pos2::new(x, a.max.y - 46.0), Vec2::new(170.0, 34.0)), "d:fr:copy", Some(if fresh { "\u{E73E}" } else { "\u{E8C8}" }), if fresh { "Copied, send it!" } else { "Copy an invite" }, Some(mix(pal.accent, pal.bg, 0.1)), code.is_some()) {
            if let Some(c) = &code {
                ctx.copy_text(format!("Add me on Cove! My friend code is {} (Cove > Friends > paste it there).", c));
                ui.data_mut(|d| d.insert_temp(egui::Id::new("fr-copied"), std::time::Instant::now()));
            }
        }
        let x = b.min.x + 22.0;
        p.text(Pos2::new(x, b.min.y + 24.0), Align2::LEFT_CENTER, "Got a friend's code?", semi(14.0), pal.text());
        let f = Rect::from_min_size(Pos2::new(x, b.min.y + 42.0), Vec2::new(b.width() - 44.0, 34.0));
        let mut buf = std::mem::take(&mut app.online.friend_code);
        let resp = ui.put(f, egui::TextEdit::singleline(&mut buf).hint_text("RL-XXXX-XXXX, or the whole message").font(semi(16.0)).margin(egui::Margin::symmetric(12, 7)).vertical_align(egui::Align::Center));
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let by = b.max.y - 46.0;
        let ready = code_in(&buf);
        if (pill(&mut Ctl { app: &mut *app }, ui, Rect::from_min_size(Pos2::new(x, by), Vec2::new(120.0, 34.0)), "d:fr:add", None, "Add friend", Some(mix(pal.accent, pal.bg, 0.1)), ready.is_some()) || enter) && ready.is_some() {
            add = ready;
            buf.clear();
        }
        if pill(&mut Ctl { app: &mut *app }, ui, Rect::from_min_size(Pos2::new(x + 128.0, by), Vec2::new(130.0, 34.0)), "d:fr:paste", Some("\u{E77F}"), "Paste", None, true) {
            match arboard::Clipboard::new().and_then(|mut c| c.get_text()).ok().and_then(|t| code_in(&t)) {
                Some(c) => buf = c,
                None => {
                    app.online.friends_note = Some("There's no friend code on the clipboard.".into());
                    app.online.friends_ok = false;
                }
            }
        }
        app.online.friend_code = buf;
        let mut y = a.max.y + 14.0;
        if let Some(n) = app.online.friends_note.clone() {
            let ok = app.online.friends_ok;
            line(&p, Pos2::new(all.min.x + 4.0, y + 8.0), &n, semi(13.5), if ok { pal.teal() } else { pal.red() }, all.width() - 8.0);
            y += 28.0;
        }
        // ----- everyone
        let Some((fr, asks, asked)) = app.online.friends.clone() else {
            p.text(Pos2::new(all.center().x, (y + all.max.y) / 2.0), Align2::CENTER_CENTER, "Looking who's there...", semi(16.0), pal.muted());
            return;
        };
        let area = Rect::from_min_max(Pos2::new(all.min.x, y), all.max);
        if fr.is_empty() && asks.is_empty() && asked.is_empty() {
            // how it works, in three steps
            let w = (area.width() - 32.0) / 3.0;
            let h = (area.height()).min(210.0);
            for (k, (g, t, s)) in [("\u{E8C8}", "Copy your invite", "Send it in WhatsApp, Discord, wherever you talk."), ("\u{E8FA}", "They paste it in", "In their Cove, on this page. Or paste theirs above."), ("\u{E7FC}", "See each other play", "What they're playing, and their character on your Plaza.")].into_iter().enumerate() {
                let b = Rect::from_min_size(area.min + Vec2::new(k as f32 * (w + 16.0), 0.0), Vec2::new(w, h));
                panel(&p, &pal, b, 20);
                let c = Pos2::new(b.center().x, b.min.y + 56.0);
                shade(&p, Rect::from_center_size(c, Vec2::splat(64.0)), 32.0, |u, v| diag(pal.accent, pal.accent2, u, v));
                p.text(c, Align2::CENTER_CENTER, g, icon(26.0), Color32::WHITE);
                p.text(Pos2::new(b.center().x, b.min.y + 112.0), Align2::CENTER_CENTER, format!("{}. {}", k + 1, t), semi(16.0), pal.text());
                let g = p.layout_job({
                    let mut j = egui::text::LayoutJob::simple(s.into(), text(13.0), pal.muted(), w - 36.0);
                    j.halign = egui::Align::Center;
                    j
                });
                p.galley(Pos2::new(b.center().x, b.min.y + 130.0), g, pal.muted());
            }
            return;
        }
        let (mut here, mut away): (Vec<Friend>, Vec<Friend>) = fr.into_iter().partition(|f| f.online || f.playing.is_some());
        here.sort_by_key(|f| (f.playing.is_none(), f.name.to_lowercase()));
        away.sort_by_key(|f| std::cmp::Reverse(f.seen));
        let mut ui2 = ui.new_child(egui::UiBuilder::new().max_rect(area));
        ui2.set_clip_rect(area.expand(4.0));
        egui::ScrollArea::vertical().id_salt("fr").max_height(area.height()).auto_shrink(false).show(&mut ui2, |ui| {
            const H: f32 = 84.0;
            const GAP: f32 = 12.0;
            let cols = if area.width() > 760.0 { 2 } else { 1 };
            let w = (area.width() - 14.0 - GAP * (cols - 1) as f32) / cols as f32;
            for (head, l, kind) in [("Want to be friends", asks, Kind::Asks), ("Here now", here, Kind::Friend), ("Away", away, Kind::Friend), ("Waiting for an answer", asked, Kind::Asked)] {
                if l.is_empty() {
                    continue;
                }
                let (h, _) = ui.allocate_exact_size(Vec2::new(area.width() - 14.0, 24.0), Sense::hover());
                ui.painter().text(h.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, format!("{}  {}", head, l.len()), semi(13.5), pal.muted());
                let (b, _) = ui.allocate_exact_size(Vec2::new(area.width() - 14.0, l.len().div_ceil(cols) as f32 * (H + GAP)), Sense::hover());
                for (n, f) in l.iter().enumerate() {
                    let q = Rect::from_min_size(b.min + Vec2::new((n % cols) as f32 * (w + GAP), (n / cols) as f32 * (H + GAP)), Vec2::new(w, H));
                    act = friend_card(app, ui, q, f, kind, remove_ask.as_deref() == Some(&f.id)).or(act.take());
                }
            }
        });
    });
    if let Some(c) = add {
        app.add_friend(c);
    }
    match act {
        Some(Do::Accept(id, name)) => app.friend_action("accept", id, format!("You and {} are friends now.", name)),
        Some(Do::Remove(id, name, kind)) => {
            remove_ask = None;
            app.friend_action("remove", id, match kind { "friend" => format!("{} is off your list.", name), "in" => "Declined.".into(), _ => "Cancelled.".into() });
        }
        Some(Do::AskRemove(id)) => remove_ask = id,
        Some(Do::Game(i)) => {
            app.open_game_page(i);
            return;
        }
        None => {}
    }
    if plaza {
        app.open_plaza(ctx);
        return;
    }
    if players {
        app.open_players(None);
        return;
    }
    if close {
        crate::sound::play(crate::sound::Sfx::Back);
        return;
    }
    *keep = Some(Dialog::Friends { remove_ask });
}

#[cfg(test)]
mod tests {
    #[test]
    fn friend_codes() {
        let c = super::code_in;
        assert_eq!(c("Add me on Cove! My friend code is RL-ab12-CD34 (x)").as_deref(), Some("RL-AB12-CD34"));
        assert_eq!(c(" ab12cd34 ").as_deref(), Some("RL-AB12-CD34"));
        assert_eq!(c("hello there"), None);
        assert_eq!(c("RL-"), None);
    }
}
