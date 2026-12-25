// System, Storage and Streaming to a TV as list pages (SystemPage.cs, Streaming.cs), and a small text prompt for the
// things typed in (Sunshine's sign-in, the TV's PIN). Included from ui.rs, so it shares its helpers.
use super::online_ui::{list_page, Ev, Row};
use super::*;
use crate::app::{Ask, Dialog};
use crate::system::{self, sunshine, sys};

fn ms_settings(page: &str) {
    crate::stores::open(&format!("ms-settings:{}", page));
}

pub fn system_page(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    let wifi = sys().wifi.clone();
    let out_name = {
        let (outs, cur) = crate::audio::outputs();
        outs.into_iter().find(|o| Some(&o.id) == cur.as_ref()).map(|o| o.name).unwrap_or_default()
    };
    let scr = system::screens();
    let (s_inst, s_run) = (sunshine::installed(), sunshine::installed() && sunshine::running());
    let newer = app.launcher.as_ref().filter(|l| crate::online::launcher_newer(&l.0)).cloned();
    let starts = system::starts_with_windows();
    let rows = vec![
        Row::new("\u{E701}", hex("#2f8fe0"), "Internet", match &wifi {
            None => "Looking...".to_string(),
            Some(w) if !w.is_empty() => format!("Wi-Fi: {}", w),
            _ => "Wired, or not connected by Wi-Fi".to_string(),
        }),
        Row::new("\u{E702}", hex("#3a6fd8"), "Bluetooth", "Pair controllers and headphones"),
        Row::new("\u{E7FC}", hex("#5b6670"), "Controllers", "Test buttons, battery, pairing"),
        Row::new("\u{E767}", hex("#3fb8a0"), "Sound", if out_name.is_empty() { "Volume and output".to_string() } else { format!("Playing on {}", out_name) }),
        Row::new(
            "\u{E7F4}",
            hex("#7b3fa0"),
            "Display",
            format!("{} {}, {}", scr.len(), if scr.len() == 1 { "screen" } else { "screens" }, scr.iter().map(|(w, h)| format!("{} x {}", w, h)).collect::<Vec<_>>().join(" and ")),
        ),
        Row::new(
            "\u{E7F4}",
            hex("#7b3fa0"),
            "Streaming to a TV",
            if s_inst {
                if s_run { "Sunshine is on: play on your TV with Moonlight" } else { "Sunshine is installed, not running" }
            } else {
                "Play on your TV (Apple TV and others) with Moonlight"
            },
        ),
        Row::new("\u{EDA2}", hex("#f4a312"), "Storage", system::storage_line()),
        Row::new("\u{E787}", hex("#e8453c"), "Date and time", chrono::Local::now().format("%A %-d %B, %H:%M").to_string()),
        Row::new("\u{E7E8}", hex("#5fae3a"), "Power and sleep", "When the screen turns off and the PC sleeps"),
        Row::new("\u{E895}", hex("#2f8fe0"), "Windows Update", "Updates for Windows itself"),
        {
            let mut r = Row::new(
                "\u{E777}",
                hex("#3fb8a0"),
                "System update",
                format!("Cove {}{}", crate::online::LAUNCHER_VERSION, newer.as_ref().map(|l| format!(": {} is out", l.0)).unwrap_or_default()),
            );
            if newer.is_some() {
                r.right = "New".into();
            }
            r
        },
        Row::new("\u{E7E8}", hex("#5b6670"), "Start with Windows", if starts { "On: Cove opens full screen on Home when the PC starts. A turns it off." } else { "Off. A makes Cove open full screen when the PC starts, like a console." }),
        Row::new("\u{E713}", hex("#7d8a93"), "Launcher settings", "Theme, Home, sound, controller and more"),
    ];
    let sub = format!("{}  \u{2022}  {}  \u{2022}  {}", system::machine_name(), system::windows_name(), chrono::Local::now().format("%H:%M"));
    match list_page(app, ctx, "SYSTEM", "System settings", &sub, &rows, "", None, 760.0) {
        Some(Ev::Close) => crate::sound::play(crate::sound::Sfx::Back),
        Some(Ev::Do(k)) => {
            crate::sound::play(crate::sound::Sfx::Select);
            match k {
                0 => ms_settings("network-status"),
                1 => crate::stores::open("ms-settings:bluetooth"),
                2 => {
                    *keep = Some(Dialog::Controllers);
                    return;
                }
                3 => ms_settings("sound"),
                4 => ms_settings("display"),
                5 => {
                    open_streaming();
                    *keep = Some(Dialog::Streaming);
                    return;
                }
                6 => {
                    open_storage(app);
                    *keep = Some(Dialog::Storage { ask: None });
                    return;
                }
                7 => ms_settings("dateandtime"),
                8 => ms_settings("powersleep"),
                9 => ms_settings("windowsupdate"),
                10 => {
                    if let Some(l) = newer {
                        crate::stores::open(&l.2);
                    } else {
                        app.check_launcher(true);
                        app.set_step("Checking for a newer launcher...", app.pal.teal());
                    }
                }
                11 => system::set_starts_with_windows(!starts),
                _ => {
                    app.settings_tab = "general";
                    app.go(Page::Settings);
                    return;
                }
            }
            *keep = Some(Dialog::System);
        }
        _ => *keep = Some(Dialog::System),
    }
}
pub fn open_system() {
    system::look_up_wifi();
}

// ---------- storage ----------
/// the installed games whose folder the launcher looks after (store games move with their store)
fn storage_games(app: &App) -> Vec<usize> {
    let mut l: Vec<usize> = (0..app.games.len())
        .filter(|&i| {
            let g = &app.games[i];
            !g.by_store() && g.settings_key.is_some() && g.inst.is_some() && !g.dir.is_empty() && std::path::Path::new(&g.dir).is_dir()
        })
        .collect();
    l.sort_by_key(|&i| (app.games[i].dir.chars().next().unwrap_or(' '), app.games[i].name.clone()));
    l
}
pub fn open_storage(app: &App) {
    let dirs = storage_games(app).into_iter().map(|i| app.games[i].dir.trim_end_matches('\\').to_string()).collect();
    system::count_sizes(dirs);
}
pub fn storage(app: &mut App, ctx: &egui::Context, ask: Option<String>, keep: &mut Option<Dialog>) {
    let drives = system::game_drives();
    let games = storage_games(app);
    let (sizes, moving, note) = {
        let s = sys();
        (s.sizes.clone(), s.moving.clone(), s.move_note.clone())
    };
    let mut rows = vec![];
    for d in &drives {
        let used = d.total.saturating_sub(d.free);
        let mut r = Row::new(
            "\u{EDA2}",
            hex("#5b6670"),
            format!("Drive {}{}", d.letter, if d.label.is_empty() { String::new() } else { format!("  ({})", d.label) }),
            format!("{} free of {}  \u{2022}  {}", system::size_gb(d.free), system::size_gb(d.total), system::bar(used as f64 / d.total.max(1) as f64)),
        );
        r.bold = true;
        rows.push(r);
    }
    // what A does on each game's row: the drive it would move to
    let mut targets: Vec<Option<String>> = vec![None; drives.len()];
    for &i in &games {
        let g = &app.games[i];
        let dir = g.dir.trim_end_matches('\\').to_string();
        let size = sizes.get(&dir).copied();
        let drive = dir.get(..2).unwrap_or("").to_uppercase();
        let target = drives.iter().find(|d| d.letter != drive && size.map(|s| d.free > s + (2 << 30)).unwrap_or(true)).map(|d| d.letter.clone());
        let mut text = format!("{}  \u{2022}  {}", drive, dir);
        let mut right = size.map(system::size_gb).unwrap_or_else(|| "...".into());
        let mut act = None;
        if moving.as_deref() == Some(g.id.as_str()) {
            text = note.clone();
            right.clear();
        } else if moving.is_none() {
            if let Some(to) = &target {
                if ask.as_deref() == Some(g.id.as_str()) {
                    text = format!("Move to {}? Press A again. Close the game first; it may take a while.", to);
                } else {
                    text.push_str(&format!("   (A: move to {})", to));
                }
                act = Some(to.clone());
            }
        }
        let mut r = Row::new("\u{E7FC}", mix(hex(&g.accent), hex(&g.accent2), 0.5), g.name.clone(), text);
        r.right = right;
        r.pic = app.faces.get(&g.id).filter(|_| g.by_store() || crate::icons::has_custom(g)).map(|t| t.id());
        rows.push(r);
        targets.push(act);
    }
    let sub = "Your installed games and where they are. A game can move to another drive: its folder, saves and settings go with it.";
    match list_page(app, ctx, "STORAGE", "Storage", sub, &rows, "", None, 820.0) {
        Some(Ev::Close) => crate::sound::play(crate::sound::Sfx::Back),
        Some(Ev::Do(k)) if k >= drives.len() => {
            let i = games[k - drives.len()];
            let Some(to) = targets[k].clone() else {
                crate::sound::play(crate::sound::Sfx::Bump);
                *keep = Some(Dialog::Storage { ask });
                return;
            };
            let id = app.games[i].id.clone();
            if ask.as_deref() != Some(id.as_str()) {
                crate::sound::play(crate::sound::Sfx::Select);
                *keep = Some(Dialog::Storage { ask: Some(id) });
                return;
            }
            let g = &app.games[i];
            let busy = g.is_busy() || app.playing.as_ref().map(|p| p.g == i).unwrap_or(false);
            if busy || crate::engine::is_running(g, &crate::engine::Procs::now()) {
                app.set_step(format!("Close {} first, then move it.", g.name), app.pal.gold());
                crate::sound::play(crate::sound::Sfx::Bump);
            } else {
                let leaf = std::path::Path::new(g.dir.trim_end_matches('\\')).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| g.id.clone());
                system::move_game(id, g.name.clone(), g.dir.clone(), format!("{}\\Games\\{}", to, leaf));
            }
            *keep = Some(Dialog::Storage { ask: None });
        }
        _ => *keep = Some(Dialog::Storage { ask }),
    }
}

// ---------- streaming to a TV ----------
pub fn open_streaming() {
    {
        let mut s = sys();
        s.stream_note = None;
        s.stream_apps = None;
        s.stream_paired = None;
    }
    sunshine::refresh();
}
pub fn streaming(app: &mut App, ctx: &egui::Context, keep: &mut Option<Dialog>) {
    let (inst, pad) = (sunshine::installed(), sunshine::pad_driver());
    let run = inst && sunshine::running();
    let signed = sunshine::signed_in();
    let (note, apps, paired, installing) = {
        let s = sys();
        (s.stream_note.clone(), s.stream_apps.clone(), s.stream_paired.clone(), s.installing)
    };
    // each row and what A does with it
    let mut rows: Vec<(Row, &str)> = vec![];
    if !inst || !pad {
        let mut r = Row::new(
            "\u{E896}",
            hex("#2f8fe0"),
            if installing {
                "Installing..."
            } else if !inst {
                "Install Sunshine and the controller driver"
            } else {
                "Install the controller driver"
            },
            if installing {
                note.clone().unwrap_or_default()
            } else {
                format!(
                    "{}Both are the official ones, checked before they run. Windows asks once on this PC's screen: press Yes there.",
                    if !inst { "Sunshine (about 30 MB) and ViGEmBus, the driver that lets the TV's controller play here. " } else { "ViGEmBus: without it the TV's controller does nothing on this PC. " }
                )
            },
        );
        r.bold = true;
        rows.push((r, if installing { "" } else { "install" }));
    }
    let mut r = Row::new(
        "\u{E7F4}",
        if run { hex("#5fae3a") } else { hex("#e8453c") },
        if !inst {
            "Sunshine isn't installed"
        } else if run {
            "Sunshine is on"
        } else {
            "Sunshine is installed, but not running"
        },
        if !inst {
            "Sunshine (free) sends this PC's picture to the TV. Install it above, or get it from its GitHub page."
        } else if run {
            "Your TV can find this PC in Moonlight. A opens Sunshine's own page."
        } else {
            "It normally starts with Windows. A starts it now."
        },
    );
    r.bold = true;
    rows.push((r, if !inst { "github" } else if run { "page" } else { "start" }));
    if inst {
        let user = settings::get("SunshineUser");
        rows.push((
            Row::new(
                "\u{E77B}",
                hex("#3a6fd8"),
                if signed { format!("Signed in to Sunshine as {}", user) } else { "Sign in to Sunshine".to_string() },
                if signed { "A signs in again with other details." } else { "The first time, open Sunshine's page and make a username and password there. Then A here and type the same." },
            ),
            "signin",
        ));
        if signed && run {
            let listed = apps.as_ref().map(|a| a.iter().any(|x| x == sunshine::APP_NAME)).unwrap_or(false);
            rows.push((
                Row::new(
                    "\u{E7FC}",
                    hex("#e8453c"),
                    if listed { "Cove is on your TV's list" } else { "Put Cove on your TV's list" },
                    if listed {
                        "In Moonlight, pick this PC, then Cove: it opens full screen on Home."
                    } else if apps.is_none() {
                        "Checking..."
                    } else {
                        "A adds it: in Moonlight it opens the launcher full screen on Home."
                    },
                ),
                if listed || apps.is_none() { "" } else { "add" },
            ));
            let p = paired.clone().unwrap_or_default();
            rows.push((
                Row::new(
                    "\u{E8EA}",
                    hex("#5b6670"),
                    if p.is_empty() { "No TV paired yet".to_string() } else { format!("{} {} paired", p.len(), if p.len() == 1 { "device" } else { "devices" }) },
                    if p.is_empty() { "X (Pair a TV): Moonlight shows a 4-digit PIN when you pick this PC; type it here.".to_string() } else { p.join(", ") },
                ),
                "",
            ));
        }
    }
    rows.push((
        Row::new(
            "\u{E946}",
            hex("#7d8a93"),
            "On the TV",
            "Install Moonlight from the TV's app store. Pair your controller with the TV. In Moonlight pick this PC; it shows a PIN to type here. A wired network, or 5 GHz Wi-Fi, gives the smoothest picture.",
        ),
        "",
    ));
    let sub = format!("{}The TV shows this PC's screen and your controller (paired with the TV) plays here.", note.map(|n| format!("{}  ", n)).unwrap_or_default());
    let can_pair = inst && run && signed;
    let list: Vec<Row> = rows.iter().map(|(r, _)| Row { glyph: r.glyph, color: r.color, pic: None, title: r.title.clone(), text: r.text.clone(), right: r.right.clone(), bold: r.bold, dim: r.dim, alt: None }).collect();
    match list_page(app, ctx, "STREAMING", "Play on your TV", &sub, &list, "", if can_pair { Some("Pair a TV") } else { None }, 780.0) {
        Some(Ev::Close) => {
            crate::sound::play(crate::sound::Sfx::Back);
            return;
        }
        Some(Ev::Extra) if can_pair => {
            *keep = Some(Dialog::Ask { what: Ask::Pin, value: String::new() });
            return;
        }
        Some(Ev::Do(k)) => match rows[k].1 {
            "install" => sunshine::install(),
            "github" => crate::stores::open("https://github.com/SunshineStream/Sunshine/releases/latest"),
            "page" => crate::stores::open(sunshine::PAGE),
            "start" => {
                let exe = sunshine::exe();
                let _ = crate::win::shell_execute(&exe.to_string_lossy(), None, exe.parent().map(|p| p.to_string_lossy().to_string()).as_deref(), false);
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    sunshine::refresh();
                });
            }
            "signin" => {
                *keep = Some(Dialog::Ask { what: Ask::SunUser, value: settings::get("SunshineUser") });
                return;
            }
            "add" => sunshine::run(|| sunshine::add_launcher(-1).map(|_| "Cove is on your TV's list now.".to_string())),
            _ => crate::sound::play(crate::sound::Sfx::Bump),
        },
        _ => {}
    }
    *keep = Some(Dialog::Streaming);
}

/// a line typed in: the Sunshine sign-in, or the TV's PIN
pub fn ask(app: &mut App, ctx: &egui::Context, what: Ask, mut value: String, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let (title, secret) = match &what {
        Ask::SunUser => ("Sunshine username".to_string(), false),
        Ask::SunPass(_) => ("Sunshine password".to_string(), true),
        Ask::Pin => ("The PIN Moonlight shows (4 digits)".to_string(), false),
        Ask::PickName(i) => (format!("Shortcut {}: its name (empty: back to {})", i + 1, crate::browser::default_name(*i)), false),
        Ask::PickUrl(_, n) => (format!("{}: its address", n), false),
    };
    let r = card(ctx, &pal, 440.0, |ui| {
        ui.label(egui::RichText::new(title).font(semi(18.0)));
        let resp = ui.add(egui::TextEdit::singleline(&mut value).password(secret).desired_width(380.0));
        resp.request_focus();
        ui.add_space(10.0);
        let mut out = 0;
        ui.horizontal(|ui| {
            if dbutton(app, ui, "d:ask:ok", "OK", true, true) || resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                out = 1;
            }
            if dbutton(app, ui, "d:ask:cancel", "Cancel", false, true) {
                out = 2;
            }
        });
        out
    })
    .unwrap_or(0);
    match r {
        1 => match what {
            Ask::PickName(i) => {
                let n = value.trim().to_string();
                if n.is_empty() {
                    crate::browser::save_pick(i, "", "");
                    *keep = Some(Dialog::Browser { idx: i });
                } else {
                    let url = crate::browser::picks()[i].1.clone();
                    *keep = Some(Dialog::Ask { what: Ask::PickUrl(i, n), value: url });
                }
            }
            Ask::PickUrl(i, n) => {
                crate::browser::save_pick(i, &n, &value);
                *keep = Some(Dialog::Browser { idx: i });
            }
            Ask::SunUser => {
                let u = value.trim().to_string();
                *keep = if u.is_empty() { Some(Dialog::Streaming) } else { Some(Dialog::Ask { what: Ask::SunPass(u), value: String::new() }) };
            }
            Ask::SunPass(user) => {
                settings::set("SunshineUser", &user);
                settings::set("SunshinePass", &value);
                settings::save();
                sys().stream_note = None;
                sunshine::refresh();
                *keep = Some(Dialog::Streaming);
            }
            Ask::Pin => {
                let pin: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
                if pin.len() != 4 {
                    app.set_step("The PIN is the 4 digits Moonlight shows.", pal.gold());
                } else {
                    let name = format!("TV {}", chrono::Local::now().format("%-d %b"));
                    sunshine::run(move || {
                        let ok = sunshine::pair(&pin, &name)?;
                        if ok {
                            crate::online::mail::add(
                                &format!("paired:{}", chrono::Local::now().timestamp()),
                                "system",
                                "A TV can stream from this PC",
                                "It's paired with Sunshine: open Moonlight on it and pick Cove.",
                                "",
                            );
                            Ok("Paired: the TV can stream now.".into())
                        } else {
                            Err("Sunshine didn't take that PIN; pick the PC in Moonlight again for a new one.".into())
                        }
                    });
                }
                *keep = Some(Dialog::Streaming);
            }
        },
        2 => {
            *keep = Some(match what {
                Ask::PickName(i) | Ask::PickUrl(i, _) => Dialog::Browser { idx: i },
                _ => Dialog::Streaming,
            });
        }
        _ => *keep = Some(Dialog::Ask { what, value }),
    }
}

/// what the threads left for the app: a status line, a game in its new place
pub fn tick(app: &mut App) {
    let xlog: Vec<(String, bool)> = std::mem::take(&mut crate::xci::JOB.lock().unwrap_or_else(|e| e.into_inner()).log);
    for (t, ok) in xlog {
        let c = if ok { app.pal.teal() } else { app.pal.red() };
        app.log(t, c);
    }
    let (step, moved) = {
        let mut s = sys();
        (s.step.take(), s.moved.take())
    };
    if let Some((t, ok)) = step {
        let c = if ok { app.pal.teal() } else { app.pal.red() };
        app.set_step(t, c);
    }
    if let Some((id, to)) = moved {
        if let Some(i) = app.games.iter().position(|g| g.id == id) {
            if let Some(k) = app.games[i].settings_key.clone() {
                settings::set(&k, &to);
                settings::save();
            }
            app.apply_settings();
            let inst = crate::engine::get_installed(&mut app.games[i]);
            app.games[i].inst = inst;
        }
    }
}

// ---------- online play through Tailscale (Tailscale.cs) ----------
pub fn online(app: &mut App, ctx: &egui::Context, gi: usize, keep: &mut Option<Dialog>) {
    use crate::tailscale as ts;
    let name = app.games[gi].name.clone();
    let (st, note) = {
        let p = ts::PAGE.lock().unwrap_or_else(|e| e.into_inner());
        (p.status.clone(), p.note.clone())
    };
    let how = "Everyone installs Tailscale (free) and joins the same Tailscale network. Then in the game: press Up on the save file screen, switch Couch to LAN and create a room; friends pick LAN and Join, and your room is in their list. Every player needs their own copy of the game and the same version of the port.";
    let mut rows: Vec<(Row, &str)> = vec![];
    let sub: String;
    match &st {
        None => sub = note.clone().unwrap_or_else(|| "Asking Tailscale...".into()),
        Some(s) if !s.installed => {
            sub = note.clone().unwrap_or_else(|| format!("Tailscale isn't installed. It joins your PC and your friends' into one private network over the internet, so the game finds their rooms as if you were at home together. {}", how));
            rows.push((Row::new("\u{E896}", hex("#3fb8a0"), "Install Tailscale", "From Tailscale's own package, with Windows' winget. Windows asks for permission once."), "install"));
            rows.push((Row::new("\u{E774}", hex("#5b6670"), "Tailscale's website", "tailscale.com/download, to install it yourself."), "site"));
        }
        Some(s) if s.state.is_none() => {
            sub = format!("Tailscale is installed but isn't answering. {} Start it from the Start menu (it sits in the tray), then refresh.", s.error);
            rows.push((Row::new("\u{E768}", hex("#3fb8a0"), "Start Tailscale", ""), "start"));
        }
        Some(s) if matches!(s.state.as_deref(), Some("NeedsLogin") | Some("NoState")) => {
            sub = format!("Tailscale is installed. Sign in to it: its page opens in your browser, where you sign in yourself. Your friends sign in with their own accounts, and you share your PC with them from Tailscale's page, or you all use one account. {}", how);
            rows.push((Row::new("\u{E77B}", hex("#3fb8a0"), "Sign in to Tailscale", "Opens Tailscale's sign-in page in your browser."), "login"));
        }
        Some(s) if !s.connected() => {
            let state = s.state.clone().unwrap_or_default();
            sub = format!("Tailscale is {}. It switches on by itself when you start {}, or now:", if state == "Stopped" { "switched off".to_string() } else { state.to_lowercase() }, name);
            rows.push((Row::new("\u{E71B}", hex("#3fb8a0"), "Connect", ""), "up"));
        }
        Some(s) => {
            let on = s.peers.iter().filter(|p| p.online).count();
            sub = format!(
                "Connected as {}{}. {} If Windows asks the first time you host a room, allow the game through the firewall, or others can't find it.",
                s.name,
                if s.ip.is_empty() { String::new() } else { format!(" ({})", s.ip) },
                if s.peers.is_empty() {
                    "Nobody else is on your Tailscale network yet: share your PC with your friends from Tailscale's page, or have them sign in with the same account.".to_string()
                } else {
                    format!("{} of {} {} online. The game finds them by itself: create a room under LAN, or join theirs.", on, s.peers.len(), if s.peers.len() == 1 { "device" } else { "devices" })
                }
            );
            for p in s.peers.iter().take(20) {
                let mut r = Row::new(
                    if p.os == "android" || p.os == "iOS" { "\u{E8EA}" } else { "\u{E7F4}" },
                    if p.online { hex("#3fb8a0") } else { hex("#5b6670") },
                    p.name.clone(),
                    format!("{}{}{}", if p.online { "Online" } else { "Offline" }, if p.os.is_empty() { String::new() } else { format!("  \u{2022}  {}", p.os) }, if p.ip.is_empty() { String::new() } else { format!("  \u{2022}  {}", p.ip) }),
                );
                r.dim = !p.online;
                rows.push((r, ""));
            }
            rows.push((Row::new("\u{E8FA}", hex("#2f8fe0"), "Invite a friend", "Tailscale's page: share this PC with them (they need Tailscale too)."), "invite"));
            rows.push((Row::new("\u{E768}", hex("#e8453c"), format!("Start {}", name), ""), "play"));
            rows.push((Row::new("\u{E711}", hex("#5b6670"), "Disconnect", "Switch Tailscale off on this PC."), "down"));
        }
    }
    let list: Vec<Row> = rows.iter().map(|(r, _)| Row { glyph: r.glyph, color: r.color, pic: None, title: r.title.clone(), text: r.text.clone(), right: String::new(), bold: false, dim: r.dim, alt: None }).collect();
    let title = format!("Play {} online", name);
    match list_page(app, ctx, "ONLINE PLAY", &title, &sub, &list, "", Some("Refresh"), 700.0) {
        Some(Ev::Close) => {
            crate::sound::play(crate::sound::Sfx::Back);
            return;
        }
        Some(Ev::Extra) => ts::refresh(std::time::Duration::ZERO),
        Some(Ev::Do(k)) => match rows[k].1 {
            "install" => ts::install(),
            "site" => crate::stores::open("https://tailscale.com/download/windows"),
            "start" => {
                ts::start_app();
                ts::refresh(std::time::Duration::from_secs(4));
            }
            "login" => {
                ts::login();
                ts::refresh(std::time::Duration::from_secs(8));
            }
            "up" => ts::run_then(ts::up),
            "down" => ts::run_then(ts::down),
            "invite" => crate::stores::open("https://login.tailscale.com/admin/machines"),
            "play" => {
                app.primary_action(gi);
                return;
            }
            _ => crate::sound::play(crate::sound::Sfx::Bump),
        },
        _ => {}
    }
    *keep = Some(Dialog::Online { g: gi });
}

// ---------- the Browser card (Browser.cs) ----------
pub fn browser_card(app: &mut App, ctx: &egui::Context, idx: usize, keep: &mut Option<Dialog>) {
    let pal = app.pal;
    let picks = crate::browser::picks();
    let mut open = None;
    let mut edit = None;
    let mut close = false;
    let mut focused = idx;
    card(ctx, &pal, 640.0, |ui| {
        ui.label(egui::RichText::new("BROWSER").font(semi(10.5)).color(pal.teal()));
        ui.label(egui::RichText::new("Where to?").font(semi(22.0)));
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            for (k, (name, url)) in picks.iter().enumerate() {
                let (r, _) = ui.allocate_exact_size(Vec2::new(138.0, 104.0), Sense::hover());
                let key = format!("d:br:{}", k);
                let mut c = Ctl { app: &mut *app };
                let (clicked, hot) = c.hit(ui, r, &key);
                if app.nav.is(&key) {
                    focused = k;
                }
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(16), if hot { mix(pal.teal(), pal.bg, 0.6) } else { alpha(pal.n(0.25), 0xC0) });
                if hot {
                    ring(p, r, 16, pal.accent);
                }
                p.text(r.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(), semi(30.0), pal.teal());
                p.text(r.center() + Vec2::new(0.0, 22.0), Align2::CENTER_CENTER, elide(name, 16), semi(14.0), pal.text());
                let resp = ui.interact(r, ui.id().with(("br-r", k)), Sense::click());
                if resp.secondary_clicked() {
                    edit = Some(k);
                }
                if clicked {
                    open = Some(url.clone());
                }
            }
        });
        ui.add_space(14.0);
        ui.label(egui::RichText::new("X (or a right-click) changes a shortcut to a site of your own. In the browser: left stick moves the pointer, A clicks, X right-clicks, right stick scrolls, B goes back, Y opens the keyboard, LB / RB change tabs, Menu goes to the address bar, View is full screen. The Xbox / PS / Home button (or View + Menu) comes back here.").font(text(11.5)).color(pal.muted()));
        ui.add_space(10.0);
        right_row(ui, |ui| {
            if dbutton(app, ui, "d:br:close", "Close", false, true) {
                close = true;
            }
        });
    });
    if app.pad_pressed("x") {
        edit = Some(focused);
    }
    if let Some(url) = open {
        crate::sound::play(crate::sound::Sfx::Open);
        match crate::browser::start(&url) {
            Ok(()) => app.set_step("The controller works the browser now: left stick points, A clicks, B goes back. The Xbox / PS / Home button comes back here.", pal.teal()),
            Err(e) => app.set_step(format!("The browser didn't open: {}", e), pal.red()),
        }
        return;
    }
    if let Some(k) = edit {
        *keep = Some(Dialog::Ask { what: Ask::PickName(k), value: picks[k].0.clone() });
        return;
    }
    if close {
        crate::sound::play(crate::sound::Sfx::Back);
        return;
    }
    *keep = Some(Dialog::Browser { idx: focused });
}
