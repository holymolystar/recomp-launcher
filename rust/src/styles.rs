// Launcher styles (Styles.cs): four home screens, each with its own themes, its own little interface sounds and its
// own home music.
//   Glow      glossy rounded icons, a soft glow behind them and a dock of round buttons
//   Console   the row of square games with round buttons under it (the launcher as it was)
//   Channels  a grid of rounded channel tiles, three high, on a softly striped background; a light, friendly look
//   Cinema    a shelf of wide tiles under a big picture of the picked game, which fills the screen behind them
// The style is the theme's (each theme belongs to one style). The home screens are drawn in ui_styles.rs.
use crate::sound::{Sfx, RATE};
use std::sync::Mutex;

pub const ALL: &[(&str, &str, &str)] = &[
    ("glow", "Glow", "Glossy rounded icons that all look alike, a soft violet glow behind them and a dock of round buttons; music and pixel art on Home."),
    ("console", "Console", "A row of big square games, round buttons under it."),
    ("channels", "Channels", "A grid of rounded channel tiles on a soft striped background, with gentle plucked sounds and a light tune."),
    ("cinema", "Cinema", "A shelf of wide tiles under a big picture of the picked game, with glassy sounds and slow airy music."),
];

static CURRENT: Mutex<&'static str> = Mutex::new("glow");
pub fn current_id() -> &'static str {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn set_current(id: &str) {
    let s = ALL.iter().find(|x| x.0 == id).map(|x| x.0).unwrap_or("glow");
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = s;
}

// tile sizes and corners of each style's Home
pub fn home_tile(style: &str) -> (f32, f32) {
    match style {
        "channels" => (190.0, 108.0),
        "cinema" => (176.0, 104.0),
        "glow" => (132.0, 132.0),
        _ => (244.0, 244.0),
    }
}
pub fn radius(style: &str) -> f32 {
    match style {
        "channels" => 16.0,
        "cinema" => 18.0,
        "glow" => 31.0,
        _ => 2.0,
    }
}

// ---------- StyleKit.cs: the styles' shared parts, how each one looks ----------
/// a shine on icons and cards (Glow, Cinema)
pub fn kit_gloss(style: &str) -> bool {
    matches!(style, "glow" | "cinema")
}
/// how round things are, from Glow's own roundness
pub fn kit_radius(style: &str, r: f32) -> f32 {
    match style {
        "console" => (r * 0.45).round(),
        "channels" => (r * 0.9).round(),
        "cinema" => (r * 0.75).round(),
        _ => r,
    }
}
/// a surface: glass (Glow, Cinema), or solid (Console: plain grey; Channels: white / slate)
pub fn glass_fill(style: &str, light: bool, a: u8) -> eframe::egui::Color32 {
    use crate::theme::hex;
    match style {
        "console" => hex(if light { "#ffffff" } else { "#1C252C" }),
        "channels" => hex(if light { "#fbfbfb" } else { "#2a3038" }),
        _ if light => eframe::egui::Color32::from_white_alpha(a.saturating_mul(6)),
        _ => eframe::egui::Color32::from_white_alpha(a),
    }
}
/// its edge: a light rim on glass, none to speak of on Console, a soft blue one on Channels
pub fn glass_rim(style: &str, light: bool, teal: eframe::egui::Color32) -> eframe::egui::Color32 {
    use crate::theme::{alpha, hex};
    match style {
        "console" => hex(if light { "#e2e2e2" } else { "#26333C" }),
        "channels" => alpha(teal, 0x90),
        _ if light => eframe::egui::Color32::WHITE,
        _ => eframe::egui::Color32::from_white_alpha(0x34),
    }
}
/// what's picked or most important: the theme's two colours (Glow, Cinema), its one accent (Console), a light sheen (Channels)
pub fn accent_pill(style: &str, teal: eframe::egui::Color32, gold: eframe::egui::Color32) -> (eframe::egui::Color32, eframe::egui::Color32) {
    match style {
        "glow" | "cinema" => (teal, gold),
        "channels" => (crate::theme::mix(teal, eframe::egui::Color32::WHITE, 0.45), teal),
        _ => (teal, teal),
    }
}

/// a style's own interface sounds: Channels soft wooden plucks, Cinema tiny glassy clicks
pub fn style_sound(s: Sfx) -> Option<Vec<f32>> {
    let buf = |ms: usize| vec![0.0f32; RATE * ms / 1000];
    let mut b;
    match current_id() {
        "channels" => match s {
            Sfx::Move => {
                b = buf(90);
                pluck(&mut b, 0, 1046.5, 0.30, 40.0);
            }
            Sfx::Bump => {
                b = buf(120);
                pluck(&mut b, 0, 196.0, 0.35, 50.0);
            }
            Sfx::Select => {
                b = buf(260);
                pluck(&mut b, 0, 784.0, 0.30, 70.0);
                pluck(&mut b, 70, 1174.7, 0.30, 110.0);
            }
            Sfx::Back => {
                b = buf(260);
                pluck(&mut b, 0, 1174.7, 0.28, 70.0);
                pluck(&mut b, 70, 784.0, 0.28, 110.0);
            }
            Sfx::Open => {
                b = buf(360);
                pluck(&mut b, 0, 659.3, 0.24, 80.0);
                pluck(&mut b, 60, 880.0, 0.24, 80.0);
                pluck(&mut b, 120, 1318.5, 0.26, 140.0);
            }
            Sfx::ToggleOn => {
                b = buf(140);
                pluck(&mut b, 0, 1568.0, 0.24, 50.0);
            }
            Sfx::ToggleOff => {
                b = buf(140);
                pluck(&mut b, 0, 1046.5, 0.24, 50.0);
            }
            Sfx::Boot => {
                b = buf(1300);
                for (i, f) in [523.3, 659.3, 784.0, 1046.5, 1318.5].iter().enumerate() {
                    pluck(&mut b, i * 110, *f, 0.22, 420.0);
                }
            }
            Sfx::Launch => {
                b = buf(900);
                for (i, f) in [784.0, 987.8, 1174.7, 1568.0].iter().enumerate() {
                    pluck(&mut b, i * 80, *f, 0.26, if i == 3 { 380.0 } else { 120.0 });
                }
            }
        },
        "cinema" => match s {
            Sfx::Move => {
                b = buf(45);
                glass(&mut b, 0, 3520.0, 0.16, 9.0);
            }
            Sfx::Bump => {
                b = buf(90);
                glass(&mut b, 0, 440.0, 0.22, 25.0);
            }
            Sfx::Select => {
                b = buf(220);
                glass(&mut b, 0, 1760.0, 0.20, 40.0);
                glass(&mut b, 45, 2637.0, 0.16, 70.0);
            }
            Sfx::Back => {
                b = buf(220);
                glass(&mut b, 0, 2637.0, 0.18, 40.0);
                glass(&mut b, 45, 1760.0, 0.18, 70.0);
            }
            Sfx::Open => {
                b = buf(420);
                for i in 0..4 {
                    glass(&mut b, i * 35, 1318.5 * 1.26f64.powi(i as i32), 0.12, 160.0);
                }
            }
            Sfx::ToggleOn => {
                b = buf(110);
                glass(&mut b, 0, 2093.0, 0.18, 30.0);
            }
            Sfx::ToggleOff => {
                b = buf(110);
                glass(&mut b, 0, 1568.0, 0.18, 30.0);
            }
            Sfx::Boot => {
                b = buf(1800);
                for f in [261.6, 392.0, 523.3, 659.3, 987.8] {
                    glass(&mut b, 0, f, 0.12, 900.0);
                }
            }
            Sfx::Launch => {
                b = buf(1000);
                for (i, f) in [1046.5, 1568.0, 2093.0, 2637.0].iter().enumerate() {
                    glass(&mut b, i * 60, *f, 0.14, if i == 3 { 500.0 } else { 200.0 });
                }
            }
        },
        _ => return None,
    }
    Some(b)
}
/// a pluck: a quick, warm decay with a woody second partial
fn pluck(b: &mut [f32], at_ms: usize, f: f64, amp: f64, tau_ms: f64) {
    use std::f64::consts::PI;
    let start = RATE * at_ms / 1000;
    let tau = tau_ms / 1000.0;
    for i in start..b.len() {
        let t = (i - start) as f64 / RATE as f64;
        let env = (t / 0.002).min(1.0) * (-t / tau).exp();
        if env < 0.0004 && t > 0.01 {
            break;
        }
        b[i] += (amp * env * ((2.0 * PI * f * t).sin() + 0.35 * (2.0 * PI * f * 3.98 * t).sin() * (-t / (tau * 0.25)).exp())) as f32;
    }
}
/// glass: a pure, quiet ping with a little shimmer
fn glass(b: &mut [f32], at_ms: usize, f: f64, amp: f64, tau_ms: f64) {
    use std::f64::consts::PI;
    let start = RATE * at_ms / 1000;
    let tau = tau_ms / 1000.0;
    for i in start..b.len() {
        let t = (i - start) as f64 / RATE as f64;
        let env = (t / 0.004).min(1.0) * (-t / tau).exp();
        if env < 0.0004 && t > 0.01 {
            break;
        }
        b[i] += (amp * env * ((2.0 * PI * f * t).sin() + 0.18 * (2.0 * PI * f * 2.76 * t).sin() + 0.08 * (2.0 * PI * f * 5.4 * t).sin())) as f32;
    }
}
