// The controller test in Settings > Controller (PadTest.cs): what the controller sends, live. Both sticks as circles
// with a dot where the stick is (the dead zone drawn in the middle, the numbers beside, a warning when a stick at rest
// isn't in the middle: drift), how far round each stick has reached (turn it round the edge: a worn stick doesn't
// reach the whole circle), both triggers as bars, every button as a light that's on while it's held and keeps a tick
// once it has been pressed, and buttons to make it buzz. Read with XInput (Xbox controllers, and others through
// Steam Input or DS4Windows).
use super::*;
use crate::overlay::pad_state;
use std::cell::RefCell;
use std::collections::HashSet;
use std::time::Instant;

const PIECES: usize = 48;
const R: f32 = 62.0;
const LT: u32 = 0x10000;
const RT: u32 = 0x20000;
const BUTTONS: [(u32, &str); 16] = [
    (0x1000, "A"),
    (0x2000, "B"),
    (0x4000, "X"),
    (0x8000, "Y"),
    (0x100, "LB"),
    (0x200, "RB"),
    (LT, "LT"),
    (RT, "RT"),
    (0x40, "LS"),
    (0x80, "RS"),
    (0x20, "View"),
    (0x10, "Menu"),
    (0x1, "Up"),
    (0x2, "Down"),
    (0x4, "Left"),
    (0x8, "Right"),
];
#[derive(Clone)]
struct Stick {
    hit: [bool; PIECES],
    rest: u32,
    rest_x: f64,
    rest_y: f64,
}
impl Default for Stick {
    fn default() -> Self {
        Stick { hit: [false; PIECES], rest: 0, rest_x: 0.0, rest_y: 0.0 }
    }
}
struct Test {
    tried: HashSet<u32>,
    left: Stick,
    right: Stick,
    ticks: u32,
    last: Instant,
    rate: f64,
    packet: u32,
}
thread_local! {
    static T: RefCell<Option<Test>> = const { RefCell::new(None) };
}
fn coverage(s: &Stick) -> i32 {
    (100.0 * s.hit.iter().filter(|h| **h).count() as f64 / PIECES as f64).round() as i32
}
fn feed(s: &mut Stick, rx: i16, ry: i16) -> (f64, f64) {
    let (x, y) = (rx as f64 / 32768.0, -(ry as f64) / 32768.0);
    let m = (x * x + y * y).sqrt();
    if m < 0.3 {
        s.rest += 1;
        let k = 1.0 / s.rest.min(60) as f64;
        s.rest_x += (x - s.rest_x) * k;
        s.rest_y += (y - s.rest_y) * k;
    }
    if m > 0.9 {
        let piece = (((y.atan2(x) + std::f64::consts::PI) / std::f64::consts::TAU * PIECES as f64) as usize) % PIECES;
        s.hit[piece] = true;
    }
    (x, y)
}
fn stick_ui(ui: &mut egui::Ui, pal: &crate::theme::Palette, name: &str, s: &Stick, x: f64, y: f64) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(name).font(semi(12.5)).color(pal.muted()));
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(R * 2.0), Sense::hover());
        let p = ui.painter();
        let c = rect.center();
        p.circle_filled(c, R, hex("#0D1215"));
        p.circle_stroke(c, R - 4.0, Stroke::new(1.0_f32, alpha(pal.ink, 0x30)));
        // the dead zone
        p.circle_filled(c, (R - 9.0) * 0.24, alpha(pal.ink, 0x14));
        // how far round it has reached
        for i in 0..PIECES {
            if !s.hit[i] {
                continue;
            }
            let a0 = i as f32 / PIECES as f32 * std::f32::consts::TAU - std::f32::consts::PI;
            let a1 = (i + 1) as f32 / PIECES as f32 * std::f32::consts::TAU - std::f32::consts::PI;
            let pts: Vec<Pos2> = (0..=4).map(|k| { let a = a0 + (a1 - a0) * k as f32 / 4.0; c + Vec2::new(a.cos(), a.sin()) * (R - 4.0) }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(4.0_f32, pal.teal())));
        }
        let m = (x * x + y * y).sqrt();
        let dot = c + Vec2::new(x as f32, y as f32) * (R - 9.0);
        p.circle_filled(dot, 9.0, if m < 0.24 { hex("#5F717C") } else { pal.teal() });
        ui.label(egui::RichText::new(format!("{:>4.0} {:>4.0}", x * 100.0, -y * 100.0)).font(egui::FontId::monospace(12.0)).color(pal.muted()));
    });
}
fn trigger_ui(ui: &mut egui::Ui, pal: &crate::theme::Palette, name: &str, v: u8) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(name).font(semi(12.5)).color(pal.muted()));
        let h = R * 2.0 - 18.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, h), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(8), hex("#1C252C"));
        let fh = h * v as f32 / 255.0;
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - fh), rect.max), CornerRadius::same(8), pal.teal());
        ui.label(egui::RichText::new(format!("{}%", (v as f64 * 100.0 / 255.0).round())).font(semi(12.0)));
    });
}
/// drawn in Settings > Controller, every frame it's on screen
pub fn pad_test(ui: &mut egui::Ui, pal: &crate::theme::Palette) {
    ui.ctx().request_repaint();
    T.with(|t| {
        let mut t = t.borrow_mut();
        let t = t.get_or_insert_with(|| Test { tried: HashSet::new(), left: Stick::default(), right: Stick::default(), ticks: 0, last: Instant::now(), rate: 0.0, packet: 0 });
        egui::Frame::new().fill(hex("#0D1215")).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
            ui.label(egui::RichText::new("TEST YOUR CONTROLLER").font(black(10.5)).color(pal.teal()));
            let st = pad_state();
            let Some(st) = st else {
                ui.label(egui::RichText::new("No Xbox-style controller answers right now. Plug one in or switch it on (PlayStation and Switch controllers show here through Steam Input or DS4Windows).").color(pal.muted()));
                return;
            };
            if st.packet != t.packet {
                t.packet = st.packet;
            }
            t.ticks += 1;
            if t.last.elapsed().as_secs_f64() >= 1.0 {
                t.rate = t.ticks as f64 / t.last.elapsed().as_secs_f64().max(0.5);
                t.ticks = 0;
                t.last = Instant::now();
            }
            let (lx, ly) = feed(&mut t.left, st.lx, st.ly);
            let (rx, ry) = feed(&mut t.right, st.rx, st.ry);
            let b = st.buttons as u32 | if st.lt > 120 { LT } else { 0 } | if st.rt > 120 { RT } else { 0 };
            for (bit, _) in BUTTONS {
                if b & bit != 0 {
                    t.tried.insert(bit);
                }
            }
            let left = BUTTONS.len() - t.tried.len();
            ui.label(
                egui::RichText::new(format!(
                    "{}   Left stick round: {}%   Right stick round: {}%   ({} readings a second)",
                    if left == 0 { "Every button works.".to_string() } else { format!("{} button{} not tried yet.", left, if left == 1 { "" } else { "s" }) },
                    coverage(&t.left),
                    coverage(&t.right),
                    t.rate.round()
                ))
                .font(text(12.0))
                .color(pal.muted()),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                stick_ui(ui, pal, "Left stick", &t.left, lx, ly);
                ui.add_space(18.0);
                trigger_ui(ui, pal, "LT", st.lt);
                trigger_ui(ui, pal, "RT", st.rt);
                ui.add_space(18.0);
                stick_ui(ui, pal, "Right stick", &t.right, rx, ry);
            });
            let mut drift = vec![];
            for (s, n) in [(&t.left, "left"), (&t.right, "right")] {
                let off = (s.rest_x * s.rest_x + s.rest_y * s.rest_y).sqrt();
                if s.rest > 40 && off > 0.12 {
                    drift.push(format!("The {} stick isn't in the middle at rest ({}%): it drifts.", n, (off * 100.0).round()));
                }
            }
            if !drift.is_empty() {
                ui.label(egui::RichText::new(drift.join("\n")).font(semi(12.5)).color(hex("#f2c230")));
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (bit, name) in BUTTONS {
                    let on = b & bit != 0;
                    let tried = t.tried.contains(&bit);
                    let g = ui.painter().layout_no_wrap(name.to_string(), semi(12.5), Color32::WHITE);
                    let (r, _) = ui.allocate_exact_size(Vec2::new((g.size().x + 20.0).max(50.0), 34.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, CornerRadius::same(17), if on { pal.teal() } else { hex("#1C252C") });
                    if tried && !on {
                        p.rect_stroke(r, CornerRadius::same(17), Stroke::new(2.0_f32, pal.teal()), StrokeKind::Inside);
                    }
                    p.text(r.center(), Align2::CENTER_CENTER, name, semi(12.5), if on { hex("#0A0E11") } else { pal.text() });
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (label, s, ms) in [("Buzz lightly", 0.3, 250), ("Buzz strongly", 1.0, 350), ("Buzz long", 0.6, 1200)] {
                    if ui.button(label).clicked() {
                        crate::pad_mouse::rumble(s, ms);
                    }
                }
                if ui.button("Start the test again").clicked() {
                    t.tried.clear();
                    t.left = Stick::default();
                    t.right = Stick::default();
                    crate::sound::play(crate::sound::Sfx::Select);
                }
            });
        });
    });
}

/// Controllers (ControllersCard.cs): which controllers are connected, each with its battery; Pair a controller
/// (Windows' Bluetooth page) and Controller settings. B closes it.
pub(super) fn controllers(app: &mut App, ctx: &egui::Context, keep: &mut Option<crate::app::Dialog>) {
    use super::online_ui::{list_page, Ev, Row};
    use crate::app::Dialog;
    let mut rows = vec![];
    if let Some(gil) = app.gilrs.as_ref() {
        for (_, gp) in gil.gamepads() {
            if !gp.is_connected() {
                continue;
            }
            let (where_, glyph) = match gp.power_info() {
                gilrs::PowerInfo::Wired => ("Plugged in".to_string(), "\u{E7FC}"),
                gilrs::PowerInfo::Charging(p) => (format!("Charging, {}%", p), "\u{EBB5}"),
                gilrs::PowerInfo::Charged => ("Charged".to_string(), "\u{EBB5}"),
                gilrs::PowerInfo::Discharging(p) => (format!("Battery {}%", p), if p < 20 { "\u{EBA0}" } else { "\u{EBA7}" }),
                gilrs::PowerInfo::Unknown => ("Connected".to_string(), "\u{E7FC}"),
            };
            let kind = gp.name().to_lowercase();
            let col = if kind.contains("dualsense") || kind.contains("dualshock") || kind.contains("playstation") || kind.contains("ps4") || kind.contains("ps5") {
                hex("#3D7BFF")
            } else if kind.contains("switch") || kind.contains("joy-con") || kind.contains("nintendo") {
                hex("#E60012")
            } else {
                hex("#3FB64B")
            };
            rows.push(Row::new(glyph, col, gp.name().to_string(), where_));
        }
    }
    if rows.is_empty() {
        if crate::overlay::pad_state().is_some() {
            let b = crate::overlay::pad_battery().map(|p| format!("Battery about {}%", p)).unwrap_or_else(|| "Connected".into());
            rows.push(Row::new("\u{E7FC}", hex("#3FB64B"), "Xbox controller", b));
        } else {
            rows.push(Row::new("\u{E7BA}", app.pal.muted(), "No controller connected", "Plug one in, or switch it on: Xbox, PlayStation and Switch Pro controllers work."));
        }
    }
    let n = rows.len();
    rows.push(Row::new("\u{E702}", hex("#3D9BF0"), "Pair a controller", "Windows' Bluetooth page: put the controller in pairing mode first"));
    rows.push(Row::new("\u{E713}", app.pal.text(), "Controller settings", "Moving when held, the buttons, and a test of every button and stick"));
    ctx.request_repaint_after(std::time::Duration::from_millis(500));
    match list_page(app, ctx, "CONTROLLERS", "Controllers", "What's connected, and how full each battery is.", &rows, "", None, 560.0) {
        Some(Ev::Do(i)) if i == n => {
            let _ = crate::win::shell_execute("ms-settings:bluetooth", None, None, false);
            *keep = Some(Dialog::Controllers);
        }
        Some(Ev::Do(i)) if i == n + 1 => {
            app.settings_tab = "controller";
            app.go(crate::app::Page::Settings);
        }
        Some(Ev::Close) => {}
        _ => *keep = Some(Dialog::Controllers),
    }
}
