// What happens around a game with the people you play with: the diary of who played what (Board.cs), play-time
// milestones and new releases in the mail (Mail.cs), what friends see you playing (FriendList.cs), Discord's status
// (Discord.cs), the weather by the clock (Weather.cs) and the phone remote's view of the launcher (Remote.cs).
use crate::app::{App, Msg};
use crate::data::{settings, State};
use crate::online::{self, board, discord, friends, mail, Me};
use std::time::{Duration, Instant};

impl App {
    /// who the friends server knows this profile as (None for Guest)
    pub fn friends_me(&self) -> Option<Me> {
        if self.profiles.is_guest() {
            return None;
        }
        let p = self.profiles.cur();
        Some(Me { profile: p.id.clone(), name: self.profiles.display_name(self.profiles.current), look: p.character.clone() })
    }
    pub fn send_presence(&mut self) {
        let Some(me) = self.friends_me() else { return };
        let game = self.playing.as_ref().map(|p| self.games[p.g].name.clone());
        self.online.presence_at = Some(Instant::now());
        std::thread::spawn(move || {
            let _ = friends::presence(&me, game.as_deref());
        });
    }
    pub fn refresh_friends(&mut self) {
        self.online.friends_at = Some(Instant::now());
        let Some(me) = self.friends_me() else { return };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let r = friends::list(&me).map_err(|e| format!("Couldn't reach the friends server ({}).", e));
            let _ = tx.send(Msg::Friends(r));
            ctx.request_repaint();
        });
    }
    /// a change on the server (accept, decline, remove), then the list again
    pub fn friend_action(&mut self, what: &'static str, id: String, done: String) {
        let Some(me) = self.friends_me() else { return };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = match what {
                "accept" => friends::accept(&me, &id),
                _ => friends::remove(&me, &id),
            };
            let _ = tx.send(match r {
                Ok(()) => Msg::FriendNote(done, true),
                Err(e) => Msg::FriendNote(format!("Couldn't reach the friends server: {}", e), false),
            });
            ctx.request_repaint();
        });
    }
    pub fn add_friend(&mut self, code: String) {
        let Some(me) = self.friends_me() else { return };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let m = match friends::add(&me, &code) {
                Ok((state, name)) if state == "friends" => Msg::FriendNote(format!("You and {} are friends now.", name), true),
                Ok((_, name)) => Msg::FriendNote(format!("Asked {}. You'll be friends when they accept.", name), true),
                Err(e) => Msg::FriendNote(e, false),
            };
            let _ = tx.send(m);
            ctx.request_repaint();
        });
    }
    /// the news of the installed Steam games not fetched yet, in the background
    pub fn fetch_news(&mut self) {
        let todo: Vec<(usize, String)> = self
            .games
            .iter()
            .enumerate()
            .filter(|(_, g)| !g.hidden && g.inst.is_some())
            .filter_map(|(i, g)| g.steam.clone().map(|s| (i, s)))
            .filter(|(_, s)| !self.online.news.contains_key(s))
            .collect();
        if todo.is_empty() || self.online.news_loading {
            return;
        }
        self.online.news_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            for (i, s) in todo {
                let l = online::steam_news(i, &s);
                let _ = tx.send(Msg::News(s, l));
            }
            let _ = tx.send(Msg::NewsDone);
            ctx.request_repaint();
        });
    }
    pub fn open_achievements(&mut self, i: usize) {
        crate::sound::play(crate::sound::Sfx::Open);
        self.trophy.from = None;
        self.dialog = Some(crate::app::Dialog::Achievements { g: i });
    }
    pub fn open_friends(&mut self) {
        crate::sound::play(crate::sound::Sfx::Open);
        self.refresh_friends();
        self.dialog = Some(crate::app::Dialog::Friends { remove_ask: None });
    }

    /// the messages of the online parts
    pub fn online_msg(&mut self, m: Msg) {
        match m {
            Msg::Friends(Ok(l)) => {
                self.online.friends = Some(l);
            }
            Msg::Friends(Err(e)) => {
                self.online.friends_note = Some(e);
                self.online.friends_ok = false;
            }
            Msg::FriendNote(s, ok) => {
                self.set_step(s.clone(), if ok { self.pal.teal() } else { self.pal.red() });
                self.online.friends_note = Some(s);
                self.online.friends_ok = ok;
                self.refresh_friends();
            }
            Msg::News(s, l) => {
                self.online.news.insert(s, l);
            }
            Msg::NewsDone => self.online.news_loading = false,
            Msg::Trophies(id, from, l) => {
                self.trophy.lists.insert((id, from), (Instant::now(), l));
            }
            Msg::About(id, a) => {
                self.abouts.insert(id, a);
            }
            Msg::Weather(town, w) => {
                if town == self.online.weather_for {
                    self.online.weather = w;
                }
            }
            Msg::RemoteStart(id) => {
                if self.playing.is_some() || self.dialog.is_some() {
                    return;
                }
                if let Some(i) = self.games.iter().position(|g| g.id == id) {
                    self.sel = i;
                    // from the phone: as the profile that's in use, without asking on the PC's screen
                    self.ask_skip = true;
                    self.primary_action(i);
                    self.ask_skip = false;
                }
            }
            Msg::Watch(day, letters, all_ok) => {
                for (id, l) in letters {
                    mail::add(&format!("watch:{}:{}", id, day), &l[0], &l[1], &l[2], &id);
                }
                self.online.watch_busy = false;
                if all_ok {
                    self.online.watch_day = day;
                }
            }
            _ => {}
        }
    }

    /// once a frame: presence, the weather, letters about updates and watched projects, the phone remote
    pub fn tick_online(&mut self) {
        let now = Instant::now();
        let due = |t: Option<Instant>, every: u64| t.map(|t| now.duration_since(t) >= Duration::from_secs(every)).unwrap_or(true);
        if due(self.online.presence_at, 60) {
            self.send_presence();
            self.online.presence_at = Some(now);
        }
        // the weather: every 30 minutes, and at once when the town or the unit changes
        let town = settings::get("WeatherCity").trim().to_string();
        let f = settings::get("WeatherUnit") == "f";
        let key = format!("{}|{}", town, f);
        if key != self.online.weather_for || due(self.online.weather_at, 1800) {
            self.online.weather_for = key.clone();
            self.online.weather_at = Some(now);
            if town.is_empty() {
                self.online.weather = None;
            } else {
                let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Weather(key, online::weather(&town, f)));
                    ctx.request_repaint();
                });
            }
        }
        if due(self.online.mail_at, 5) {
            self.online.mail_at = Some(now);
            self.mail_updates();
            self.mail_watch();
            if let Err(e) = crate::remote::apply(&self.tx, &self.ctx) {
                if self.online.remote_err.is_none() {
                    self.set_step(format!("The phone remote couldn't start: {}", e), self.pal.red());
                }
                self.online.remote_err = Some(e);
            } else {
                self.online.remote_err = None;
            }
        }
        if due(self.online.remote_at, 1) {
            self.online.remote_at = Some(now);
            self.remote_snapshot();
        }
    }
    fn remote_snapshot(&self) {
        if settings::get("PhoneRemote") != "on" {
            return;
        }
        let mut games: Vec<(crate::data::Game, String)> = self
            .games
            .iter()
            .filter(|g| !g.hidden && g.inst.is_some())
            .map(|g| (g.clone(), g.store_name().map(String::from).unwrap_or_else(|| "Recomp".into())))
            .collect();
        games.sort_by_cached_key(|a| (std::cmp::Reverse(App::last_played_any(&a.0)), a.0.name.clone()));
        let playing = self.playing.as_ref().map(|p| (self.games[p.g].clone(), p.since));
        crate::remote::set_snapshot(crate::remote::Snapshot { games, playing, busy: self.dialog.is_some() });
    }
    /// a letter for each new release
    fn mail_updates(&self) {
        for g in self.games.iter().filter(|g| !g.hidden && g.state() == State::Update) {
            if let Some(l) = &g.latest {
                mail::add(&format!("update:{}:{}", g.id, l.tag), "update", &format!("{} {} is out", g.name, l.tag), "An update for your game. Open it to see what's new, or update from Home.", &g.id);
            }
        }
    }
    /// once a day, for each game with "Watch" in games.json: how it's coming along, from its GitHub page
    fn mail_watch(&mut self) {
        let day = chrono::Local::now().format("%Y-%m-%d").to_string();
        if self.online.watch_busy || self.online.watch_day == day {
            return;
        }
        let todo: Vec<(String, String, String)> = self
            .games
            .iter()
            .filter(|g| g.watch && !g.port_watch)
            .filter_map(|g| g.repo.clone().filter(|r| !r.starts_with("http")).map(|r| (g.id.clone(), g.name.clone(), r)))
            .filter(|(id, _, _)| !mail::has(&format!("watch:{}:{}", id, day)))
            .collect();
        if todo.is_empty() {
            self.online.watch_day = day;
            return;
        }
        self.online.watch_busy = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let mut ok = true;
            let mut letters = vec![];
            for (id, name, repo) in todo {
                match online::watch_letter(&name, &repo) {
                    Ok(l) => letters.push((id, l)),
                    Err(_) => ok = false, // no internet now: tried again later today
                }
            }
            let _ = tx.send(Msg::Watch(day, letters, ok));
        });
    }
    /// asks GitHub for the newest launcher release
    pub fn check_launcher(&mut self, loud: bool) {
        self.launcher_loud = loud;
        if self.launcher_checking {
            return;
        }
        self.launcher_checking = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Launcher(online::launcher_latest()));
            ctx.request_repaint();
        });
    }
    pub fn mail_installed(&self, i: usize) {
        let g = &self.games[i];
        let Some(l) = &g.latest else { return };
        let needs = if g.needs.is_empty() { "" } else { "It needs your own game files the first time." };
        mail::add(&format!("install:{}:{}", g.id, l.tag), "install", &format!("{} is installed", g.name), &format!("Version {} is ready. {}", l.tag, needs), &g.id);
    }
}

/// a game closed after `secs` seconds; `before` is its play time before this start
pub fn on_game_closed(app: &mut App, g: usize, secs: f64, before: f64) {
    app.send_presence();
    discord::clear();
    let game = app.games[g].clone();
    let profile = app.profiles.cur().id.clone();
    // a play-time milestone (1, 5, 10, 25 ... hours)
    let (was, now) = (before / 3600.0, (before + secs) / 3600.0);
    for h in online::MILESTONES {
        let hf = h as f64;
        if was < hf && now >= hf {
            let unit = if h == 1 { "hour" } else { "hours" };
            let who = app.profiles.display_name(app.profiles.current);
            mail::add(&format!("hours:{}:{}:{}", profile, game.id, h), "milestone", &format!("{} {} in {}", h, unit, game.name), &format!("{} has played {} for {} {}. Nice!", who, game.name, h, unit), &game.id);
        }
    }
    if secs >= 60.0 {
        board::add("play", &profile, &game.id, "", secs);
    }
    let won = app.trophies_won(g, secs, before);
    if !won.is_empty() {
        let names: Vec<&str> = won.iter().map(|a| a.name.as_str()).collect();
        let teal = app.pal.teal();
        app.set_step(format!("New in {}: {}. See Achievements.", game.name, names.join(", ")), teal);
    }
}
/// a game started
pub fn on_game_started(app: &mut App, g: usize) {
    app.send_presence();
    let game = &app.games[g];
    let image = game.steam.as_ref().map(|s| format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}/header.jpg", s)).or_else(|| game.store_art.clone());
    let from = if game.by_store() { game.store_name().unwrap_or("PC").to_string() } else { "PC recomp".to_string() };
    discord::playing(game.name.clone(), image, from, chrono::Utc::now().timestamp());
}
/// a game was updated: on the board
pub fn on_game_updated(app: &App, g: usize) {
    let game = &app.games[g];
    if let Some(l) = &game.latest {
        board::add("update", "", &game.id, &format!("{} was updated to {}.", game.name, l.tag), 0.0);
    }
}
