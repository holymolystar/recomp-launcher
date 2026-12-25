// While a game runs, and the console touches around it (Tray.cs, Extras.cs, SaverShow.cs, HomeMusic.cs):
//  - The game is followed on a thread of its own (by its process name every 3 seconds; one that never shows up counts
//    as closed after 90 seconds, 240 for a store game), so it keeps working while the launcher is hidden. In its first
//    two minutes a window it opens on another screen is moved to the launcher's.
//  - "Wait in the tray": the launcher hides to an icon by the clock while the game runs, its memory given back to
//    Windows, and comes back by itself when the game closes. The icon opens it, or quits it from its menu.
//  - Break reminder (Settings BreakAfter, minutes; off unless set): a note in the corner after that long playing,
//    again each time that much more has passed.
//  - Screensaver (Settings Screensaver, minutes, 5 by default, "off"): after a while untouched on Home, the screen
//    dims to a big clock with drifting light, or your screenshots one after another; any input wakes it.
//  - Home music and a game page's own tune, fading in and out.
use crate::app::{App, Msg, Page, Playing};
use crate::data::{playtime, settings};
use crate::{desk, engine, music, sound};
use eframe::egui;
use eframe::egui::TextureHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

impl App {
    /// a game was started: follow it until it closes
    pub fn watch_game(&mut self, i: usize) {
        if let Some(p) = self.playing.take() {
            p.stop.store(true, Ordering::Relaxed);
        }
        self.play_runs += 1;
        let run = self.play_runs;
        let stop = Arc::new(AtomicBool::new(false));
        let before = playtime::total(&self.games[i].id);
        self.playing = Some(Playing { g: i, since: Instant::now(), seen: false, run, stop: stop.clone(), before });
        self.overlay_set_game();
        let g = self.games[i].clone();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let screen_off = settings::get("GameScreen") == "off";
        let break_after = settings::get("BreakAfter").parse::<u64>().ok().filter(|m| *m > 0);
        std::thread::Builder::new()
            .name("Game watch".into())
            .spawn(move || {
                let since = Instant::now();
                let mut seen = false;
                let mut placed = std::collections::HashSet::new();
                let mut breaks = 0u64;
                let limit = if g.by_store() { 240 } else { 90 };
                loop {
                    std::thread::sleep(Duration::from_secs(3));
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let procs = engine::Procs::now();
                    let runs = engine::is_running(&g, &procs);
                    if runs && !seen {
                        seen = true;
                        let _ = tx.send(Msg::GameSeen(run));
                    }
                    // its windows, on the launcher's screen
                    if runs && !screen_off && since.elapsed() < Duration::from_secs(120) {
                        let pids = engine::game_pids(&g, &procs);
                        for h in desk::windows_of(&pids) {
                            if placed.insert(h) && desk::move_here(h) {
                                let _ = tx.send(Msg::Note(format!("{} opened on your other screen: moved it here.", g.name)));
                            }
                        }
                    }
                    // time for a break?
                    if let Some(m) = break_after {
                        let played = since.elapsed().as_secs() / 60;
                        if runs && played >= m * (breaks + 1) {
                            breaks += 1;
                            desk::toast(
                                "Time for a break?",
                                &format!("You've been playing {} for {}. Stretch, have a drink, rest your eyes.", g.name, playtime::format(since.elapsed().as_secs_f64())),
                            );
                        }
                    }
                    if (seen && !runs) || (!seen && since.elapsed().as_secs() > limit) {
                        // back, if the launcher waits in the tray (straight from here: its window isn't drawing)
                        if crate::desk::tray_waiting() {
                            desk::tray_hide();
                            desk::show_main();
                        }
                        let _ = tx.send(Msg::GameClosed(run));
                        ctx.request_repaint();
                        return;
                    }
                }
            })
            .ok();
    }

    pub fn game_closed(&mut self, ctx: &egui::Context) {
        let Some(p) = self.playing.take() else { return };
        p.stop.store(true, Ordering::Relaxed);
        crate::pad_mouse::off();
        self.overlay_set_game();
        self.overlay_tick();
        let g = p.g;
        let secs = p.since.elapsed().as_secs_f64();
        let id = self.games[g].id.clone();
        crate::social::on_game_closed(self, g, secs, p.before);
        if self.in_tray {
            self.come_back(Some(g), ctx);
        }
        let _ = playtime::total(&id);
    }

    /// "Wait in the tray": hidden to an icon by the clock until the game closes
    pub fn wait_in_tray(&mut self, i: usize) {
        let name = self.games[i].name.clone();
        desk::tray_show(&format!("Cove: back when {} closes", name));
        self.in_tray = true;
        desk::set_tray_waiting(true);
        desk::hide_main();
        desk::trim_memory();
    }
    /// the game closed (or the icon was used): the launcher is back as it was, where it was
    pub fn come_back(&mut self, from: Option<usize>, ctx: &egui::Context) {
        desk::tray_hide();
        desk::set_tray_waiting(false);
        self.in_tray = false;
        desk::show_main();
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        if let Some(g) = from {
            let n = self.games[g].name.clone();
            self.set_step(format!("Welcome back from {}.", n), self.pal.teal());
        }
    }
    /// a short note by the clock while the launcher waits in the tray (an update found, an install done)
    pub fn notify(&self, title: &str, text: &str) {
        if self.in_tray {
            desk::notify(title, text);
        }
    }

    // ---------- the screensaver ----------
    fn saver_minutes() -> u64 {
        let v = settings::get("Screensaver");
        if v == "off" {
            return 0;
        }
        v.parse::<u64>().ok().filter(|m| *m > 0).unwrap_or(5)
    }
    pub fn show_saver(&mut self) {
        crate::hang::mark("screensaver starts (fades in over 2 s)");
        self.saver.on = true;
        self.saver.since = Some(Instant::now());
        self.saver.shots = if settings::get("SaverPictures") != "off" { crate::album::all() } else { vec![] };
        self.saver.at = if self.saver.shots.is_empty() { 0 } else { (chrono::Local::now().timestamp() as usize) % self.saver.shots.len() };
        self.saver.front = None;
        self.saver.back = None;
        self.saver.next = Some(Instant::now());
    }
    pub fn hide_saver(&mut self) {
        crate::hang::mark(&format!("screensaver ends after {} ms", self.saver.since.map(|t| t.elapsed().as_millis()).unwrap_or(0)));
        self.saver.on = false;
        self.saver.front = None;
        self.saver.back = None;
        self.last_input = Instant::now();
    }
    /// the next screenshot of the slideshow, every 9 seconds
    fn saver_picture(&mut self, ctx: &egui::Context) {
        if self.saver.shots.is_empty() || self.saver.loading {
            return;
        }
        let shot = self.saver.shots[self.saver.at % self.saver.shots.len()].clone();
        self.saver.at += 1;
        self.saver.loading = true;
        let (tx, c) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let face = crate::album::load(&shot.file, 1920).map(|(rgba, w, h)| crate::icons::Face { rgba, w, h, is_art: true, pixel: false, full: None, blur: None });
            let _ = tx.send(Msg::SaverPicture(face, shot.game));
            c.request_repaint();
        });
    }
    pub fn saver_loaded(&mut self, face: Option<crate::icons::Face>, game: String, ctx: &egui::Context) {
        self.saver.loading = false;
        let Some(f) = face else { return };
        if !self.saver.on {
            return;
        }
        let tex = ctx.load_texture("saver", egui::ColorImage::from_rgba_unmultiplied([f.w, f.h], &f.rgba), egui::TextureOptions::LINEAR);
        self.saver.back = self.saver.front.take().map(|x| x.0);
        self.saver.front = Some((tex, Instant::now(), game));
    }

    // ---------- every frame ----------
    pub fn tick_extras(&mut self, ctx: &egui::Context) {
        crate::pad_mouse::set_helpers(&self.games);
        let (focused, minimised) = ctx.input(|i| (i.viewport().focused.unwrap_or(true), i.viewport().minimized.unwrap_or(false)));
        self.focused_win = focused;
        self.minimised = minimised;
        if self.ov.is_some() && self.ov_tick.elapsed() >= Duration::from_secs(1) {
            self.ov_tick = Instant::now();
            self.overlay_tick();
        }
        // the screensaver
        if self.saver.on {
            if self.saver.next.map(|t| Instant::now() >= t).unwrap_or(false) {
                self.saver.next = Some(Instant::now() + Duration::from_secs(9));
                self.saver_picture(ctx);
            }
        } else {
            let m = Self::saver_minutes();
            if m > 0 && self.playing.is_none() && focused && !minimised && matches!(self.page, Page::Home | Page::Consoles) && self.dialog.is_none() && !self.overlay_blocks_saver() {
                let idle = desk::idle_seconds().min(self.last_input.elapsed().as_secs_f64());
                if idle >= (m * 60) as f64 {
                    self.show_saver();
                }
            }
        }
        // the music, a few times a second
        if Instant::now() >= self.music_next {
            self.music_next = Instant::now() + Duration::from_millis(250);
            let want = music::music_on() && music::music_volume() > 0 && focused && !minimised && !self.in_tray && self.playing.is_none() && !self.saver.on && !self.music_held();
            let style = self.game_music_style().unwrap_or_else(|| music::home_style(self.style, self.pal.light));
            music::want(if want { Some(style) } else { None }, if want { music::level_for(music::music_volume()) } else { 0.0 });
        }
    }
    /// a game's page plays its own tune
    fn game_music_style(&self) -> Option<String> {
        if settings::get("GameMusic") == "off" || self.page != Page::Game {
            return None;
        }
        Some(format!("game-{}", self.games[self.sel].id))
    }
    pub fn play(&self, s: sound::Sfx) {
        sound::play(s);
    }
}

impl App {
    /// LB / RB while a dialog is open, once
    pub fn pad_pressed(&mut self, which: &str) -> bool {
        if self.shoulder == Some(which) {
            self.shoulder = None;
            true
        } else {
            false
        }
    }
    /// an Album picture at a width, loaded in the background (None until it's there)
    pub fn album_picture(&mut self, file: &std::path::Path, width: u32) -> Option<TextureHandle> {
        let key = if width > 400 { file.with_extension("png.big") } else { file.to_path_buf() };
        if let Some(t) = self.album_pics.get(&key) {
            return t.clone();
        }
        self.album_pics.insert(key.clone(), None);
        let (tx, ctx, f) = (self.tx.clone(), self.ctx.clone(), file.to_path_buf());
        std::thread::spawn(move || {
            let face = crate::album::load(&f, width).map(|(rgba, w, h)| crate::icons::Face { rgba, w, h, is_art: true, pixel: false, full: None, blur: None });
            let _ = tx.send(Msg::AlbumPicture(key, face));
            ctx.request_repaint();
        });
        None
    }
}
