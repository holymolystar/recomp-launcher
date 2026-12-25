// Personalise (Profile.cs): the current profile's picture, its frame colour and its name. The picture is the
// launcher's logo, any game's artwork, a picture of your own (kept in the avatars folder; "Add a picture" copies one
// there) or your character from the creator. Picks apply at once. Kept in the profile: Avatar ("", "char",
// "game:<id>" or "pic:<file name>"), Frame ("" for the theme's, "none" or a colour) and Name.
use super::*;

const FRAMES: [&str; 10] = ["", "#ffffff", "#0ab4dc", "#3fb8a0", "#d9b45a", "#f0453a", "#ff8fb8", "#8a57d6", "#2d2d2d", "none"];

fn avatar_dir() -> std::path::PathBuf {
    data::paths().root.join("avatars")
}
fn is_picture(f: &std::path::Path) -> bool {
    matches!(f.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "bmp" | "gif"))
}
fn frame_colour(pal: &Palette, f: &str) -> Option<Color32> {
    match f {
        "none" => None,
        "" => Some(pal.n(0.16)),
        c => Some(hex(c)),
    }
}

/// a profile's round picture in its frame
pub(super) fn profile_picture(app: &mut App, ctx: &egui::Context, p: &egui::Painter, k: usize, c: Pos2, r: f32) {
    let prof = if k == crate::profiles::GUEST { app.profiles.guest.clone() } else { app.profiles.all[k].clone() };
    let pal = app.pal;
    if let Some(fc) = frame_colour(&pal, &prof.frame) {
        p.circle_filled(c, r, fc);
    }
    let inner = if prof.frame == "none" { r } else { r - r * 0.12 };
    p.circle_filled(c, inner, pal.n(0.16));
    if let Some(t) = app.avatar_picture(ctx, &prof.avatar, &prof.character) {
        creator_ui::round_image(p, t.id(), c, inner);
    }
}

fn choice(c: &mut Ctl, ui: &mut egui::Ui, key: &str, tip: &str, picked: bool, draw: impl FnOnce(&egui::Painter, Pos2)) -> bool {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(66.0), Sense::hover());
    let (clicked, hot) = c.hit(ui, r, key);
    let p = ui.painter();
    draw(p, r.center());
    let pal = c.app.pal;
    if picked {
        p.circle_stroke(r.center(), 31.5, Stroke::new(3.0_f32, pal.teal()));
    } else if hot {
        p.circle_stroke(r.center(), 31.5, Stroke::new(2.0_f32, pal.n(0.4)));
    }
    if !tip.is_empty() {
        ui.interact(r, ui.id().with(("tip", key)), Sense::hover()).on_hover_text(tip);
    }
    clicked
}

pub(super) fn personalise(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let mut done = false;
    let mut pick_avatar: Option<String> = None;
    let mut pick_frame: Option<String> = None;
    let mut open_creator = false;
    let mut add_picture = false;
    let cur = app.profiles.current;
    let mut name = app.profiles.cur().name.clone();
    let mut pics: Vec<String> = std::fs::read_dir(avatar_dir())
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_picture(p) && !p.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case("preview")).unwrap_or(false))
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .collect()
        })
        .unwrap_or_default();
    pics.sort();
    let games: Vec<(String, String)> = app.games.iter().filter(|g| app.faces.contains_key(&g.id)).map(|g| (g.id.clone(), g.name.clone())).collect();
    let mut avatar_now = app.profiles.cur().avatar.clone();
    let frame_now = app.profiles.cur().frame.clone();
    let has_char = !app.profiles.cur().character.is_empty();
    card(ctx, &pal, 700.0, |ui| {
        // the picture as it looks now, the name box
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(78.0), Sense::hover());
            let p = ui.painter().clone();
            profile_picture(app, ctx, &p, cur, r.center(), 39.0);
            ui.add_space(22.0);
            ui.vertical(|ui| {
                ui.label(egui::RichText::new("PERSONALISE").font(semi(10.5)).color(pal.teal()));
                ui.label(egui::RichText::new("Your picture and name").font(semi(24.0)));
                ui.add_space(4.0);
                ui.add(egui::TextEdit::singleline(&mut name).hint_text("Your name (shown beside the picture)").char_limit(24).desired_width(420.0));
            });
        });
        ui.add_space(14.0);
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 290.0).max(260.0)).show(ui, |ui| {
            let mut c = Ctl { app: &mut *app };
            ui.label(egui::RichText::new("FRAME").font(semi(10.5)).color(pal.teal()));
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for f in FRAMES {
                    let tip = match f {
                        "" => "The theme's",
                        "none" => "No frame",
                        _ => "",
                    };
                    if choice(&mut c, ui, &format!("frame:{}", f), tip, frame_now == f, |p, cc| {
                        match frame_colour(&pal, f) {
                            Some(col) => {
                                p.circle_filled(cc, 21.0, col);
                            }
                            None => {
                                p.line_segment([cc + Vec2::new(-8.0, 8.0), cc + Vec2::new(8.0, -8.0)], Stroke::new(1.5_f32, pal.muted()));
                            }
                        }
                        p.circle_stroke(cc, 21.0, Stroke::new(1.0_f32, pal.n(0.2)));
                    }) {
                        pick_frame = Some(f.to_string());
                    }
                }
            });
            ui.add_space(14.0);
            ui.label(egui::RichText::new("YOUR PICTURES").font(semi(10.5)).color(pal.teal()));
            ui.label(
                egui::RichText::new("Any character you like: add a picture (PNG or JPG, square works best). It's copied to the avatars folder, where you can also drop pictures yourself.")
                    .size(11.5)
                    .color(pal.muted()),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let logo = c.app.logo.clone();
                if choice(&mut c, ui, "avatar:", "The launcher's logo", avatar_now.is_empty(), |p, cc| {
                    if let Some(t) = &logo {
                        creator_ui::round_image(p, t.id(), cc, 26.0);
                    }
                }) {
                    pick_avatar = Some(String::new());
                }
                for f in &pics {
                    let key = format!("pic:{}", f);
                    let t = c.app.avatar_picture(ctx, &key, "");
                    let stem = std::path::Path::new(f).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if choice(&mut c, ui, &format!("avatar:{}", key), &stem, avatar_now == key, |p, cc| {
                        if let Some(t) = &t {
                            creator_ui::round_image(p, t.id(), cc, 26.0);
                        }
                    }) {
                        pick_avatar = Some(key);
                    }
                }
                if has_char {
                    let ch = c.app.profiles.cur().character.clone();
                    let t = c.app.avatar_picture(ctx, "char", &ch);
                    if choice(&mut c, ui, "avatar:char", "Your character", avatar_now == "char", |p, cc| {
                        if let Some(t) = &t {
                            creator_ui::round_image(p, t.id(), cc, 26.0);
                        }
                    }) {
                        pick_avatar = Some("char".into());
                    }
                }
                let dashed = |p: &egui::Painter, cc: Pos2, glyph: &str| {
                    p.circle_filled(cc, 26.0, pal.n(0.12));
                    p.circle_stroke(cc, 26.0, Stroke::new(1.0_f32, pal.n(0.25)));
                    p.text(cc, Align2::CENTER_CENTER, glyph, icon(18.0), pal.muted());
                };
                if choice(&mut c, ui, "prof:char", if has_char { "Edit your character" } else { "Make a character" }, false, |p, cc| dashed(p, cc, "\u{E77B}")) {
                    open_creator = true;
                }
                if choice(&mut c, ui, "prof:add", "Add a picture", false, |p, cc| dashed(p, cc, "\u{E710}")) {
                    add_picture = true;
                }
                if choice(&mut c, ui, "prof:folder", "Open the avatars folder", false, |p, cc| dashed(p, cc, "\u{E8B7}")) {
                    let _ = std::fs::create_dir_all(avatar_dir());
                    let _ = crate::win::shell_execute("explorer.exe", Some(&engine::q(&avatar_dir().to_string_lossy())), None, false);
                }
            });
            if !games.is_empty() {
                ui.add_space(14.0);
                ui.label(egui::RichText::new("FROM YOUR GAMES").font(semi(10.5)).color(pal.teal()));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (id, gname) in &games {
                        let key = format!("game:{}", id);
                        let t = c.app.faces.get(id).cloned();
                        if choice(&mut c, ui, &format!("avatar:{}", key), gname, avatar_now == key, |p, cc| {
                            if let Some(t) = &t {
                                creator_ui::round_image(p, t.id(), cc, 26.0);
                            }
                        }) {
                            pick_avatar = Some(key);
                        }
                    }
                });
            }
        });
        ui.add_space(16.0);
        right_row(ui, |ui| {
            if dbutton(app, ui, "prof:done", "Done", true, true) {
                done = true;
            }
        });
    });
    if name.trim() != app.profiles.cur().name {
        app.profiles.rename(name.trim());
    }
    if let Some(a) = pick_avatar {
        crate::sound::play(crate::sound::Sfx::Select);
        app.profiles.cur_mut().avatar = a.clone();
        avatar_now = a;
        app.profiles.save();
    }
    let _ = avatar_now;
    if let Some(f) = pick_frame {
        crate::sound::play(crate::sound::Sfx::Select);
        app.profiles.cur_mut().frame = f;
        app.profiles.save();
    }
    if add_picture {
        if let Some(f) = rfd::FileDialog::new().set_title("Choose a picture").add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif"]).pick_file() {
            let dir = avatar_dir();
            let _ = std::fs::create_dir_all(&dir);
            let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "picture.png".into());
            let mut dest = dir.join(&name);
            let same = std::fs::canonicalize(&f).ok() == std::fs::canonicalize(&dest).ok() && dest.exists();
            if !same {
                let stem = std::path::Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let ext = std::path::Path::new(&name).extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
                let mut n = 2;
                while dest.exists() {
                    dest = dir.join(format!("{} {}{}", stem, n, ext));
                    n += 1;
                }
                if let Err(e) = std::fs::copy(&f, &dest) {
                    app.set_step(format!("Couldn't add the picture: {}", e), pal.red());
                }
            }
            if dest.exists() {
                app.profiles.cur_mut().avatar = format!("pic:{}", dest.file_name().unwrap().to_string_lossy());
                app.profiles.save();
                app.avatar_pics.retain(|k, _| k.starts_with("char|"));
            }
        }
    }
    if open_creator {
        app.profiles.save();
        app.open_creator(ctx);
        return;
    }
    if done {
        app.profiles.save();
        crate::sound::play(crate::sound::Sfx::Back);
        return;
    }
    *keep = Some(Dialog::Personalise);
}

// ---------- Who's playing? (Players.cs) ----------
// The profiles as big pictures with their names, Guest, and a New profile card. Picking one plays as it (its own
// saves, its picture on Home); Edit opens Personalise for it; Delete (pressed twice) takes it off the list, and its
// saves stay in the profiles folder. Opens from the profile at the top, LB on a controller, and before a game when
// there is more than one profile. Controller: the d-pad moves, A plays as (or makes a new one), X edits, B closes.

/// a profile's play time in all, and the game it played most
fn played(app: &App, k: usize) -> (f64, Option<String>) {
    let f = app.profiles.playtime_file(k);
    let Some(d) = crate::json::read_file(&f) else { return (0.0, None) };
    let mut total = 0.0;
    let mut top: Option<(f64, String)> = None;
    for (id, v) in d.iter() {
        let t = crate::json::num(v.as_object(), "total");
        total += t;
        if top.as_ref().map(|x| t > x.0).unwrap_or(true) {
            top = Some((t, id.clone()));
        }
    }
    (total, top.map(|t| t.1))
}

impl App {
    pub fn open_players(&mut self, then: Option<usize>) {
        crate::sound::play(crate::sound::Sfx::Open);
        let card = if self.profiles.is_guest() { self.profiles.all.len() } else { self.profiles.current };
        self.nav.focus = Some(format!("pl:card:{}", card));
        self.dialog = Some(Dialog::Players { then, card, confirm: false, note: String::new() });
    }
    /// a made character standing there whole, on its backdrop
    pub fn body_picture(&mut self, ctx: &egui::Context, character: &str) -> Option<egui::TextureHandle> {
        let cache = format!("body|{}", character);
        if let Some(t) = self.avatar_pics.get(&cache) {
            return t.clone();
        }
        let own = character.to_string();
        let made = crate::creator::kept_picture(ctx, &cache, 300, 436, move || {
            use crate::avatar_art::{render, Crop, State};
            render(&crate::avatar::Def::parse(&own), &State::with_backdrop(), Crop::Full, 300, 436)
        })?;
        let t = made.map(|ci| ctx.load_texture("body", ci, egui::TextureOptions::LINEAR));
        self.avatar_pics.insert(cache, t.clone());
        t
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn players(app: &mut App, ctx: &egui::Context, then: Option<usize>, mut pick: usize, mut confirm: bool, mut note: String, keep: &mut Option<Dialog>) {
    use crate::profiles::GUEST;
    let pal = app.pal;
    let n = app.profiles.all.len();
    let cards = n + 2;
    pick = pick.min(cards - 1);
    // the card the controller is on is the one picked
    if let Some(f) = app.nav.focus.as_deref().and_then(|f| f.strip_prefix("pl:card:")).and_then(|x| x.parse::<usize>().ok()) {
        if f != pick {
            pick = f.min(cards - 1);
            confirm = false;
        }
    }
    let target = if pick < n { Some(pick) } else if pick == n { Some(GUEST) } else { None };
    let shared = app.games.iter().filter(|g| g.inst.is_some() && !crate::profiles::Profiles::separate(g)).count();
    if note.is_empty() {
        note = format!(
            "Each profile has its own picture and its own saves: when a game starts, the launcher puts that profile's saves in place. Game settings stay shared.{}",
            if shared > 0 { format!(" {} {} one save for everyone (the launcher doesn't know where they save).", shared, if shared == 1 { "installed game keeps" } else { "installed games keep" }) } else { String::new() }
        );
    }
    let mut act: Option<&str> = None;
    let title = match then {
        Some(g) => format!("Who's playing {}?", app.games[g].name),
        None => "Who's playing?".to_string(),
    };
    card(ctx, &pal, 780.0, |ui| {
        ui.label(egui::RichText::new("PROFILES").font(semi(10.5)).color(pal.teal()));
        ui.label(egui::RichText::new(&title).font(semi(24.0)));
        ui.add_space(20.0);
        egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 300.0).max(260.0)).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for k in 0..cards {
                    let prof = if k < n { Some(k) } else if k == n { Some(GUEST) } else { None };
                    let body = prof.filter(|&p| p != GUEST).map(|p| app.profiles.all[p].avatar == "char").unwrap_or(false);
                    let (r, _) = ui.allocate_exact_size(Vec2::new(144.0, if body { 250.0 } else { 202.0 }), Sense::hover());
                    let mut c = Ctl { app: &mut *app };
                    let (clicked, hot) = c.hit(ui, r, &format!("pl:card:{}", k));
                    let p = ui.painter().clone();
                    let pic = Rect::from_min_size(Pos2::new(r.center().x - 56.0, r.min.y), Vec2::new(112.0, if body { 160.0 } else { 112.0 }));
                    let ring = if k == pick { Some(pal.teal()) } else if hot { Some(pal.n(0.4)) } else { None };
                    match prof {
                        Some(pk) if body => {
                            let ch = app.profiles.all[pk].character.clone();
                            let inner = pic.shrink(7.0);
                            p.rect_filled(inner, CornerRadius::same(14), pal.n(0.14));
                            if let Some(t) = app.body_picture(ctx, &ch) {
                                // the picture fills the card (UniformToFill), its rounded corners left to the ring
                                let (tw, th) = (200.0f32, 290.0f32);
                                let k2 = (inner.width() / tw).max(inner.height() / th);
                                let (vw, vh) = (inner.width() / k2 / tw, inner.height() / k2 / th);
                                let uv = Rect::from_min_max(Pos2::new(0.5 - vw / 2.0, 0.5 - vh / 2.0), Pos2::new(0.5 + vw / 2.0, 0.5 + vh / 2.0));
                                p.image(t.id(), inner, uv, Color32::WHITE);
                            }
                            if let Some(rc) = ring {
                                p.rect_stroke(pic, CornerRadius::same(20), Stroke::new(4.0_f32, rc), StrokeKind::Inside);
                            }
                        }
                        Some(GUEST) => {
                            p.circle_filled(pic.center(), 48.0, hex("#97a3ab"));
                            p.text(pic.center(), Align2::CENTER_CENTER, "\u{E77B}", icon(40.0), Color32::WHITE);
                            if let Some(rc) = ring {
                                p.circle_stroke(pic.center(), 54.0, Stroke::new(4.0_f32, rc));
                            }
                        }
                        Some(pk) => {
                            profile_picture(app, ctx, &p, pk, pic.center(), 48.0);
                            if let Some(rc) = ring {
                                p.circle_stroke(pic.center(), 54.0, Stroke::new(4.0_f32, rc));
                            }
                        }
                        None => {
                            p.circle_filled(pic.center(), 48.0, pal.n(0.12));
                            p.circle_stroke(pic.center(), 48.0, Stroke::new(1.5_f32, pal.n(0.25)));
                            p.text(pic.center(), Align2::CENTER_CENTER, "\u{E710}", icon(26.0), pal.muted());
                            if let Some(rc) = ring {
                                p.circle_stroke(pic.center(), 54.0, Stroke::new(4.0_f32, rc));
                            }
                        }
                    }
                    let mut y = pic.max.y + 16.0;
                    let name = match prof {
                        Some(pk) => app.profiles.display_name(pk),
                        None => "New profile".into(),
                    };
                    p.text(Pos2::new(r.center().x, y), Align2::CENTER_CENTER, elide(&name, 16), semi(14.0), pal.text());
                    y += 17.0;
                    let sub = match prof {
                        Some(pk) if pk == app.profiles.current => "Playing now",
                        Some(GUEST) => "Nothing is kept",
                        _ => "",
                    };
                    if !sub.is_empty() {
                        p.text(Pos2::new(r.center().x, y), Align2::CENTER_CENTER, sub, text(11.0), pal.teal());
                    }
                    if let Some(pk) = prof.filter(|&x| x != GUEST) {
                        let (secs, top) = played(app, pk);
                        if secs > 60.0 {
                            y += 15.0;
                            p.text(Pos2::new(r.center().x, y), Align2::CENTER_CENTER, playtime::format(secs), text(11.0), pal.muted());
                            if let Some(g) = top.and_then(|id| app.games.iter().find(|g| g.id == id)) {
                                y += 14.0;
                                p.text(Pos2::new(r.center().x, y), Align2::CENTER_CENTER, elide(&format!("{} most", if g.short.is_empty() { g.name.clone() } else { g.short.clone() }), 22), text(11.0), pal.muted());
                            }
                        }
                    }
                    if clicked {
                        if k == pick {
                            act = Some("play");
                        } else {
                            crate::sound::play(crate::sound::Sfx::Move);
                            pick = k;
                            confirm = false;
                        }
                    }
                }
            });
        });
        ui.label(egui::RichText::new(&note).size(11.5).color(pal.muted()));
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            let editable = target.map(|t| t != GUEST).unwrap_or(false);
            if editable && n > 1 {
                let label = if confirm { format!("Delete {}? Press again", app.profiles.display_name(pick)) } else { "Delete profile".to_string() };
                if dbutton(app, ui, "pl:delete", &label, false, true) {
                    act = Some("delete");
                }
            }
            right_row(ui, |ui| {
                let play = match target {
                    None => "New profile".to_string(),
                    Some(t) => format!("Play as {}", app.profiles.display_name(t)),
                };
                if dbutton(app, ui, "pl:play", &play, true, true) {
                    act = Some("play");
                }
                if dbutton(app, ui, "pl:edit", "Edit", false, editable) {
                    act = Some("edit");
                }
            });
        });
    });
    if app.pad_pressed("x") {
        act = Some("edit");
    }
    if app.pad_pressed("y") {
        return;
    }
    match act {
        Some("play") => match target {
            None => {
                let k = app.profiles.add();
                app.profiles.switch(k);
                app.avatar_pics.clear();
                app.send_presence();
                app.dialog = Some(Dialog::Personalise);
                return;
            }
            Some(t) => {
                crate::sound::play(crate::sound::Sfx::Select);
                app.profiles.switch(t);
                app.send_presence();
                let msg = if t == GUEST { "Playing as Guest: play time and favourites aren't kept.".to_string() } else { format!("Playing as {}.", app.profiles.display_name(t)) };
                app.set_step(msg, pal.teal());
                if let Some(g) = then {
                    app.after_who_picked(g, t);
                }
                return;
            }
        },
        Some("edit") => {
            if let Some(t) = target.filter(|&t| t != GUEST) {
                app.profiles.switch(t);
                app.dialog = Some(Dialog::Personalise);
                return;
            }
        }
        Some("delete") => {
            if let Some(t) = target.filter(|&t| t != GUEST && n > 1) {
                if !confirm {
                    confirm = true;
                    crate::sound::play(crate::sound::Sfx::Bump);
                } else {
                    let name = app.profiles.display_name(t);
                    let id = app.profiles.all[t].id.clone();
                    app.profiles.remove(t);
                    crate::sound::play(crate::sound::Sfx::Back);
                    confirm = false;
                    pick = if app.profiles.is_guest() { app.profiles.all.len() } else { app.profiles.current };
                    app.nav.focus = Some(format!("pl:card:{}", pick));
                    note = format!("{} is off the list. Their saves are kept in the profiles folder (profiles\\{}).", name, id);
                }
            }
        }
        _ => {}
    }
    *keep = Some(Dialog::Players { then, card: pick, confirm, note });
}
