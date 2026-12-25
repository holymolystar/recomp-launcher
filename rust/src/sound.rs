// Little interface sounds, console style (Sfx.cs): a soft tick when the selection moves, a two-note chime to pick,
// the same going down to go back, a short rising run to open a page, a bright arpeggio when a game starts. No sound
// files: every sound is drawn here as a few soft bell tones and played from memory. Settings SoundVolume (0 to 100)
// scales them; 0 is off. The launcher style can have its own set (styles.rs), and the season adds a little extra.
use crate::data::settings;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    Move,
    Bump,
    Select,
    Back,
    Open,
    ToggleOn,
    ToggleOff,
    Launch,
    Boot,
}

pub const RATE: usize = 44100;
static VOLUME: AtomicI32 = AtomicI32::new(50);
struct State {
    last: Option<Instant>,
    busy_until: Option<Instant>,
    wav: HashMap<(Sfx, i32, String), &'static [u8]>,
}
static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(|| Mutex::new(State { last: None, busy_until: None, wav: HashMap::new() }));

pub fn volume() -> i32 {
    VOLUME.load(Ordering::Relaxed)
}
pub fn set_volume(v: i32) {
    VOLUME.store(v.clamp(0, 100), Ordering::Relaxed);
}
pub fn load_volume() {
    if let Ok(v) = settings::get("SoundVolume").parse::<i32>() {
        set_volume(v);
    }
}
/// when the sound playing now ends (the launcher waits for the start sound before it closes)
pub fn busy_until() -> Option<Instant> {
    STATE.lock().ok().and_then(|s| s.busy_until)
}

pub fn play(s: Sfx) {
    play_at(s, volume());
}
/// one sound at a time; a second one asked for in the same moment (a button and the page it opens) is skipped
pub fn play_at(s: Sfx, vol: i32) {
    if vol <= 0 {
        return;
    }
    let Ok(mut st) = STATE.lock() else { return };
    let now = Instant::now();
    if st.last.map(|l| now - l < Duration::from_millis(45)).unwrap_or(false) {
        return;
    }
    st.last = Some(now);
    let key = (s, vol, format!("{}|{}", crate::styles::current_id(), crate::season::now().unwrap_or("")));
    let wav = match st.wav.get(&key) {
        Some(w) => *w,
        None => {
            let b = draw(s);
            let w: &'static [u8] = Box::leak(wave(&b, (vol as f64 / 100.0).powf(1.3)).into_boxed_slice());
            st.wav.insert(key, w);
            w
        }
    };
    let ms = (wav.len().saturating_sub(44) / 2 * 1000 / RATE) as u64;
    st.busy_until = Some(now + Duration::from_millis(ms));
    drop(st);
    crate::win::play_wav(wav);
}

fn buf(ms: usize) -> Vec<f32> {
    vec![0.0; RATE * ms / 1000]
}
/// a soft bell: a sine with a little octave and fifth above it, a 3 ms rise and an exponential fade (tau in ms)
pub fn bell(b: &mut [f32], at_ms: usize, f: f64, amp: f64, tau_ms: f64, bright: f64) {
    let start = RATE * at_ms / 1000;
    let (tau, rise) = (tau_ms / 1000.0, 0.003);
    use std::f64::consts::PI;
    for i in start..b.len() {
        let t = (i - start) as f64 / RATE as f64;
        let env = (t / rise).min(1.0) * (-t / tau).exp();
        if env < 0.0005 && t > rise {
            break;
        }
        let w = (2.0 * PI * f * t).sin()
            + bright * (4.0 * PI * f * t).sin() * (-t / (tau * 0.5)).exp()
            + bright * 0.4 * (6.0 * PI * f * t).sin() * (-t / (tau * 0.3)).exp();
        b[i] += (amp * env * w / (1.0 + 1.4 * bright)) as f32;
    }
}
pub fn draw(s: Sfx) -> Vec<f32> {
    if let Some(mut b) = crate::styles::style_sound(s) {
        crate::season::dress(s, &mut b);
        return b;
    }
    let mut b;
    match s {
        Sfx::Move => {
            b = buf(60);
            bell(&mut b, 0, 2093.0, 0.36, 9.0, 0.35);
        }
        Sfx::Bump => {
            b = buf(110);
            bell(&mut b, 0, 220.0, 0.40, 28.0, 0.15);
            bell(&mut b, 0, 330.0, 0.12, 20.0, 0.1);
        }
        Sfx::Select => {
            b = buf(240);
            bell(&mut b, 0, 1318.5, 0.30, 45.0, 0.3);
            bell(&mut b, 55, 1975.5, 0.30, 70.0, 0.3);
        }
        Sfx::Back => {
            b = buf(240);
            bell(&mut b, 0, 1318.5, 0.28, 45.0, 0.3);
            bell(&mut b, 55, 880.0, 0.28, 70.0, 0.3);
        }
        Sfx::Open => {
            b = buf(300);
            bell(&mut b, 0, 784.0, 0.20, 40.0, 0.25);
            bell(&mut b, 40, 1046.5, 0.22, 40.0, 0.25);
            bell(&mut b, 80, 1568.0, 0.24, 90.0, 0.25);
        }
        Sfx::ToggleOn => {
            b = buf(120);
            bell(&mut b, 0, 1760.0, 0.24, 30.0, 0.2);
        }
        Sfx::ToggleOff => {
            b = buf(120);
            bell(&mut b, 0, 1174.7, 0.24, 30.0, 0.2);
        }
        Sfx::Boot => {
            b = buf(1500);
            bell(&mut b, 0, 261.6, 0.20, 600.0, 0.15);
            bell(&mut b, 0, 392.0, 0.10, 500.0, 0.1);
            let up = [783.99, 1046.5, 1318.5, 1568.0];
            for (i, f) in up.iter().enumerate() {
                bell(&mut b, 120 + i * 85, *f, 0.17, 520.0 - i as f64 * 40.0, 0.25);
                bell(&mut b, 120 + i * 85, f * 1.004, 0.06, 420.0, 0.15);
            }
        }
        Sfx::Launch => {
            b = buf(800);
            let notes = [1046.5, 1318.5, 1568.0, 2093.0];
            for (i, f) in notes.iter().enumerate() {
                let last = i == notes.len() - 1;
                bell(&mut b, i * 70, *f, 0.26, if last { 220.0 } else { 70.0 }, 0.3);
                bell(&mut b, i * 70, f * 1.003, 0.10, if last { 220.0 } else { 70.0 }, 0.2);
            }
        }
    }
    crate::season::dress(s, &mut b);
    b
}
/// 16-bit mono WAV, with a short fade at the very end and a soft limit
pub fn wave(b: &[f32], gain: f64) -> Vec<u8> {
    let n = b.len();
    let fade = RATE / 200;
    let mut w = Vec::with_capacity(44 + n * 2);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&((36 + n * 2) as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&(RATE as u32).to_le_bytes());
    w.extend_from_slice(&((RATE * 2) as u32).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&((n * 2) as u32).to_le_bytes());
    for (i, s) in b.iter().enumerate() {
        let mut v = (*s as f64 * 1.2).tanh() * gain;
        if i > n.saturating_sub(fade) {
            v *= (n - i) as f64 / fade as f64;
        }
        w.extend_from_slice(&((v * 30000.0).round() as i16).to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_header() {
        let w = super::wave(&super::draw(super::Sfx::Select), 0.5);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(w.len(), 44 + super::RATE * 240 / 1000 * 2);
    }
}
