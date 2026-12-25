// A character for the creator and the profile pictures (Avatar.cs): every part, colour and slider is listed once in
// the spec (which tab it's on, its choices, its range), and a Def holds one value per key. Stored in the profile as
// "v2|key=value;key=value" (the same text as Cove.exe): keys it doesn't know are ignored and missing keys get their
// default. Characters from the first maker ("0,1,1,...") are read too.
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Part,
    Colour,
    Slider,
}
pub struct Item {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub names: Vec<&'static str>,
    pub palette: &'static [&'static str],
    pub min: f64,
    pub max: f64,
    pub def: f64,
    pub def_colour: &'static str,
    /// parts: 0 the head, 1 the whole body, 2 the picture with its background, 3 the middle of the face
    pub thumb: u8,
    pub percent: bool,
}
pub struct Tab {
    pub name: &'static str,
    pub glyph: &'static str,
    pub zoom: bool,
    pub items: Vec<Item>,
}

pub const SKIN: &[&str] = &["#ffe3cc", "#f9d4b4", "#f5c9a3", "#eebb8e", "#e3a87c", "#d49465", "#c68456", "#a96f45", "#8d5a3b", "#744830", "#5c3a26", "#45291a", "#a8e0a0", "#a9cdf5", "#d6b4f0", "#f5a9c8"];
pub const HAIR: &[&str] = &["#111111", "#2b2118", "#3b2a20", "#5a3825", "#7a4a2a", "#a0652f", "#c27c3e", "#d9a15b", "#e6c36a", "#f2dc9b", "#9a9a9a", "#dcdcdc", "#ffffff", "#b0322a", "#e0503c", "#ff8a3d", "#e06ab8", "#ff9ad5", "#8a57d6", "#6b3fa0", "#4a7be0", "#1f3f8a", "#2ac0c8", "#47b26b"];
pub const EYE: &[&str] = &["#2a2230", "#3b2a20", "#6b4a2e", "#8a6a3a", "#b07850", "#2f7d4a", "#5aa36b", "#18a3a3", "#2f6fe0", "#5fb3f0", "#7f8c99", "#4a4a4a", "#8a57d6", "#c43c8a", "#d6455b", "#e6a23c"];
pub const LIP: &[&str] = &["#8c2f3c", "#6e2a3a", "#b2404f", "#d65a6a", "#e88a94", "#c96f6f", "#9b4a3f", "#4a2a2a", "#e06ab8", "#8a57d6"];
pub const COLOUR: &[&str] = &[
    "#f0453a", "#b0322a", "#ff7f50", "#f4a312", "#c98f12", "#f2d24b", "#fff3b8", "#47b26b", "#6b8e23", "#1e7a5a", "#d5f2de", "#0ab4dc", "#18a3a3", "#cff3fb", "#2f6fe0", "#1f3f8a", "#d6e3ff", "#8a57d6", "#5c2e91", "#e6dbff", "#e06ab8",
    "#a0526d", "#ffd9ee", "#ffd6d1", "#ffe8c2", "#8b5a2b", "#c2b280", "#f7f7f7", "#eeeeee", "#7f8c99", "#4a4a4a", "#2d2d2d", "#14213d", "#111111",
];
pub const MOODS: &[&str] = &["Your face", "Happy", "Laughing", "Surprised", "Wink", "Cool", "Sleepy", "Angry", "Sad"];
pub const POSES: &[&str] = &["Stand", "Wave", "Cheer", "Hands on hips", "Point", "Thinking", "Shrug"];

struct Builder {
    tabs: Vec<Tab>,
}
impl Builder {
    fn tab(&mut self, name: &'static str, glyph: &'static str, zoom: bool) {
        self.tabs.push(Tab { name, glyph, zoom, items: vec![] });
    }
    fn add(&mut self, it: Item) {
        self.tabs.last_mut().unwrap().items.push(it);
    }
    fn part(&mut self, key: &'static str, label: &'static str, thumb: u8, def: i32, names: &[&'static str]) {
        self.add(Item { key, label, kind: Kind::Part, names: names.to_vec(), palette: &[], min: 0.0, max: 0.0, def: def as f64, def_colour: "", thumb, percent: false });
    }
    fn col(&mut self, key: &'static str, label: &'static str, pal: &'static [&'static str], def: &'static str) {
        self.add(Item { key, label, kind: Kind::Colour, names: vec![], palette: pal, min: 0.0, max: 0.0, def: 0.0, def_colour: def, thumb: 0, percent: false });
    }
    fn slide(&mut self, key: &'static str, label: &'static str, min: f64, max: f64, def: f64, pct: bool) {
        self.add(Item { key, label, kind: Kind::Slider, names: vec![], palette: &[], min, max, def, def_colour: "", thumb: 0, percent: pct });
    }
}
pub fn tabs() -> &'static Vec<Tab> {
    static T: OnceLock<Vec<Tab>> = OnceLock::new();
    T.get_or_init(|| {
        let mut b = Builder { tabs: vec![] };
        b.tab("Face", "\u{1F642}", true);
        b.part("face", "Face shape", 0, 0, &["Round", "Oval", "Heart", "Square", "Long", "Wide", "Pear", "Diamond"]);
        b.col("skin", "Skin", SKIN, "#f5c9a3");
        b.slide("headSize", "Head size", 0.85, 1.15, 1.0, true);
        b.part("ears", "Ears", 0, 0, &["Normal", "Small", "Pointy", "Big"]);
        b.part("extra", "Face details", 0, 0, &["None", "Freckles", "Rosy cheeks", "Beauty mark", "Bandage", "Face paint", "Star sticker", "Smile lines"]);
        b.tab("Hair", "\u{1F487}", true);
        b.part(
            "hair",
            "Style",
            0,
            2,
            &["Bald", "Buzz", "Short", "Spiky", "Swept", "Side part", "Curtains", "Curly", "Afro", "Mohawk", "Pixie", "Bob", "Long", "Wavy", "Ponytail", "High ponytail", "Twin tails", "Bun", "Space buns", "Braids", "Messy", "Quiff"],
        );
        b.col("hairCol", "Colour", HAIR, "#5a3825");
        b.part("hairFlip", "Parting", 0, 0, &["Normal", "Mirrored"]);
        b.tab("Eyes", "\u{1F441}", true);
        b.part("eyes", "Style", 3, 1, &["Dots", "Round", "Almond", "Big", "Sparkle", "Sleepy", "Cat", "Wide", "Narrow", "Happy", "Star", "Lashes", "Droopy", "Sharp", "Button", "Heart"]);
        b.col("eyeCol", "Colour", EYE, "#3b2a20");
        b.slide("eyeSize", "Size", 0.6, 1.5, 1.0, true);
        b.slide("eyeSpace", "Spacing", -18.0, 18.0, 0.0, false);
        b.slide("eyeY", "Height", -20.0, 20.0, 0.0, false);
        b.slide("eyeTilt", "Tilt", -20.0, 20.0, 0.0, false);
        b.tab("Eyebrows", "\u{1F928}", true);
        b.part("brows", "Style", 3, 2, &["None", "Thin", "Soft", "Thick", "Bushy", "Arched", "Straight", "Angled", "Worried", "Short", "Dots", "Unibrow"]);
        b.col("browCol", "Colour", HAIR, "#5a3825");
        b.slide("browSize", "Size", 0.6, 1.5, 1.0, true);
        b.slide("browSpace", "Spacing", -15.0, 15.0, 0.0, false);
        b.slide("browY", "Height", -15.0, 15.0, 0.0, false);
        b.slide("browTilt", "Tilt", -25.0, 25.0, 0.0, false);
        b.tab("Nose", "\u{1F443}", true);
        b.part("nose", "Style", 3, 3, &["None", "Dot", "Button", "Curve", "Triangle", "Round", "Long", "Pointy", "Wide", "Bump"]);
        b.slide("noseSize", "Size", 0.5, 1.6, 1.0, true);
        b.slide("noseY", "Height", -15.0, 15.0, 0.0, false);
        b.tab("Mouth", "\u{1F444}", true);
        b.part("mouth", "Style", 3, 0, &["Smile", "Big smile", "Grin", "Laugh", "Small", "Oh", "Flat", "Smirk", "Kitty", "Tongue", "Frown", "Pout", "Fang", "Kiss"]);
        b.col("lipCol", "Lip colour", LIP, "#8c2f3c");
        b.slide("mouthSize", "Size", 0.6, 1.5, 1.0, true);
        b.slide("mouthY", "Height", -15.0, 15.0, 0.0, false);
        b.tab("Beard", "\u{1F9D4}", true);
        b.part("beard", "Style", 0, 0, &["None", "Stubble", "Moustache", "Handlebar", "Goatee", "Short beard", "Full beard", "Chin strap", "Soul patch"]);
        b.col("beardCol", "Colour", HAIR, "#5a3825");
        b.tab("Body", "\u{1F9CD}", false);
        b.part("style", "Style", 1, 0, &["Simple", "Detailed"]);
        b.slide("height", "Height", 0.85, 1.2, 1.0, true);
        b.slide("build", "Build", 0.8, 1.3, 1.0, true);
        b.col("skin", "Skin", SKIN, "#f5c9a3");
        b.tab("Top", "\u{1F455}", false);
        b.part("top", "Style", 1, 0, &["T-shirt", "Long sleeves", "Hoodie", "Jacket", "Sweater", "Tank top", "Shirt", "Jersey", "Dress", "Overalls"]);
        b.col("topCol", "Colour", COLOUR, "#2f6fe0");
        b.col("topCol2", "Second colour", COLOUR, "#f7f7f7");
        b.part("pattern", "Pattern", 1, 0, &["Plain", "Stripes", "Dots", "Star", "Heart", "Lightning"]);
        b.tab("Bottoms", "\u{1F456}", false);
        b.part("bottom", "Style", 1, 0, &["Jeans", "Shorts", "Skirt", "Joggers", "Cargo", "Leggings", "Short skirt"]);
        b.col("bottomCol", "Colour", COLOUR, "#1f3f8a");
        b.tab("Shoes", "\u{1F45F}", false);
        b.part("shoes", "Style", 1, 0, &["Sneakers", "High-tops", "Boots", "Sandals", "Slip-ons", "Rain boots", "Barefoot"]);
        b.col("shoeCol", "Colour", COLOUR, "#f0453a");
        b.tab("Hat", "\u{1F3A9}", true);
        b.part("hat", "Style", 0, 0, &["None", "Cap", "Backwards cap", "Beanie", "Crown", "Headband", "Bow", "Beret", "Cowboy hat", "Top hat", "Wizard hat", "Bunny ears", "Cat ears", "Headphones", "Flower"]);
        b.col("hatCol", "Colour", COLOUR, "#f0453a");
        b.tab("Glasses", "\u{1F453}", true);
        b.part("glasses", "Style", 3, 0, &["None", "Round", "Square", "Thin", "Cat-eye", "Shades", "Aviators", "Star", "Goggles", "Monocle"]);
        b.col("glassCol", "Frame colour", COLOUR, "#2d2d2d");
        b.slide("glassSize", "Size", 0.8, 1.3, 1.0, true);
        b.slide("glassY", "Height", -12.0, 12.0, 0.0, false);
        b.tab("Extras", "\u{1F392}", false);
        b.part("neck", "Neck", 1, 0, &["None", "Scarf", "Bow tie", "Tie", "Necklace", "Bandana"]);
        b.col("neckCol", "Neck colour", COLOUR, "#f0453a");
        b.part("back", "Back", 1, 0, &["None", "Backpack", "Cape", "Wings"]);
        b.col("backCol", "Back colour", COLOUR, "#f4a312");
        b.part("earrings", "Earrings", 0, 0, &["None", "Studs", "Hoops", "Stars"]);
        b.col("earCol", "Earring colour", COLOUR, "#f2d24b");
        b.tab("Pose", "\u{1F483}", false);
        b.part("pose", "Pose", 1, 0, POSES);
        b.part("mood", "Mood (for your picture)", 2, 0, MOODS);
        b.tab("Backdrop", "\u{1F5BC}", false);
        b.col("bgCol", "Colour", COLOUR, "#cff3fb");
        b.part("bgPattern", "Pattern", 2, 0, &["Plain", "Dots", "Stripes", "Stars", "Sunburst", "Checks"]);
        b.tabs
    })
}
/// an item by its key (the first tab that has it)
pub fn item(key: &str) -> &'static Item {
    tabs().iter().flat_map(|t| t.items.iter()).find(|i| i.key == key).unwrap_or_else(|| panic!("no avatar item {}", key))
}
fn all_items() -> impl Iterator<Item = &'static Item> {
    let mut seen = std::collections::HashSet::new();
    tabs().iter().flat_map(|t| t.items.iter()).filter(move |i| seen.insert(i.key))
}

#[derive(Clone, PartialEq)]
pub struct Def {
    nums: BTreeMap<&'static str, f64>,
    cols: BTreeMap<&'static str, String>,
}
impl Default for Def {
    fn default() -> Def {
        let mut d = Def { nums: BTreeMap::new(), cols: BTreeMap::new() };
        for it in all_items() {
            if it.kind == Kind::Colour {
                d.cols.insert(it.key, it.def_colour.to_string());
            } else {
                d.nums.insert(it.key, it.def);
            }
        }
        d
    }
}
fn num3(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" { "0".into() } else { s }
}
impl Def {
    /// a part's index
    pub fn i(&self, key: &str) -> usize {
        let it = item(key);
        let n = it.names.len() as i64;
        let v = self.nums.get(it.key).copied().unwrap_or(0.0).round() as i64;
        (((v % n) + n) % n) as usize
    }
    pub fn d(&self, key: &str) -> f64 {
        self.nums.get(key).copied().unwrap_or(0.0)
    }
    pub fn c(&self, key: &str) -> &str {
        self.cols.get(key).map(|s| s.as_str()).unwrap_or("#000000")
    }
    pub fn set(&mut self, key: &str, v: f64) {
        let it = item(key);
        let v = if it.kind == Kind::Slider { v.clamp(it.min, it.max) } else { v };
        self.nums.insert(it.key, v);
    }
    pub fn set_colour(&mut self, key: &str, hex: &str) {
        let it = item(key);
        self.cols.insert(it.key, hex.to_lowercase());
    }
    pub fn to_text(&self) -> String {
        let mut keys: Vec<&str> = self.nums.keys().chain(self.cols.keys()).copied().collect();
        keys.sort();
        keys.dedup();
        let parts: Vec<String> = keys.iter().map(|k| format!("{}={}", k, self.cols.get(k).cloned().unwrap_or_else(|| num3(self.nums[k])))).collect();
        format!("v2|{}", parts.join(";"))
    }
    pub fn parse(s: &str) -> Def {
        let mut d = Def::default();
        if s.is_empty() {
            return d;
        }
        let Some(rest) = s.strip_prefix("v2|") else { return Def::from_old(s) };
        for kv in rest.split(';') {
            let Some((k, v)) = kv.split_once('=') else { continue };
            let Some(it) = all_items().find(|i| i.key == k) else { continue };
            if it.kind == Kind::Colour {
                if v.starts_with('#') && v.len() == 7 {
                    d.cols.insert(it.key, v.to_lowercase());
                }
            } else if let Ok(x) = v.parse::<f64>() {
                d.set(k, x);
            }
        }
        d
    }
    /// the first maker's thirteen numbers
    fn from_old(s: &str) -> Def {
        let mut d = Def::default();
        let v: Vec<i64> = s.split(',').map(|x| x.trim().parse().unwrap_or(0)).collect();
        let at = |i: usize| v.get(i).copied().unwrap_or(0);
        let m = |x: i64, n: i64| (((x % n) + n) % n) as usize;
        const SKIN_OLD: [&str; 8] = ["#ffe3cc", "#f5c9a3", "#e3a87c", "#c68456", "#8d5a3b", "#5c3a26", "#a8e0a0", "#a9cdf5"];
        const HAIR_OLD: [&str; 10] = ["#2b2118", "#5a3825", "#a0652f", "#e6c36a", "#dcdcdc", "#e0503c", "#4a7be0", "#e06ab8", "#47b26b", "#8a57d6"];
        const CLOTH: [&str; 10] = ["#f0453a", "#f4a312", "#f2d24b", "#47b26b", "#0ab4dc", "#2f6fe0", "#8a57d6", "#e06ab8", "#f7f7f7", "#2d2d2d"];
        const BG: [&str; 11] = ["#cff3fb", "#ffd6d1", "#ffe8c2", "#fff3b8", "#d5f2de", "#d6e3ff", "#e6dbff", "#ffd9ee", "#eeeeee", "#2d2d2d", "#14213d"];
        d.set("face", [0, 1, 3, 5][m(at(0), 4)] as f64);
        d.set_colour("skin", SKIN_OLD[m(at(1), 8)]);
        d.set("hair", [0, 2, 3, 12, 11, 17, 7, 9, 5][m(at(2), 9)] as f64);
        let hc = HAIR_OLD[m(at(3), 10)];
        d.set_colour("hairCol", hc);
        d.set_colour("browCol", hc);
        d.set_colour("beardCol", hc);
        d.set("brows", [0, 1, 3, 7, 8][m(at(4), 5)] as f64);
        let eye = m(at(5), 7);
        d.set("eyes", [0, 1, 9, 5, 1, 3, 11][eye] as f64);
        if eye == 4 {
            d.set("mood", 4.0);
        }
        d.set("mouth", [0, 2, 5, 6, 9, 7, 8][m(at(6), 7)] as f64);
        d.set("glasses", [0, 1, 2, 5][m(at(7), 4)] as f64);
        d.set("beard", [0, 2, 6, 1][m(at(8), 4)] as f64);
        d.set("hat", [0, 1, 3, 4, 5][m(at(9), 5)] as f64);
        d.set_colour("hatCol", CLOTH[m(at(10), 10)]);
        d.set_colour("topCol", CLOTH[m(at(11), 10)]);
        d.set_colour("bgCol", BG[m(at(12), 11)]);
        d
    }
    /// a random character that looks put together: matching brows and beard, extras now and then
    pub fn random(seed: i32) -> Def {
        let mut r = crate::music::NetRandom::new(seed);
        let mut next = |n: usize| r.next(0, n as i32) as usize;
        let mut d = Def::default();
        let items: Vec<&Item> = all_items().collect();
        let mut rnd = crate::music::NetRandom::new(seed ^ 0x5bd1e995);
        for it in items {
            match it.kind {
                Kind::Part => d.set(it.key, next(it.names.len()) as f64),
                Kind::Colour => d.set_colour(it.key, it.palette[next(it.palette.len())]),
                Kind::Slider => d.set(it.key, it.def + (rnd.next_double() - 0.5) * (it.max - it.min) * 0.35),
            }
        }
        let n5 = next(5);
        d.set_colour("skin", SKIN[next(if n5 == 0 { 16 } else { 12 })]);
        let hc = d.c("hairCol").to_string();
        d.set_colour("browCol", &hc);
        d.set_colour("beardCol", &hc);
        for (k, of) in [("beard", 3), ("glasses", 3), ("hat", 2), ("neck", 3), ("back", 3), ("earrings", 3), ("extra", 2), ("pattern", 2), ("bgPattern", 2)] {
            if next(of) > 0 {
                d.set(k, 0.0);
            }
        }
        d.set("hairFlip", next(2) as f64);
        let mood = if next(3) == 0 { next(MOODS.len()) } else { 0 };
        d.set("mood", mood as f64);
        let e = if next(3) == 0 { 16 } else { 7 };
        d.set_colour("eyeCol", EYE[next(e)]);
        d.set_colour("lipCol", LIP[next(5)]);
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let d = Def::random(7);
        assert_eq!(Def::parse(&d.to_text()).to_text(), d.to_text());
        let old = Def::parse("0,1,1,0,0,0,0,0,0,0,0,0,0");
        assert_eq!(old.i("hair"), 2);
        assert!(Def::default().to_text().starts_with("v2|back=0;backCol=#f4a312;"));
    }
}
