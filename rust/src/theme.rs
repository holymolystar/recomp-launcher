// Themes (Theme.cs): each is a background, an ink and two accents; every neutral shade is placed between the
// background and the ink. The Rust launcher draws everything in the Glow style; the themes of the other styles
// recolour it the same way.
use eframe::egui::Color32;

pub struct ThemeDef {
    pub style: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub bg: &'static str,
    pub ink: &'static str,
    pub accent: &'static str,
    pub accent2: &'static str,
}

const fn t(style: &'static str, id: &'static str, name: &'static str, desc: &'static str, bg: &'static str, ink: &'static str, accent: &'static str, accent2: &'static str) -> ThemeDef {
    ThemeDef { style, id, name, desc, bg, ink, accent, accent2 }
}

pub const ALL: &[ThemeDef] = &[
    t("glow", "glow-night", "Glow Night", "Deep night blue, a violet and a blue glow", "#0B0B18", "#F3F1FF", "#8B7BFF", "#4FA8FF"),
    t("glow", "glow-berry", "Glow Berry", "Plum night with pink and violet", "#130A1C", "#FFF0FA", "#FF6EC7", "#9B7BFF"),
    t("glow", "glow-ocean", "Glow Ocean", "Deep sea blue with cyan and mint", "#06111C", "#ECF8FF", "#3FC8FF", "#5EF2C2"),
    t("glow", "glow-light", "Glow Light", "Soft white with violet and blue", "#EEEFF7", "#1D1B2C", "#6D5CFF", "#2F8FFF"),
    t("console", "midnight", "Midnight", "The original: deep blue-grey, teal and gold", "#090C0F", "#F2EFE6", "#3FB8A0", "#D9B45A"),
    t("console", "neon", "Neon", "Synthwave purple with cyan and magenta", "#0A0614", "#F4EEFF", "#00E5FF", "#FF3DCB"),
    t("console", "aurora", "Aurora", "Northern lights green and violet", "#03110E", "#EAFFF6", "#4DF5B0", "#B08CFF"),
    t("console", "ember", "Ember", "Warm charcoal, orange and amber", "#120806", "#FFF1E6", "#FF7A3D", "#FFC94D"),
    t("console", "sakura", "Sakura", "Plum night with pink and sky blue", "#140A11", "#FFEFF5", "#FF8FB8", "#8FD3FF"),
    t("console", "daylight", "Daylight", "Light grey and white, cyan and red", "#EBEBEB", "#2D2D2D", "#0AB4DC", "#F0453A"),
    t("console", "graphite", "Graphite", "Dark grey with cyan and red", "#2D2D2D", "#F2F2F2", "#1CC6EE", "#F0453A"),
    t("console", "white", "Basic White", "Plain white and black, easy to read", "#FAFAFA", "#141414", "#00A2E0", "#141414"),
    t("console", "black", "Basic Black", "Plain black and white, easy to read", "#101010", "#F5F5F5", "#00C3F0", "#F5F5F5"),
    t("console", "abyss", "Abyss", "Pure black for OLED screens, ice blue", "#000000", "#F5F5F5", "#6EC1FF", "#E6E6E6"),
    t("channels", "ch-white", "Channel White", "Bright white and silver, soft blue and leaf green", "#EDEFF2", "#3C4146", "#34BEED", "#7CC242"),
    t("channels", "ch-sky", "Channel Sky", "Pale sky blue with sunshine yellow", "#E3F1FA", "#22445C", "#2E9BDA", "#F5A623"),
    t("channels", "ch-night", "Channel Night", "Dark slate with soft blue", "#1B1F24", "#E9EDF0", "#34BEED", "#7CC242"),
    t("cinema", "cin-dark", "Cinema Dark", "Deep black glass with a white glow", "#0B0B0E", "#F5F5F7", "#F5F5F7", "#0A84FF"),
    t("cinema", "cin-blue", "Cinema Blue", "Night blue with ice blue and violet", "#07111E", "#EAF4FF", "#64D2FF", "#BF5AF2"),
    t("cinema", "cin-light", "Cinema Light", "Light frosted grey with blue", "#F2F2F7", "#1C1C1E", "#0A84FF", "#FF375F"),
];

/// the base palette's neutral shades and accents in the theme's colours (Theme.cs: Use and Map)
static MAP: std::sync::RwLock<Vec<([u8; 6], Color32)>> = std::sync::RwLock::new(Vec::new());
const NEUTRALS: [&str; 24] = [
    "050709", "090C0F", "0A0E11", "0B1114", "0D1215", "0E1418", "11181D", "1A242B", "1C252C", "1F2A32", "203039", "22303A", "26333C", "2A3640", "33424D", "5F717C", "6E808B", "7F8F99", "8A9AA5",
    "A9B6BE", "B5C0C7", "C9CCC8", "E8E6DF", "F2EFE6",
];
fn lum(c: Color32) -> f32 {
    0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32
}
/// from here on hex() gives the base palette's colours as this theme has them
pub fn activate(p: &Palette) {
    let mut m: Vec<([u8; 6], Color32)> = vec![];
    if p.bg != raw("#090C0F") {
        let mut put = |k: &str, c: Color32| m.push((k.as_bytes().try_into().unwrap(), c));
        let (l0, l1) = (lum(raw("#090C0F")), lum(raw("#F2EFE6")));
        for n in NEUTRALS {
            let t = (lum(raw(n)) - l0) / (l1 - l0);
            // darker than the base background (dim overlays): darker than the theme's background too
            put(n, if t < 0.0 { if p.light { mix(p.ink, Color32::BLACK, 0.4) } else { mix(p.bg, Color32::BLACK, (-t * 4.0).min(1.0)) } } else { mix(p.bg, p.ink, t) });
        }
        put("3FB8A0", p.accent);
        put("27D6C7", p.accent);
        put("7FD6C9", mix(p.accent, Color32::WHITE, 0.35));
        put("D9B45A", p.accent2);
        put("F2D27A", mix(p.accent2, Color32::WHITE, 0.3));
    }
    *MAP.write().unwrap_or_else(|e| e.into_inner()) = m;
}
/// a colour, in the theme's own shades when it's one of the base palette's. Written in lower case it's left as it is
/// (as in Cove.exe's Theme.Map)
pub fn hex(s: &str) -> Color32 {
    let b = s.as_bytes();
    if b.len() >= 6 {
        if let Ok(k) = <[u8; 6]>::try_from(&b[b.len() - 6..]) {
            let m = MAP.read().unwrap_or_else(|e| e.into_inner());
            if let Some((_, c)) = m.iter().find(|x| x.0 == k) {
                return *c;
            }
        }
    }
    raw(s)
}
/// a colour exactly as written
pub fn raw(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let s = if s.len() == 8 { &s[2..] } else { s };
    let p = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    Color32::from_rgb(p(0), p(2), p(4))
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub ink: Color32,
    pub accent: Color32,
    pub accent2: Color32,
    pub light: bool,
}
impl Palette {
    pub fn of(id: &str) -> (Palette, &'static ThemeDef) {
        let d = ALL.iter().find(|t| t.id == id).unwrap_or(&ALL[0]);
        let bg = raw(d.bg);
        let lum = 0.2126 * bg.r() as f32 + 0.7152 * bg.g() as f32 + 0.0722 * bg.b() as f32;
        (Palette { bg, ink: raw(d.ink), accent: raw(d.accent), accent2: raw(d.accent2), light: lum > 128.0 }, d)
    }
    /// one of the base palette's neutral shades as this theme has it (also for a theme that isn't the current one)
    pub fn c(&self, s: &str) -> Color32 {
        if self.bg == raw("#090C0F") {
            return raw(s);
        }
        let (l0, l1) = (lum(raw("#090C0F")), lum(raw("#F2EFE6")));
        self.n((lum(raw(s)) - l0) / (l1 - l0))
    }
    /// a neutral shade: 0 the background, 1 the ink
    pub fn n(&self, t: f32) -> Color32 {
        mix(self.bg, self.ink, t)
    }
    pub fn text(&self) -> Color32 {
        self.c("#E8E6DF")
    }
    pub fn muted(&self) -> Color32 {
        self.c("#8A9AA5")
    }
    pub fn dim(&self) -> Color32 {
        self.c("#5F717C")
    }
    pub fn panel(&self) -> Color32 {
        alpha(self.n(0.12), 0xD8)
    }
    pub fn line(&self) -> Color32 {
        alpha(self.n(0.25), 0xA0)
    }
    pub fn red(&self) -> Color32 {
        hex("#E06C5B")
    }
    pub fn teal(&self) -> Color32 {
        self.accent
    }
    pub fn gold(&self) -> Color32 {
        self.accent2
    }
}
