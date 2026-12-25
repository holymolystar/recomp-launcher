// Home music (HomeMusic.cs), a game page's own tune (GameMusic.cs) and the creator's jingle (Jingle.cs). Every tune
// is the launcher's own, drawn here from a few soft tones and written once as a WAV in cache\ (the same files Cove.exe
// writes: cache\home-music-<style>-1.wav); your own music\<id>.mp3 (or .m4a, .wma, .wav, .ogg, .flac) plays on that
// game's page instead. One audio thread plays them, fading in over about two seconds and out over one, and moves to
// the new output when the sound output changes (a TV starts streaming, headphones go in).
use crate::data::{paths, settings};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const MRATE: usize = 32000;

enum Cmd {
    /// what should play now (None: quiet) and how loud (0..1)
    Want(Option<String>, f32),
    Jingle(bool, f32),
}
static TX: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
fn send(c: Cmd) {
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel::<Cmd>();
        std::thread::Builder::new().name("Music".into()).spawn(move || player(rx)).ok();
        Mutex::new(tx)
    });
    if let Ok(t) = tx.lock() {
        let _ = t.send(c);
    }
}

/// called a few times a second: the tune that should play (or None) and the level it fades to
pub fn want(style: Option<String>, level: f32) {
    send(Cmd::Want(style, level));
}
pub fn jingle(on: bool) {
    let v = crate::sound::volume();
    send(Cmd::Jingle(on && v > 0, ((v as f32 / 100.0).powf(1.3) * 0.6).min(1.0)));
}

// ---------- the settings ----------
pub fn music_on() -> bool {
    let v = settings::get("HomeMusicOn");
    v == "on" || (v != "off" && settings::get("HomeMusic") != "off")
}
pub fn music_volume() -> i32 {
    settings::get("HomeMusicVolume").parse::<i32>().map(|v| (v / 10 * 10).clamp(10, 100)).unwrap_or(50)
}
/// the home tune: each style has its own; Console's follows the theme (dark: calm, light: bright) or the setting
pub fn home_style(style: &str, light: bool) -> String {
    if style != "console" {
        return style.to_string();
    }
    let v = settings::get("HomeMusic");
    if v == "calm" || v == "bright" {
        return v;
    }
    if light { "bright".into() } else { "calm".into() }
}
pub fn level_for(volume: i32) -> f32 {
    (0.5 * (volume as f64 / 100.0).powf(1.6)) as f32
}

// ---------- the player ----------
fn music_path(style: &str) -> PathBuf {
    paths().root.join("cache").join(format!("home-music-{}-1.wav", style))
}
pub fn own_game_music(id: &str) -> Option<PathBuf> {
    let dir = paths().root.join("music");
    ["mp3", "m4a", "wma", "wav", "ogg", "flac"].iter().map(|e| dir.join(format!("{}.{}", id, e))).find(|f| f.is_file())
}
fn music_file(style: &str) -> Option<PathBuf> {
    if let Some(id) = style.strip_prefix("game-") {
        if let Some(f) = own_game_music(id) {
            return Some(f);
        }
    }
    let f = music_path(style);
    f.is_file().then_some(f)
}
fn build(style: &str) -> std::io::Result<()> {
    let f = music_path(style);
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    let part = f.with_extension("wav.part");
    std::fs::write(&part, tune(style))?;
    let _ = std::fs::remove_file(&f);
    std::fs::rename(part, f)
}

fn default_output_name() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};
    rodio::cpal::default_host().default_output_device().and_then(|d| d.name().ok())
}

fn open(file: &Path, handle: &rodio::OutputStreamHandle) -> Option<rodio::Sink> {
    use rodio::Source;
    let f = std::fs::File::open(file).ok()?;
    let dec = rodio::Decoder::new(std::io::BufReader::new(f)).ok()?;
    let sink = rodio::Sink::try_new(handle).ok()?;
    sink.set_volume(0.0);
    sink.append(dec.repeat_infinite());
    Some(sink)
}

fn player(rx: std::sync::mpsc::Receiver<Cmd>) {
    let mut out: Option<(rodio::OutputStream, rodio::OutputStreamHandle)> = None;
    let mut device: Option<String> = None;
    let mut checked = Instant::now() - Duration::from_secs(10);
    let (mut want_style, mut want_level): (Option<String>, f32) = (None, 0.0);
    let mut playing: Option<(String, rodio::Sink)> = None;
    let mut level = 0.0f32;
    let mut building: Option<std::thread::JoinHandle<()>> = None;
    let mut jingle_sink: Option<rodio::Sink> = None;
    let (mut jingle_on, mut jingle_level, mut jingle_now) = (false, 0.0f32, 0.0f32);
    loop {
        // take every command waiting, keep the last wish
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(c) => {
                let mut apply = |c: Cmd| match c {
                    Cmd::Want(s, l) => {
                        want_style = s;
                        want_level = l;
                    }
                    Cmd::Jingle(on, l) => {
                        jingle_on = on;
                        jingle_level = l;
                    }
                };
                apply(c);
                while let Ok(c) = rx.try_recv() {
                    apply(c);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        // the output changed: start again on the new one
        if checked.elapsed() > Duration::from_secs(2) {
            checked = Instant::now();
            let now = default_output_name();
            if out.is_some() && now.is_some() && now != device {
                playing = None;
                jingle_sink = None;
                out = None;
            }
            if now.is_some() {
                device = now;
            }
        }
        let active = want_style.is_some() && want_level > 0.0 || jingle_on;
        if out.is_none() && active {
            out = rodio::OutputStream::try_default().ok();
        }
        let Some((_, handle)) = out.as_ref() else { continue };
        // the tune
        if let Some(style) = want_style.clone().filter(|_| want_level > 0.0) {
            if playing.as_ref().map(|p| p.0 != style).unwrap_or(true) {
                match music_file(&style) {
                    Some(f) => {
                        playing = open(&f, handle).map(|s| (style.clone(), s));
                        level = 0.0;
                    }
                    None => {
                        if building.as_ref().map(|b| b.is_finished()).unwrap_or(true) {
                            let s = style.clone();
                            building = Some(std::thread::spawn(move || {
                                let _ = build(&s);
                            }));
                        }
                    }
                }
            }
        }
        if let Some((_, sink)) = playing.as_ref() {
            let target = if want_style.is_some() && playing.as_ref().map(|p| Some(&p.0) == want_style.as_ref()).unwrap_or(false) { want_level } else { 0.0 };
            // in over about two seconds, out over one
            let step = if target > level { 0.03 } else { 0.06 } * want_level.max(0.5).min(1.0);
            level = if (target - level).abs() <= step { target } else { level + step * (target - level).signum() };
            sink.set_volume(level);
            if level <= 0.0 && target <= 0.0 {
                sink.pause();
                if want_style.as_ref() != playing.as_ref().map(|p| &p.0) {
                    playing = None;
                }
            } else {
                sink.play();
            }
        }
        // the jingle
        if jingle_on && jingle_sink.is_none() {
            let f = std::env::temp_dir().join("RecompLauncher-lounge.wav");
            if !f.is_file() {
                let _ = std::fs::write(&f, crate::sound::wave(&jingle_draw(), 0.95));
            }
            jingle_sink = open(&f, handle);
            jingle_now = jingle_level;
        }
        if let Some(s) = jingle_sink.as_ref() {
            if jingle_on {
                jingle_now = jingle_level;
                s.set_volume(jingle_now);
                s.play();
            } else {
                jingle_now = (jingle_now - jingle_level / 2.0 - 0.01).max(0.0);
                s.set_volume(jingle_now);
                if jingle_now <= 0.0 {
                    jingle_sink = None;
                }
            }
        }
        if !active && playing.is_none() && jingle_sink.is_none() {
            out = None;
        }
    }
}

// ---------- the tunes ----------
pub fn freq(midi: i32) -> f64 {
    440.0 * 2f64.powf((midi - 69) as f64 / 12.0)
}
/// a soft tone: attack, then a decay, with a short release; a little second harmonic makes it bell-like; it wraps round
/// the end of the loop so the loop has no seam
#[allow(clippy::too_many_arguments)]
pub fn tone(mix: &mut [f64], start: f64, len: f64, f: f64, amp: f64, attack: f64, decay: f64, harm: f64, vibrato: f64) {
    use std::f64::consts::PI;
    let n = mix.len();
    let s0 = (start * MRATE as f64) as usize;
    let count = (len * MRATE as f64) as usize;
    for i in 0..count {
        let t = i as f64 / MRATE as f64;
        let mut env = if t < attack { t / attack } else { (-(t - attack) / decay.max(0.05)).exp() };
        env *= ((len - t) / 0.08).min(1.0).max(0.0);
        let ph = 2.0 * PI * f * t + if vibrato > 0.0 { vibrato * 20.0 * (2.0 * PI * 5.0 * t).sin() } else { 0.0 };
        let v = ph.sin() + harm * (2.0 * ph).sin() * (-t * 3.0).exp();
        mix[(s0 + i) % n] += amp * env * v;
    }
}
pub fn tune(style: &str) -> Vec<u8> {
    if let Some(id) = style.strip_prefix("game-") {
        return mix_to_wav(&tune_game(id));
    }
    match style {
        "channels" => return mix_to_wav(&tune_channels()),
        "cinema" => return mix_to_wav(&tune_cinema()),
        _ => {}
    }
    let bright = style == "bright";
    let bpm = if bright { 108.0 } else { 84.0 };
    let beat = 60.0 / bpm;
    let chords: [[i32; 4]; 4] = if bright { [[60, 64, 67, 72], [57, 60, 64, 69], [53, 57, 60, 65], [55, 59, 62, 67]] } else { [[53, 57, 60, 64], [52, 55, 59, 62], [50, 53, 57, 60], [48, 52, 55, 59]] };
    let scale = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16];
    let tune: [i32; 64] = if bright {
        [4, -1, 5, 4, 2, -1, 0, -1, 2, -1, 4, 2, 1, -1, -1, -1, 0, -1, 2, 0, 3, -1, 2, -1, 1, -1, 2, 1, 4, -1, -1, -1, 4, -1, 5, 7, 6, -1, 5, -1, 4, -1, 5, 4, 2, -1, -1, -1, 3, -1, 2, 3, 5, -1, 4, -1, 2, -1, 1, -1, 0, -1, -1, -1]
    } else {
        [2, -1, -1, 4, 3, -1, 2, -1, 1, -1, -1, -1, 2, -1, -1, -1, 0, -1, -1, 2, 1, -1, 0, -1, -1, -1, -1, -1, 4, -1, -1, -1, 5, -1, -1, 4, 3, -1, 4, -1, 2, -1, -1, -1, 3, -1, -1, -1, 1, -1, -1, 2, 0, -1, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1]
    };
    let beats = 64;
    let mut mix = vec![0.0; (beats as f64 * beat * MRATE as f64) as usize];
    let key = 72;
    for b in 0..beats {
        let ch = chords[(b / 8) % 4];
        let t0 = b as f64 * beat;
        if b % 4 == 0 {
            for m in ch {
                tone(&mut mix, t0, beat * 4.4, freq(m), if bright { 0.045 } else { 0.05 }, 0.6, 1.2, 0.0, 0.003);
            }
        }
        if b % 2 == 0 {
            tone(&mut mix, t0, beat * 1.8, freq(ch[0] - 12), 0.09, 0.02, 0.6, 0.15, 0.0);
        }
        let order: [usize; 8] = if bright { [0, 2, 1, 3, 2, 1, 3, 2] } else { [0, 1, 2, 3, 2, 1, 2, 3] };
        for k in 0..2 {
            let note = ch[order[(b * 2 + k) % 8]] + 12;
            tone(&mut mix, t0 + k as f64 * beat / 2.0, beat * 1.2, freq(note), if bright { 0.035 } else { 0.03 }, 0.005, 0.5, 0.25, 0.0);
        }
        let st = tune[b];
        if st >= 0 {
            tone(&mut mix, t0, beat * 2.2, freq(key + scale[st as usize] - if bright { 0 } else { 5 }), 0.075, 0.008, 1.0, 0.35, 0.004);
        }
    }
    mix_to_wav(&mix)
}
pub fn mix_to_wav(mix: &[f64]) -> Vec<u8> {
    let n = mix.len();
    let (d1, d2) = ((0.23 * MRATE as f64) as usize, (0.41 * MRATE as f64) as usize);
    let outp: Vec<f64> = (0..n).map(|i| mix[i] + 0.22 * mix[(i + n - d1 % n) % n] + 0.12 * mix[(i + n - d2 % n) % n]).collect();
    let peak = outp.iter().fold(0.0001f64, |p, v| p.max(v.abs()));
    let mut w = Vec::with_capacity(44 + n * 2);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&((36 + n * 2) as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&(MRATE as u32).to_le_bytes());
    w.extend_from_slice(&((MRATE * 2) as u32).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&((n * 2) as u32).to_le_bytes());
    for v in outp {
        w.extend_from_slice(&((v / peak * 0.8 * 32767.0) as i16).to_le_bytes());
    }
    w
}
fn tune_channels() -> Vec<f64> {
    let beat = 60.0 / 112.0;
    let mut mix = vec![0.0; (64.0 * beat * MRATE as f64) as usize];
    let chords: [[i32; 4]; 8] = [[60, 64, 67, 71], [62, 65, 69, 72], [64, 67, 71, 74], [65, 69, 72, 76], [60, 64, 67, 71], [57, 60, 64, 67], [62, 65, 69, 72], [55, 59, 62, 65]];
    let mel: &[(f64, i32, f64)] = &[
        (0.0, 76, 1.0), (1.5, 79, 0.5), (2.0, 77, 1.0), (3.0, 76, 1.0), (4.0, 74, 1.5), (6.0, 72, 2.0),
        (8.0, 72, 1.0), (9.0, 74, 0.5), (9.5, 76, 0.5), (10.0, 79, 1.5), (12.0, 81, 1.0), (13.0, 79, 1.0), (14.0, 77, 2.0),
        (16.0, 76, 1.0), (17.5, 74, 0.5), (18.0, 72, 1.0), (19.0, 71, 1.0), (20.0, 72, 1.5), (22.0, 69, 2.0),
        (24.0, 74, 1.0), (25.0, 72, 1.0), (26.0, 71, 1.0), (27.0, 74, 1.0), (28.0, 79, 3.5),
        (32.0, 76, 1.0), (33.5, 79, 0.5), (34.0, 77, 1.0), (35.0, 76, 1.0), (36.0, 74, 1.5), (38.0, 76, 2.0),
        (40.0, 77, 1.0), (41.0, 76, 0.5), (41.5, 74, 0.5), (42.0, 72, 1.5), (44.0, 69, 1.0), (45.0, 72, 1.0), (46.0, 76, 2.0),
        (48.0, 74, 1.0), (49.0, 76, 1.0), (50.0, 77, 1.0), (51.0, 81, 1.0), (52.0, 79, 2.0), (54.0, 76, 2.0),
        (56.0, 74, 1.0), (57.0, 72, 1.0), (58.0, 71, 1.0), (59.0, 67, 1.0), (60.0, 72, 3.5),
    ];
    for bar in 0..16 {
        let ch = chords[bar % 8];
        let t0 = bar as f64 * 4.0 * beat;
        for off in [0.0, 1.5, 3.0] {
            for m in ch {
                tone(&mut mix, t0 + off * beat, beat * 0.9, freq(m), 0.028, 0.004, 0.22, 0.4, 0.0);
            }
        }
        let root = ch[0] - 24;
        for (k, n) in [root, root + 7, root + 12, root + 10].iter().enumerate() {
            tone(&mut mix, t0 + k as f64 * beat, beat * 0.9, freq(*n), 0.10, 0.004, 0.35, 0.1, 0.0);
        }
    }
    for (b, n, l) in mel {
        tone(&mut mix, b * beat, l * beat * 1.05, freq(*n), 0.07, 0.03, 0.9, 0.08, 0.0025);
    }
    mix
}
fn tune_cinema() -> Vec<f64> {
    let beat = 60.0 / 66.0;
    let mut mix = vec![0.0; (64.0 * beat * MRATE as f64) as usize];
    let chords: [[i32; 5]; 4] = [[50, 57, 62, 66, 69], [47, 54, 59, 62, 66], [43, 50, 55, 59, 62], [45, 52, 57, 61, 64]];
    for c in 0..8 {
        let ch = chords[c % 4];
        let t0 = c as f64 * 8.0 * beat;
        for m in ch {
            tone(&mut mix, t0, beat * 9.0, freq(m), 0.03, 1.6, 6.0, 0.0, 0.002);
            tone(&mut mix, t0, beat * 9.0, freq(m) * 1.003, 0.02, 1.8, 6.0, 0.0, 0.002);
        }
        tone(&mut mix, t0, beat * 8.0, freq(ch[0] - 12), 0.06, 0.8, 4.0, 0.0, 0.0);
        for (k, m) in [ch[3] + 12, ch[4] + 12, ch[2] + 24].iter().enumerate() {
            tone(&mut mix, t0 + (1.0 + k as f64 * 2.5) * beat, beat * 4.0, freq(*m), 0.025, 0.005, 1.4, 0.3, 0.0);
        }
    }
    mix
}

/// .NET's Random (the subtractive generator), so a game's tune is the same one Cove.exe writes for it
pub struct NetRandom {
    seed: [i32; 56],
    inext: usize,
    inextp: usize,
}
impl NetRandom {
    pub fn new(seed: i32) -> NetRandom {
        let mut sa = [0i32; 56];
        let subtraction = if seed == i32::MIN { i32::MAX } else { seed.abs() };
        let mut mj = 161803398 - subtraction;
        sa[55] = mj;
        let mut mk = 1;
        for i in 1..55 {
            let ii = (21 * i) % 55;
            sa[ii] = mk;
            mk = mj - mk;
            if mk < 0 {
                mk += i32::MAX;
            }
            mj = sa[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                sa[i] = sa[i].wrapping_sub(sa[1 + (i + 30) % 55]);
                if sa[i] < 0 {
                    sa[i] += i32::MAX;
                }
            }
        }
        NetRandom { seed: sa, inext: 0, inextp: 21 }
    }
    fn internal(&mut self) -> i32 {
        let mut a = self.inext + 1;
        if a >= 56 {
            a = 1;
        }
        let mut b = self.inextp + 1;
        if b >= 56 {
            b = 1;
        }
        let mut r = self.seed[a].wrapping_sub(self.seed[b]);
        if r == i32::MAX {
            r -= 1;
        }
        if r < 0 {
            r += i32::MAX;
        }
        self.seed[a] = r;
        self.inext = a;
        self.inextp = b;
        r
    }
    pub fn next_double(&mut self) -> f64 {
        self.internal() as f64 * (1.0 / i32::MAX as f64)
    }
    pub fn next(&mut self, lo: i32, hi: i32) -> i32 {
        let range = hi as i64 - lo as i64;
        (self.next_double() * range as f64) as i32 + lo
    }
    pub fn below(&mut self, hi: i32) -> i32 {
        (self.next_double() * hi as f64) as i32
    }
}
fn stable_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for c in s.encode_utf16() {
        h ^= c as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}
fn tune_game(id: &str) -> Vec<f64> {
    let (accent, platform) = crate::app::game_look(id).unwrap_or(("#3fb8a0".into(), None));
    let mut rnd = NetRandom::new(stable_hash(id) as i32);
    let c = crate::theme::hex(&accent);
    let (r, g, b) = (c.r() as f64 / 255.0, c.g() as f64 / 255.0, c.b() as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let hue = if max == min {
        0.0
    } else if max == r {
        60.0 * (((g - b) / (max - min) + 6.0) % 6.0)
    } else if max == g {
        60.0 * ((b - r) / (max - min) + 2.0)
    } else {
        60.0 * ((r - g) / (max - min) + 4.0)
    };
    let minor = (hue > 190.0 && hue < 300.0) || max < 0.35;
    let retro = platform.as_deref().map(|p| ["NES", "SNES", "N64", "Game Boy", "GBC", "GBA", "Genesis", "PS1", "NDS"].contains(&p)).unwrap_or(false);
    let bpm = 80.0 + rnd.next(0, 9) as f64 * 4.0;
    let beat = 60.0 / bpm;
    let root = 57 + rnd.next(0, 8);
    let majors: [[i32; 4]; 5] = [[0, 4, 5, 3], [0, 5, 3, 4], [5, 3, 0, 4], [0, 3, 5, 4], [0, 2, 3, 4]];
    let minors: [[i32; 4]; 4] = [[0, 5, 2, 6], [0, 3, 5, 4], [0, 6, 5, 6], [0, 2, 6, 3]];
    let prog = if minor { minors[rnd.below(4) as usize] } else { majors[rnd.below(5) as usize] };
    let scale: [i32; 7] = if minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
    let note = |deg: i32| root + scale[(((deg % 7) + 7) % 7) as usize] + 12 * (deg as f64 / 7.0).floor() as i32;
    let chord = |deg: i32| [note(deg), note(deg + 2), note(deg + 4), note(deg + 6)];
    let mut idea: Vec<(f64, i32, f64)> = vec![];
    let mut at = 0.0;
    let mut step = 4 + rnd.next(0, 3);
    while at < 8.0 {
        let mut len = [0.5, 1.0, 1.0, 1.0, 1.5, 2.0][rnd.below(6) as usize];
        if at + len > 8.0 {
            len = 8.0 - at;
        }
        if rnd.next_double() < 0.18 && at > 0.0 {
            at += len;
            continue;
        }
        step += [-2, -1, -1, 1, 1, 2, 0][rnd.below(7) as usize];
        step = step.clamp(2, 9);
        idea.push((at, step, len));
        at += len;
    }
    let bars = 8;
    let mut mix = vec![0.0; (bars as f64 * 4.0 * beat * MRATE as f64) as usize];
    let harm = if retro { 0.65 } else { 0.3 };
    let pad = if retro { 0.03 } else { 0.045 };
    for bar in 0..bars {
        let ch = chord(prog[bar % 4]);
        let t0 = bar as f64 * 4.0 * beat;
        for m in ch {
            tone(&mut mix, t0, beat * 4.3, freq(m), pad, if retro { 0.05 } else { 0.5 }, if retro { 0.6 } else { 1.2 }, if retro { 0.4 } else { 0.0 }, 0.003);
        }
        tone(&mut mix, t0, beat * 1.8, freq(ch[0] - 12), 0.09, 0.02, 0.6, 0.15, 0.0);
        tone(&mut mix, t0 + 2.0 * beat, beat * 1.8, freq(ch[2] - 12), 0.07, 0.02, 0.6, 0.15, 0.0);
        for k in 0..8 {
            let idx = [0, 1, 2, 3, 2, 1, 2, 3][k];
            tone(&mut mix, t0 + k as f64 * beat / 2.0, beat * 1.1, freq(ch[idx] + 12), if retro { 0.03 } else { 0.025 }, 0.005, if retro { 0.25 } else { 0.45 }, harm, 0.0);
        }
    }
    for part in 0..4 {
        let shift = if part == 1 { 1 } else { 0 };
        let t0 = part as f64 * 8.0 * beat;
        for (k, nt) in idea.iter().enumerate() {
            let mut s = nt.1 + shift;
            if part == 3 && k == idea.len() - 1 {
                s = 7;
            }
            tone(&mut mix, t0 + nt.0 * beat, nt.2 * beat * 1.15, freq(note(s) + 12), if retro { 0.06 } else { 0.075 }, 0.008, if retro { 0.5 } else { 1.0 }, harm, if retro { 0.0 } else { 0.004 });
        }
    }
    mix
}

// ---------- the creator's jingle: a bossa-lounge loop, 16 bars of F major at 108 ----------
const JRATE: usize = crate::sound::RATE;
fn hz(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}
fn jat(beat: f64) -> usize {
    (beat * 60.0 / 108.0 * JRATE as f64).round() as usize
}
fn jingle_draw() -> Vec<f32> {
    use std::f64::consts::PI;
    let melody: &[(f64, f64, f64)] = &[
        (0.5, 69.0, 0.5), (1.0, 72.0, 0.5), (1.5, 76.0, 1.0), (3.0, 74.0, 0.5), (3.5, 72.0, 0.5),
        (4.0, 69.0, 1.5), (5.5, 65.0, 0.5), (6.0, 67.0, 0.5), (6.5, 69.0, 0.5), (7.0, 72.0, 1.0),
        (8.5, 70.0, 0.5), (9.0, 74.0, 0.5), (9.5, 77.0, 1.0), (11.0, 76.0, 0.5), (11.5, 74.0, 0.5),
        (12.0, 72.0, 1.0), (13.0, 70.0, 0.5), (13.5, 67.0, 0.5), (14.0, 74.0, 1.5),
        (16.5, 76.0, 0.5), (17.0, 79.0, 0.5), (17.5, 76.0, 0.5), (18.0, 72.0, 1.0), (19.5, 71.0, 0.5),
        (20.0, 69.0, 0.5), (20.5, 72.0, 0.5), (21.0, 78.0, 1.0), (22.0, 76.0, 0.5), (22.5, 74.0, 0.5), (23.0, 72.0, 1.0),
        (24.0, 70.0, 1.5), (25.5, 74.0, 0.5), (26.0, 77.0, 1.0), (27.0, 81.0, 0.5), (27.5, 79.0, 0.5),
        (28.0, 77.0, 1.0), (29.0, 76.0, 0.5), (29.5, 72.0, 0.5), (31.0, 67.0, 0.5), (31.5, 69.0, 0.5),
        (32.0, 70.0, 0.5), (32.5, 74.0, 0.5), (33.0, 77.0, 0.5), (33.5, 81.0, 1.0), (35.0, 79.0, 0.5), (35.5, 77.0, 0.5),
        (36.0, 76.0, 1.5), (37.5, 73.0, 0.5), (38.0, 76.0, 0.5), (38.5, 79.0, 1.0),
        (40.0, 77.0, 1.0), (41.0, 76.0, 0.5), (41.5, 74.0, 0.5), (42.0, 69.0, 1.5),
        (44.0, 71.0, 0.5), (44.5, 74.0, 0.5), (45.0, 77.0, 1.0), (46.0, 76.0, 0.5), (46.5, 74.0, 0.5), (47.0, 71.0, 1.0),
        (48.0, 70.0, 0.5), (48.5, 74.0, 0.5), (49.0, 79.0, 1.0), (50.0, 77.0, 0.5), (50.5, 74.0, 0.5), (51.0, 70.0, 1.0),
        (52.0, 72.0, 0.5), (52.5, 76.0, 0.5), (53.0, 79.0, 0.5), (53.5, 82.0, 1.0), (55.0, 81.0, 0.5), (55.5, 79.0, 0.5),
        (56.0, 77.0, 2.0), (58.0, 76.0, 0.5), (58.5, 72.0, 0.5), (59.0, 69.0, 1.0),
        (60.0, 67.0, 1.0), (62.0, 72.0, 0.5),
    ];
    let chords: [[i32; 5]; 16] = [
        [41, 64, 67, 69, 72], [38, 60, 64, 65, 69], [43, 62, 65, 69, 70], [36, 62, 64, 67, 70],
        [45, 64, 67, 71, 72], [38, 60, 64, 66, 69], [43, 62, 65, 69, 70], [36, 62, 65, 67, 70],
        [46, 62, 65, 69, 72], [45, 61, 64, 67, 71], [38, 60, 64, 65, 69], [43, 59, 62, 65, 69],
        [43, 62, 65, 69, 70], [36, 62, 64, 67, 70], [41, 64, 67, 69, 72], [36, 62, 65, 67, 70],
    ];
    let loop_len = jat(64.0);
    let mut b = vec![0.0f32; loop_len + JRATE * 3];
    let r = JRATE as f64;
    let vibe = |b: &mut Vec<f32>, beat: f64, f: f64, amp: f64, len: f64| {
        let s0 = jat(beat);
        let tau = 0.35 + len * 0.25;
        for i in s0..b.len() {
            let t = (i - s0) as f64 / r;
            let env = (t / 0.004).min(1.0) * (-t / tau).exp();
            if env < 0.0004 && t > 0.01 {
                break;
            }
            let w = (2.0 * PI * f * t).sin() + 0.22 * (2.0 * PI * 4.0 * f * t).sin() * (-t / 0.05).exp() + 0.08 * (2.0 * PI * 3.0 * f * t).sin() * (-t / 0.2).exp();
            b[i] += (amp * env * w * (1.0 + 0.22 * (2.0 * PI * 5.2 * t).sin())) as f32;
        }
    };
    let keys = |b: &mut Vec<f32>, beat: f64, f: f64, amp: f64, len: f64| {
        let s0 = jat(beat);
        let off = jat(beat + len) - s0;
        for i in s0..b.len() {
            let t = (i - s0) as f64 / r;
            let mut env = (t / 0.006).min(1.0) * (-t / 0.9).exp();
            if i - s0 > off {
                env *= (-((i - s0 - off) as f64 / r) / 0.06).exp();
            }
            if env < 0.0004 && t > 0.01 {
                break;
            }
            let w = (2.0 * PI * f * t).sin() + 0.45 * (2.0 * PI * 2.0 * f * t).sin() * (-t / 0.3).exp() + 0.12 * (2.0 * PI * 7.0 * f * t).sin() * (-t / 0.03).exp();
            b[i] += (amp * env * w) as f32;
        }
    };
    let bass = |b: &mut Vec<f32>, beat: f64, f: f64, amp: f64, len: f64| {
        let s0 = jat(beat);
        let off = jat(beat + len) - s0;
        for i in s0..b.len() {
            let t = (i - s0) as f64 / r;
            let mut env = (t / 0.008).min(1.0) * (-t / 0.7).exp();
            if i - s0 > off {
                env *= (-((i - s0 - off) as f64 / r) / 0.05).exp();
            }
            if env < 0.0004 && t > 0.02 {
                break;
            }
            b[i] += (amp * env * ((2.0 * PI * f * t).sin() + 0.3 * (2.0 * PI * 2.0 * f * t).sin() * (-t / 0.15).exp())) as f32;
        }
    };
    let mut noise = NetRandom::new(11);
    let mut shaker = |b: &mut Vec<f32>, beat: f64, amp: f64| {
        let s0 = jat(beat);
        let mut prev = 0.0;
        for i in s0..(s0 + JRATE / 12).min(b.len()) {
            let t = (i - s0) as f64 / r;
            let n = noise.next_double() * 2.0 - 1.0;
            b[i] += (amp * (t / 0.006).min(1.0) * (-t / 0.025).exp() * (n - prev)) as f32;
            prev = n;
        }
    };
    let rim = |b: &mut Vec<f32>, beat: f64, amp: f64| {
        let s0 = jat(beat);
        for i in s0..(s0 + JRATE / 10).min(b.len()) {
            let t = (i - s0) as f64 / r;
            let e = (-t / 0.012).exp();
            b[i] += (amp * e * ((2.0 * PI * 1750.0 * t).sin() + 0.6 * (2.0 * PI * 2650.0 * t).sin() + 0.4 * (2.0 * PI * 480.0 * t).sin())) as f32;
        }
    };
    for (at, m, l) in melody {
        vibe(&mut b, *at, hz(*m), 0.17, *l);
    }
    for (bar, c) in chords.iter().enumerate() {
        let at = bar as f64 * 4.0;
        bass(&mut b, at, hz(c[0] as f64), 0.34, 1.4);
        bass(&mut b, at + 1.5, hz(c[0] as f64), 0.2, 0.45);
        bass(&mut b, at + 2.0, hz((c[0] + 7) as f64), 0.3, 1.4);
        bass(&mut b, at + 3.5, hz((c[0] + 7) as f64), 0.18, 0.45);
        let hits: &[f64] = if bar % 2 == 0 { &[0.0, 1.5, 2.5] } else { &[0.5, 2.0, 3.5] };
        for h in hits {
            for k in 1..c.len() {
                keys(&mut b, at + h, hz(c[k] as f64), 0.032, if *h == 0.0 { 1.2 } else { 0.6 });
            }
        }
        let clave: &[f64] = if bar % 2 == 0 { &[0.0, 1.5, 3.0] } else { &[1.0, 2.5] };
        for h in clave {
            rim(&mut b, at + h, 0.05);
        }
        for e in 0..16 {
            shaker(&mut b, at + e as f64 * 0.25, if e % 2 == 1 { 0.035 } else { 0.018 });
        }
    }
    let mut o = vec![0.0f32; loop_len];
    for (i, v) in b.iter().enumerate() {
        o[i % loop_len] += v;
    }
    o
}

#[cfg(test)]
mod tests {
    #[test]
    fn net_random_matches_dotnet() {
        // new Random(42).Next(100) is 66 in .NET Framework
        let mut r = super::NetRandom::new(42);
        assert_eq!(r.below(100), 66);
    }
}
