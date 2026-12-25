// The online pages (Mail.cs, Board.cs, FriendList.cs, News.cs, Achievements.cs, ListPages.cs) and Settings > Online.
// Included from ui.rs, so it shares its helpers.
use super::*;
use super::creator_ui::round_image as creator_pic;
use crate::app::Dialog;
use crate::online::{self, board, mail};

/// a row of a list page
pub struct Row {
    pub glyph: &'static str,
    pub color: Color32,
    pub pic: Option<egui::TextureId>,
    pub title: String,
    pub text: String,
    pub right: String,
    pub bold: bool,
    pub dim: bool,
    /// what Y does (and the small button on the right)
    pub alt: Option<&'static str>,
}
impl Row {
    pub fn new(glyph: &'static str, color: Color32, title: impl Into<String>, text: impl Into<String>) -> Row {
        Row { glyph, color, pic: None, title: title.into(), text: text.into(), right: String::new(), bold: false, dim: false, alt: None }
    }
}
pub enum Ev {
    Do(usize),
    Alt(usize),
    Extra,
    Close,
}
/// a page of rows in a card: A picks a row, Y its second action, X the extra button, B closes
pub fn list_page(app: &mut App, ctx: &egui::Context, tag: &str, title: &str, sub: &str, rows: &[Row], empty: &str, extra: Option<&str>, width: f32) -> Option<Ev> {
    let pal = app.pal;
    let mut ev = None;
    card(ctx, &pal, width, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tag).font(semi(10.5)).color(pal.teal()));
            right_row(ui, |ui| {
                if dbutton(app, ui, "d:lp:close", "Close", false, true) {
                    ev = Some(Ev::Close);
                }
                if let Some(x) = extra {
                    if dbutton(app, ui, "d:lp:extra", x, true, true) {
                        ev = Some(Ev::Extra);
                    }
                }
            });
        });
        ui.label(egui::RichText::new(title).font(semi(22.0)).color(pal.text()));
        if !sub.is_empty() {
            ui.label(egui::RichText::new(sub).font(text(12.5)).color(pal.muted()));
        }
        ui.add_space(12.0);
        if rows.is_empty() {
            ui.label(egui::RichText::new(empty).font(text(13.5)).color(pal.muted()));
            return;
        }
        let w = width - 52.0;
        egui::ScrollArea::vertical().id_salt(("lp", tag)).max_height(470.0).show(ui, |ui| {
            for (k, r) in rows.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w - 12.0, 58.0), Sense::hover());
                let key = format!("d:lp:{}", k);
                let mut c = Ctl { app: &mut *app };
                let (clicked, hot) = c.hit(ui, rect, &key);
                let focused = app.nav.is(&key);
                let p = ui.painter();
                if hot {
                    p.rect_filled(rect, CornerRadius::same(12), alpha(pal.teal(), 0x30));
                    p.rect_stroke(rect, CornerRadius::same(12), Stroke::new(2.0_f32, pal.teal()), StrokeKind::Inside);
                }
                let ic = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::splat(42.0));
                if let Some(t) = r.pic {
                    p.image(t, ic, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                } else {
                    p.rect_filled(ic, CornerRadius::same(10), r.color);
                    p.text(ic.center(), Align2::CENTER_CENTER, r.glyph, icon(18.0), Color32::WHITE);
                }
                let fg = if r.dim { pal.muted() } else { pal.text() };
                let tx = ic.max.x + 14.0;
                let right_w = if r.right.is_empty() { 0.0 } else { 10.0 + 7.0 * r.right.chars().count() as f32 };
                let alt_w = if r.alt.is_some() && hot { 90.0 } else { 0.0 };
                let room = ((rect.max.x - tx - right_w - alt_w) / 7.5) as usize;
                p.text(Pos2::new(tx, rect.min.y + 19.0), Align2::LEFT_CENTER, elide(&r.title, room.max(10)), if r.bold { semi(15.0) } else { text(15.0) }, fg);
                if !r.text.is_empty() {
                    p.text(Pos2::new(tx, rect.min.y + 40.0), Align2::LEFT_CENTER, elide(&r.text, (room as f32 * 1.15) as usize), text(12.0), pal.muted());
                }
                if !r.right.is_empty() {
                    p.text(Pos2::new(rect.max.x - 12.0 - alt_w, rect.center().y), Align2::RIGHT_CENTER, &r.right, text(12.0), pal.muted());
                }
                if clicked {
                    ev = Some(Ev::Do(k));
                }
                if let Some(a) = r.alt {
                    if hot {
                        let br = Rect::from_min_size(Pos2::new(rect.max.x - alt_w - 2.0, rect.center().y - 14.0), Vec2::new(alt_w - 8.0, 28.0));
                        let resp = ui.interact(br, ui.id().with(("lpalt", k)), Sense::click());
                        let p = ui.painter();
                        p.rect_filled(br, CornerRadius::same(14), if resp.hovered() { pal.red() } else { pal.n(0.22) });
                        p.text(br.center(), Align2::CENTER_CENTER, format!("Y  {}", a), text(12.0), pal.text());
                        if resp.clicked() {
                            ev = Some(Ev::Alt(k));
                        }
                    }
                    if focused && app.pad_pressed("y") {
                        ev = Some(Ev::Alt(k));
                    }
                }
                ui.add_space(4.0);
            }
        });
    });
    if extra.is_some() && app.pad_pressed("x") {
        ev = Some(Ev::Extra);
    }
    ev
}
fn face_of(app: &App, id: &str) -> Option<egui::TextureId> {
    app.faces.get(id).map(|t| t.id())
}
fn when_text(w: Option<chrono::DateTime<chrono::Local>>) -> String {
    crate::data::playtime::when(w)
}

pub fn mail(app: &mut App, ctx: &egui::Context, open: Option<String>, keep: &mut Option<Dialog>) {
    let _ = app.pal;
    let all = mail::all();
    // one letter, to read
    if let Some(key) = open {
        let Some(l) = all.iter().find(|l| l.key == key).cloned() else {
            *keep = Some(Dialog::Mail { open: None });
            return;
        };
        mail::mark_read(&key);
        let gi = app.games.iter().position(|g| g.id == l.game && !l.game.is_empty());
        let mut rows = vec![];
        if let Some(i) = gi {
            let mut r = Row::new("\u{E768}", hex("#2f8fe0"), format!("Go to {}", app.games[i].name), "Its game page: play, update or see what's new.");
            r.pic = face_of(app, &app.games[i].id);
            rows.push(r);
        }
        rows.push(Row::new("\u{E74D}", hex("#c0453c"), "Delete this letter", ""));
        rows.push(Row::new("\u{E72B}", hex("#5b6670"), "Back to Mail", ""));
        let sub = format!("{}\n\n{}", l.when.map(|w| w.format("%A %-d %B %Y, %H:%M").to_string()).unwrap_or_default(), l.text);
        match list_page(app, ctx, "LETTER", &l.title, &sub, &rows, "", None, 640.0) {
            Some(Ev::Do(k)) => {
                let k = if gi.is_some() { k } else { k + 1 };
                match k {
                    0 => {
                        let i = gi.unwrap();
                        app.sel = i;
                        app.open_game_page(i);
                    }
                    1 => {
                        mail::delete(&key);
                        *keep = Some(Dialog::Mail { open: None });
                    }
                    _ => *keep = Some(Dialog::Mail { open: None }),
                }
            }
            Some(Ev::Close) => *keep = Some(Dialog::Mail { open: None }),
            _ => *keep = Some(Dialog::Mail { open: Some(key) }),
        }
        return;
    }
    let unread = all.iter().filter(|l| !l.read).count();
    let mut rows = vec![];
    if unread > 0 {
        rows.push(Row::new("\u{E8FB}", hex("#3fb8a0"), "Mark all as read", format!("{} unread {}  \u{b7}  or press X", unread, if unread == 1 { "letter" } else { "letters" })));
    }
    let letters: Vec<_> = all.iter().take(60).collect();
    for l in &letters {
        let (glyph, col) = match l.kind.as_str() {
            "update" => ("\u{E896}", hex("#2f8fe0")),
            "install" => ("\u{E73E}", hex("#3fb8a0")),
            "milestone" => ("\u{E734}", hex("#f4a312")),
            "system" => ("\u{E946}", hex("#5b6670")),
            _ => ("\u{E715}", hex("#5b6670")),
        };
        let mut r = Row::new(glyph, col, format!("{}{}", if l.read { "" } else { "\u{25CF}  " }, l.title), l.text.clone());
        r.right = when_text(l.when);
        r.bold = !l.read;
        r.alt = Some("Delete");
        if let Some(i) = app.games.iter().position(|g| g.id == l.game && !l.game.is_empty()) {
            if app.faces.get(&app.games[i].id).is_some() {
                r.pic = face_of(app, &app.games[i].id);
            }
        }
        rows.push(r);
    }
    let sub = if unread == 0 { "All read.".to_string() } else { format!("{} new {}", unread, if unread == 1 { "letter" } else { "letters" }) };
    let off = if unread > 0 { 1 } else { 0 };
    let ev = list_page(app, ctx, "MAIL", "Your mail", &sub, &rows, "No mail yet. New releases for your games, finished installs and play-time milestones arrive here.", if unread > 0 { Some("Mark all read") } else { None }, 760.0);
    match ev {
        Some(Ev::Do(0)) if off == 1 => mail::mark_all_read(),
        Some(Ev::Extra) => mail::mark_all_read(),
        Some(Ev::Do(k)) => {
            crate::sound::play(crate::sound::Sfx::Open);
            *keep = Some(Dialog::Mail { open: Some(letters[k - off].key.clone()) });
            return;
        }
        Some(Ev::Alt(k)) if k >= off => mail::delete(&letters[k - off].key),
        Some(Ev::Close) => {
            crate::sound::play(crate::sound::Sfx::Back);
            return;
        }
        _ => {}
    }
    *keep = Some(Dialog::Mail { open: None });
}

pub fn board_page(app: &mut App, ctx: &egui::Context, mut day: i64, mut note: Option<String>, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let all = board::all();
    let today = chrono::Local::now().date_naive();
    let date = today - chrono::Duration::days(day);
    let mut close = false;
    card(ctx, &pal, 760.0, |ui| {
        ui.label(egui::RichText::new("MESSAGE BOARD").font(semi(10.5)).color(pal.teal()));
        let title = match day {
            0 => "Today".to_string(),
            1 => "Yesterday".to_string(),
            _ => date.format("%A %-d %B").to_string(),
        };
        ui.label(egui::RichText::new(title).font(semi(22.0)).color(pal.text()));
        ui.add_space(10.0);
        // the last two weeks: a dot where something happened
        let (strip, _) = ui.allocate_exact_size(Vec2::new(14.0 * 46.0, 64.0), Sense::hover());
        for i in (0..14i64).rev() {
            let d = today - chrono::Duration::days(i);
            let any = all.iter().any(|e| e.when.date_naive() == d);
            let col = Rect::from_min_size(strip.min + Vec2::new((13 - i) as f32 * 46.0, 0.0), Vec2::new(46.0, 64.0));
            let resp = ui.interact(col, ui.id().with(("bdday", i)), Sense::click());
            let p = ui.painter();
            p.text(Pos2::new(col.center().x, col.min.y + 7.0), Align2::CENTER_CENTER, d.format("%a").to_string().chars().take(2).collect::<String>(), text(11.0), pal.muted());
            let c = Pos2::new(col.center().x, col.min.y + 32.0);
            if i == day {
                p.circle_filled(c, 18.0, pal.teal());
            } else if resp.hovered() {
                p.circle_filled(c, 18.0, pal.n(0.2));
            }
            p.text(c, Align2::CENTER_CENTER, d.format("%-d").to_string(), semi(14.0), if i == day { if pal.light { Color32::WHITE } else { hex("#0A0E11") } } else { pal.text() });
            if any {
                p.circle_filled(Pos2::new(col.center().x, col.min.y + 58.0), 3.0, hex("#f2b84b"));
            }
            if resp.clicked() {
                day = i;
                crate::sound::play(crate::sound::Sfx::Move);
            }
        }
        ui.add_space(12.0);
        let mut items: Vec<&online::Entry> = all.iter().filter(|e| e.when.date_naive() == date).collect();
        items.sort_by(|a, b| b.when.cmp(&a.when));
        egui::ScrollArea::vertical().id_salt("board").max_height(300.0).min_scrolled_height(300.0).show(ui, |ui| {
            ui.set_width(700.0);
            if items.is_empty() {
                ui.label(egui::RichText::new(if day == 0 { "Nothing yet today. Play something, or leave a note." } else { "Nothing on this day." }).font(text(13.5)).color(pal.muted()));
            }
            for e in items {
                let who = app.profiles.all.iter().position(|p| p.id == e.profile).map(|k| app.profiles.display_name(k)).unwrap_or_default();
                let gname = app.games.iter().find(|g| g.id == e.game).map(|g| g.name.clone()).unwrap_or_else(|| e.game.clone());
                let line = if e.kind == "play" { format!("{} played {} for {}", who, gname, crate::data::playtime::format(e.secs)) } else { e.text.clone() };
                ui.horizontal(|ui| {
                    let g = if e.kind == "update" { "\u{E896}" } else if e.kind == "note" { "\u{E70B}" } else { "\u{E7FC}" };
                    // whose it is: their character's picture
                    let pic = app.profiles.all.iter().find(|p| p.id == e.profile).map(|p| p.character.clone()).and_then(|ch| app.avatar_picture(ctx, "char", &ch));
                    match pic {
                        Some(t) => {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                            creator_pic(ui.painter(), t.id(), r.center(), 17.0);
                        }
                        None => {
                            ui.label(egui::RichText::new(g).font(icon(18.0)).color(pal.teal()));
                        }
                    }
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.set_width(560.0);
                        ui.label(egui::RichText::new(line).font(if e.kind == "note" { semi(15.0) } else { text(14.0) }).color(pal.text()));
                        if e.kind == "note" && !who.is_empty() {
                            ui.label(egui::RichText::new(format!("a note from {}", who)).font(text(11.5)).color(pal.muted()));
                        }
                    });
                    ui.label(egui::RichText::new(e.when.format("%H:%M").to_string()).font(text(12.0)).color(pal.muted()));
                });
                ui.add_space(8.0);
            }
        });
        ui.add_space(12.0);
        if let Some(mut n) = note.take() {
            ui.label(egui::RichText::new("A note on the board").font(semi(14.0)));
            let resp = ui.add(egui::TextEdit::singleline(&mut n).desired_width(560.0));
            resp.request_focus();
            let mut keep_note = true;
            ui.horizontal(|ui| {
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if dbutton(app, ui, "d:bd:post", "Put it up", true, true) || enter {
                    let t = n.trim().to_string();
                    if !t.is_empty() {
                        let pid = app.profiles.cur().id.clone();
                        board::add("note", &pid, "", &t, 0.0);
                        crate::sound::play(crate::sound::Sfx::Select);
                        day = 0;
                    }
                    keep_note = false;
                }
                if dbutton(app, ui, "d:bd:cancel", "Cancel", false, true) {
                    keep_note = false;
                }
            });
            if keep_note {
                note = Some(n);
            }
        } else {
            ui.horizontal(|ui| {
                if dbutton(app, ui, "d:bd:note", "Write a note", true, true) {
                    note = Some(String::new());
                }
                if dbutton(app, ui, "d:bd:close", "Close", false, true) {
                    close = true;
                }
            });
        }
    });
    if note.is_none() {
        if app.pad_pressed("x") {
            note = Some(String::new());
        }
        let (l, r) = (app.pad_pressed("lb"), app.pad_pressed("rb"));
        let (kl, kr) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        let was = day;
        if l || (kl && app.nav.focus.is_none()) {
            day = (day + 1).min(13);
        }
        if r || (kr && app.nav.focus.is_none()) {
            day = (day - 1).max(0);
        }
        if day != was {
            crate::sound::play(crate::sound::Sfx::Move);
        }
    }
    if close {
        crate::sound::play(crate::sound::Sfx::Back);
    } else {
        *keep = Some(Dialog::Board { day, note });
    }
}


pub fn news(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    app.fetch_news();
    // the recomps' releases (already fetched) and the Steam games' own news, newest first
    let mut items: Vec<(Option<chrono::DateTime<chrono::Local>>, usize, String, String, String)> = vec![];
    for (i, g) in app.games.iter().enumerate().filter(|(_, g)| !g.hidden && !g.by_store() && g.inst.is_some()) {
        if let Some(l) = &g.latest {
            let when = l.date.as_deref().and_then(crate::data::parse_time);
            items.push((when, i, format!("{} {}", g.name, l.tag), online::plain(l.notes.as_deref().unwrap_or(""), 220), String::new()));
        }
    }
    for list in app.online.news.values() {
        for n in list {
            items.push((n.when, n.game, n.title.clone(), n.text.clone(), n.url.clone()));
        }
    }
    items.sort_by(|a, b| b.0.cmp(&a.0));
    items.truncate(60);
    let rows: Vec<Row> = items
        .iter()
        .map(|(w, i, t, x, url)| {
            let g = &app.games[*i];
            let mut r = Row::new(if url.is_empty() { "\u{E896}" } else { "\u{E12A}" }, theme::hex(&g.accent), t.clone(), format!("{}  \u{2022}  {}", g.name, x));
            r.right = when_text(*w);
            r.pic = face_of(app, &g.id);
            r
        })
        .collect();
    let sub = if app.online.news_loading { "Getting news from Steam..." } else { "A picks one: a release opens its notes, Steam news opens in the browser." };
    match list_page(app, ctx, "NEWS", "What's new for your games", sub, &rows, "Nothing new yet.", None, 820.0) {
        Some(Ev::Close) => {
            crate::sound::play(crate::sound::Sfx::Back);
            return;
        }
        Some(Ev::Do(k)) => {
            let (_, i, _, _, url) = items[k].clone();
            if url.is_empty() {
                app.sel = i;
                app.notes_tab = "notes";
                app.notes_lookup(i);
                app.go(Page::Notes);
                return;
            }
            crate::stores::open(&url);
        }
        _ => {}
    }
    *keep = Some(Dialog::News);
}

/// a text box in Settings that saves to a setting
fn text_setting(c: &mut Ctl, ui: &mut egui::Ui, key: &'static str, label: &str, desc: &str, hint: &str, secret: bool) {
    let pal = c.app.pal;
    ui.add_space(6.0);
    ui.label(egui::RichText::new(label).font(semi(14.0)).color(pal.text()));
    if !desc.is_empty() {
        ui.label(egui::RichText::new(desc).font(text(12.0)).color(pal.muted()));
    }
    let saved = settings::get(key);
    let buf = c.app.online.edits.entry(key).or_insert_with(|| if secret { String::new() } else { saved.clone() });
    ui.horizontal(|ui| {
        let hint = if secret && !saved.is_empty() { "Saved (type to replace it)" } else { hint };
        ui.add(egui::TextEdit::singleline(buf).password(secret).hint_text(hint).desired_width(320.0));
        if ui.button("Save").clicked() {
            settings::set(key, buf.trim());
            settings::save();
            if secret {
                buf.clear();
            }
        }
        if secret && !saved.is_empty() && ui.button("Remove").clicked() {
            settings::set(key, "");
            settings::save();
        }
    });
}

pub fn settings_online(c: &mut Ctl, ui: &mut egui::Ui) {
    let pal = c.app.pal;
    ui.label(egui::RichText::new("FRIENDS").font(semi(10.5)).color(pal.teal()));
    let me = c.app.friends_me();
    let code = me.as_ref().and_then(|m| online::friends::my_code(&m.profile));
    ui.label(egui::RichText::new(match (&me, &code) {
        (None, _) => "Guest has no friend code.".to_string(),
        (Some(_), Some(cd)) => format!("Your friend code: {}", cd),
        (Some(_), None) => "Your friend code is made the first time the launcher reaches the friends server.".to_string(),
    }).font(text(13.0)).color(pal.text()));
    choice_row(c, ui, "FriendsShare", "Show what I'm playing", "Friends see the game you're playing, or only that you're online.", &[("on", "Show"), ("off", "Only online")], "on");
    ui.horizontal(|ui| {
        if ui.button("Open the friend list").clicked() {
            c.app.open_friends();
        }
    });
    ui.add_space(10.0);
    ui.label(egui::RichText::new("WEATHER").font(semi(10.5)).color(pal.teal()));
    text_setting(c, ui, "WeatherCity", "Your town", "The weather by the clock on Home, from Open-Meteo (no account). Empty: no weather, nothing is looked up.", "Amsterdam", false);
    choice_row(c, ui, "WeatherUnit", "Degrees", "", &[("c", "\u{b0}C"), ("f", "\u{b0}F")], "c");
    if let Some((t, tip)) = &c.app.online.weather {
        ui.label(egui::RichText::new(format!("{}   {}", t, tip)).font(text(12.5)).color(pal.muted()));
    }
    ui.add_space(10.0);
    ui.label(egui::RichText::new("DISCORD").font(semi(10.5)).color(pal.teal()));
    text_setting(c, ui, "DiscordAppId", "Discord status", "While a game runs, Discord shows it on your profile. Make an application named Cove at discord.com/developers/applications and paste its Application ID. Nothing goes anywhere but Discord on this PC.", "Application ID", false);
    ui.add_space(10.0);
    ui.label(egui::RichText::new("STEAM ACHIEVEMENTS").font(semi(10.5)).color(pal.teal()));
    text_setting(c, ui, "SteamApiKey", "Steam Web API key (not needed)", "Your Steam achievements come from Steam on this PC. Only for games that were never installed here does a key (steamcommunity.com/dev/apikey) help. It only goes to Steam.", "Paste a key", true);
    ui.add_space(10.0);
    ui.label(egui::RichText::new("RETROACHIEVEMENTS").font(semi(10.5)).color(pal.teal()));
    text_setting(c, ui, "RetroUser", "Your user name there", "Free achievements made by its community for old console games (N64, SNES, GBA, PS1...). With an account at retroachievements.org a game's Achievements shows its list and what you have. They unlock in emulators that support them, not in PC ports.", "User name", false);
    text_setting(c, ui, "RetroKey", "Your web API key there", "On retroachievements.org: Settings, then Authentication. It only goes to RetroAchievements.", "Paste the key", true);
    ui.add_space(10.0);
    ui.label(egui::RichText::new("PHONE REMOTE").font(semi(10.5)).color(pal.teal()));
    choice_row(c, ui, "PhoneRemote", "Phone remote", "A page for your phone on the same Wi-Fi: start a game, close it, the volume, the music, sleep. Windows may ask once whether to allow the launcher on your network.", &[("on", "On"), ("off", "Off")], "off");
    if settings::get("PhoneRemote") == "on" {
        let addr = crate::remote::address();
        let pin = crate::remote::pin();
        ui.label(egui::RichText::new(format!("On your phone: {}   PIN {}", addr, pin)).font(semi(14.0)).color(pal.text()));
        if let Some(e) = &c.app.online.remote_err {
            ui.label(egui::RichText::new(format!("It couldn't start: {}", e)).color(pal.red()));
        }
        let url = format!("{}/?pin={}", addr, pin);
        if !addr.starts_with('(') {
            if c.app.online.qr.as_ref().map(|q| q.0 != url).unwrap_or(true) {
                if let Some(m) = crate::qr::make(&url) {
                    let n = m.len() + 8;
                    let scale = 5;
                    let mut img = egui::ColorImage::new([n * scale, n * scale], vec![Color32::WHITE; n * scale * n * scale]);
                    for (y, row) in m.iter().enumerate() {
                        for (x, &d) in row.iter().enumerate() {
                            if d {
                                for dy in 0..scale {
                                    for dx in 0..scale {
                                        img.pixels[((y + 4) * scale + dy) * n * scale + (x + 4) * scale + dx] = Color32::BLACK;
                                    }
                                }
                            }
                        }
                    }
                    let tex = ui.ctx().load_texture("remote-qr", img, egui::TextureOptions::NEAREST);
                    c.app.online.qr = Some((url.clone(), tex));
                }
            }
            if let Some((_, t)) = &c.app.online.qr {
                ui.add_space(6.0);
                ui.image((t.id(), Vec2::splat(180.0)));
                ui.label(egui::RichText::new("Point the phone's camera at it: the page opens with the PIN filled in.").font(text(12.0)).color(pal.muted()));
            }
        }
        if ui.button("New PIN").clicked() {
            crate::remote::new_pin();
        }
    }
}
