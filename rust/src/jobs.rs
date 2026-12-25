// Update checks, installs, updates, NSP conversion, uninstall and Play (Jobs.cs, Steam.cs, Stores.cs, Tray.cs,
// PreCheck.cs). Checks: only installed games are looked up (six at a time, in the background), and a release found
// in the last 20 minutes is used instead of asking again. One worker runs at a time; its log is followed.
use crate::app::{App, Dialog, Fix, Issue, Job, Msg, NspJob, Page, Purpose};
use crate::data::{self, combine, paths, roms, settings, Release, State};
use crate::engine::{self, q, Ev, Procs, WorkerRun};
use crate::json::{self, Obj};
use crate::{stores, versions, win};
use eframe::egui;
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CACHE_MINUTES: i64 = 20;

fn fresh(r: &Release) -> bool {
    r.checked_at().map(|t| (chrono::Local::now() - t).num_minutes() < CACHE_MINUTES).unwrap_or(false)
}

impl App {
    /// looks releases up on six threads; each result comes back as a Msg::Lookup
    pub fn lookup(&self, list: Vec<usize>, purpose: Purpose) {
        let token = Some(settings::get("GitHubToken")).filter(|t| !t.is_empty());
        let work: Arc<Mutex<VecDeque<(usize, data::Game)>>> = Arc::new(Mutex::new(list.into_iter().map(|i| (i, self.games[i].clone())).collect()));
        let gen = self.check_gen;
        for _ in 0..6 {
            let (w, tx, token) = (work.clone(), self.tx.clone(), token.clone());
            std::thread::spawn(move || loop {
                let Some((idx, g)) = w.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else { return };
                let mut result = engine::fetch_latest(&g, token.clone());
                if let Ok(r) = result.as_mut() {
                    if !r.tag.is_empty() {
                        r.checked = Some(data::now_iso());
                        data::release_cache::put(&g.id, r.clone());
                    }
                }
                if tx.send(Msg::Lookup { gen, idx, result, purpose }).is_err() {
                    return;
                }
            });
        }
    }

    pub fn set_latest(&mut self, i: usize, r: Release) {
        let g = &mut self.games[i];
        g.latest = Some(r);
        if g.inst.is_none() {
            if !g.is_busy() {
                g.state = Some(State::Missing);
            }
            return;
        }
        if g.is_busy() {
            return;
        }
        let newer = versions::is_newer(g.latest.as_ref(), g.inst.as_ref());
        g.state = Some(if !newer {
            State::Current
        } else if g.latest.as_ref().and_then(|l| l.problem.as_ref()).is_some() {
            State::Problem
        } else {
            State::Update
        });
    }

    pub fn check_all(&mut self, force: bool) {
        self.check_gen += 1;
        let mut todo = vec![];
        for i in 0..self.games.len() {
            if self.games[i].is_busy() {
                continue;
            }
            let mut g = std::mem::take(&mut self.games[i]);
            g.inst = engine::get_installed(&mut g);
            self.games[i] = g;
            let g = &mut self.games[i];
            if g.by_store() {
                g.state = Some(if g.inst.is_none() { State::Missing } else { State::Current });
                g.latest = Some(stores::note(g));
                continue;
            }
            if g.inst.is_none() {
                g.state = Some(State::Missing);
                g.latest = data::release_cache::get(&g.id);
                continue;
            }
            if let Some(c) = data::release_cache::get(&g.id) {
                if !force && fresh(&c) {
                    self.set_latest(i, c);
                    continue;
                }
            }
            self.games[i].state = Some(State::Checking);
            todo.push(i);
        }
        self.used_old = false;
        self.checks_left = todo.len();
        if todo.is_empty() {
            self.finish_check();
            return;
        }
        self.checking = true;
        self.set_step(format!("Checking {} installed game{} for updates...", todo.len(), if todo.len() == 1 { "" } else { "s" }), self.pal.text());
        self.indeterminate = true;
        self.lookup(todo, Purpose::Check);
    }

    pub fn on_lookup(&mut self, gen: u64, i: usize, result: Result<Release, String>, purpose: Purpose) {
        match purpose {
            Purpose::Check => {
                if gen != self.check_gen {
                    return;
                }
                match result {
                    Ok(r) if !r.tag.is_empty() => self.set_latest(i, r),
                    _ => {
                        if let Some(old) = data::release_cache::get(&self.games[i].id) {
                            self.used_old = true;
                            self.set_latest(i, old);
                        } else if !self.games[i].is_busy() {
                            self.games[i].state = Some(State::Offline);
                        }
                    }
                }
                self.checks_left = self.checks_left.saturating_sub(1);
                if self.checks_left == 0 {
                    self.finish_check();
                }
            }
            Purpose::Notes => {
                if let Ok(r) = result {
                    self.set_latest(i, r);
                }
            }
            Purpose::Install => {
                self.indeterminate = false;
                let name = self.games[i].name.clone();
                let c = self.games[i].latest.clone();
                match result {
                    Ok(r) if !r.tag.is_empty() && r.url.is_some() => {
                        let tag = r.tag.clone();
                        self.games[i].latest = Some(r);
                        self.set_step(format!("Found {} {}", name, tag), self.pal.teal());
                        self.continue_install(i);
                    }
                    Err(err) if c.as_ref().and_then(|c| c.url.as_ref()).is_some() => {
                        self.set_step(format!("Using the last known {} release ({}): {}", name, c.unwrap().tag, err), self.pal.gold());
                        self.continue_install(i);
                    }
                    other => {
                        let why = match other {
                            Ok(r) => r.problem.unwrap_or_else(|| "the release page couldn't be reached. Check your internet connection and try again.".into()),
                            Err(e) => e,
                        };
                        self.set_step(format!("Can't install {} yet: {}", name, why), self.pal.red());
                        self.log(format!("Can't install {}: {}", name, why), self.pal.red());
                    }
                }
            }
        }
    }

    fn finish_check(&mut self) {
        let was = self.checking;
        self.checking = false;
        if was {
            self.indeterminate = false;
        }
        self.last_check = Some(chrono::Local::now());
        if self.running {
            return;
        }
        let listed: Vec<&data::Game> = self.games.iter().filter(|g| !g.hidden).collect();
        let n = listed.iter().filter(|g| g.state() == State::Update).count();
        let off = listed.iter().filter(|g| g.state() == State::Offline).count();
        let inst = listed.iter().filter(|g| g.inst.is_some()).count();
        let old = if self.used_old { "Some release pages could not be reached; showing the last known versions." } else { "" };
        if n > 0 {
            self.set_step(if n == 1 { "1 update available".to_string() } else { format!("{} updates available", n) }, self.pal.gold());
            self.detail = old.into();
            self.progress = Some(0.0);
        } else if off > 0 {
            self.set_step("Couldn't reach the release pages", self.pal.red());
            self.detail = "Check your internet connection, or add a GitHub token in Settings.".into();
            self.progress = Some(0.0);
        } else if inst == 0 {
            self.set_step("No games installed yet: pick one and press Install", self.pal.muted());
            self.progress = Some(0.0);
        } else {
            self.set_step("Everything is up to date", self.pal.teal());
            self.detail = old.into();
            self.progress = Some(1.0);
        }
    }

    // ---------- the main button ----------
    pub fn primary_action(&mut self, i: usize) {
        self.show_game(i);
        let g = self.games[i].clone();
        if g.port_watch && g.inst.is_none() {
            self.open_game_page(i);
            return;
        }
        if !self.ask_skip
            && g.inst.is_some()
            && !g.is_busy()
            && self.playing.is_none()
            && self.profiles.all.len() > 1
            && {
                let a = settings::get("AskWho");
                a != "start" && a != "never"
            }
        {
            self.open_players(Some(i));
            return;
        }
        // starting a game: the splash first (Motion.cs), the start itself when it has opened up
        let starts = if g.by_store() { g.inst.is_some() } else { g.state() != State::Missing && !g.is_busy() };
        if starts && crate::ui::fx_ui::splash_begin(self, i) {
            return;
        }
        self.start_now(i);
    }
    /// the start itself (after the splash)
    pub fn start_now(&mut self, i: usize) {
        let g = self.games[i].clone();
        if g.by_store() {
            if g.inst.is_none() {
                self.store_install(i);
            } else {
                self.store_start(i);
            }
            return;
        }
        if g.state() == State::Missing {
            self.start_install(i);
        } else if !g.is_busy() {
            if let Err(e) = self.start_game(i) {
                self.indeterminate = false;
                self.set_step(format!("Starting {} failed: {}", g.name, e), self.pal.red());
                self.log(format!("Starting {} failed: {}", g.name, e), self.pal.red());
            }
        }
    }

    // ---------- install ----------
    pub fn setup_dir_of(g: &data::Game) -> String {
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let sub = if g.id == "totk" { "totk-setup".to_string() } else { format!("{}-setup", g.id) };
        let now = Path::new(&local).join("Cove").join(&sub);
        let old = Path::new(&local).join("RecompLauncher").join(&sub);
        if !now.is_dir() && old.is_dir() { old } else { now }.to_string_lossy().to_string()
    }
    fn setup_exe_of(g: &data::Game) -> String {
        g.setup.clone().unwrap_or_else(|| "TotK-Setup.exe".into())
    }
    pub fn start_install(&mut self, i: usize) {
        let c = self.games[i].latest.clone();
        if c.as_ref().map(|c| c.url.is_none() || !fresh(c)).unwrap_or(true) {
            self.set_step(format!("Looking up the {} download...", self.games[i].name), self.pal.text());
            self.indeterminate = true;
            self.lookup(vec![i], Purpose::Install);
            return;
        }
        self.continue_install(i);
    }
    fn continue_install(&mut self, i: usize) {
        let g = &self.games[i];
        if let Some(p) = g.latest.as_ref().and_then(|l| l.problem.clone()) {
            self.set_step(format!("Can't install {}: {}", g.name, p), self.pal.red());
            return;
        }
        if g.id != "totk" && regex::Regex::new(r"(?i)^[A-Za-z]:\\Program Files").unwrap().is_match(&g.dir) {
            self.dialog = Some(Dialog::Message { title: "Can't install there".into(), text: "Program Files isn't writable for games. Pick another folder in Settings.".into() });
            return;
        }
        self.open_rom_picker(i);
    }
    pub fn open_rom_picker(&mut self, i: usize) {
        let g = &self.games[i];
        let mut nsp = NspJob::default();
        if g.rom.has_nsp {
            nsp.keys = find_keys();
            nsp.out = paths().root.join("dumps").join(&g.id).to_string_lossy().to_string();
        }
        self.dialog = Some(Dialog::Rom { g: i, path: roms::get(&g.id).unwrap_or_default(), nsp_open: false, nsp });
    }
    pub fn confirm_rom(&mut self, i: usize, path: String, skip: bool) {
        self.dialog = None;
        let kind_none = self.games[i].rom.kind == "none";
        let g = &mut self.games[i];
        g.rom_path = None;
        if !skip && !kind_none {
            let p = path.trim().trim_matches('"').to_string();
            roms::set(&g.id, &p);
            g.rom_path = Some(p);
        }
        let kind = if g.id == "totk" || g.setup.is_some() { "setup" } else { "install" };
        self.run_jobs(vec![Job { g: i, kind: kind.into(), keep_saves: false, nsp: None }]);
    }

    pub fn start_queue(&mut self, list: Vec<usize>) {
        let procs = Procs::now();
        let busy: Vec<String> = list.iter().filter(|&&i| engine::is_running(&self.games[i], &procs)).map(|&i| self.games[i].name.clone()).collect();
        if !busy.is_empty() {
            self.dialog = Some(Dialog::Message { title: "Close it first".into(), text: format!("Close {} before updating.", busy.join(" and ")) });
            return;
        }
        let mut rest = vec![];
        for i in list {
            // a game its own builder updates (Longshot): the builder opens on its update
            if self.games[i].builds.is_some() {
                let g = self.games[i].clone();
                let (f, _) = engine::play_file(&g, false);
                let dir = Path::new(&f).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                let stem = Path::new(&f).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                match engine::start(&f, None, &dir, false) {
                    Ok(()) => {
                        let tool = versions::tool_newer(g.latest.as_ref(), g.inst.as_ref());
                        let l = g.latest.clone().unwrap_or_default();
                        self.set_step(
                            if tool {
                                format!("{} {} is out: it's open and updates itself (say yes when it asks). Then update your build there if it offers one.", stem, l.tool_tag.unwrap_or_default())
                            } else {
                                format!("{} {}: {} is open. Update your build there; your saves stay.", g.name, l.tag, stem)
                            },
                            self.pal.teal(),
                        );
                        self.log(format!("{}: opened {} to build {} (it updates the game itself)", g.name, stem, l.tag), crate::theme::hex(&g.accent));
                    }
                    Err(e) => self.set_step(format!("Couldn't open {}: {}", stem, e), self.pal.red()),
                }
            } else {
                rest.push(i);
            }
        }
        if rest.is_empty() {
            return;
        }
        self.run_jobs(rest.into_iter().map(|g| Job { g, kind: "update".into(), keep_saves: false, nsp: None }).collect());
    }

    pub fn run_jobs(&mut self, jobs: Vec<Job>) {
        self.queue = jobs.into();
        self.results.clear();
        self.running = true;
        self.notes_tab = "activity";
        self.start_next();
    }

    fn start_next(&mut self) {
        let Some(mut j) = self.queue.pop_front() else {
            self.finish_queue();
            return;
        };
        let i = j.g;
        self.games[i].state = Some(match j.kind.as_str() {
            "update" => State::Updating,
            "convert" => State::Converting,
            "uninstall" => State::Uninstalling,
            _ => State::Installing,
        });
        self.show_game(i);
        engine::trim_logs();
        let g = self.games[i].clone();
        let log = paths().logs.join(format!("{}-{}.log", g.id, chrono::Local::now().format("%Y%m%d-%H%M%S"))).to_string_lossy().to_string();
        let mut worker = WorkerRun::new(log.clone());
        let accent = crate::theme::hex(&g.accent);
        let latest = g.latest.clone().unwrap_or_default();
        match j.kind.as_str() {
            "update" => self.log(format!("{}: updating {} to {}", g.name, g.inst.as_ref().map(|x| x.label()).unwrap_or_default(), latest.tag), accent),
            "convert" => {
                let n = j.nsp.clone().unwrap_or_default();
                let up = if n.update.is_empty() { String::new() } else { format!(" with {}", file_name(&n.update)) };
                self.log(format!("{}: converting {}{} to exefs + romfs", g.name, file_name(&n.base), up), accent)
            }
            "uninstall" => self.log(format!("{}: uninstalling from {}", g.name, g.dir), accent),
            _ => self.log(format!("{}: installing {}", g.name, latest.tag), accent),
        }
        self.set_step(format!("{}: starting...", g.name), self.pal.text());
        self.indeterminate = true;
        let root = paths().root.clone();
        let started = if j.kind == "uninstall" {
            let mut a = format!(
                "-Game {} -Exe {} -Log {} -Saves {} -BackupDir {}",
                q(&g.dir),
                q(&g.exe),
                q(&log),
                q(g.saves.as_deref().unwrap_or("")),
                q(&g.backups)
            );
            if j.keep_saves {
                a += " -KeepSaves";
            }
            engine::run_worker(&root.join("uninstall-worker.ps1").to_string_lossy(), &a)
        } else if j.kind == "convert" {
            let n = j.nsp.clone().unwrap_or_default();
            let mut a = format!("-Base {} -Keys {} -Out {} -Log {}", q(&n.base), q(&n.keys), q(&n.out), q(&log));
            if !n.update.is_empty() {
                a += &format!(" -Update {}", q(&n.update));
            }
            if !n.title_keys.is_empty() {
                a += &format!(" -TitleKeys {}", q(&n.title_keys));
            }
            engine::run_worker(&root.join("nsp-worker.ps1").to_string_lossy(), &a)
        } else {
            // a game with its own setup program is updated by running the new setup (it rebuilds the game)
            if g.setup.is_some() && j.kind == "update" {
                j.kind = "setup".into();
            }
            let totk_worker = g.id == "totk" && j.kind == "update";
            let script = if totk_worker { g.worker.clone() } else { root.join("recomp-worker.ps1").to_string_lossy().to_string() };
            if !Path::new(&script).is_file() {
                self.current = Some(j);
                self.worker = Some(worker);
                self.finish_game("failed", &format!("The update helper is missing: {}. Check the TotK Updater folder in Settings.", script), None, None);
                return;
            }
            let url = latest.url.clone().unwrap_or_default();
            let a = if totk_worker {
                format!("-Game {} -Url {} -Tag {} -Log {}", q(&g.dir), q(&url), q(&latest.tag), q(&log))
            } else {
                let dest = if j.kind == "setup" { Self::setup_dir_of(&g) } else { g.dir.clone() };
                let pattern = g.exe.contains('*') || g.exe.contains('?');
                let file = url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
                let lower = file.to_lowercase();
                let archive = lower.ends_with(".zip") || lower.ends_with(".tar.gz") || lower.ends_with(".tgz");
                let exe = if j.kind == "setup" {
                    Self::setup_exe_of(&g)
                } else if pattern && !archive {
                    percent_decode(&file)
                } else {
                    g.exe.clone()
                };
                let mut a = format!(
                    "-Mode {} -Game {} -Url {} -Tag {} -Sha256 {} -Log {} -Exe {} -BackupDir {} -Backup {} -Keep {} -Replace {}",
                    j.kind,
                    q(&dest),
                    q(&url),
                    q(&latest.tag),
                    q(latest.sha.as_deref().unwrap_or("")),
                    q(&log),
                    q(&exe),
                    q(&g.backups),
                    q(g.backup.as_deref().unwrap_or("")),
                    q(g.keep.as_deref().unwrap_or("")),
                    q(g.replace.as_deref().unwrap_or(""))
                );
                if pattern {
                    a += &format!(" -RemoveOld {}", q(&g.exe));
                }
                if g.no_sha && latest.sha.is_none() {
                    a += " -NoSha";
                }
                if j.kind == "update" && (g.setup_arg.is_some() || g.rebuild.is_some()) {
                    a += " -NeedsSetup";
                }
                a
            };
            engine::run_worker(&script, &a)
        };
        match started {
            Ok(c) => worker.proc_ = Some(c),
            Err(e) => {
                self.current = Some(j);
                self.worker = Some(worker);
                self.finish_game("failed", &format!("PowerShell didn't start: {}", e), None, None);
                return;
            }
        }
        self.current = Some(j);
        self.worker = Some(worker);
    }

    fn poll_worker(&mut self) {
        let Some(w) = self.worker.as_mut() else { return };
        if w.finished {
            return;
        }
        let evs = w.read_events();
        for e in evs {
            match e {
                Ev::Text(t) => self.log(t, self.pal.muted()),
                Ev::Json(o) => self.handle_event(&o),
            }
            if self.worker.as_ref().map(|w| w.finished).unwrap_or(true) {
                return;
            }
        }
        let w = self.worker.as_mut().unwrap();
        if w.exited() && !w.finished {
            // the last lines may have been written as it ended
            let evs = w.read_events();
            for e in evs {
                if let Ev::Json(o) = e {
                    self.handle_event(&o);
                }
                if self.worker.as_ref().map(|w| w.finished).unwrap_or(true) {
                    return;
                }
            }
            self.finish_game("failed", "The updater stopped unexpectedly.", None, None);
        }
    }

    fn handle_event(&mut self, e: &Obj) {
        let Some(cur) = self.current.as_ref() else { return };
        let who = self.games[cur.g].name.clone();
        let s = |k: &str| json::str_(Some(e), k);
        let ty = s("type").unwrap_or_default();
        let (muted, teal, red, gold) = (self.pal.muted(), self.pal.teal(), self.pal.red(), self.pal.gold());
        match ty.as_str() {
            "stage" => {
                let t = s("text").unwrap_or_default();
                self.set_step(format!("{}: {}", who, t), self.pal.text());
                self.indeterminate = true;
                self.log(t, self.pal.text());
            }
            "text" => self.log(s("text").unwrap_or_default(), muted),
            "start" => self.log(format!("Installer {} in {} mode", s("release").unwrap_or_default(), s("mode").unwrap_or_default()), muted),
            "step" => {
                let name = step_name(&s("step").unwrap_or_default());
                let state = s("state").unwrap_or_default();
                match state.as_str() {
                    "started" => {
                        self.set_step(format!("{}: {}", who, name), self.pal.text());
                        self.indeterminate = true;
                        self.log(name, self.pal.text());
                    }
                    "done" => self.log(format!("  done in {:.0} s", json::num(Some(e), "seconds")), teal),
                    "skipped" => self.log(format!("{}  -  skipped ({})", name, s("reason").unwrap_or_default()), muted),
                    _ => self.log(format!("{}  -  {}", name, state), muted),
                }
            }
            "progress" => {
                let phase = s("phase").unwrap_or_default().replace('_', " ");
                let (total, done) = (json::num(Some(e), "total"), json::num(Some(e), "done"));
                if total > 0.0 {
                    let f = (done / total) as f32;
                    self.indeterminate = false;
                    self.progress = Some(f);
                    let count = if s("unit").as_deref() == Some("bytes") {
                        format!("{:.0} / {:.0} MB", done / 1048576.0, total / 1048576.0)
                    } else {
                        format!("{:.0} / {:.0} {}", done, total, s("unit").unwrap_or_default())
                    };
                    self.detail = format!("{}   {}   {:.0}%", phase, count, 100.0 * f);
                } else {
                    self.indeterminate = true;
                    self.detail = phase;
                }
            }
            "end" | "plan" => {}
            "done" => {
                let (r, m, b, o) = (s("result").unwrap_or_default(), s("message").unwrap_or_default(), s("backup"), s("out"));
                self.finish_game(&r, &m, b, o);
            }
            _ => {
                let color = if ty.contains("error") || ty.contains("fail") { red } else if ty.contains("warn") { gold } else { muted };
                self.log(serde_json::to_string(e).unwrap_or_default(), color);
            }
        }
    }

    fn finish_game(&mut self, result: &str, message: &str, backup: Option<String>, out_dir: Option<String>) {
        if let Some(w) = self.worker.as_mut() {
            w.finished = true;
        }
        let Some(cur) = self.current.take() else { return };
        let i = cur.g;
        let job = cur.kind.clone();
        let g = self.games[i].clone();
        let tag = g.latest.as_ref().map(|l| l.tag.clone()).unwrap_or_default();
        let (teal, muted, red) = (self.pal.teal(), self.pal.muted(), self.pal.red());
        if result == "ok" {
            match job.as_str() {
                "update" => {
                    self.log(format!("{} updated to {}. Saves and settings were kept.", g.name, tag), teal);
                    crate::social::on_game_updated(self, i);
                    if let Some(b) = &backup {
                        self.log(format!("Backup: {}", b), muted);
                    }
                    if g.id == "smo" {
                        self.log("The first start after an update can rebuild the game code (a few minutes).", muted);
                    }
                    if g.setup_arg.is_some() {
                        self.log("The next Play runs the game's setup once, to rebuild the game for this version.", muted);
                    }
                    if g.rebuild.is_some() {
                        self.log("The next Play opens the builder once: build over the same folder with the same game to update it.", muted);
                    }
                    if g.rom.handoff.as_deref() == Some("discs") {
                        if self.games[i].rom_path.is_none() {
                            self.games[i].rom_path = roms::get(&g.id);
                        }
                        self.start_first_run(i);
                    }
                }
                "install" => {
                    self.log(format!("{} {} is in {}.", g.name, tag, g.dir), teal);
                    self.start_first_run(i);
                    self.mail_installed(i);
                }
                "uninstall" => {
                    self.log(format!("{} is uninstalled.", g.name), teal);
                    if let Some(b) = &backup {
                        self.log(format!("Saves and settings kept in {}", b), muted);
                    }
                }
                "convert" => {
                    let out = out_dir.unwrap_or_default();
                    self.log(format!("{}: exefs and romfs are in {}.", g.name, out), teal);
                    roms::set(&g.id, &out);
                    self.reopen_rom = Some(i);
                }
                "setup" => {
                    let (sdir, sname) = (Self::setup_dir_of(&g), Self::setup_exe_of(&g));
                    match find_in(Path::new(&sdir), &sname) {
                        Some(exe) => {
                            self.log(
                                format!("Started the {} setup. Choose your game files, and {} as the install folder (or change it in Settings to match).", g.short, g.dir),
                                teal,
                            );
                            let d = exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                            let _ = engine::start(&exe.to_string_lossy(), None, &d, false);
                            self.setup_watch.push((i, Instant::now()));
                        }
                        None => self.log(format!("The {} download has no {} in it.", g.short, sname), red),
                    }
                }
                _ => {}
            }
            let mut gg = std::mem::take(&mut self.games[i]);
            gg.inst = engine::get_installed(&mut gg);
            self.games[i] = gg;
            self.reload_face(i);
            self.games[i].state = Some(State::Missing);
            if self.games[i].inst.is_some() {
                match self.games[i].latest.clone() {
                    Some(l) => self.set_latest(i, l),
                    None => self.games[i].state = Some(State::Current),
                }
            }
            self.size_asked.remove(&g.id);
            self.results.push((i, true, job));
        } else {
            let what = match job.as_str() {
                "update" => "update",
                "convert" => "NSP conversion",
                "uninstall" => "uninstall",
                _ => "install",
            };
            self.log(format!("{} {} failed: {}", g.name, what, message), red);
            let lp = self.worker.as_ref().map(|w| w.log_path.clone()).unwrap_or_default();
            self.log(format!("Log: {}", lp), muted);
            let mut gg = std::mem::take(&mut self.games[i]);
            gg.inst = engine::get_installed(&mut gg);
            gg.state = Some(if gg.inst.is_none() {
                State::Missing
            } else if job == "update" {
                State::Update
            } else {
                State::Current
            });
            self.games[i] = gg;
            if job == "convert" {
                self.reopen_rom = Some(i);
            }
            self.results.push((i, false, job));
        }
        self.start_next();
    }

    fn finish_queue(&mut self) {
        self.current = None;
        self.running = false;
        self.indeterminate = false;
        let failed: Vec<String> = self.results.iter().filter(|r| !r.1).map(|r| self.games[r.0].name.clone()).collect();
        let jobs: Vec<&str> = self.results.iter().map(|r| r.2.as_str()).collect();
        let word = if jobs.contains(&"uninstall") {
            "Uninstall"
        } else if jobs.contains(&"convert") {
            "Conversion"
        } else if jobs.iter().any(|x| *x != "update") {
            "Install"
        } else {
            "Update"
        };
        if failed.is_empty() {
            self.progress = Some(1.0);
            self.set_step(format!("{} complete", word), self.pal.teal());
        } else {
            self.progress = Some(0.0);
            self.set_step(format!("{} failed: {}  \u{2022}  details in What's new > Activity", word, failed.join(", ")), self.pal.red());
        }
        if let Some(i) = self.reopen_rom.take() {
            self.open_rom_picker(i);
            if let Some(Dialog::Rom { nsp_open, path, .. }) = &mut self.dialog {
                *path = roms::get(&self.games[i].id).unwrap_or_default();
                if !failed.is_empty() {
                    *nsp_open = true;
                }
            }
        }
    }

    // ---------- first start after an install: the game's own setup, with the chosen game handed over ----------
    pub fn first_run(&mut self, i: usize) {
        self.start_first_run(i)
    }
    fn start_first_run(&mut self, i: usize) {
        // an RVZ to ISO first, or the disc unpacked (disc.rs); the first start comes after
        if self.prepare_disc(i) {
            return;
        }
        let g = self.games[i].clone();
        let rom = g.rom_path.clone();
        let spec = &g.rom;
        let muted = self.pal.muted();
        if let Some(r) = &rom {
            if spec.handoff.as_deref() == Some("tod") {
                let setup = combine(&g.dir, "tod_setup.exe");
                if Path::new(&setup).is_file() {
                    self.log(format!("Installing the game from {} (tod_setup.exe --install). This copies the disc, about 24 GB.", r), muted);
                    let _ = engine::start(&setup, Some(&format!("--install --base {} {}", q(&g.dir), q(r))), &g.dir, false);
                    return;
                }
            }
            if spec.handoff.as_deref() == Some("nectar") {
                let nl = combine(&g.dir, "nectar-launcher.exe");
                if Path::new(&nl).is_file() {
                    self.log(format!("Open Nectar is checking your disc ({}) and extracting the game: a minute or two.", r), muted);
                    let _ = engine::start(&nl, Some(&format!("--rom {} --install-dir {}", q(r), q(&g.dir))), &g.dir, false);
                    return;
                }
            }
        }
        let first = match &g.first_run {
            Some(f) if *f == g.exe => Some(engine::resolve_exe(&g)),
            Some(f) => Some(combine(&g.dir, f)),
            None => None,
        };
        let Some(first) = first.filter(|f| Path::new(f).is_file()) else { return };
        if let Some(r) = rom.as_ref().filter(|r| Path::new(r).is_file()) {
            if spec.handoff.as_deref() == Some("discs") {
                let disc2 = other_disc(r);
                let tag = g.latest.as_ref().map(|l| l.tag.clone());
                let a = format!(
                    "-InstallDir {} -Disc1:{}{} -AcceptVsLicense{}",
                    q(&g.dir),
                    q(r),
                    disc2.as_ref().map(|d| format!(" -Disc2:{}", q(d))).unwrap_or_default(),
                    tag.map(|t| format!(" -Branch {}", q(&t))).unwrap_or_default()
                );
                if disc2.is_none() {
                    self.log(format!("Disc 2 wasn't found next to {}; put both disc images in one folder and install again if the build asks for it.", r), self.pal.gold());
                }
                self.log(
                    format!(
                        "Building {} from {}{}. This takes one to two hours the first time; its window shows the progress.",
                        g.name,
                        file_name(r),
                        disc2.as_ref().map(|d| format!(" and {}", file_name(d))).unwrap_or_default()
                    ),
                    muted,
                );
                self.set_step(format!("{}: building the game from your discs (one to two hours)", g.name), self.pal.teal());
                let _ = engine::start(&first, Some(&a), &g.dir, false);
                return;
            }
            if let Some(ca) = &spec.copy_as {
                let dest = combine(&g.dir, ca);
                let res = Path::new(&dest).parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::copy(r, &dest));
                match res {
                    Ok(_) => {
                        self.log(format!("Copied your game in as {}.", ca), muted);
                        let _ = engine::start(&first, None, &g.dir, false);
                        return;
                    }
                    Err(e) => self.log(format!("Couldn't copy your game in: {}", e), self.pal.red()),
                }
            }
        }
        if let Some(r) = rom.as_ref().filter(|r| Path::new(r).is_dir() && !spec.copy_in.is_empty()) {
            let cmds: Vec<String> = spec.copy_in.iter().map(|f| format!("robocopy {} {} /E /NFL /NDL /NJH /NP", q(&combine(r, f)), q(&combine(&g.dir, f)))).collect();
            let line = format!("{} & cd /d {} & call {}", cmds.join(" & "), q(&g.dir), q(&first));
            self.log(format!("Copying {} from {} into the game's folder, then starting its setup.", spec.copy_in.join(" and "), r), muted);
            let _ = engine::start("cmd.exe", Some(&format!("/c \"{}\"", line)), &g.dir, false);
            return;
        }
        if let Some(r) = &rom {
            if let Ok(mut cb) = arboard::Clipboard::new() {
                let _ = cb.set_text(r.clone());
            }
            self.log(format!("Starting its setup. Your game is {}; that path is on the clipboard: paste it (Ctrl+V) into the setup's file box.", r), muted);
            self.set_step(format!("{}: paste your game's path into its setup (Ctrl+V)", g.name), self.pal.teal());
        } else {
            self.log(format!("Starting its setup: choose your game there. {}", g.needs), muted);
        }
        let hidden = first.to_lowercase().ends_with(".bat") && !g.console;
        let _ = engine::start(&first, None, &g.dir, hidden);
    }

    // ---------- Play ----------
    fn start_game(&mut self, i: usize) -> Result<(), String> {
        let g = self.games[i].clone();
        let (file, args) = engine::play_file(&g, true);
        if g.online.as_deref() == Some("tailscale") {
            // online play: Tailscale on first, when it's signed in and switched off
            crate::tailscale::ensure_up();
        }
        if !Path::new(&file).is_file() {
            self.set_step(format!("{}: {} isn't there. Install it again, or check its folder in Settings.", g.name, file_name(&file)), self.pal.red());
            return Ok(());
        }
        let procs = Procs::now();
        let running = engine::is_running(&g, &procs);
        if !running && !self.game_ready(i) {
            return Ok(());
        }
        let play_dir = if data::under(&file, &g.dir) {
            g.dir.clone()
        } else {
            Path::new(&file).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
        };
        let hidden = file.to_lowercase().ends_with(".bat") && !g.console;
        if !running {
            if let Err(e) = self.profiles.prepare_saves(&g) {
                let who = self.profiles.display_name(self.profiles.current);
                self.set_step(format!("Couldn't put {}'s saves in place for {}, so it wasn't started: {}", who, g.name, e), self.pal.red());
                self.log(format!("Save switch for {} failed: {}", g.name, e), self.pal.red());
                return Ok(());
            }
        }
        engine::start(&file, args.as_deref(), &play_dir, hidden)?;
        self.set_step(format!("Starting {}...", g.name), self.pal.teal());
        engine::start_playtime(&g, &play_dir);
        self.watch_game(i);
        self.after_play(i);
        Ok(())
    }
    pub fn on_play_mode() -> String {
        let v = settings::get("OnPlay");
        if v == "stay" || v == "close" || v == "tray" {
            return v;
        }
        if settings::get("CloseOnPlay") == "off" { "stay".into() } else { "close".into() }
    }
    fn after_play(&mut self, i: usize) {
        crate::sound::play(crate::sound::Sfx::Launch);
        crate::social::on_game_started(self, i);
        if self.running {
            return;
        }
        match Self::on_play_mode().as_str() {
            "close" => {
                // the start sound plays out first
                if let Some(t) = crate::sound::busy_until() {
                    let wait = t.saturating_duration_since(Instant::now()).min(Duration::from_millis(900));
                    std::thread::sleep(wait);
                }
                self.quit = true
            }
            "tray" => self.wait_in_tray(i),
            _ => {}
        }
    }

    // ---------- before you play (PreCheck.cs) ----------
    pub fn game_checks(&mut self, i: usize) -> Vec<Issue> {
        let mut l = vec![];
        let g = self.games[i].clone();
        if g.by_store() || g.free {
            return l;
        }
        if self.needs_files(i) {
            l.push(Issue { stops: true, title: "Your game files aren't there yet".into(), text: format!("You need: {}", g.needs), fix: Some(Fix::PickFiles) });
        }
        if !vc_runtime_there() {
            l.push(Issue {
                stops: false,
                title: "The Microsoft Visual C++ runtime is missing".into(),
                text: "Most recomps need it. Microsoft's download opens; run it, then start the game again.".into(),
                fix: Some(Fix::VcRedist),
            });
        }
        if !vulkan_there() {
            l.push(Issue {
                stops: false,
                title: "Your graphics driver has no Vulkan".into(),
                text: "Most recomps draw with Vulkan. Update your graphics driver (NVIDIA, AMD or Intel's own site), then start the game again.".into(),
                fix: None,
            });
        }
        if !g.dir.is_empty() && Path::new(&g.dir).is_dir() {
            if let Some(free) = win::free_space(&g.dir) {
                if free < 2 * 1024 * 1024 * 1024 {
                    let drive: String = g.dir.chars().take(2).collect();
                    l.push(Issue {
                        stops: false,
                        title: format!("Little room left on {}", drive),
                        text: format!("{} free. Saves and shader caches may not fit.", crate::app::gb(free)),
                        fix: Some(Fix::Storage),
                    });
                }
            }
        }
        l
    }
    fn game_ready(&mut self, i: usize) -> bool {
        if self.check_passed.as_deref() == Some(self.games[i].id.as_str()) {
            self.check_passed = None;
            return true;
        }
        let issues = self.game_checks(i);
        if issues.is_empty() {
            return true;
        }
        self.dialog = Some(Dialog::Checks { g: i, issues });
        false
    }

    // ---------- the stores ----------
    pub fn store_install(&mut self, i: usize) {
        let g = self.games[i].clone();
        if g.steam.is_some() {
            if stores::steam::root().is_empty() {
                self.set_step(format!("Steam isn't installed on this PC: {} is installed through Steam.", g.name), self.pal.red());
                return;
            }
            stores::steam::open("install", &g);
            self.set_step(format!("Steam is opening {}'s install. The launcher shows it here once it's installed.", g.name), self.pal.teal());
        } else {
            if g.store.as_deref() == Some("epic") {
                stores::open(&stores::epic::uri(&g, "install"));
            } else if Path::new(r"C:\Program Files (x86)\GOG Galaxy\GalaxyClient.exe").is_file() {
                stores::open(&format!("goggalaxy://openGameView/{}", g.store_id.clone().unwrap_or_default()));
            } else {
                stores::open("https://www.gog.com/en/account");
            }
            self.set_step(format!("{} is opening {}'s install. The launcher shows it here once it's installed.", g.store_name().unwrap_or(""), g.name), self.pal.teal());
        }
        self.store_watch.retain(|w| w.0 != i);
        self.store_watch.push((i, g.inst.is_some(), Instant::now()));
    }
    fn store_start(&mut self, i: usize) {
        let g = self.games[i].clone();
        stores::prepare_scummvm(&g);
        if settings::get("StoreWindows") != "leave" {
            self.store_hide_until = Some(Instant::now() + Duration::from_secs(30));
        }
        if g.steam.is_some() {
            stores::steam::open("rungameid", &g);
            self.set_step(format!("Starting {} through Steam...", g.name), self.pal.teal());
        } else if g.store.as_deref() == Some("epic") {
            stores::open(&stores::epic::uri(&g, "launch"));
            self.set_step(format!("Starting {} through the Epic Games Launcher...", g.name), self.pal.teal());
        } else {
            let exe = g.store_exe.clone().unwrap_or_default();
            let dir = Path::new(&exe).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            if let Err(e) = engine::start(&exe, g.store_args.as_deref(), &dir, false) {
                self.set_step(format!("{} didn't start: {}", g.name, e), self.pal.red());
                return;
            }
            self.set_step(format!("Starting {}...", g.name), self.pal.teal());
        }
        if Path::new(&g.dir).is_dir() {
            engine::start_playtime(&g, &g.dir);
        }
        self.watch_game(i);
        self.after_play(i);
    }
    pub fn store_uninstall(&mut self, i: usize) {
        let g = self.games[i].clone();
        if g.steam.is_some() {
            stores::steam::open("uninstall", &g);
            self.set_step(format!("Steam asks to uninstall {}.", g.name), self.pal.muted());
        } else if g.store.as_deref() == Some("gog") && g.store_uninstall.as_deref().map(|u| Path::new(u).is_file()).unwrap_or(false) {
            let _ = win::shell_execute(g.store_uninstall.as_deref().unwrap(), None, None, false);
            self.set_step(format!("GOG's uninstaller for {} is open.", g.name), self.pal.muted());
        } else {
            stores::open("com.epicgames.launcher://store/library");
            self.set_step(format!("In the Epic Games Launcher's library: the three dots on {}, then Uninstall.", g.name), self.pal.muted());
        }
        self.store_watch.retain(|w| w.0 != i);
        self.store_watch.push((i, g.inst.is_some(), Instant::now()));
    }

    // ---------- uninstall ----------
    pub fn open_uninstall(&mut self, i: usize) {
        if self.games[i].by_store() {
            self.store_uninstall(i);
            return;
        }
        let keep = self.games[i].saves.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
        self.ask_size(i);
        self.dialog = Some(Dialog::Uninstall { g: i, keep });
    }
    pub fn confirm_uninstall(&mut self, i: usize, keep: bool) {
        let g = &self.games[i];
        if Procs::now().runs_from(&g.dir) {
            self.dialog = Some(Dialog::Message { title: "Still running".into(), text: format!("Close {} first: it's still running.", g.name) });
            return;
        }
        let keep = keep && g.saves.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
        self.dialog = None;
        self.run_jobs(vec![Job { g: i, kind: "uninstall".into(), keep_saves: keep, nsp: None }]);
    }
    pub fn start_convert(&mut self, i: usize, mut n: NspJob) {
        n.title_keys = title_keys(&n.keys);
        if !n.keys.is_empty() {
            roms::set("_keys", &n.keys);
        }
        self.dialog = None;
        self.run_jobs(vec![Job { g: i, kind: "convert".into(), keep_saves: false, nsp: Some(n) }]);
    }

    // ---------- every frame ----------
    pub fn tick(&mut self, ctx: &egui::Context) {
        if self.running {
            self.poll_worker();
        }
        if Instant::now() > self.next_auto {
            self.next_auto = Instant::now() + Duration::from_secs(3 * 3600);
            if settings::on("AutoCheck") && !self.running && !self.checking {
                self.check_all(true);
            }
        }
        if Instant::now() < self.next_watch {
            return;
        }
        self.next_watch = Instant::now() + Duration::from_secs(if self.store_hide_until.is_some() { 1 } else { 3 });
        // the stores' own windows pop up when a game starts through them: minimised for 30 seconds
        if let Some(until) = self.store_hide_until {
            if Instant::now() > until {
                self.store_hide_until = None;
            } else {
                let procs = Procs::now();
                let pids: HashSet<u32> = ["steam", "steamwebhelper", "EpicGamesLauncher", "EpicWebHelper", "GalaxyClient", "GalaxyClient Helper"]
                    .iter()
                    .flat_map(|n| procs.pids_named(n))
                    .collect();
                if !pids.is_empty() {
                    win::minimise_windows_of(&pids);
                }
            }
        }
        // (a game that was started is followed on its own thread: extras.rs)
        let _ = ctx;
        // a game whose own setup builds it: shown as soon as it's there (up to 6 hours)
        let watch = std::mem::take(&mut self.setup_watch);
        for (i, since) in watch {
            if self.games[i].inst.is_some() || since.elapsed() > Duration::from_secs(6 * 3600) {
                continue;
            }
            let mut g = std::mem::take(&mut self.games[i]);
            let inst = engine::get_installed(&mut g);
            self.games[i] = g;
            match inst {
                Some(x) => {
                    self.games[i].inst = Some(x);
                    match self.games[i].latest.clone() {
                        Some(l) => self.set_latest(i, l),
                        None => self.games[i].state = Some(State::Current),
                    }
                    self.reload_face(i);
                    let n = self.games[i].name.clone();
                    self.set_step(format!("{} is built and ready to play.", n), self.pal.teal());
                }
                None => self.setup_watch.push((i, since)),
            }
        }
        // while a store installs or uninstalls: shown when it changes (up to 3 hours)
        let watch = std::mem::take(&mut self.store_watch);
        for (i, was, since) in watch {
            if since.elapsed() > Duration::from_secs(3 * 3600) {
                continue;
            }
            let mut g = std::mem::take(&mut self.games[i]);
            let inst = stores::detect(&mut g);
            self.games[i] = g;
            if inst.is_some() == was {
                self.store_watch.push((i, was, since));
                continue;
            }
            let on = inst.is_some();
            let g = &mut self.games[i];
            g.inst = inst;
            g.state = Some(if on { State::Current } else { State::Missing });
            g.latest = Some(stores::note(g));
            let (n, s) = (g.name.clone(), g.store_name().unwrap_or("").to_string());
            self.reload_face(i);
            self.log(format!("{}{} (through {}).", n, if on { " is installed" } else { " is uninstalled" }, s), self.pal.teal());
            self.set_step(format!("{}{}", n, if on { " is installed: press Start." } else { " is uninstalled." }), self.pal.teal());
        }
    }

    pub fn open_versions(&mut self, i: usize) {
        self.dialog = Some(Dialog::Versions { g: i, list: None });
        let g = self.games[i].clone();
        let (tx, token) = (self.tx.clone(), Some(settings::get("GitHubToken")).filter(|t| !t.is_empty()));
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Versions { idx: i, result: engine::fetch_versions(&g, token) });
        });
    }
    /// going back (or forward) to one release: installed over the game like an update
    pub fn install_version(&mut self, i: usize, r: Release) {
        self.dialog = None;
        let mut r = r;
        r.checked = Some(data::now_iso());
        self.games[i].latest = Some(r);
        self.run_jobs(vec![Job { g: i, kind: "update".into(), keep_saves: false, nsp: None }]);
    }
    pub fn notes_lookup(&mut self, i: usize) {
        let g = &self.games[i];
        if g.by_store() || g.latest.as_ref().map(fresh).unwrap_or(false) {
            return;
        }
        self.lookup(vec![i], Purpose::Notes);
    }
    pub fn after_who_picked(&mut self, g: usize, profile: usize) {
        self.profiles.switch(profile);
        self.dialog = None;
        self.ask_skip = true;
        self.primary_action(g);
        self.ask_skip = false;
        if self.page == Page::Home {
            self.nav.focus = None;
        }
    }
}

fn step_name(step: &str) -> String {
    match step {
        "backup" => "Backing up saves",
        "download" => "Downloading",
        "unpack" => "Unpacking",
        "install" => "Starting installer",
        "check" => "Checking game files",
        "extract" => "Extracting game files",
        "lift" => "Translating game code",
        "compile" => "Building totk.exe",
        "prepare" => "Building shaders",
        "cleanup" => "Finishing up",
        "verify" => "Checking the download",
        "tools" => "Getting hactool",
        "keys" => "Reading your keys",
        other => other,
    }
    .to_string()
}
fn file_name(p: &str) -> String {
    Path::new(p).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()
}
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
fn find_in(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_in(&p, name) {
                return Some(f);
            }
        } else if engine::like(&e.file_name().to_string_lossy(), name) {
            return Some(p);
        }
    }
    None
}
/// the second disc image beside the first: the same name with 1 turned into 2, else the only other image there
fn other_disc(disc1: &str) -> Option<String> {
    let p = Path::new(disc1);
    let dir = p.parent()?;
    let ext = p.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
    let name = p.file_stem()?.to_string_lossy().to_string();
    if let Some(i) = name.rfind('1') {
        let guess = dir.join(format!("{}2{}.{}", &name[..i], &name[i + 1..], ext));
        if guess.is_file() {
            return Some(guess.to_string_lossy().to_string());
        }
    }
    let others: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case(&ext)).unwrap_or(false))
        .filter(|f| !f.to_string_lossy().eq_ignore_ascii_case(disc1))
        .collect();
    if others.len() == 1 {
        Some(others[0].to_string_lossy().to_string())
    } else {
        None
    }
}
pub fn find_keys() -> String {
    let a = std::env::var("APPDATA").unwrap_or_default();
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let c = [
        roms::get("_keys").unwrap_or_default(),
        format!(r"{}\Eden\prod.keys", sys),
        format!(r"{}\eden\keys\prod.keys", a),
        format!(r"{}\yuzu\keys\prod.keys", a),
        format!(r"{}\suyu\keys\prod.keys", a),
        format!(r"{}\citron\keys\prod.keys", a),
        format!(r"{}\sudachi\keys\prod.keys", a),
        format!(r"{}\Ryujinx\system\prod.keys", a),
        format!(r"{}\.switch\prod.keys", home),
    ];
    c.into_iter().find(|p| !p.is_empty() && Path::new(p).is_file()).unwrap_or_default()
}
fn title_keys(keys: &str) -> String {
    if keys.is_empty() {
        return String::new();
    }
    let p = Path::new(keys).with_file_name("title.keys");
    if p.is_file() { p.to_string_lossy().to_string() } else { String::new() }
}
fn vc_runtime_there() -> bool {
    use winreg::enums::*;
    for key in [r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64", r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\X64"] {
        if let Ok(k) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key) {
            if k.get_value::<u32, _>("Installed").unwrap_or(0) == 1 {
                return true;
            }
        }
    }
    system32().join("vcruntime140_1.dll").is_file()
}
fn vulkan_there() -> bool {
    system32().join("vulkan-1.dll").is_file()
}
fn system32() -> std::path::PathBuf {
    Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("System32")
}

// ---------- checks a picked file or folder against what the game's setup reads (RomCheck) ----------
pub struct RomResult {
    pub ok: bool,
    pub text: String,
    pub color: &'static str, // muted, red, gold, teal
    pub better: Option<String>,
}
fn npdm_title(dir: &str) -> Option<String> {
    let b = std::fs::read(combine(dir, r"exefs\main.npdm")).ok()?;
    let i = b.windows(4).position(|w| w == b"ACI0")?;
    let s = b.get(i + 0x10..i + 0x18)?;
    Some(format!("{:016X}", u64::from_le_bytes(s.try_into().ok()?)))
}
fn rom_match(s: &data::RomSpec, dir: &str) -> (Option<Vec<String>>, Option<String>) {
    for need in &s.folder_needs {
        if need.iter().all(|n| Path::new(&combine(dir, n)).exists()) {
            if let Some(tid) = &s.title_id {
                if let Some(id) = npdm_title(dir) {
                    if &id != tid {
                        return (None, Some(id));
                    }
                }
            }
            return (Some(need.clone()), None);
        }
    }
    (None, None)
}
pub fn rom_test(s: &data::RomSpec, path: &str) -> RomResult {
    let path = path.trim().trim_matches('"');
    let r = |ok, text: String, color| RomResult { ok, text, color, better: None };
    if path.is_empty() {
        return r(false, "Choose your game file or folder.".into(), "muted");
    }
    let p = Path::new(path);
    if p.is_file() {
        if s.kind == "folder" {
            return r(false, format!("This game needs a folder, not a file: {}.", s.formats.join(", ")), "red");
        }
        let ext = p.extension().map(|x| format!(".{}", x.to_string_lossy().to_lowercase())).unwrap_or_default();
        if !s.ext.contains(&ext) {
            return r(false, format!("{} files aren't accepted. Use {}{}.", ext, s.ext.join(", "), if s.kind == "both" { " or a game folder" } else { "" }), "red");
        }
        let len = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let size = crate::app::gb(len);
        let name = file_name(path);
        if (ext == ".wux" || ext == ".wud") && !p.with_extension("key").is_file() {
            return r(
                true,
                format!(
                    "\u{2713}  {} ({}). Its setup also asks for the disc key (put it next to the image as {}.key to have it found) and the Wii U common key.",
                    name,
                    size,
                    p.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()
                ),
                "gold",
            );
        }
        return r(true, format!("\u{2713}  {} ({}){}", name, size, crate::disc::note(s, path)), "teal");
    }
    if !p.is_dir() {
        return r(false, "That file or folder doesn't exist.".into(), "red");
    }
    if s.kind == "file" {
        return r(false, format!("This game needs a disc image file: {}.", s.ext.join(", ")), "red");
    }
    let (set, other) = rom_match(s, path);
    if let Some(set) = set {
        return r(true, format!("\u{2713}  Folder with {}{}", set.join(", "), s.title_id.as_ref().map(|t| format!(", title ID {}", t)).unwrap_or_default()), "teal");
    }
    if let Some(o) = other {
        return r(false, format!("This is a different game (title ID {}); this one is {}.", o, s.title_id.clone().unwrap_or_default()), "red");
    }
    for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            let sub = e.path().to_string_lossy().to_string();
            if rom_match(s, &sub).0.is_some() {
                return RomResult {
                    ok: false,
                    text: format!("The game is one folder deeper, in \"{}\". Choose that folder.", e.file_name().to_string_lossy()),
                    color: "gold",
                    better: Some(sub),
                };
            }
        }
    }
    let needs: Vec<String> = s.folder_needs.iter().map(|n| n.join(" + ")).collect();
    r(false, format!("This folder doesn't have the game in it: it needs {}.", needs.join(", or ")), "red")
}
/// every NSP starts with "PFS0": says why a file isn't one, or None
pub fn nsp_problem(path: &str) -> Option<String> {
    let mut b = [0u8; 32];
    let len;
    match std::fs::File::open(path) {
        Ok(mut f) => {
            use std::io::Read;
            let _ = f.read(&mut b);
            len = f.metadata().map(|m| m.len()).unwrap_or(0);
        }
        Err(e) => return Some(format!("can't be read: {}", e)),
    }
    let magic = &b[0..4];
    if magic == b"PFS0" {
        return None;
    }
    let kind = if magic == [0x37, 0x7A, 0xBC, 0xAF] {
        Some("7-Zip archive")
    } else if magic == b"PK\x03\x04" {
        Some("ZIP archive")
    } else if magic == b"Rar!" {
        Some("RAR archive")
    } else if magic == b"NCZS" || magic == b"NCZB" {
        Some("NSZ (compressed NSP)")
    } else {
        None
    };
    if kind == Some("7-Zip archive") {
        let want = 32 + u64::from_le_bytes(b[12..20].try_into().unwrap()) + u64::from_le_bytes(b[20..28].try_into().unwrap());
        if len < want {
            return Some(format!(
                "is a 7-Zip archive renamed to .nsp, and an incomplete download: {:.0} of {:.0} MB. Download it again, then unpack it and choose the .nsp inside.",
                len as f64 / 1048576.0,
                want as f64 / 1048576.0
            ));
        }
    }
    Some(match kind {
        Some(k) => format!("is a {} renamed to .nsp, not an NSP. Unpack it first (with 7-Zip, for example) and choose the .nsp that comes out.", k),
        None => "isn't an NSP (an NSP starts with PFS0).".into(),
    })
}
/// what's wrong with the NSP form, or a warning (CheckNsp)
pub fn nsp_check(g: &data::Game, n: &NspJob) -> (Option<String>, Option<String>) {
    let s = &g.rom;
    let with_update = s.nsp_update || (s.nsp_update_optional && !n.update.trim().is_empty());
    let (b, u, k, o) = (n.base.trim().trim_matches('"'), n.update.trim().trim_matches('"'), n.keys.trim().trim_matches('"'), n.out.trim().trim_matches('"'));
    let bad = if b.is_empty() {
        Some("Choose the base game NSP.".to_string())
    } else if !Path::new(b).is_file() {
        Some("The base game NSP doesn't exist.".into())
    } else if !b.to_lowercase().ends_with(".nsp") {
        Some("Only .nsp works here (not .nsz or .xci).".into())
    } else if let Some(w) = nsp_problem(b) {
        Some(format!("The base game file {}", w))
    } else if with_update && u.is_empty() {
        Some("Choose the update NSP too.".into())
    } else if with_update && !Path::new(u).is_file() {
        Some("The update NSP doesn't exist.".into())
    } else if let Some(w) = if with_update { nsp_problem(u) } else { None } {
        Some(format!("The update file {}", w))
    } else if k.is_empty() || !Path::new(k).is_file() {
        Some("Choose your prod.keys.".into())
    } else if o.is_empty() {
        Some("Choose where to save the exefs and romfs.".into())
    } else if o.len() > 80 {
        Some(format!("That folder's path is too long for Windows ({} characters, 80 at most): choose a shorter one, such as C:\\Games\\{}.", o.len(), g.id))
    } else {
        None
    };
    if bad.is_some() {
        return (bad, None);
    }
    let tid = regex::Regex::new(r"\[(0100[0-9A-Fa-f]{12})\]").unwrap();
    let ver = regex::Regex::new(r"\[v(\d+)\]").unwrap();
    let bn = file_name(b);
    let mut warn = None;
    let other_id = tid.captures(&bn).filter(|c| !c[1].eq_ignore_ascii_case(s.title_id.as_deref().unwrap_or("")));
    if let Some(c) = other_id {
        warn = Some(format!("The base NSP's name says [{}]; {} is [{}].", c[1].to_uppercase(), g.name, s.title_id.clone().unwrap_or_default()));
    } else if let Some(c) = ver.captures(&bn).filter(|c| &c[1] != "0") {
        warn = Some(format!("The base NSP's name says [v{}]: that looks like an update, not the base game.", &c[1]));
    }
    if warn.is_none() && with_update {
        if let Some(c) = tid.captures(&file_name(u)) {
            if !c[1].eq_ignore_ascii_case(s.nsp_update_id.as_deref().unwrap_or("")) {
                warn = Some(format!("The update NSP's name says [{}]; the {} update is [{}].", c[1].to_uppercase(), g.name, s.nsp_update_id.clone().unwrap_or_default()));
            }
        }
    }
    (None, warn)
}
