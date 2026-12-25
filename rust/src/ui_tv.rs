// TV & Movies (TvApp.cs and the Tv*.cs around it): a streaming service's look over the launcher. "Who's watching?"
// first (the free profile and your IPTV logins), then a page of rows under a big preview of what's picked: For You,
// Movies, Shows, TV Live (categories down the left, channels beside them), a TV guide, search; a film's or series'
// page with its seasons and episodes; and the player, mpv drawing straight into the window, with its controls over the
// picture. Controller: d-pad moves, A picks, Y My list, X more, LB / RB sections, B back; the View button is full
// screen. Keys: arrows, Enter, Esc, F (My list), E (more), PageUp / PageDown (sections), S (search), F11.
use super::*;
use crate::app::Dir;
use crate::json;
use crate::mpv;
use crate::sound::{play, Sfx};
use crate::tv::{self, Acc, It, Item};
use crate::tv_free;
use crate::tv_rows::{self as rows, Row};
use crate::webimg::Images;
use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{Galley, Mesh, TextureHandle, TextureId};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const ACCENT: &str = "#FF3D1F";
const PAL8: [&str; 8] = ["#5b2a86", "#1b4f72", "#7b241c", "#145a32", "#784212", "#4a235a", "#1a5276", "#6e2c00"];
/// the built-in profile pictures: two colours and a symbol
const AVATARS: [(&str, &str, &str); 12] = [
    ("#FF6A2B", "#D7141E", "\u{E7FC}"),
    ("#3FB8A0", "#1B5F7A", "\u{E909}"),
    ("#8B6CFF", "#3B1E9E", "\u{E734}"),
    ("#FF5FA8", "#9E1E63", "\u{EB51}"),
    ("#3D9BF0", "#123A7A", "\u{E8D6}"),
    ("#F7C948", "#C4581A", "\u{E706}"),
    ("#34D17A", "#14532D", "\u{E80F}"),
    ("#22B8E6", "#0B3B5C", "\u{E714}"),
    ("#B36BFF", "#4C1D95", "\u{E945}"),
    ("#FF8A3D", "#7C2D12", "\u{E7C3}"),
    ("#7D8BA3", "#1E293B", "\u{E77B}"),
    ("#F25555", "#7F1D1D", "\u{E8B2}"),
];
/// the bar: the sections (as pills), then the round buttons on the right
const RAIL: [(&str, &str, &str); 10] = [
    ("home", "", "For You"),
    ("iptv-movies", "", "Movies"),
    ("iptv-series", "", "Shows"),
    ("iptv-live", "", "TV Live"),
    ("guide", "", "TV Guide"),
    ("langs", "\u{E774}", "Languages"),
    ("search", "\u{E721}", "Search"),
    ("full", "\u{E740}", "Full screen (F11)"),
    ("profiles", "", "Profiles"),
    ("close", "\u{E8BB}", "Back to Home"),
];
const SECTIONS: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Z {
    Profiles,
    Rail,
    Hero,
    Rows,
    Detail,
    Browse,
    Guide,
    Search,
    Player,
    Form,
}
struct RowS {
    r: Row,
    col: usize,
    x: f32,
}
struct Detail {
    it: It,
    from: Z,
    row: usize,
    btn: usize,
    season: usize,
    season_focus: usize,
    ep: usize,
    more: Vec<It>,
    ep_x: f32,
    placed: bool,
}
struct BrowseS {
    mode: String,
    title: String,
    gen: u64,
    data: Option<rows::Browse>,
    status: String,
    cat: usize,
    idx: usize,
    in_grid: bool,
    cat_y: f32,
    grid_y: f32,
    start_cat: Option<String>,
    from_rows: bool,
}
struct GuideS {
    gen: u64,
    chans: Vec<It>,
    guide: Option<std::sync::Arc<tv_free::Guide>>,
    status: String,
    idx: usize,
    y: f32,
}
struct SearchS {
    q: String,
    asked: String,
    changed: Instant,
    field: bool,
}
struct Play {
    it: It,
    list: Option<Vec<It>>,
    started: bool,
    loaded_at: Instant,
    saved_at: Instant,
    polled: Instant,
    tool: i32,
    awake_until: Instant,
    zap_to: Option<It>,
    zap_at: Instant,
    speed: f64,
    mini: Option<usize>,
    pos: f64,
    dur: f64,
    paused: bool,
    idle: bool,
    tex: Option<TextureId>,
    seeking: bool,
}
struct Form {
    id: String,
    free: bool,
    new: bool,
    name: String,
    kind: String,
    server: String,
    user: String,
    pass: String,
    url: String,
    avatar: String,
    status: String,
    idx: usize,
    picking: bool,
    pick: usize,
    busy: bool,
    focus: Option<usize>,
    from_profiles: bool,
}
#[derive(Clone)]
enum Ma {
    Lang(String),
    LangAll,
    Speed(f64),
    Prop(&'static str, String),
    SubFile,
    Fav(It),
    Watched(It, bool),
    Hide(It),
    Info(It),
    Pick(It),
    Sort(String),
    ShowHidden,
    Nothing,
}
struct Menu {
    title: String,
    items: Vec<(String, bool, Ma)>,
    idx: usize,
    y: f32,
}
enum Msg {
    Rows { gen: u64, res: Result<(Vec<Row>, Option<It>), String> },
    Browse { gen: u64, res: Result<rows::Browse, String> },
    Guide { gen: u64, chans: Vec<It>, res: Result<std::sync::Arc<tv_free::Guide>, String> },
    Search { q: String, rows: Vec<Row> },
    Changed,
    Resolved { url: String, real: Result<String, String> },
    NowNext { key: String, lines: Vec<String> },
    SignIn { ok: bool, msg: String, acc: Acc },
    MpvReady(Result<(), String>),
    Prof { id: String, res: Result<(), String> },
    Status(String),
}

pub struct Tv {
    pub acc: Option<Acc>,
    zone: Z,
    page: String,
    rail: usize,
    rows: Vec<RowS>,
    row: usize,
    hero_btn: usize,
    featured: Option<It>,
    focus: Option<It>,
    hero: Option<It>,
    focus_at: Instant,
    status: String,
    gen: u64,
    scroll: f32,
    detail: Option<Detail>,
    browse: Option<BrowseS>,
    guide: Option<GuideS>,
    search: Option<SearchS>,
    play: Option<Play>,
    form: Option<Form>,
    menu: Option<Menu>,
    prof_idx: i32,
    prof_last: i32,
    manage: bool,
    prof_wait: Option<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    imgs: Images,
    grads: HashMap<(u32, u32), TextureHandle>,
    resolved: HashMap<String, String>,
    now_next: HashMap<String, Vec<String>>,
    enriched: HashSet<String>,
    pending: Option<(It, Option<Vec<It>>)>,
    player: Option<mpv::Player>,
    dead: Vec<mpv::Player>,
    collection_from: Option<String>,
    person: String,
    show_hidden: bool,
    pub closing: bool,
    opened: Instant,
    wheel_at: Instant,
    mouse_nav: bool,
    last_mouse: Option<Pos2>,
    page_in: Instant,
}

// ---------- small pieces ----------
fn accent() -> Color32 {
    hex(ACCENT)
}
fn wa(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}
fn ba(a: u8) -> Color32 {
    Color32::from_black_alpha(a)
}
fn hash(s: &str) -> usize {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h as usize
}
fn ease(cur: &mut f32, to: f32, dt: f32, speed: f32) -> bool {
    let k = 1.0 - (-dt * speed).exp();
    let d = to - *cur;
    if d.abs() < 0.5 {
        *cur = to;
        return false;
    }
    *cur += d * k;
    true
}
fn job(s: &str, font: FontId, color: Color32, width: f32, rows: usize) -> LayoutJob {
    let mut j = LayoutJob::single_section(s.to_string(), TextFormat { font_id: font, color, ..Default::default() });
    j.wrap = TextWrapping { max_width: width.max(10.0), max_rows: rows, break_anywhere: rows == 1, overflow_character: Some('…') };
    j
}
fn line(p: &egui::Painter, pos: Pos2, s: &str, font: FontId, color: Color32, width: f32) -> Rect {
    let g = p.layout_job(job(s, font, color, width, 1));
    let r = Rect::from_min_size(pos, g.size());
    p.galley(pos, g, color);
    r
}
fn lines(p: &egui::Painter, pos: Pos2, s: &str, font: FontId, color: Color32, width: f32, rows: usize) -> Rect {
    let g = p.layout_job(job(s, font, color, width, rows));
    let r = Rect::from_min_size(pos, g.size());
    p.galley(pos, g, color);
    r
}
fn galley(p: &egui::Painter, s: &str, font: FontId, color: Color32, width: f32, rows: usize) -> std::sync::Arc<Galley> {
    p.layout_job(job(s, font, color, width, rows))
}
/// a picture filling a rectangle (cut to fit, like UniformToFill), with round corners
fn fill_uv(size: [usize; 2], r: Rect) -> Rect {
    let (iw, ih) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let (ia, ra) = (iw / ih, r.width() / r.height().max(1.0));
    if ia > ra {
        let w = ra / ia;
        Rect::from_min_max(Pos2::new(0.5 - w / 2.0, 0.0), Pos2::new(0.5 + w / 2.0, 1.0))
    } else {
        let h = ia / ra;
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, h))
    }
}
fn pic(p: &egui::Painter, r: Rect, tex: TextureId, size: [usize; 2], radius: u8, tint: Color32) {
    p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(radius), tint).with_texture(tex, fill_uv(size, r)));
}
/// a picture inside a rectangle, whole (Uniform)
fn pic_fit(p: &egui::Painter, r: Rect, tex: TextureId, size: [usize; 2], tint: Color32) -> Rect {
    let (iw, ih) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let k = (r.width() / iw).min(r.height() / ih);
    let fr = Rect::from_center_size(r.center(), Vec2::new(iw * k, ih * k));
    p.image(tex, fr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
    fr
}
fn vfade(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(m));
}
fn hfade(p: &egui::Painter, r: Rect, left: Color32, right: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), left);
    m.colored_vertex(r.right_top(), right);
    m.colored_vertex(r.left_bottom(), left);
    m.colored_vertex(r.right_bottom(), right);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(egui::Shape::mesh(m));
}
fn time_text(s: f64) -> String {
    let s = s.max(0.0) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
fn spaced(s: &str) -> String {
    s.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(" ")
}
fn genres2(it: &Item) -> Vec<String> {
    if it.kind == "service" {
        return vec![];
    }
    it.genre.split([',', '/', ';', '|']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && x.len() < 24).take(2).collect()
}
/// MOVIE · ADVENTURE · 2018 · 2h 29m   ★ 8.2
fn meta_parts(it: &Item, extra: Option<&str>, kind_too: bool) -> (Vec<String>, Option<f64>) {
    let mut parts = vec![];
    if kind_too {
        let kind = match it.kind.as_str() {
            "live" => Some("Live"),
            "series" => Some("Show"),
            "episode" => Some("Episode"),
            "service" => Some("Free to watch"),
            "movie" => Some("Movie"),
            "file" if it.episodes.is_none() => Some("Movie"),
            _ => None,
        };
        if let Some(k) = kind {
            parts.push(k.to_string());
        }
        parts.extend(genres2(it));
    }
    if !it.year.is_empty() {
        parts.push(it.year.clone());
    }
    if !it.duration.is_empty() {
        parts.push(it.duration.clone());
    }
    if let Some(e) = extra.filter(|e| !e.is_empty()) {
        parts.push(e.to_string());
    }
    let r = it.rating.parse::<f64>().ok().filter(|r| *r > 0.0);
    (parts, r)
}
fn draw_meta(p: &egui::Painter, pos: Pos2, parts: &[String], rating: Option<f64>, width: f32) -> f32 {
    let mut j = LayoutJob::default();
    let f = semi(14.5);
    for (i, s) in parts.iter().enumerate() {
        if i > 0 {
            j.append("   ·   ", 0.0, TextFormat { font_id: f.clone(), color: wa(0x59), ..Default::default() });
        }
        j.append(&spaced(&s.to_uppercase()), 0.0, TextFormat { font_id: f.clone(), color: wa(0xF2), ..Default::default() });
    }
    if let Some(r) = rating {
        j.append(&format!("{}★ {:.1}", if parts.is_empty() { "" } else { "      " }, r), 0.0, TextFormat { font_id: f.clone(), color: hex("#F5B50A"), ..Default::default() });
    }
    j.wrap = TextWrapping { max_width: width, max_rows: 2, break_anywhere: false, overflow_character: Some('…') };
    let g = p.layout_job(j);
    let h = g.size().y;
    p.galley(pos, g, Color32::WHITE);
    h
}
fn vlc() -> Option<std::path::PathBuf> {
    for v in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(pf) = std::env::var(v) {
            let f = std::path::Path::new(&pf).join("VideoLAN").join("VLC").join("vlc.exe");
            if f.exists() {
                return Some(f);
            }
        }
    }
    None
}
fn lang_name(l: &str) -> String {
    match l.to_lowercase().as_str() {
        "nl" | "nld" | "dut" => "Nederlands".into(),
        "en" | "eng" => "English".into(),
        "de" | "ger" | "deu" => "Deutsch".into(),
        "fr" | "fre" | "fra" => "Français".into(),
        "es" | "spa" => "Español".into(),
        "it" | "ita" => "Italiano".into(),
        "pt" | "por" => "Português".into(),
        "tr" | "tur" => "Türkçe".into(),
        "ar" | "ara" => "العربية".into(),
        "pl" | "pol" => "Polski".into(),
        "ru" | "rus" => "Русский".into(),
        "ja" | "jpn" => "日本語".into(),
        "" | "und" => String::new(),
        o => o.to_uppercase(),
    }
}
fn accounts() -> Vec<Acc> {
    tv::store().accounts.clone()
}
fn is_fav(it: &It) -> bool {
    let k = it.key();
    tv::store().is_fav(&k)
}
fn resume_at(it: &It) -> f64 {
    let i = it.r().clone();
    tv::store().resume_at(&i)
}
fn watched(it: &It) -> bool {
    let k = it.key();
    tv::mine().is_watched(&k)
}
fn progress_of(it: &It) -> Option<f64> {
    let k = it.key();
    let s = tv::store();
    let p = s.progress.get(&k)?.as_object();
    let (pos, dur) = (json::num(p, "Pos"), json::num(p, "Dur"));
    (dur > 0.0).then(|| (pos / dur).min(1.0))
}
/// the episode that's next: carry on where you were (or the one after it, once it's finished)
fn next_episode(series: &It) -> Option<It> {
    let eps = series.r().episodes.clone()?;
    if eps.is_empty() {
        return None;
    }
    let (mut last, mut when): (Option<usize>, String) = (None, String::new());
    {
        let s = tv::store();
        for (i, e) in eps.iter().enumerate() {
            let k = e.key();
            if let Some(w) = s.progress.get(&k).and_then(|p| json::str_(p.as_object(), "When")) {
                if w > when {
                    when = w;
                    last = Some(i);
                }
            }
        }
    }
    let Some(i) = last else { return Some(eps.iter().find(|e| !watched(e)).unwrap_or(&eps[0]).clone()) };
    if resume_at(&eps[i]) > 0.0 && !watched(&eps[i]) {
        return Some(eps[i].clone());
    }
    eps[i + 1..].iter().find(|e| !watched(e)).or(eps.get(i + 1)).or(eps.get(i)).cloned()
}
fn seasons_of(it: &It) -> Vec<i32> {
    let mut s: Vec<i32> = it.r().episodes.as_ref().map(|e| e.iter().map(|x| x.r().season).collect()).unwrap_or_default();
    s.sort();
    s.dedup();
    s
}
fn season_eps(it: &It, k: usize) -> Vec<It> {
    let s = seasons_of(it);
    let Some(want) = s.get(k.min(s.len().saturating_sub(1))).copied() else { return vec![] };
    it.r().episodes.as_ref().map(|e| e.iter().filter(|x| x.r().season == want).cloned().collect()).unwrap_or_default()
}

impl Tv {
    pub fn new() -> Tv {
        let (tx, rx) = channel();
        // tv.json and tv-prefs.json are read now (the first time)
        drop(tv::store());
        drop(tv::mine());
        let last = tv::mine().last_profile.clone();
        let accs = accounts();
        let prof_idx = accs.iter().position(|a| a.id() == last).map(|i| i as i32 + 1).unwrap_or(0);
        Tv {
            acc: None,
            zone: Z::Profiles,
            page: "home".into(),
            rail: 0,
            rows: vec![],
            row: 0,
            hero_btn: 0,
            featured: None,
            focus: None,
            hero: None,
            focus_at: Instant::now(),
            status: String::new(),
            gen: 0,
            scroll: 0.0,
            detail: None,
            browse: None,
            guide: None,
            search: None,
            play: None,
            form: None,
            menu: None,
            prof_idx,
            prof_last: prof_idx,
            manage: false,
            prof_wait: None,
            tx,
            rx,
            imgs: Images::new(),
            grads: HashMap::new(),
            resolved: HashMap::new(),
            now_next: HashMap::new(),
            enriched: HashSet::new(),
            pending: None,
            player: None,
            dead: vec![],
            collection_from: None,
            person: String::new(),
            show_hidden: false,
            closing: false,
            opened: Instant::now(),
            wheel_at: Instant::now(),
            mouse_nav: false,
            last_mouse: None,
            page_in: Instant::now(),
        }
    }
    fn spawn(&self, f: impl FnOnce(&Sender<Msg>) + Send + 'static) {
        let tx = self.tx.clone();
        std::thread::Builder::new().name("tv".into()).spawn(move || f(&tx)).ok();
    }
    fn grad(&mut self, ctx: &egui::Context, c1: Color32, c2: Color32) -> TextureId {
        let key = (u32::from_le_bytes(c1.to_array()), u32::from_le_bytes(c2.to_array()));
        self.grads
            .entry(key)
            .or_insert_with(|| {
                let m = mix(c1, c2, 0.5);
                let img = egui::ColorImage::from_rgba_unmultiplied([2, 2], &[c1.to_array(), m.to_array(), m.to_array(), c2.to_array()].concat());
                ctx.load_texture(format!("tvgrad-{:?}", key), img, egui::TextureOptions::LINEAR)
            })
            .id()
    }
    fn grad_rect(&mut self, ctx: &egui::Context, p: &egui::Painter, r: Rect, c1: Color32, c2: Color32, radius: u8) {
        let id = self.grad(ctx, c1, c2);
        p.add(egui::epaint::RectShape::filled(r, CornerRadius::same(radius), Color32::WHITE).with_texture(id, Rect::from_min_max(Pos2::new(0.25, 0.25), Pos2::new(0.75, 0.75))));
    }
    fn avatar(&mut self, ctx: &egui::Context, p: &egui::Painter, av: &str, center: Pos2, size: f32) {
        let r = Rect::from_center_size(center, Vec2::splat(size));
        let n = av.strip_prefix('a').filter(|s| s.len() <= 2).and_then(|s| s.parse::<usize>().ok());
        if n.is_none() && !av.is_empty() {
            if let Some(pc) = self.imgs.get(ctx, av, 320, 0) {
                let (id, sz) = (pc.tex.id(), pc.size);
                pic(p, r, id, sz, (size / 2.0) as u8, Color32::WHITE);
                return;
            }
        }
        let a = AVATARS[n.unwrap_or(0) % AVATARS.len()];
        self.grad_rect(ctx, p, r, hex(a.0), hex(a.1), (size / 2.0).min(255.0) as u8);
        p.circle_filled(r.center() + Vec2::new(-size * 0.2, -size * 0.3), size * 0.35, wa(22));
        p.text(r.center(), Align2::CENTER_CENTER, a.2, icon(size * 0.44), Color32::WHITE);
    }
    fn profile_avatar(&self) -> String {
        match &self.acc {
            Some(a) => {
                let av = a.r().avatar.clone();
                if av.is_empty() {
                    let i = accounts().iter().position(|x| x.same(a)).unwrap_or(0);
                    format!("a{}", (i + 1) % AVATARS.len())
                } else {
                    av
                }
            }
            None => tv::store().free_avatar.clone(),
        }
    }

    // ---------- the background work's answers ----------
    fn pump(&mut self, app: &mut App, ctx: &egui::Context) {
        self.imgs.pump(ctx);
        while let Ok(m) = self.rx.try_recv() {
            ctx.request_repaint();
            match m {
                Msg::Rows { gen, res } => {
                    if gen != self.gen {
                        continue;
                    }
                    match res {
                        Ok((rows, featured)) => {
                            self.status.clear();
                            self.set_rows(rows, featured);
                        }
                        Err(e) => {
                            self.status = format!("Couldn't load this: {}", e);
                            self.set_rows(vec![], None);
                        }
                    }
                }
                Msg::Browse { gen, res } => {
                    let Some(b) = self.browse.as_mut().filter(|b| b.gen == gen) else { continue };
                    match res {
                        Ok(d) => {
                            if d.groups.is_empty() || (d.groups.len() == 1 && d.groups[0].1.is_empty()) {
                                b.status = "Nothing here.".into();
                            } else {
                                b.status.clear();
                            }
                            b.cat = b.start_cat.as_ref().and_then(|s| d.groups.iter().position(|g| &g.0 == s)).unwrap_or(0);
                            if b.start_cat.is_some() && !d.groups.get(b.cat).map(|g| g.1.is_empty()).unwrap_or(true) {
                                b.in_grid = true;
                            }
                            b.data = Some(d);
                        }
                        Err(e) => b.status = format!("Couldn't load the channels: {}", e),
                    }
                }
                Msg::Guide { gen, chans, res } => {
                    let Some(g) = self.guide.as_mut().filter(|g| g.gen == gen) else { continue };
                    g.chans = chans;
                    match res {
                        Ok(gd) => {
                            g.guide = Some(gd);
                            g.status.clear();
                        }
                        Err(e) => g.status = format!("No TV guide right now: {}", e),
                    }
                    if g.chans.is_empty() {
                        g.status = "No channels here.".into();
                    }
                }
                Msg::Search { q, rows } => {
                    if self.page == "search" && self.search.as_ref().map(|s| s.asked == q).unwrap_or(false) {
                        self.status = if rows.is_empty() { format!("Nothing found for \"{}\".", q) } else { String::new() };
                        let keep = self.zone;
                        self.set_rows(rows, None);
                        self.zone = keep;
                    }
                }
                Msg::Changed => {}
                Msg::Resolved { url, real } => match real {
                    Ok(u) => {
                        self.resolved.insert(url, u);
                        app.set_step("", app.pal.teal());
                        if let Some((it, list)) = self.pending.take() {
                            self.play(app, it, list);
                        }
                    }
                    Err(e) => {
                        let t = self.pending.take().map(|p| p.0.r().title.clone()).unwrap_or_default();
                        app.set_step(format!("TV: {} couldn't be played: {}", t, e), app.pal.red());
                    }
                },
                Msg::NowNext { key, lines } => {
                    self.now_next.insert(key, lines);
                }
                Msg::SignIn { ok, msg, acc } => self.signed_in(app, ok, msg, acc),
                Msg::MpvReady(r) => match r {
                    Ok(()) => {
                        app.set_step("TV: the video player is ready.", app.pal.teal());
                        if let Some((it, list)) = self.pending.take() {
                            self.play(app, it, list);
                        }
                    }
                    Err(e) => {
                        let it = self.pending.take();
                        if !it.map(|p| self.vlc(app, &p.0)).unwrap_or(false) {
                            app.set_step(format!("TV: the video player couldn't be fetched: {}", e), app.pal.red());
                        }
                    }
                },
                Msg::Prof { id, res } => {
                    if self.prof_wait.as_deref() != Some(id.as_str()) {
                        continue;
                    }
                    self.prof_wait = None;
                    if let Err(e) = res {
                        app.set_step(format!("TV: {}", e), app.pal.red());
                    }
                    let start = tv::mine().start_pages.get(&id).cloned().unwrap_or_else(|| "home".into());
                    self.show_page(app, &start);
                }
                Msg::Status(s) => {
                    if !s.is_empty() && self.rows.is_empty() {
                        self.status = s;
                    }
                }
            }
        }
    }

    // ---------- the sections ----------
    fn rail_shown(&self, i: usize) -> bool {
        match RAIL[i].0 {
            "langs" => self.acc.is_some(),
            _ => true,
        }
    }
    fn show_page(&mut self, app: &mut App, id: &str) {
        match id {
            "close" => {
                self.close(app);
                return;
            }
            "full" => {
                app.toggle_fullscreen(&app_ctx(app));
                return;
            }
            "search" => {
                self.open_search();
                return;
            }
            "langs" => {
                self.open_langs();
                return;
            }
            "profiles" => {
                self.open_profiles();
                return;
            }
            _ => {}
        }
        self.imgs.forget_waiting();
        // the page's own zone comes when its rows do; the bar meanwhile
        self.zone = Z::Rail;
        self.browse = None;
        self.guide = None;
        self.search = None;
        self.detail = None;
        self.menu = None;
        self.featured = None;
        self.page = id.to_string();
        self.gen += 1;
        self.rows.clear();
        self.row = 0;
        self.scroll = 0.0;
        self.status.clear();
        self.page_in = Instant::now();
        if let Some(ri) = RAIL.iter().position(|r| r.0 == id) {
            self.rail = ri;
        }
        if id == "guide" {
            self.open_guide();
            return;
        }
        if id == "iptv-live" {
            self.open_browse("live", None, false);
            return;
        }
        let gen = self.gen;
        let acc = self.acc.clone();
        let free_loaded = tv_free::catalogue().loaded;
        self.status = match (id, &acc) {
            (_, Some(a)) => format!("Loading {}...", a.r().name),
            ("library", None) => format!("Looking through your video folders ({})...", tv::library_folders().iter().map(|f| f.to_string_lossy().to_string()).collect::<Vec<_>>().join(", ")),
            _ if !free_loaded => "Getting the free films and series (the first time takes about a minute)...".into(),
            _ => "Loading...".into(),
        };
        let id2 = id.to_string();
        self.spawn(move |tx| {
            let tx2 = tx.clone();
            let say = move |s: &str| {
                let _ = tx2.send(Msg::Status(s.to_string()));
            };
            let res: Result<(Vec<Row>, Option<It>), String> = match (id2.as_str(), &acc) {
                ("home", Some(a)) => rows::provider_home(a),
                ("home", None) => Ok(rows::free_home(&say)),
                ("library", _) => Ok((rows::library_rows(), None)),
                ("accounts", _) => Ok((account_rows(), None)),
                ("iptv-movies", None) => Ok(rows::free_movies(&say)),
                ("iptv-series", None) => Ok(rows::free_shows(&say)),
                ("iptv-live", None) | ("live", _) => Ok((rows::free_live(), None)),
                (p, Some(a)) if p.starts_with("iptv") => rows::iptv_rows(a, p),
                _ => Ok((vec![], None)),
            };
            let _ = tx.send(Msg::Rows { gen, res });
        });
    }
    fn set_rows(&mut self, rows: Vec<Row>, featured: Option<It>) {
        self.rows = rows
            .into_iter()
            .filter_map(|mut r| {
                r.items.retain(|x| rows::allowed(&x.r()));
                (!r.items.is_empty()).then_some(RowS { r, col: 0, x: 0.0 })
            })
            .collect();
        self.row = 0;
        self.hero_btn = 0;
        if self.zone != Z::Rail || !self.rows.is_empty() {
            self.zone = if self.rows.is_empty() { Z::Rail } else { Z::Hero };
        }
        self.featured = featured;
        self.focus = self.featured.clone().or_else(|| self.rows.first().map(|r| r.r.items[0].clone()));
        self.hero = self.focus.clone();
        if self.rows.is_empty() && self.status.is_empty() && self.page != "search" {
            self.status = "Nothing here.".into();
        }
    }
    fn focus_tile(&mut self, row: usize, col: usize) {
        if row >= self.rows.len() {
            return;
        }
        let n = self.rows[row].r.items.len();
        if n == 0 {
            return;
        }
        let col = col.min(n - 1);
        let moved = row != self.row || col != self.rows[row].col || self.zone != Z::Rows;
        self.row = row;
        self.rows[row].col = col;
        self.zone = Z::Rows;
        self.focus = Some(self.rows[row].r.items[col].clone());
        self.focus_at = Instant::now();
        play(if moved { Sfx::Move } else { Sfx::Bump });
    }
    fn to_rail(&mut self) {
        self.zone = Z::Rail;
        if let Some(ri) = RAIL.iter().position(|r| r.0 == self.page) {
            self.rail = ri;
        }
        play(Sfx::Move);
    }
    pub fn close(&mut self, _app: &mut App) {
        if self.play.is_some() {
            self.stop();
        }
        self.closing = true;
        play(Sfx::Back);
    }

    // ---------- profiles ----------
    fn open_profiles(&mut self) {
        self.zone = Z::Profiles;
        self.manage = false;
        self.menu = None;
        self.prof_idx = match &self.acc {
            None => 0,
            Some(a) => accounts().iter().position(|x| x.same(a)).map(|i| i as i32 + 1).unwrap_or(0),
        };
    }
    fn profile_act(&mut self, app: &mut App, i: usize, edit: bool) {
        if self.prof_wait.is_some() {
            return;
        }
        let accs = accounts();
        if i == accs.len() + 1 {
            play(Sfx::Select);
            self.open_form(None, false, true);
            return;
        }
        let a = if i == 0 { None } else { accs.get(i - 1).cloned() };
        if edit || self.manage {
            play(Sfx::Select);
            self.open_form(a, i == 0, true);
            return;
        }
        play(Sfx::Launch);
        self.acc = a.clone();
        let id = tv::profile_id(a.as_ref());
        {
            let mut m = tv::mine();
            if m.last_profile != id {
                m.last_profile = id.clone();
                m.save();
            }
        }
        // everything is loaded here, with the pill, before the profile opens
        self.prof_wait = Some(id.clone());
        let _ = app;
        self.spawn(move |tx| {
            let res = match &a {
                Some(a) => {
                    if a.r().loaded {
                        Ok(())
                    } else {
                        tv::load_account(a)
                    }
                }
                None => {
                    tv_free::load(&|_| {});
                    Ok(())
                }
            };
            let _ = tx.send(Msg::Prof { id, res });
        });
    }

    // ---------- a login or the free profile: name, picture, the login itself ----------
    fn open_form(&mut self, a: Option<Acc>, free: bool, from_profiles: bool) {
        let n = accounts().len();
        let f = if free {
            let s = tv::store();
            Form { id: "free".into(), free: true, new: false, name: s.free_name.clone(), kind: String::new(), server: String::new(), user: String::new(), pass: String::new(), url: String::new(), avatar: s.free_avatar.clone(), status: String::new(), idx: 0, picking: false, pick: 0, busy: false, focus: None, from_profiles }
        } else if let Some(a) = a {
            let r = a.r();
            Form { id: r.id.clone(), free: false, new: false, name: r.name.clone(), kind: if r.kind.is_empty() { "xtream".into() } else { r.kind.clone() }, server: r.server.clone(), user: r.user.clone(), pass: r.pass.clone(), url: r.url.clone(), avatar: r.avatar.clone(), status: r.status.clone(), idx: 0, picking: false, pick: 0, busy: false, focus: None, from_profiles }
        } else {
            Form {
                id: format!("acc{}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0) / 100 + 621355968000000000),
                free: false,
                new: true,
                name: "My IPTV".into(),
                kind: "xtream".into(),
                server: String::new(),
                user: String::new(),
                pass: String::new(),
                url: String::new(),
                avatar: format!("a{}", (n + 1) % AVATARS.len()),
                status: String::new(),
                idx: 0,
                picking: false,
                pick: 0,
                busy: false,
                focus: None,
                from_profiles,
            }
        };
        self.form = Some(f);
        self.zone = Z::Form;
    }
    /// the form's rows: (what, label)
    fn form_rows(f: &Form) -> Vec<(&'static str, String)> {
        let mut v = vec![("name", "Name".to_string()), ("picture", "Profile picture".to_string())];
        if !f.free {
            v.push(("start", "Starts on".into()));
            v.push(("kind", format!("Kind: {}", if f.kind == "m3u" { "Playlist link (M3U)" } else { "Xtream login" })));
            if f.kind == "m3u" {
                v.push(("url", "Playlist link".into()));
            } else {
                v.push(("server", "Server address".into()));
                v.push(("user", "Username".into()));
                v.push(("pass", "Password".into()));
            }
            v.push(("save", "Save and sign in".into()));
            if !f.new {
                v.push(("remove", "Remove this login".into()));
            }
        } else {
            v.push(("start", "Starts on".into()));
            v.push(("save", "Save".into()));
        }
        v.push(("back", "Back".into()));
        v
    }
    fn form_act(&mut self, app: &mut App, what: &str) {
        let Some(f) = self.form.as_mut() else { return };
        match what {
            "picture" => {
                f.picking = true;
                f.pick = f.avatar.strip_prefix('a').and_then(|s| s.parse().ok()).unwrap_or(0);
            }
            "kind" => f.kind = if f.kind == "m3u" { "xtream".into() } else { "m3u".into() },
            "start" => {
                let id = f.id.clone();
                let mut m = tv::mine();
                let cur = m.start_pages.get(&id).cloned().unwrap_or_else(|| "home".into());
                let order = ["home", "iptv-movies", "iptv-series", "iptv-live", "guide"];
                let i = order.iter().position(|x| *x == cur).unwrap_or(0);
                m.start_pages.insert(id, order[(i + 1) % order.len()].into());
                m.save();
            }
            "name" | "url" | "server" | "user" | "pass" => {
                let i = Self::form_rows(f).iter().position(|r| r.0 == what);
                f.focus = i;
            }
            "save" => self.save_form(app),
            "remove" => {
                let id = f.id.clone();
                {
                    let mut s = tv::store();
                    s.accounts.retain(|a| a.id() != id);
                    s.save();
                }
                if self.acc.as_ref().map(|a| a.id() == id).unwrap_or(false) {
                    self.acc = accounts().first().cloned();
                }
                self.leave_form();
            }
            "back" => self.leave_form(),
            _ => {}
        }
    }
    fn leave_form(&mut self) {
        let from = self.form.take().map(|f| f.from_profiles).unwrap_or(true);
        play(Sfx::Back);
        if from {
            self.zone = Z::Profiles;
            self.prof_idx = self.prof_idx.min(accounts().len() as i32 + 1);
        } else {
            self.zone = Z::Rail;
        }
    }
    fn save_form(&mut self, app: &mut App) {
        let Some(f) = self.form.as_mut() else { return };
        if f.free {
            {
                let mut s = tv::store();
                s.free_name = if f.name.trim().is_empty() { "Free TV".into() } else { f.name.trim().to_string() };
                s.free_avatar = if f.avatar.is_empty() { "a0".into() } else { f.avatar.clone() };
                s.save();
            }
            self.leave_form();
            return;
        }
        let ready = if f.kind == "m3u" { !f.url.is_empty() } else { !f.server.is_empty() && !f.user.is_empty() && !f.pass.is_empty() };
        if !ready {
            f.status = format!("Fill in {} first.", if f.kind == "m3u" { "the playlist link" } else { "the server, username and password" });
            return;
        }
        if !f.server.is_empty() && !f.server.contains("://") {
            f.server = format!("http://{}", f.server.trim());
        }
        // only the name or the picture changed: no need to sign in again
        if let Some(o) = accounts().into_iter().find(|a| a.id() == f.id) {
            let same = {
                let r = o.r();
                r.kind == f.kind && r.server == f.server && r.user == f.user && r.pass == f.pass && r.url == f.url
            };
            if same {
                {
                    let mut w = o.w();
                    w.name = f.name.clone();
                    w.avatar = f.avatar.clone();
                }
                tv::store().save();
                f.status = "✓  Nothing in the login changed.".into();
                return;
            }
        }
        f.status = "Signing in...".into();
        f.busy = true;
        let acc = Acc(std::sync::Arc::new(std::sync::RwLock::new(tv::Account {
            id: f.id.clone(),
            name: f.name.clone(),
            kind: f.kind.clone(),
            server: f.server.trim().to_string(),
            user: f.user.trim().to_string(),
            pass: f.pass.clone(),
            url: f.url.trim().to_string(),
            avatar: f.avatar.clone(),
            ..Default::default()
        })));
        let _ = app;
        self.spawn(move |tx| {
            let (ok, msg) = tv::sign_in(&acc);
            let _ = tx.send(Msg::SignIn { ok, msg, acc });
        });
    }
    fn signed_in(&mut self, app: &mut App, ok: bool, msg: String, acc: Acc) {
        let id = acc.id();
        if let Some(f) = self.form.as_mut().filter(|f| f.id == id) {
            f.busy = false;
            f.status = format!("{}  {}", if ok { "✓" } else { "✗" }, msg);
            if ok {
                f.new = false;
            }
        }
        if !ok {
            return;
        }
        acc.w().status = msg.clone();
        {
            let mut s = tv::store();
            match s.accounts.iter().position(|a| a.id() == id) {
                Some(i) => s.accounts[i] = acc.clone(),
                None => s.accounts.push(acc.clone()),
            }
            s.save();
        }
        app.set_step(format!("TV: signed in to {}. {}", acc.r().name, msg), app.pal.teal());
        let from = self.form.as_ref().map(|f| f.from_profiles).unwrap_or(true);
        if !from {
            self.form = None;
            self.acc = Some(acc);
            self.show_page(app, "iptv-live");
        }
    }

    // ---------- browsing by category (TvLive) ----------
    fn open_browse(&mut self, mode: &str, start_cat: Option<String>, from_rows: bool) {
        self.gen += 1;
        let gen = self.gen;
        let status = match mode {
            "world" => "Loading channels from all over the world (about 11,000, this takes a moment)...",
            "live" => "Loading the channels...",
            _ => "Loading...",
        };
        self.browse = Some(BrowseS { mode: mode.into(), title: String::new(), gen, data: None, status: status.into(), cat: 0, idx: 0, in_grid: false, cat_y: 0.0, grid_y: 0.0, start_cat, from_rows });
        self.zone = Z::Browse;
        let (acc, mode2, person, hidden) = (self.acc.clone(), mode.to_string(), self.person.clone(), self.show_hidden);
        self.spawn(move |tx| {
            let res = rows::browse(acc.as_ref(), &mode2, &person, hidden);
            let _ = tx.send(Msg::Browse { gen, res });
        });
    }
    fn reopen_browse(&mut self) {
        if let Some(b) = &self.browse {
            let (mode, cat, from) = (b.mode.clone(), b.data.as_ref().and_then(|d| d.groups.get(b.cat)).map(|g| g.0.clone()), b.from_rows);
            self.open_browse(&mode, cat, from);
        }
    }
    fn browse_list(&self) -> Vec<It> {
        self.browse.as_ref().and_then(|b| b.data.as_ref().and_then(|d| d.groups.get(b.cat)).map(|g| g.1.clone())).unwrap_or_default()
    }
    fn browse_chans(&self) -> bool {
        self.browse.as_ref().map(|b| b.mode == "live" || b.mode == "world").unwrap_or(false)
    }

    // ---------- the TV guide: now and next, per channel ----------
    fn open_guide(&mut self) {
        self.gen += 1;
        let gen = self.gen;
        self.guide = Some(GuideS { gen, chans: vec![], guide: None, status: "Loading the TV guide...".into(), idx: 0, y: 0.0 });
        self.zone = Z::Guide;
        let acc = self.acc.clone();
        self.spawn(move |tx| {
            let chans: Vec<It> = match &acc {
                Some(a) => {
                    if !a.r().loaded {
                        let _ = tv::load_account(a);
                    }
                    a.r().live.clone().unwrap_or_default()
                }
                None => rows::free_sources().into_iter().flat_map(|g| g.1).collect(),
            };
            let mut seen = HashSet::new();
            let chans: Vec<It> = chans.into_iter().filter(|c| rows::allowed(&c.r()) && seen.insert(c.r().url.clone())).collect();
            let res = tv_free::guide(acc.as_ref());
            // with a guide: the channels it knows first, My list's first of those
            let (mut known, mut rest): (Vec<It>, Vec<It>) = match &res {
                Ok(g) => chans.into_iter().partition(|c| tv_free::for_channel(g, &c.r()).is_some()),
                Err(_) => (chans, vec![]),
            };
            let favs: HashSet<String> = tv::store().favs.iter().cloned().collect();
            known.sort_by_key(|c| if favs.contains(&c.key()) { 0 } else { 1 });
            known.append(&mut rest);
            let _ = tx.send(Msg::Guide { gen, chans: known, res });
        });
    }

    // ---------- search ----------
    fn open_search(&mut self) {
        self.browse = None;
        self.guide = None;
        self.detail = None;
        self.page = "search".into();
        self.rows.clear();
        self.status = "Type what you're looking for: a film, a series, a channel or someone in it.".into();
        self.search = Some(SearchS { q: String::new(), asked: String::new(), changed: Instant::now(), field: true });
        self.zone = Z::Search;
        if let Some(ri) = RAIL.iter().position(|r| r.0 == "search") {
            self.rail = ri;
        }
        // the free films are there to search too
        if !tv_free::catalogue().loaded {
            self.spawn(|_| tv_free::load(&|_| {}));
        }
    }
    fn search_tick(&mut self) {
        let Some(s) = self.search.as_mut() else { return };
        let q = s.q.trim().to_string();
        if q == s.asked || s.changed.elapsed() < Duration::from_millis(350) {
            return;
        }
        s.asked = q.clone();
        if q.is_empty() {
            self.rows.clear();
            return;
        }
        self.status = "Searching...".into();
        let acc = self.acc.clone();
        self.spawn(move |tx| {
            let rows = rows::search(acc.as_ref(), &q);
            let _ = tx.send(Msg::Search { q, rows });
        });
    }

    // ---------- languages, for a provider's profile ----------
    fn open_langs(&mut self) {
        let Some(a) = self.acc.clone() else { return };
        let id = a.id();
        let on: Vec<String> = tv::mine().langs.get(&id).cloned().unwrap_or_default();
        let mut items = vec![("All languages".to_string(), on.is_empty(), Ma::LangAll)];
        for (code, n) in tv::langs(&a) {
            let name = tv::name_of_lang(&code);
            items.push((format!("{}  ({})", name, n), on.contains(&code), Ma::Lang(code)));
        }
        if items.len() == 1 {
            items.push(("The provider's names don't say their language".into(), false, Ma::Nothing));
        }
        self.menu = Some(Menu { title: "Languages".into(), items, idx: 0, y: 0.0 });
        play(Sfx::Open);
    }

    // ---------- an item's actions (X) ----------
    fn actions(&mut self, it: &It) {
        let (kind, title) = {
            let r = it.r();
            (r.kind.clone(), r.title.clone())
        };
        if matches!(kind.as_str(), "add" | "account" | "category" | "folder" | "addfolder") {
            play(Sfx::Bump);
            return;
        }
        let mut items = vec![(if kind == "series" { "Episodes".to_string() } else if kind == "live" { "Watch".into() } else { "Open".into() }, false, Ma::Pick(it.clone()))];
        items.push((if is_fav(it) { "Remove from My list".into() } else { "Add to My list".into() }, false, Ma::Fav(it.clone())));
        if kind != "live" {
            let w = watched(it);
            items.push((if w { "Mark as not watched".into() } else { "Mark as watched".into() }, false, Ma::Watched(it.clone(), !w)));
            items.push(("Info".into(), false, Ma::Info(it.clone())));
        } else {
            let hidden = {
                let k = it.key();
                tv::mine().hidden_items.contains(&k)
            };
            items.push((if hidden { "Show this channel again".into() } else { "Hide this channel".into() }, false, Ma::Hide(it.clone())));
        }
        if let Some(b) = &self.browse {
            if let Some(d) = &b.data {
                let sort = tv::mine().sort_of(&d.scope);
                items.push((format!("Sort: {}", tv::sort_name(&sort)), false, Ma::Sort(d.scope.clone())));
                items.push((if self.show_hidden { "Leave out hidden categories".into() } else { "Show hidden categories".into() }, false, Ma::ShowHidden));
            }
        }
        self.menu = Some(Menu { title, items, idx: 0, y: 0.0 });
        play(Sfx::Open);
    }
    fn menu_do(&mut self, app: &mut App, a: Ma) {
        match a {
            Ma::LangAll | Ma::Lang(_) => {
                let Some(acc) = self.acc.clone() else { return };
                let id = acc.id();
                {
                    let mut m = tv::mine();
                    let l = m.langs.entry(id).or_default();
                    match &a {
                        Ma::Lang(c) => {
                            if let Some(i) = l.iter().position(|x| x == c) {
                                l.remove(i);
                            } else {
                                l.push(c.clone());
                            }
                        }
                        _ => l.clear(),
                    }
                    m.save();
                }
                // the menu stays open to pick more; the page is made again
                let idx = self.menu.as_ref().map(|m| m.idx).unwrap_or(0);
                self.open_langs();
                if let Some(m) = self.menu.as_mut() {
                    m.idx = idx;
                }
                let page = self.page.clone();
                let menu = self.menu.take();
                self.show_page(app, &page);
                self.menu = menu;
                return;
            }
            Ma::Speed(v) => {
                if let (Some(pl), Some(p)) = (self.player.as_ref(), self.play.as_mut()) {
                    pl.set("speed", &format!("{}", v));
                    pl.command(&["show-text", &format!("Speed {}", if v == 1.0 { "Normal".into() } else { format!("{}×", v) }), "1500"]);
                    p.speed = v;
                }
            }
            Ma::Prop(prop, v) => {
                if let Some(pl) = self.player.as_ref() {
                    pl.set(prop, &v);
                    let what = if prop == "sid" { if v == "no" { "Subtitles off".to_string() } else { "Subtitles changed".into() } } else { "Audio changed".into() };
                    pl.command(&["show-text", &what, "1500"]);
                }
            }
            Ma::SubFile => {
                if let Some(f) = rfd::FileDialog::new().add_filter("Subtitles", &["srt", "ass", "ssa", "vtt", "sub"]).set_title("A subtitle file").pick_file() {
                    if let Some(pl) = self.player.as_ref() {
                        let fs = f.to_string_lossy().to_string();
                        pl.command(&["sub-add", &fs, "select"]);
                        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        pl.command(&["show-text", &format!("Subtitles: {}", name), "1800"]);
                    }
                }
            }
            Ma::Fav(it) => {
                tv::toggle_fav(&it);
                let t = it.r().title.clone();
                app.set_step(if is_fav(&it) { format!("{} is in My list.", t) } else { format!("{} is out of My list.", t) }, app.pal.teal());
            }
            Ma::Watched(it, on) => tv::set_watched(&it.r(), on),
            Ma::Hide(it) => {
                let k = it.key();
                {
                    let mut m = tv::mine();
                    if !m.hidden_items.remove(&k) {
                        m.hidden_items.insert(k);
                        m.remember(&it.r());
                    }
                    m.save();
                }
                self.reopen_browse();
            }
            Ma::Info(it) => self.open_detail(it),
            Ma::Pick(it) => self.pick(app, it, None),
            Ma::Sort(scope) => {
                {
                    let mut m = tv::mine();
                    let cur = m.sort_of(&scope);
                    m.sorts.insert(scope, tv::next_sort(&cur).into());
                    m.save();
                }
                self.reopen_browse();
            }
            Ma::ShowHidden => {
                self.show_hidden = !self.show_hidden;
                self.reopen_browse();
            }
            Ma::Nothing => {}
        }
    }

    // ---------- picking something ----------
    fn pick(&mut self, app: &mut App, it: It, list: Option<Vec<It>>) {
        let (kind, url, group, title) = {
            let r = it.r();
            (r.kind.clone(), r.url.clone(), r.group.clone(), r.title.clone())
        };
        play(Sfx::Select);
        match kind.as_str() {
            "service" => {
                let _ = std::process::Command::new("explorer").arg(&url).spawn();
            }
            "add" => self.open_form(None, false, false),
            "account" => {
                self.acc = it.r().account.clone();
                if let Some(a) = &self.acc {
                    app.set_step(format!("TV: using {}.", a.r().name), app.pal.teal());
                }
                self.show_page(app, "iptv-live");
            }
            "collection" => {
                let films = it.r().episodes.clone().unwrap_or_default();
                if self.page != "collection" {
                    self.collection_from = Some(self.page.clone());
                }
                self.page = "collection".into();
                self.gen += 1;
                self.set_rows(vec![rows::row(title, films, false)], None);
            }
            "category" => {
                let mode = if group.is_empty() { "movies".to_string() } else { group };
                self.open_browse(&mode, Some(title), true);
            }
            "folder" | "addfolder" => self.folder(app, &it),
            "live" => self.play(app, it, list),
            _ => self.open_detail(it),
        }
    }
    fn folder(&mut self, app: &mut App, it: &It) {
        let mut list: Vec<String> = tv::library_folders().iter().map(|f| f.to_string_lossy().to_string()).collect();
        let url = it.r().url.clone();
        if it.r().kind == "folder" {
            list.retain(|x| *x != url);
            app.set_step(format!("TV: your library doesn't look in {} any more.", url), app.pal.teal());
        } else if let Some(d) = rfd::FileDialog::new().set_title("A folder with your films and series").pick_folder() {
            let s = d.to_string_lossy().to_string();
            if !list.contains(&s) {
                list.push(s.clone());
                app.set_step(format!("TV: your library looks in {} too.", s), app.pal.teal());
            }
        } else {
            return;
        }
        crate::data::settings::set("TvFolders", &list.join(";"));
        crate::data::settings::save();
        rows::forget_library();
        self.show_page(app, "library");
    }

    // ---------- a film's or series' page ----------
    fn open_detail(&mut self, it: It) {
        let from = match &self.detail {
            Some(d) => d.from,
            None => self.zone,
        };
        let (kind, need_info, need_eps) = {
            let r = it.r();
            (r.kind.clone(), r.kind == "movie" && r.account.is_some() && r.plot.is_empty(), r.kind == "series" && r.episodes.is_none())
        };
        let more = if kind == "movie" { rows::similar(&it) } else { vec![] };
        self.detail = Some(Detail { it: it.clone(), from, row: 0, btn: 0, season: 0, season_focus: 0, ep: 0, more, ep_x: 0.0, placed: false });
        self.zone = Z::Detail;
        self.menu = None;
        play(Sfx::Open);
        self.enrich(&it);
        if need_info || need_eps {
            self.spawn(move |tx| {
                if need_info {
                    tv::movie_info(&it);
                } else {
                    tv::series_info(&it);
                }
                let _ = tx.send(Msg::Changed);
            });
        }
    }
    fn close_detail(&mut self) {
        let Some(d) = self.detail.take() else { return };
        play(Sfx::Back);
        self.zone = match d.from {
            Z::Hero | Z::Browse | Z::Guide | Z::Search => d.from,
            _ if self.rows.is_empty() && self.browse.is_some() => Z::Browse,
            _ => Z::Rows,
        };
    }
    /// Cinemeta's pictures, logo and story for a film or series, once per title
    fn enrich(&mut self, it: &It) {
        let (kind, key, has) = {
            let r = it.r();
            (r.kind.clone(), r.key(), !r.backdrop.is_empty() && !r.logo.is_empty())
        };
        if has || !matches!(kind.as_str(), "movie" | "series") || !self.enriched.insert(key) {
            return;
        }
        let it = it.clone();
        self.spawn(move |tx| {
            if crate::cinemeta::enrich(&it) {
                let _ = tx.send(Msg::Changed);
            }
        });
    }
    fn detail_buttons(d: &Detail) -> Vec<(&'static str, &'static str, String)> {
        let it = &d.it;
        let series = it.r().kind == "series";
        let mut v = vec![];
        if series {
            if let Some(n) = next_episode(it) {
                let (s, e) = (n.r().season, n.r().episode);
                v.push(("play", "\u{E768}", format!("{}   S{} E{}", if resume_at(&n) > 0.0 { "Resume" } else { "Play" }, s, e)));
            }
        } else {
            let at = resume_at(it);
            v.push(("play", "\u{E768}", if at > 0.0 { format!("Resume   {}", time_text(at)) } else if it.r().kind == "live" { "Watch".into() } else { "Play".into() }));
            if at > 0.0 {
                v.push(("restart", "\u{E72C}", String::new()));
            }
        }
        v.push(("fav", if is_fav(it) { "\u{E73E}" } else { "\u{E710}" }, String::new()));
        v.push(("more", "\u{E712}", String::new()));
        v.push(("back", "\u{E72B}", String::new()));
        v
    }
    fn detail_tip(what: &str, it: &It) -> String {
        match what {
            "restart" => "From the start".into(),
            "fav" => {
                if is_fav(it) {
                    "In My list (pick to take it out)".into()
                } else {
                    "Add to My list".into()
                }
            }
            "more" => "More: My list, watched".into(),
            "back" => "Back".into(),
            "play" => {
                let d = it.r().duration.clone();
                if d.is_empty() {
                    String::new()
                } else {
                    format!("Duration {}", d)
                }
            }
            _ => String::new(),
        }
    }
    fn detail_do(&mut self, app: &mut App, what: &str) {
        let Some(d) = &self.detail else { return };
        let it = d.it.clone();
        match what {
            "play" => {
                if it.r().kind == "series" {
                    if let Some(n) = next_episode(&it) {
                        let eps = it.r().episodes.clone();
                        self.play(app, n, eps);
                    }
                } else {
                    self.play(app, it, None);
                }
            }
            "restart" => {
                {
                    let k = it.key();
                    let mut s = tv::store();
                    s.progress.remove(&k);
                }
                self.play(app, it, None);
            }
            "fav" => tv::toggle_fav(&it),
            "more" => self.actions(&it),
            "back" => self.close_detail(),
            _ => {}
        }
    }

    // ---------- the player ----------
    fn url_of(&self, it: &It) -> String {
        let u = it.r().url.clone();
        self.resolved.get(&u).cloned().unwrap_or(u)
    }
    fn vlc(&self, app: &mut App, it: &It) -> bool {
        let Some(v) = vlc() else { return false };
        let at = resume_at(it);
        let mut c = std::process::Command::new(v);
        c.args(["--fullscreen", "--play-and-exit"]);
        if at > 0.0 {
            c.arg(format!("--start-time={}", at as i64));
        }
        c.arg(self.url_of(it));
        match c.spawn() {
            Ok(_) => {
                app.set_step(format!("TV: {} plays in VLC.", it.r().title), app.pal.teal());
                true
            }
            Err(_) => false,
        }
    }
    fn play(&mut self, app: &mut App, it: It, list: Option<Vec<It>>) {
        let (url, kind, title) = {
            let r = it.r();
            (r.url.clone(), r.kind.clone(), r.title.clone())
        };
        if url.is_empty() {
            return;
        }
        // a free film from the Internet Archive: its file is looked up first
        if url.starts_with("ia:") && !self.resolved.contains_key(&url) {
            app.set_step(format!("TV: getting {} from the Internet Archive...", title), app.pal.teal());
            self.pending = Some((it, list));
            self.spawn(move |tx| {
                let real = tv_free::resolve(&url);
                let _ = tx.send(Msg::Resolved { url, real });
            });
            return;
        }
        // the player is fetched the first time
        if !mpv::ready() {
            app.set_step("TV: getting the video player (about 30 MB, once)...", app.pal.teal());
            self.pending = Some((it, list));
            self.spawn(|tx| {
                let tx2 = tx.clone();
                let r = mpv::download(&move |t| {
                    let _ = tx2.send(Msg::Status(t.to_string()));
                });
                let _ = tx.send(Msg::MpvReady(r));
            });
            return;
        }
        if self.player.as_ref().map(|p| p.stuck(3.0)).unwrap_or(false) {
            mpv::note("the main player got stuck and was replaced");
            if let Some(p) = self.player.take() {
                self.dead.push(p);
            }
        }
        if self.player.is_none() {
            match mpv::Player::new() {
                Ok(p) => self.player = Some(p),
                Err(e) => {
                    if !self.vlc(app, &it) {
                        app.set_step(format!("TV: the player didn't start: {}", e), app.pal.red());
                    }
                    return;
                }
            }
        }
        if kind == "live" {
            let acc = self.acc.clone();
            tv::mine().add_last_live(&it.r(), acc.as_ref());
        }
        let at = resume_at(&it);
        let u = self.url_of(&it);
        if let Some(pl) = &self.player {
            if kind == "live" {
                pl.set("sid", "no");
            } else {
                pl.set("sid", "auto");
            }
            pl.set("speed", "1");
            pl.set("start", &if at > 0.0 { format!("{}", at as i64) } else { "none".into() });
            pl.command(&["loadfile", &u, "replace"]);
            pl.set("pause", "no");
            pl.command(&["show-text", &title, "2500"]);
        }
        let now = Instant::now();
        let tex = self.play.as_ref().and_then(|p| p.tex);
        self.play = Some(Play {
            it,
            list,
            started: false,
            loaded_at: now,
            saved_at: now,
            polled: now - Duration::from_secs(1),
            tool: -1,
            awake_until: now + Duration::from_secs(4),
            zap_to: None,
            zap_at: now,
            speed: 1.0,
            mini: None,
            pos: 0.0,
            dur: 0.0,
            paused: false,
            idle: true,
            tex,
            seeking: false,
        });
        self.menu = None;
        self.zone = Z::Player;
        play(Sfx::Launch);
    }
    fn step(&self, d: i32) -> Option<It> {
        let p = self.play.as_ref()?;
        let list = p.list.as_ref()?;
        let from = p.zap_to.as_ref().unwrap_or(&p.it).key();
        let i = list.iter().position(|x| x.key() == from)? as i32 + d;
        (i >= 0 && (i as usize) < list.len()).then(|| list[i as usize].clone())
    }
    fn stop(&mut self) {
        let Some(p) = self.play.take() else { return };
        let live = p.it.r().kind == "live";
        if let Some(pl) = &self.player {
            if p.started && !live {
                let (pos, dur) = (pl.num("time-pos"), pl.num("duration"));
                if pos > 0.0 && dur > 0.0 {
                    let i = p.it.r().clone();
                    tv::store().set_progress(&i, pos, dur);
                    if pos > dur * 0.95 {
                        tv::set_watched(&i, true);
                    }
                }
            }
            pl.command(&["stop"]);
        }
        tv::store().save();
        self.menu = None;
        play(Sfx::Back);
        self.zone = if self.detail.is_some() {
            Z::Detail
        } else if self.guide.is_some() {
            Z::Guide
        } else if self.browse.is_some() {
            Z::Browse
        } else if self.page == "search" {
            Z::Search
        } else if self.rows.is_empty() {
            Z::Rail
        } else {
            Z::Rows
        };
    }
    fn pause(&mut self) {
        let (Some(pl), Some(p)) = (self.player.as_ref(), self.play.as_mut()) else { return };
        let paused = !pl.paused();
        pl.set("pause", if paused { "yes" } else { "no" });
        pl.command(&["show-text", if paused { "⏸  Paused" } else { "▶  Playing" }, "1500"]);
        p.paused = paused;
        play(if paused { Sfx::ToggleOff } else { Sfx::ToggleOn });
    }
    fn seek(&mut self, s: i32) {
        let (Some(pl), Some(p)) = (self.player.as_ref(), self.play.as_ref()) else { return };
        if p.it.r().kind != "live" {
            pl.command(&["seek", &s.to_string(), "relative"]);
            pl.command(&["show-progress"]);
        }
    }
    fn zap(&mut self, d: i32) {
        let Some(to) = self.step(d) else {
            play(Sfx::Bump);
            return;
        };
        play(Sfx::Move);
        if let Some(pl) = &self.player {
            pl.command(&["show-text", &to.r().title, "1500"]);
        }
        if let Some(p) = self.play.as_mut() {
            p.zap_to = Some(to);
            p.zap_at = Instant::now();
        }
    }
    fn tools(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        let Some(p) = &self.play else { return vec![] };
        let live = p.it.r().kind == "live";
        let mut v = vec![("pause", if p.paused { "\u{E768}" } else { "\u{E769}" }, "")];
        if !live {
            v.push(("back10", "\u{ED3C}", "10"));
            v.push(("fwd10", "\u{ED3D}", "10"));
            v.push(("fwd30", "\u{ED3D}", "30"));
            if self.step(1).is_some() {
                v.push(("next", "\u{E893}", "Next episode"));
            }
        }
        v.push(("subs", "\u{E7F0}", "Subtitles"));
        v.push(("audio", "\u{E8D6}", "Audio"));
        if live {
            v.push(("chans", "\u{E8FD}", "Channels"));
        } else {
            v.push(("speed", "\u{EC4A}", "Speed"));
        }
        v
    }
    fn tool_do(&mut self, app: &mut App, what: &str) {
        match what {
            "pause" => self.pause(),
            "back10" => self.seek(-10),
            "fwd10" => self.seek(10),
            "fwd30" => self.seek(30),
            "next" => {
                if let Some(n) = self.step(1) {
                    let list = self.play.as_ref().and_then(|p| p.list.clone());
                    self.play(app, n, list);
                }
            }
            "subs" => self.tracks("sub"),
            "audio" => self.tracks("audio"),
            "speed" => self.tracks("speed"),
            "chans" => self.open_mini(),
            _ => {}
        }
    }
    fn open_mini(&mut self) {
        let Some(p) = self.play.as_mut() else { return };
        let Some(list) = &p.list else {
            play(Sfx::Bump);
            return;
        };
        let k = p.it.key();
        p.mini = Some(list.iter().position(|x| x.key() == k).unwrap_or(0));
        play(Sfx::Open);
    }
    /// the menus: subtitles, audio, speed
    fn tracks(&mut self, kind: &str) {
        let Some(pl) = self.player.as_ref() else { return };
        let mut items: Vec<(String, bool, Ma)> = vec![];
        let title;
        if kind == "speed" {
            title = "Speed";
            let cur = self.play.as_ref().map(|p| p.speed).unwrap_or(1.0);
            for v in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                items.push((if v == 1.0 { "Normal".into() } else { format!("{}×", v) }, (cur - v).abs() < 0.01, Ma::Speed(v)));
            }
        } else {
            title = if kind == "sub" { "Subtitles" } else { "Audio" };
            let prop = if kind == "sub" { "sid" } else { "aid" };
            let count = pl.num("track-list/count").max(0.0) as usize;
            let mut tracks = vec![];
            let mut any_sel = false;
            for i in 0..count {
                if pl.get(&format!("track-list/{}/type", i)).as_deref() != Some(kind) {
                    continue;
                }
                let g = |f: &str| pl.get(&format!("track-list/{}/{}", i, f)).unwrap_or_default();
                let (id, lang, t, sel, ext) = (g("id"), g("lang"), g("title"), g("selected") == "yes", g("external") == "yes");
                let mut name = lang_name(&lang);
                if !t.is_empty() && t != lang {
                    name = if name.is_empty() { t.clone() } else { format!("{}  –  {}", name, t) };
                }
                if name.is_empty() {
                    name = format!("{}{}", if kind == "sub" { "Subtitles " } else { "Track " }, id);
                }
                if ext {
                    name.push_str("  (file)");
                }
                any_sel |= sel;
                tracks.push((name, sel, Ma::Prop(prop, id)));
            }
            if kind == "sub" {
                items.push(("Off".into(), !any_sel, Ma::Prop("sid", "no".into())));
            }
            let none = tracks.is_empty();
            items.extend(tracks);
            if kind == "sub" {
                items.push(("Load a subtitle file...".into(), false, Ma::SubFile));
            }
            if none && kind == "audio" {
                items.push(("Only one audio track".into(), true, Ma::Nothing));
            }
        }
        let idx = items.iter().position(|x| x.1).unwrap_or(0);
        self.menu = Some(Menu { title: title.into(), items, idx, y: 0.0 });
        play(Sfx::Open);
    }
    /// twice a second: the time, saving where you are, the end, or that it can't be played
    fn play_tick(&mut self, app: &mut App) {
        // a channel zapped to is only loaded once you stop on it
        if let Some(p) = &self.play {
            if p.zap_to.is_some() && p.zap_at.elapsed() > Duration::from_millis(450) {
                let (to, list) = (p.zap_to.clone().unwrap(), p.list.clone());
                self.play(app, to, list);
                return;
            }
        }
        let Some(p) = self.play.as_mut() else { return };
        if p.polled.elapsed() < Duration::from_millis(500) {
            return;
        }
        p.polled = Instant::now();
        let Some(pl) = self.player.as_ref() else { return };
        if pl.stuck(8.0) {
            let (it, list) = (p.it.clone(), p.list.clone());
            if let Some(old) = self.player.take() {
                self.dead.push(old);
            }
            mpv::note("the main player got stuck and was replaced");
            self.play(app, it, list);
            return;
        }
        p.pos = pl.num("time-pos");
        p.dur = pl.num("duration");
        p.idle = pl.idle();
        p.paused = pl.paused();
        if p.pos > 0.5 && !p.started {
            p.started = true;
        }
        let live = p.it.r().kind == "live";
        if p.started && !live && p.dur > 0.0 && p.saved_at.elapsed() > Duration::from_secs(5) {
            let i = p.it.r().clone();
            tv::store().set_progress(&i, p.pos, p.dur);
            p.saved_at = Instant::now();
        }
        if p.idle && p.loaded_at.elapsed() > Duration::from_millis(1500) {
            let it = p.it.clone();
            if p.started {
                // the end: a series carries on with the next episode
                tv::set_watched(&it.r(), true);
                let ep = {
                    let r = it.r();
                    r.kind == "episode" || (r.kind == "file" && r.season > 0)
                };
                if ep {
                    if let Some(n) = self.step(1) {
                        let list = self.play.as_ref().and_then(|p| p.list.clone());
                        self.play(app, n, list);
                        return;
                    }
                }
                self.stop();
            } else {
                self.stop();
                let what = if it.r().kind == "live" { "This channel isn't on the air right now, or the provider doesn't let it play here." } else { "It couldn't be played. The link may have gone, or the provider is busy." };
                app.set_step(format!("TV: {}  {}", it.r().title, what), app.pal.red());
            }
        }
    }
}
fn account_rows() -> Vec<Row> {
    let mut items: Vec<It> = accounts()
        .into_iter()
        .map(|a| {
            let (id, name, plot) = {
                let r = a.r();
                (r.id.clone(), r.name.clone(), if r.kind == "m3u" { "Playlist link".to_string() } else { format!("Xtream login: {}", r.base()) })
            };
            It::new(Item { kind: "account".into(), id: Some(id), title: name, plot, account: Some(a), ..Default::default() })
        })
        .collect();
    items.push(It::new(Item { kind: "add".into(), title: "Add a login".into(), plot: "Your provider's Xtream login (server, username, password) or a playlist (M3U) link.".into(), ..Default::default() }));
    vec![rows::row("Your IPTV logins", items, true)]
}
fn app_ctx(_app: &App) -> egui::Context {
    CTX.with(|c| c.borrow().clone()).unwrap_or_default()
}
thread_local! {
    static CTX: std::cell::RefCell<Option<egui::Context>> = const { std::cell::RefCell::new(None) };
}

// ---------- the controller and the keyboard ----------
impl App {
    pub fn open_tv(&mut self) {
        if self.tv.is_none() {
            self.tv = Some(Tv::new());
        }
        play(Sfx::Launch);
    }
    pub fn tv_input(&mut self, mv: Option<Dir>, act: Option<&str>, ctx: &egui::Context) {
        let Some(mut tv) = self.tv.take() else { return };
        CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
        tv.input(self, mv, act);
        self.tv = Some(tv);
    }
}
impl Tv {
    fn input(&mut self, app: &mut App, mv: Option<Dir>, act: Option<&str>) {
        self.mouse_nav = false;
        let a = act.unwrap_or("");
        // the View button (two squares): full screen and back, anywhere but the player
        if (a == "view" || a == "full") && self.zone != Z::Player {
            app.toggle_fullscreen(&app_ctx(app));
            return;
        }
        if self.menu.is_some() {
            self.menu_input(app, mv, a);
            return;
        }
        match self.zone {
            Z::Profiles => self.profiles_input(app, mv, a),
            Z::Form => self.form_input(app, mv, a),
            Z::Player => self.player_input(app, mv, a),
            Z::Detail => self.detail_input(app, mv, a),
            _ => {
                if a == "lb" || a == "rb" {
                    let ids: Vec<usize> = (0..SECTIONS).filter(|i| self.rail_shown(*i)).collect();
                    let at = ids.iter().position(|i| RAIL[*i].0 == self.page).unwrap_or(0) as i32;
                    let to = (at + if a == "rb" { 1 } else { -1 }).rem_euclid(ids.len() as i32) as usize;
                    play(Sfx::Move);
                    self.show_page(app, RAIL[ids[to]].0);
                    return;
                }
                match self.zone {
                    Z::Rail => self.rail_input(app, mv, a),
                    Z::Browse => self.browse_input(app, mv, a),
                    Z::Guide => self.guide_input(app, mv, a),
                    Z::Search => self.search_input(app, mv, a),
                    Z::Hero => self.hero_input(app, mv, a),
                    _ => self.rows_input(app, mv, a),
                }
            }
        }
    }
    fn menu_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let Some(m) = self.menu.as_mut() else { return };
        match (mv, a) {
            (Some(Dir::Up), _) | (Some(Dir::Down), _) => {
                let j = m.idx as i32 + if mv == Some(Dir::Up) { -1 } else { 1 };
                if j >= 0 && (j as usize) < m.items.len() {
                    m.idx = j as usize;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (_, "a") => {
                let act = m.items.get(m.idx).map(|x| x.2.clone());
                let keep = m.title == "Languages";
                if !keep {
                    self.menu = None;
                }
                play(Sfx::Select);
                if let Some(x) = act {
                    self.menu_do(app, x);
                }
            }
            (_, "b") | (_, "x") => {
                self.menu = None;
                play(Sfx::Back);
            }
            _ => {}
        }
    }
    fn profiles_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let count = accounts().len() as i32 + 2;
        if a == "b" {
            if self.manage {
                self.manage = false;
                play(Sfx::Select);
            } else if self.prof_wait.is_some() {
                self.prof_wait = None;
            } else {
                self.close(app);
            }
            return;
        }
        if self.prof_idx < 0 {
            match (mv, a) {
                (Some(Dir::Up), _) => {
                    self.prof_idx = self.prof_last.min(count - 1);
                    play(Sfx::Move);
                }
                (_, "a") => {
                    self.manage = !self.manage;
                    play(Sfx::Select);
                }
                _ => play(Sfx::Bump),
            }
            return;
        }
        match (mv, a) {
            (Some(Dir::Left), _) | (Some(Dir::Right), _) => {
                let j = self.prof_idx + if mv == Some(Dir::Left) { -1 } else { 1 };
                if j < 0 || j >= count {
                    play(Sfx::Bump);
                } else {
                    self.prof_idx = j;
                    play(Sfx::Move);
                }
            }
            (Some(Dir::Down), _) => {
                self.prof_last = self.prof_idx;
                self.prof_idx = -1;
                play(Sfx::Move);
            }
            (_, "a") => self.profile_act(app, self.prof_idx as usize, false),
            (_, "x") => self.profile_act(app, self.prof_idx as usize, true),
            _ => {}
        }
    }
    fn form_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let Some(f) = self.form.as_mut() else { return };
        if f.picking {
            let n = AVATARS.len() + 1;
            match (mv, a) {
                (Some(Dir::Left), _) => f.pick = (f.pick + n - 1) % n,
                (Some(Dir::Right), _) => f.pick = (f.pick + 1) % n,
                (Some(Dir::Up), _) => f.pick = f.pick.saturating_sub(6),
                (Some(Dir::Down), _) => f.pick = (f.pick + 6).min(n - 1),
                (_, "a") => {
                    if f.pick < AVATARS.len() {
                        f.avatar = format!("a{}", f.pick);
                    } else if let Some(file) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "bmp", "gif"]).set_title("A profile picture").pick_file() {
                        let dir = crate::data::paths().root.join("tvavatars");
                        let _ = std::fs::create_dir_all(&dir);
                        let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
                        let to = dir.join(format!("{}-{}.{}", f.id, chrono::Utc::now().timestamp(), ext));
                        if std::fs::copy(&file, &to).is_ok() {
                            f.avatar = to.to_string_lossy().to_string();
                        }
                    }
                    f.picking = false;
                    play(Sfx::Select);
                    return;
                }
                (_, "b") => {
                    f.picking = false;
                    play(Sfx::Back);
                    return;
                }
                _ => return,
            }
            play(Sfx::Move);
            return;
        }
        let rows = Self::form_rows(f);
        match (mv, a) {
            (Some(Dir::Up), _) | (Some(Dir::Down), _) => {
                let j = f.idx as i32 + if mv == Some(Dir::Up) { -1 } else { 1 };
                if j >= 0 && (j as usize) < rows.len() {
                    f.idx = j as usize;
                    f.focus = None;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (_, "a") => {
                if f.busy {
                    return;
                }
                let what = rows[f.idx.min(rows.len() - 1)].0;
                play(Sfx::Select);
                self.form_act(app, what);
            }
            (_, "b") => self.leave_form(),
            _ => {}
        }
    }
    fn rail_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        match (mv, a) {
            (Some(Dir::Left), _) | (Some(Dir::Right), _) => {
                let mut k = self.rail as i32;
                loop {
                    k += if mv == Some(Dir::Left) { -1 } else { 1 };
                    if k < 0 || k as usize >= RAIL.len() || self.rail_shown(k as usize) {
                        break;
                    }
                }
                if k >= 0 && (k as usize) < RAIL.len() {
                    self.rail = k as usize;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (_, "a") => {
                play(Sfx::Select);
                let id = RAIL[self.rail].0;
                self.show_page(app, id);
            }
            (Some(Dir::Down), _) => {
                if self.guide.is_some() {
                    self.zone = Z::Guide;
                } else if self.browse.is_some() {
                    self.zone = Z::Browse;
                } else if self.page == "search" && self.search.is_some() {
                    self.zone = Z::Search;
                    if let Some(s) = self.search.as_mut() {
                        s.field = true;
                    }
                } else if !self.rows.is_empty() {
                    self.zone = Z::Hero;
                    self.hero_btn = 0;
                    self.hero = self.focus.clone();
                } else {
                    play(Sfx::Bump);
                    return;
                }
                play(Sfx::Move);
            }
            (_, "b") => self.close(app),
            _ => {}
        }
    }
    fn hero_buttons(&self) -> Vec<(&'static str, &'static str, String)> {
        let Some(it) = &self.hero else { return vec![] };
        let (kind, title) = {
            let r = it.r();
            (r.kind.clone(), r.title.clone())
        };
        match kind.as_str() {
            "add" => vec![("pick", "\u{E710}", "Add a login".into())],
            "account" => vec![("pick", "\u{E768}", "Use".into()), ("edit", "\u{E70F}", "Edit".into())],
            "category" => vec![("pick", "\u{E8FD}", format!("Browse {}", title))],
            "collection" => vec![("pick", "\u{E8FD}", "Open the collection".into())],
            "service" => vec![("pick", "\u{E8A7}", format!("Open {}", title))],
            "folder" => vec![("pick", "\u{E74D}", "Stop looking here".into())],
            "addfolder" => vec![("pick", "\u{E710}", "Add a folder".into())],
            k => {
                let at = resume_at(it);
                let mut v = vec![("pick", "\u{E768}", if k == "series" { "Episodes".into() } else if at > 0.0 { "Resume".into() } else if k == "live" { "Watch".into() } else { "Play".into() })];
                if k != "live" {
                    v.push(("info", "\u{E946}", "Info".into()));
                }
                v.push(("fav", if is_fav(it) { "\u{E73E}" } else { "\u{E710}" }, "My list".into()));
                v
            }
        }
    }
    fn hero_do(&mut self, app: &mut App, what: &str) {
        let Some(it) = self.hero.clone() else { return };
        match what {
            "pick" => {
                let list = self.rows.get(self.row).map(|r| r.r.items.clone());
                self.pick(app, it, list);
            }
            "edit" => {
                let a = it.r().account.clone();
                self.open_form(a, false, false);
            }
            "info" => self.open_detail(it),
            "fav" => {
                tv::toggle_fav(&it);
                play(Sfx::Select);
            }
            _ => {}
        }
    }
    fn hero_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let n = self.hero_buttons().len();
        match (mv, a) {
            (Some(Dir::Left), _) => {
                if self.hero_btn > 0 {
                    self.hero_btn -= 1;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Right), _) => {
                if self.hero_btn + 1 < n {
                    self.hero_btn += 1;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Down), _) => {
                if !self.rows.is_empty() {
                    let c = self.rows[0].col;
                    self.focus_tile(0, c);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Up), _) | (_, "b") => self.to_rail(),
            (_, "a") => {
                if let Some(b) = self.hero_buttons().get(self.hero_btn) {
                    let w = b.0;
                    self.hero_do(app, w);
                }
            }
            _ => {}
        }
    }
    fn rows_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        if self.rows.is_empty() {
            self.to_rail();
            return;
        }
        let r = self.row.min(self.rows.len() - 1);
        let col = self.rows[r].col;
        match (mv, a) {
            (Some(Dir::Left), _) => {
                if col > 0 {
                    self.focus_tile(r, col - 1);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Right), _) => self.focus_tile(r, col + 1),
            (Some(Dir::Down), _) => {
                if r + 1 < self.rows.len() {
                    let c = self.rows[r + 1].col;
                    self.focus_tile(r + 1, c);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Up), _) => {
                if r > 0 {
                    let c = self.rows[r - 1].col;
                    self.focus_tile(r - 1, c);
                } else if self.page == "search" {
                    self.zone = Z::Search;
                    if let Some(s) = self.search.as_mut() {
                        s.field = true;
                    }
                    play(Sfx::Move);
                } else {
                    self.zone = Z::Hero;
                    self.hero_btn = 0;
                    self.hero = self.focus.clone();
                    play(Sfx::Move);
                }
            }
            (_, "a") => {
                let it = self.rows[r].r.items[col].clone();
                let list = Some(self.rows[r].r.items.clone());
                self.pick(app, it, list);
            }
            (_, "x") => {
                let it = self.rows[r].r.items[col].clone();
                self.actions(&it);
            }
            (_, "y") => {
                let it = self.rows[r].r.items[col].clone();
                if !matches!(it.r().kind.as_str(), "add" | "account" | "category" | "folder" | "addfolder") {
                    self.menu_do(app, Ma::Fav(it));
                    play(Sfx::Select);
                }
            }
            (_, "b") => {
                if self.page == "collection" {
                    let to = self.collection_from.clone().unwrap_or_else(|| "home".into());
                    self.show_page(app, &to);
                } else if self.page == "search" {
                    self.zone = Z::Search;
                    play(Sfx::Back);
                } else {
                    self.to_rail();
                }
            }
            _ => {}
        }
    }
    fn browse_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let list = self.browse_list();
        let chans = self.browse_chans();
        let cols = BROWSE_COLS.with(|c| c.get()).max(1);
        let Some(b) = self.browse.as_mut() else { return };
        let ncat = b.data.as_ref().map(|d| d.groups.len()).unwrap_or(0);
        if !b.in_grid {
            match (mv, a) {
                (Some(Dir::Up), _) | (Some(Dir::Down), _) => {
                    let j = b.cat as i32 + if mv == Some(Dir::Up) { -1 } else { 1 };
                    if j >= 0 && (j as usize) < ncat {
                        b.cat = j as usize;
                        b.idx = 0;
                        b.grid_y = 0.0;
                        play(Sfx::Move);
                    } else if j < 0 {
                        self.to_rail();
                    } else {
                        play(Sfx::Bump);
                    }
                }
                (Some(Dir::Right), _) | (_, "a") => {
                    if list.is_empty() {
                        play(Sfx::Bump);
                    } else {
                        b.in_grid = true;
                        b.idx = b.idx.min(list.len() - 1);
                        play(Sfx::Move);
                    }
                }
                (_, "b") => {
                    if b.from_rows {
                        self.browse = None;
                        self.zone = if self.rows.is_empty() { Z::Rail } else { Z::Rows };
                        play(Sfx::Back);
                    } else {
                        self.to_rail();
                    }
                }
                _ => {}
            }
            return;
        }
        let n = list.len();
        match (mv, a) {
            (Some(Dir::Left), _) => {
                if b.idx % cols == 0 {
                    b.in_grid = false;
                } else {
                    b.idx -= 1;
                }
                play(Sfx::Move);
            }
            (Some(Dir::Right), _) => {
                if b.idx + 1 < n && (b.idx + 1) % cols != 0 {
                    b.idx += 1;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Up), _) => {
                if b.idx >= cols {
                    b.idx -= cols;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Down), _) => {
                if b.idx + cols < n {
                    b.idx += cols;
                    play(Sfx::Move);
                } else if b.idx / cols < (n.saturating_sub(1)) / cols {
                    b.idx = n - 1;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (_, "b") => {
                b.in_grid = false;
                play(Sfx::Back);
            }
            (_, "a") => {
                if let Some(it) = list.get(b.idx).cloned() {
                    if chans {
                        self.play(app, it, Some(list));
                    } else {
                        self.pick(app, it, Some(list));
                    }
                }
            }
            (_, "x") => {
                if let Some(it) = list.get(b.idx).cloned() {
                    self.actions(&it);
                }
            }
            (_, "y") => {
                if let Some(it) = list.get(b.idx).cloned() {
                    self.menu_do(app, Ma::Fav(it));
                    play(Sfx::Select);
                }
            }
            _ => {}
        }
    }
    fn guide_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let Some(g) = self.guide.as_mut() else { return };
        let n = g.chans.len();
        match (mv, a) {
            (Some(Dir::Up), _) => {
                if g.idx > 0 {
                    g.idx -= 1;
                    play(Sfx::Move);
                } else {
                    self.to_rail();
                }
            }
            (Some(Dir::Down), _) => {
                if g.idx + 1 < n {
                    g.idx += 1;
                    play(Sfx::Move);
                } else {
                    play(Sfx::Bump);
                }
            }
            (_, "a") => {
                if let Some(c) = g.chans.get(g.idx).cloned() {
                    let list = g.chans.clone();
                    self.play(app, c, Some(list));
                }
            }
            (_, "x") => {
                if let Some(c) = g.chans.get(g.idx).cloned() {
                    self.actions(&c);
                }
            }
            (_, "y") => {
                if let Some(c) = g.chans.get(g.idx).cloned() {
                    self.menu_do(app, Ma::Fav(c));
                    play(Sfx::Select);
                }
            }
            (_, "b") => self.to_rail(),
            _ => {}
        }
    }
    fn search_input(&mut self, _app: &mut App, mv: Option<Dir>, a: &str) {
        match (mv, a) {
            (Some(Dir::Down), _) => {
                if !self.rows.is_empty() {
                    if let Some(s) = self.search.as_mut() {
                        s.field = false;
                    }
                    let c = self.rows[0].col;
                    self.focus_tile(0, c);
                } else {
                    play(Sfx::Bump);
                }
            }
            (Some(Dir::Up), _) | (_, "b") => {
                if let Some(s) = self.search.as_mut() {
                    s.field = false;
                }
                self.to_rail();
            }
            (_, "a") => {
                if let Some(s) = self.search.as_mut() {
                    s.field = true;
                }
            }
            _ => {}
        }
    }
    fn detail_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let Some(d) = self.detail.as_mut() else { return };
        let series = d.it.r().kind == "series";
        let nseasons = if series { seasons_of(&d.it).len() } else { 0 };
        let neps = if series { season_eps(&d.it, d.season).len() } else { d.more.len() };
        let nbtn = Self::detail_buttons(d).len();
        if a == "b" {
            self.close_detail();
            return;
        }
        match mv {
            Some(Dir::Up) | Some(Dir::Down) => {
                let down = mv == Some(Dir::Down);
                let mut want = d.row as i32 + if down { 1 } else { -1 };
                if want == 1 && nseasons == 0 {
                    want += if down { 1 } else { -1 };
                }
                if want == 2 && neps == 0 {
                    want = -1;
                }
                if !(0..=2).contains(&want) {
                    play(Sfx::Bump);
                    return;
                }
                d.row = want as usize;
                if want == 1 {
                    d.season_focus = d.season;
                }
                play(Sfx::Move);
                return;
            }
            Some(Dir::Left) | Some(Dir::Right) => {
                let dx: i32 = if mv == Some(Dir::Left) { -1 } else { 1 };
                let (cur, n) = match d.row {
                    0 => (&mut d.btn, nbtn),
                    1 => (&mut d.season_focus, nseasons),
                    _ => (&mut d.ep, neps),
                };
                let j = (*cur as i32 + dx).clamp(0, n.saturating_sub(1) as i32) as usize;
                play(if j != *cur { Sfx::Move } else { Sfx::Bump });
                *cur = j;
                return;
            }
            None => {}
        }
        match a {
            "a" => match d.row {
                0 => {
                    let b = Self::detail_buttons(d);
                    if let Some(x) = b.get(d.btn) {
                        let w = x.0;
                        play(Sfx::Select);
                        self.detail_do(app, w);
                    }
                }
                1 => {
                    d.season = d.season_focus;
                    d.ep = 0;
                    d.ep_x = 0.0;
                    play(Sfx::Select);
                }
                _ => {
                    if series {
                        let eps = season_eps(&d.it, d.season);
                        let all = d.it.r().episodes.clone();
                        if let Some(e) = eps.get(d.ep).cloned() {
                            self.play(app, e, all);
                        }
                    } else if let Some(m) = d.more.get(d.ep).cloned() {
                        play(Sfx::Select);
                        self.open_detail(m);
                    }
                }
            },
            "x" => {
                let it = d.it.clone();
                self.actions(&it);
            }
            "y" => {
                let it = d.it.clone();
                tv::toggle_fav(&it);
                play(Sfx::Select);
            }
            _ => {}
        }
    }
    fn player_input(&mut self, app: &mut App, mv: Option<Dir>, a: &str) {
        let live = self.play.as_ref().map(|p| p.it.r().kind == "live").unwrap_or(false);
        let tools = self.tools();
        let Some(p) = self.play.as_mut() else {
            self.zone = Z::Rows;
            return;
        };
        let was_up = p.awake_until > Instant::now() || p.paused;
        p.awake_until = Instant::now() + Duration::from_secs(4);
        // LT / RT: the volume, 5 a press, shown on the picture
        if a == "lt" || a == "rt" {
            if let Some(pl) = &self.player {
                let v = pl.num("volume");
                let nv = if a == "rt" { (v + 5.0).min(130.0) } else { (v - 5.0).max(0.0) };
                pl.set("volume", &format!("{}", nv.round()));
                pl.command(&["show-text", &format!("Volume {}%", nv.round()), "1200"]);
            }
            return;
        }
        // the channel list (live)
        if let Some(mi) = p.mini {
            let n = p.list.as_ref().map(|l| l.len()).unwrap_or(0);
            match (mv, a) {
                (Some(Dir::Up), _) => p.mini = Some(mi.saturating_sub(1)),
                (Some(Dir::Down), _) => p.mini = Some((mi + 1).min(n.saturating_sub(1))),
                (_, "a") => {
                    let (to, list) = (p.list.as_ref().and_then(|l| l.get(mi).cloned()), p.list.clone());
                    p.mini = None;
                    if let Some(to) = to {
                        self.play(app, to, list);
                    }
                    return;
                }
                (_, "b") => {
                    p.mini = None;
                    play(Sfx::Back);
                    self.stop();
                    return;
                }
                (_, "x") => p.mini = None,
                _ => return,
            }
            play(Sfx::Move);
            return;
        }
        if p.tool >= 0 {
            match (mv, a) {
                (Some(Dir::Left), _) | (Some(Dir::Right), _) => {
                    let j = p.tool + if mv == Some(Dir::Left) { -1 } else { 1 };
                    if j >= 0 && (j as usize) < tools.len() {
                        p.tool = j;
                        play(Sfx::Move);
                    } else {
                        play(Sfx::Bump);
                    }
                }
                (_, "a") => {
                    if let Some(t) = tools.get(p.tool as usize) {
                        let w = t.0;
                        play(Sfx::Select);
                        self.tool_do(app, w);
                    }
                }
                (Some(Dir::Up), _) | (_, "b") => {
                    p.tool = -1;
                    play(Sfx::Move);
                }
                _ => {}
            }
            return;
        }
        if live && (a == "b" || a == "view") {
            self.open_mini();
            return;
        }
        if live && matches!(mv, Some(Dir::Left) | Some(Dir::Right)) {
            self.zap(if mv == Some(Dir::Right) { 1 } else { -1 });
            return;
        }
        match (mv, a) {
            (_, "b") => self.stop(),
            (_, "a") => self.pause(),
            (_, "x") => {
                if live {
                    self.open_mini();
                } else {
                    self.tracks("sub");
                }
            }
            (_, "y") => {
                if let Some(pl) = &self.player {
                    pl.command(&["show-progress"]);
                }
            }
            (Some(Dir::Left), _) => self.seek(-10),
            (Some(Dir::Right), _) => self.seek(10),
            (_, "lb") => self.seek(-60),
            (_, "rb") => self.seek(60),
            (Some(Dir::Up), _) | (Some(Dir::Down), _) if live => self.zap(if mv == Some(Dir::Down) { 1 } else { -1 }),
            (Some(Dir::Up), _) | (Some(Dir::Down), _) => {
                if was_up {
                    if let Some(p) = self.play.as_mut() {
                        p.tool = 0;
                    }
                    play(Sfx::Move);
                }
            }
            _ => {}
        }
    }
}
thread_local! {
    static BROWSE_COLS: std::cell::Cell<usize> = const { std::cell::Cell::new(5) };
}

// ---------- the window's thread: the picture, and leaving ----------
/// once a frame, before drawing: the video's picture is drawn into its texture (it needs the window's GL), players
/// that were let go are closed, and a TV that was closed goes
pub fn gl(app: &mut App, ctx: &egui::Context, frame: &mut eframe::Frame) {
    let Some(tv) = app.tv.as_mut() else { return };
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    for p in tv.dead.drain(..) {
        p.close(Some(frame));
    }
    if tv.closing {
        if let Some(p) = tv.player.take() {
            p.close(Some(frame));
        }
        app.tv = None;
        return;
    }
    if tv.play.is_some() {
        let px = ctx.pixels_per_point();
        let full = ctx.content_rect();
        let (w, h) = ((full.width() * px) as i32, (full.height() * px) as i32);
        if let Some(pl) = tv.player.as_mut() {
            let tex = pl.draw(frame, w, h);
            if let Some(p) = tv.play.as_mut() {
                p.tex = tex;
            }
        }
        ctx.request_repaint();
    }
}

// ---------- drawing ----------
pub fn draw(app: &mut App, ctx: &egui::Context) {
    let Some(mut tv) = app.tv.take() else { return };
    if tv.closing {
        app.tv = Some(tv);
        return;
    }
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    tv.pump(app, ctx);
    tv.play_tick(app);
    tv.search_tick();
    // keys of its own
    let typing = ctx.memory(|m| m.focused().is_some());
    if !typing {
        let keys = ctx.input_mut(|i| {
            [
                i.consume_key(egui::Modifiers::NONE, egui::Key::F),
                i.consume_key(egui::Modifiers::NONE, egui::Key::E),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::S),
            ]
        });
        for (k, a) in keys.iter().zip(["y", "x", "lb", "rb", "s"]) {
            if *k {
                if a == "s" {
                    if tv.zone != Z::Player && tv.zone != Z::Profiles && tv.zone != Z::Form {
                        tv.open_search();
                    }
                } else {
                    tv.input(app, None, Some(a));
                }
            }
        }
    }
    let full = ctx.content_rect();
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    egui::Area::new(egui::Id::new("tv")).order(egui::Order::Foreground).fixed_pos(full.min).show(ctx, |ui| {
        ui.set_min_size(full.size());
        ui.interact(full, ui.id().with("tv-block"), Sense::click());
        let p = ui.painter().clone();
        p.rect_filled(full, CornerRadius::ZERO, Color32::BLACK);
        // the mouse: a real move picks what it's over
        let mp = ui.input(|i| i.pointer.hover_pos());
        let moved = match (mp, tv.last_mouse) {
            (Some(a), Some(b)) => (a - b).length() > 2.0,
            (Some(_), None) => false,
            _ => false,
        };
        if mp.is_some() {
            tv.last_mouse = mp;
        }
        if moved {
            tv.mouse_nav = true;
        }
        match tv.zone {
            Z::Profiles => tv.draw_profiles(app, ctx, ui, &p, full),
            Z::Form => tv.draw_form(app, ctx, ui, &p, full),
            Z::Player => tv.draw_player(app, ctx, ui, &p, full, dt),
            Z::Detail => tv.draw_detail(app, ctx, ui, &p, full, dt),
            _ => {
                if tv.browse.is_some() {
                    tv.draw_browse(app, ctx, ui, &p, full, dt);
                } else if tv.guide.is_some() {
                    tv.draw_guide(app, ctx, ui, &p, full, dt);
                } else {
                    tv.draw_page(app, ctx, ui, &p, full, dt);
                }
                tv.draw_bar(app, ctx, ui, &p, full);
            }
        }
        if tv.menu.is_some() {
            tv.draw_menu(app, ui, &p, full, dt);
        }
        tv.draw_hints(&p, full);
    });
    ctx.request_repaint_after(Duration::from_millis(33));
    if app.tv.is_none() {
        app.tv = Some(tv);
    }
}
impl Tv {
    fn hints(&self) -> Vec<(&'static str, String)> {
        let mut v: Vec<(&'static str, String)> = vec![];
        if self.menu.is_some() {
            return vec![("A", "Select".into()), ("B", "Close".into())];
        }
        match self.zone {
            Z::Profiles => {
                v.push(("A", if self.prof_idx < 0 { if self.manage { "Done".into() } else { "Manage".into() } } else if self.manage { "Change".into() } else { "Open".into() }));
                if self.prof_idx >= 0 && !self.manage {
                    v.push(("X", "Change".into()));
                }
                v.push(("B", if self.manage { "Done".into() } else { "Close".into() }));
            }
            Z::Form => {
                v.push(("A", "Select".into()));
                v.push(("B", "Back".into()));
            }
            Z::Player => {}
            Z::Detail => {
                v.push(("Y", "My list".into()));
                v.push(("A", "Select".into()));
                v.push(("B", "Back".into()));
            }
            Z::Browse => {
                let grid = self.browse.as_ref().map(|b| b.in_grid).unwrap_or(false);
                if grid {
                    v.push(("A", if self.browse_chans() { "Watch".into() } else { "Open".into() }));
                    v.push(("X", "More".into()));
                    v.push(("Y", "My list".into()));
                    v.push(("B", "Categories".into()));
                } else {
                    v.push(("↕", "Category".into()));
                    v.push(("A", if self.browse_chans() { "Channels".into() } else { "Open".into() }));
                    v.push(("B", "Top".into()));
                }
            }
            Z::Guide => {
                v.push(("X", "More".into()));
                v.push(("A", "Watch".into()));
                v.push(("↕", "Channel".into()));
                v.push(("B", "Top".into()));
            }
            _ => {
                v.push(("LB", "Section".into()));
                v.push(("RB", "Section".into()));
                if self.zone == Z::Rows {
                    if let Some(f) = &self.focus {
                        if !matches!(f.r().kind.as_str(), "add" | "account" | "category" | "folder" | "addfolder") {
                            v.push(("Y", if is_fav(f) { "Remove from My list".into() } else { "My list".into() }));
                        }
                    }
                    v.push(("X", "More".into()));
                }
                v.push(("A", if self.zone == Z::Rail { "Open".into() } else { "Select".into() }));
                v.push(("B", if self.zone == Z::Rail { "Close".into() } else { "Top".into() }));
            }
        }
        v
    }
    fn draw_hints(&self, p: &egui::Painter, full: Rect) {
        let hs = self.hints();
        let mut x = full.max.x - 40.0;
        let y = full.max.y - 34.0;
        for (k, t) in hs.iter().rev() {
            let g = galley(p, t, semi(13.5), wa(0xB3), 400.0, 1);
            x -= g.size().x;
            p.galley(Pos2::new(x, y - g.size().y / 2.0), g, wa(0xB3));
            x -= 8.0;
            let kg = galley(p, k, semi(12.0), Color32::BLACK, 60.0, 1);
            let w = kg.size().x.max(14.0) + 12.0;
            let r = Rect::from_min_size(Pos2::new(x - w, y - 11.0), Vec2::new(w, 22.0));
            p.rect_filled(r, CornerRadius::same(11), wa(0xE6));
            p.galley(r.center() - kg.size() / 2.0, kg, Color32::BLACK);
            x = r.min.x - 22.0;
        }
    }
    fn mark(&self, p: &egui::Painter, pos: Pos2, h: f32) -> Rect {
        let r = Rect::from_min_size(pos, Vec2::new(h, h));
        p.rect_filled(r, CornerRadius::same((h * 0.28) as u8), accent());
        let c = r.center() + Vec2::new(h * 0.04, 0.0);
        let s = h * 0.22;
        p.add(egui::Shape::convex_polygon(vec![c + Vec2::new(-s * 0.8, -s), c + Vec2::new(s, 0.0), c + Vec2::new(-s * 0.8, s)], Color32::WHITE, Stroke::NONE));
        let t = line(p, Pos2::new(r.max.x + 10.0, r.center().y - h * 0.32), "TV", black(h * 0.55), Color32::WHITE, 100.0);
        r.union(t)
    }
    fn draw_bar(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        // past the first row the bar steps aside
        if self.zone == Z::Rows && self.row > 0 && self.page != "search" {
            return;
        }
        vfade(p, Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + 150.0)), ba(0xB3), ba(0));
        let y = full.min.y + 26.0;
        let m = self.mark(p, Pos2::new(full.min.x + 48.0, y + 6.0), 34.0);
        let mut x = m.max.x + 36.0;
        let mut clicked: Option<usize> = None;
        for i in 0..RAIL.len() {
            if !self.rail_shown(i) || i >= SECTIONS {
                continue;
            }
            let on = self.zone == Z::Rail && self.rail == i;
            let cur = RAIL[i].0 == self.page;
            let g = galley(p, RAIL[i].2, semi(16.5), if on { Color32::BLACK } else if cur { Color32::WHITE } else { wa(0xB3) }, 300.0, 1);
            let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(g.size().x + 40.0, 46.0));
            let resp = ui.interact(r, ui.id().with(("tvrail", i)), Sense::click());
            if on {
                p.rect_filled(r.expand(2.0), CornerRadius::same(24), Color32::WHITE);
            } else if cur {
                p.rect_filled(r, CornerRadius::same(23), wa(0x2E));
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(23), wa(0x1A));
            }
            p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            if resp.clicked() {
                clicked = Some(i);
            }
            x = r.max.x + 6.0;
        }
        // the round ones on the right, and the clock
        let clock = chrono::Local::now().format("%a %H:%M").to_string();
        let cg = galley(p, &clock, semi(16.0), wa(0xD9), 200.0, 1);
        let mut rx = full.max.x - 48.0 - cg.size().x;
        p.galley(Pos2::new(rx, y + 23.0 - cg.size().y / 2.0), cg, wa(0xD9));
        rx -= 24.0;
        for i in (SECTIONS..RAIL.len()).rev() {
            if !self.rail_shown(i) {
                continue;
            }
            let on = self.zone == Z::Rail && self.rail == i;
            let r = Rect::from_center_size(Pos2::new(rx - 26.0, y + 23.0), Vec2::splat(if on { 52.0 } else { 46.0 }));
            let resp = ui.interact(r, ui.id().with(("tvrail", i)), Sense::click());
            if RAIL[i].0 == "profiles" {
                let av = self.profile_avatar();
                if on {
                    p.circle_stroke(r.center(), r.width() / 2.0 + 3.0, Stroke::new(3.0_f32, Color32::WHITE));
                }
                self.avatar(ctx, p, &av, r.center(), r.width() - 6.0);
            } else {
                p.circle_filled(r.center(), r.width() / 2.0, if on { Color32::WHITE } else if resp.hovered() { wa(0x33) } else { wa(0x1F) });
                p.text(r.center(), Align2::CENTER_CENTER, RAIL[i].1, icon(19.0), if on { Color32::BLACK } else { Color32::WHITE });
            }
            if resp.clicked() {
                clicked = Some(i);
            }
            rx = r.min.x - 8.0;
        }
        if let Some(i) = clicked {
            self.rail = i;
            play(Sfx::Select);
            self.show_page(app, RAIL[i].0);
        }
    }

    // ---------- the profiles: "Who's watching?" ----------
    fn draw_profiles(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        // a glow of the accent at the top
        for k in 0..14 {
            let f = 1.0 - k as f32 / 14.0;
            p.circle_filled(Pos2::new(full.center().x, full.min.y + full.height() * 0.05), full.width() * 0.75 * f, alpha(accent(), (3.0 + (1.0 - f) * 3.0) as u8));
        }
        let accs = accounts();
        let mut list: Vec<(String, String, String)> = {
            let s = tv::store();
            vec![(s.free_name.clone(), s.free_avatar.clone(), "Free films, series and TV".into())]
        };
        for (i, a) in accs.iter().enumerate() {
            let r = a.r();
            list.push((r.name.clone(), if r.avatar.is_empty() { format!("a{}", (i + 1) % AVATARS.len()) } else { r.avatar.clone() }, if r.kind == "m3u" { "Playlist".into() } else { "IPTV login".into() }));
        }
        list.push(("Add profile".into(), String::new(), "Your IPTV login".into()));
        let size = if list.len() > 6 { 118.0 } else { 146.0 };
        let cy = full.center().y - 20.0;
        let mk = self.mark(p, Pos2::new(full.center().x - 40.0, cy - 280.0), 58.0);
        let _ = mk;
        let t = galley(p, "Who's watching?", black(46.0), Color32::WHITE, 900.0, 1);
        p.galley(Pos2::new(full.center().x - t.size().x / 2.0, cy - 200.0), t, Color32::WHITE);
        let sub = if self.prof_wait.is_some() { "Loading..." } else if self.manage { "Pick a profile to change its name, picture or login" } else { "Pick a profile" };
        let sg = galley(p, sub, text(16.5), wa(0x8C), 900.0, 1);
        p.galley(Pos2::new(full.center().x - sg.size().x / 2.0, cy - 138.0), sg, wa(0x8C));
        let tile_w = size + 44.0 + 20.0;
        let x0 = full.center().x - tile_w * list.len() as f32 / 2.0;
        for (i, (name, av, sub)) in list.iter().enumerate() {
            let c = Pos2::new(x0 + tile_w * (i as f32 + 0.5), cy - 20.0);
            let hit = Rect::from_center_size(c + Vec2::new(0.0, 40.0), Vec2::new(tile_w - 10.0, size + 110.0));
            let resp = ui.interact(hit, ui.id().with(("tvprof", i)), Sense::click());
            if resp.hovered() && self.mouse_nav && self.prof_idx != i as i32 {
                self.prof_idx = i as i32;
            }
            let on = self.prof_idx == i as i32;
            let k = if on { 1.08 } else { 1.0 };
            let s = size * k;
            if i == list.len() - 1 {
                p.circle_filled(c, s / 2.0, wa(0x1F));
                p.circle_stroke(c, s / 2.0, Stroke::new(1.5_f32, wa(0x40)));
                p.text(c, Align2::CENTER_CENTER, "\u{E710}", icon(s * 0.32), wa(0xD9));
            } else {
                self.avatar(ctx, p, av, c, s);
                if self.manage {
                    p.circle_filled(c, s / 2.0, ba(0x8C));
                    p.text(c, Align2::CENTER_CENTER, "\u{E70F}", icon(s * 0.26), Color32::WHITE);
                }
            }
            if on {
                p.circle_stroke(c, s / 2.0 + 7.0, Stroke::new(3.0_f32, Color32::WHITE));
            }
            if self.prof_wait.is_some() && on {
                let a = (self.opened.elapsed().as_secs_f32() * 4.0) % std::f32::consts::TAU;
                p.add(egui::Shape::line((0..20).map(|k| { let t = a + k as f32 * 0.08; c + Vec2::new(t.cos(), t.sin()) * (s / 2.0 + 14.0) }).collect(), Stroke::new(3.0_f32, accent())));
            }
            let ng = galley(p, name, semi(19.0), if on { Color32::WHITE } else { wa(0xA6) }, tile_w - 10.0, 1);
            p.galley(Pos2::new(c.x - ng.size().x / 2.0, c.y + s / 2.0 + 14.0), ng, Color32::WHITE);
            let sg = galley(p, sub, text(13.5), wa(0x59), tile_w - 10.0, 1);
            p.galley(Pos2::new(c.x - sg.size().x / 2.0, c.y + s / 2.0 + 42.0), sg, wa(0x59));
            if resp.clicked() {
                self.prof_idx = i as i32;
                self.profile_act(app, i, false);
            } else if resp.secondary_clicked() {
                self.prof_idx = i as i32;
                self.profile_act(app, i, true);
            }
        }
        // Manage profiles
        let m_on = self.prof_idx < 0;
        let label = if self.manage { "Done" } else { "Manage profiles" };
        let g = galley(p, label, semi(16.5), if m_on { Color32::BLACK } else { Color32::WHITE }, 400.0, 1);
        let r = Rect::from_center_size(Pos2::new(full.center().x, cy + size / 2.0 + 140.0), Vec2::new(g.size().x + 52.0, 44.0));
        let resp = ui.interact(r, ui.id().with("tvmanage"), Sense::click());
        if m_on {
            p.rect_filled(r, CornerRadius::same(22), Color32::WHITE);
        } else {
            p.rect_filled(r, CornerRadius::same(22), if self.manage { wa(0x33) } else { Color32::TRANSPARENT });
            p.rect_stroke(r, CornerRadius::same(22), Stroke::new(1.5_f32, wa(0x66)), StrokeKind::Inside);
        }
        p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
        if resp.clicked() {
            self.manage = !self.manage;
            play(Sfx::Select);
        }
    }

    // ---------- the profile's details ----------
    fn draw_form(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(f) = self.form.as_ref() else { return };
        let w = 640.0;
        let rows = Self::form_rows(f);
        let card = Rect::from_center_size(full.center(), Vec2::new(w, (rows.len() as f32 * 58.0 + 210.0).min(full.height() - 60.0)));
        p.rect_filled(card, CornerRadius::same(22), hex("#15181c"));
        p.rect_stroke(card, CornerRadius::same(22), Stroke::new(1.0_f32, wa(0x22)), StrokeKind::Inside);
        let title = if f.free { format!("Change {}", f.name) } else if f.new { "Add a profile".into() } else { format!("Change {}", f.name) };
        line(p, card.min + Vec2::new(30.0, 26.0), &title, black(28.0), Color32::WHITE, w - 60.0);
        let sub = if f.free {
            "The free profile: free films and series (public domain, from the Internet Archive), and free channels from the Netherlands and around the world. It's always here.".to_string()
        } else {
            "From your provider: an Xtream login (server address, username and password) or a playlist link. It's kept on this PC only, encrypted with your Windows account, and only goes to your provider's server.".to_string()
        };
        let sr = lines(p, card.min + Vec2::new(30.0, 68.0), &sub, text(14.0), wa(0x99), w - 60.0, 3);
        let mut y = sr.max.y + 12.0;
        if !f.status.is_empty() {
            let c = if f.status.starts_with('✓') { app.pal.teal() } else if f.status.starts_with('✗') { app.pal.red() } else { wa(0xCC) };
            let r = lines(p, Pos2::new(card.min.x + 30.0, y), &f.status, semi(14.0), c, w - 60.0, 2);
            y = r.max.y + 8.0;
        }
        let (idx, picking) = (f.idx, f.picking);
        let mut act: Option<&'static str> = None;
        let start_name = {
            let id = f.id.clone();
            let sp = tv::mine().start_pages.get(&id).cloned().unwrap_or_else(|| "home".into());
            RAIL.iter().find(|r| r.0 == sp).map(|r| r.2).unwrap_or("For You").to_string()
        };
        for (i, (what, label)) in rows.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(card.min.x + 20.0, y), Vec2::new(w - 40.0, 50.0));
            let on = i == idx && !picking;
            let resp = ui.interact(r, ui.id().with(("tvform", i)), Sense::click());
            p.rect_filled(r, CornerRadius::same(12), if on { wa(0x26) } else if resp.hovered() { wa(0x14) } else { Color32::TRANSPARENT });
            if on {
                p.rect_stroke(r, CornerRadius::same(12), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
            }
            let c = match *what {
                "save" => app.pal.teal(),
                "remove" => app.pal.red(),
                _ => Color32::WHITE,
            };
            line(p, Pos2::new(r.min.x + 16.0, r.center().y - 10.0), label, semi(16.0), c, 190.0);
            let vr = Rect::from_min_max(Pos2::new(r.min.x + 210.0, r.min.y + 8.0), Pos2::new(r.max.x - 12.0, r.max.y - 8.0));
            let fm = self.form.as_mut().unwrap();
            let field: Option<(&mut String, bool)> = match *what {
                "name" => Some((&mut fm.name, false)),
                "server" => Some((&mut fm.server, false)),
                "user" => Some((&mut fm.user, false)),
                "pass" => Some((&mut fm.pass, true)),
                "url" => Some((&mut fm.url, true)),
                _ => None,
            };
            if let Some((v, secret)) = field {
                let te = ui.put(vr, egui::TextEdit::singleline(v).password(secret).font(text(15.0)).hint_text("(empty: pick to type it)"));
                if fm.focus == Some(i) {
                    te.request_focus();
                    fm.focus = None;
                }
                if te.gained_focus() {
                    fm.idx = i;
                }
            } else if *what == "picture" {
                let av = fm.avatar.clone();
                self.avatar(ctx, p, &av, Pos2::new(vr.min.x + 18.0, vr.center().y), 34.0);
                line(p, Pos2::new(vr.min.x + 46.0, vr.center().y - 9.0), "Pick to change it", text(14.0), wa(0x99), 300.0);
            } else if *what == "start" {
                line(p, Pos2::new(vr.min.x, vr.center().y - 9.0), &format!("{}   (pick to change)", start_name), text(14.5), wa(0xCC), 360.0);
            }
            if resp.clicked() {
                act = Some(what);
                if let Some(fm) = self.form.as_mut() {
                    fm.idx = i;
                }
            }
            y += 56.0;
        }
        // the pictures to pick from
        if picking {
            let pick = self.form.as_ref().map(|f| f.pick).unwrap_or(0);
            let pr = Rect::from_center_size(full.center(), Vec2::new(560.0, 330.0));
            p.rect_filled(full, CornerRadius::ZERO, ba(0x99));
            p.rect_filled(pr, CornerRadius::same(22), hex("#1b1f24"));
            line(p, pr.min + Vec2::new(26.0, 20.0), "Pick a picture", black(22.0), Color32::WHITE, 400.0);
            for k in 0..=AVATARS.len() {
                let c = pr.min + Vec2::new(70.0 + (k % 6) as f32 * 84.0, 110.0 + (k / 6) as f32 * 84.0);
                let hit = Rect::from_center_size(c, Vec2::splat(76.0));
                let resp = ui.interact(hit, ui.id().with(("tvav", k)), Sense::click());
                if k < AVATARS.len() {
                    self.avatar(ctx, p, &format!("a{}", k), c, 64.0);
                } else {
                    p.circle_filled(c, 32.0, wa(0x26));
                    p.text(c, Align2::CENTER_CENTER, "\u{EB9F}", icon(22.0), Color32::WHITE);
                }
                if k == pick {
                    p.circle_stroke(c, 37.0, Stroke::new(3.0_f32, Color32::WHITE));
                }
                if resp.clicked() {
                    if let Some(f) = self.form.as_mut() {
                        f.pick = k;
                    }
                    self.form_input(app, None, "a");
                    return;
                }
            }
            line(p, Pos2::new(pr.min.x + 26.0, pr.max.y - 40.0), "The last one: a picture of your own from this PC.", text(13.5), wa(0x99), 500.0);
        }
        if let Some(a) = act {
            play(Sfx::Select);
            self.form_act(app, a);
        }
    }

    // ---------- a page of rows under the big preview ----------
    fn draw_backdrop(&mut self, ctx: &egui::Context, p: &egui::Painter, full: Rect, it: &It, dim_rows: bool) {
        let (art, poster, logo) = {
            let r = it.r();
            let art = if !r.backdrop.is_empty() { r.backdrop.clone() } else { r.image.clone() };
            let poster = r.backdrop.is_empty() && !r.image.is_empty() && r.ext != "lowres" && matches!(r.kind.as_str(), "movie" | "series" | "episode" | "file");
            let logo = poster || r.kind == "live" || r.ext == "lowres" || (r.backdrop.is_empty() && matches!(r.kind.as_str(), "service" | "account"));
            (art, poster, logo)
        };
        let (px, blur, op) = if !logo { (1600, 0, 1.0) } else if poster { (480, 45, 0.55) } else { (480, 70, 0.42) };
        let pic_ok = if !art.is_empty() {
            if let Some(pc) = self.imgs.get(ctx, &art, px, blur) {
                let fade = if pc.from_disk { 1.0 } else { (pc.came.elapsed().as_secs_f32() / 0.3).min(1.0) };
                let (id, sz) = (pc.tex.id(), pc.size);
                pic(p, full, id, sz, 0, Color32::from_white_alpha((255.0 * op * fade) as u8));
                true
            } else {
                false
            }
        } else {
            false
        };
        if !pic_ok {
            let (c1, c2) = if it.r().kind == "service" && it.r().genre.contains('|') {
                let g = it.r().genre.clone();
                let mut s = g.split('|');
                (hex(s.next().unwrap_or("#5b2a86")), hex(s.next().unwrap_or("#0b1114")))
            } else {
                (hex(PAL8[hash(&it.r().title) % PAL8.len()]), hex("#0b1114"))
            };
            self.grad_rect(ctx, p, full, alpha(c1, if art.is_empty() { 255 } else { 90 }), c2, 0);
            if art.is_empty() {
                let g = galley(p, &it.r().title, semi(160.0), wa(40), full.width(), 1);
                p.galley(Pos2::new(full.max.x - g.size().x - 60.0, full.min.y + full.height() * 0.62 - g.size().y), g, wa(40));
            }
        }
        // the fades: left, bottom, top
        hfade(p, Rect::from_min_max(full.min, Pos2::new(full.min.x + full.width() * 0.62, full.max.y)), ba(0xE6), ba(0));
        let by = if dim_rows { 0.38 } else { 0.5 };
        vfade(p, Rect::from_min_max(Pos2::new(full.min.x, full.min.y + full.height() * by), full.max), ba(0), ba(0xFF));
        // a poster alone: shown whole on the right, over its own blurred copy
        if poster && !dim_rows {
            let img = it.r().image.clone();
            let r = Rect::from_min_size(Pos2::new(full.max.x - 96.0 - 250.0, full.min.y + 110.0), Vec2::new(250.0, 375.0));
            if let Some(pc) = self.imgs.get(ctx, &img, 500, 0) {
                let (id, sz) = (pc.tex.id(), pc.size);
                p.rect_filled(r.translate(Vec2::new(0.0, 10.0)).expand(8.0), CornerRadius::same(20), ba(0x80));
                pic(p, r, id, sz, 14, Color32::WHITE);
            }
        }
    }
    fn draw_page(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, dt: f32) {
        // the preview follows the focused tile a moment after it stops
        if self.zone == Z::Rows && self.focus_at.elapsed() > Duration::from_millis(220) {
            let same = match (&self.hero, &self.focus) {
                (Some(a), Some(b)) => a.same(b),
                (None, None) => true,
                _ => false,
            };
            if !same {
                self.hero = self.focus.clone();
                if let Some(h) = self.hero.clone() {
                    self.enrich(&h);
                    let live_acc = h.r().kind == "live" && h.r().account.is_some();
                    let key = h.key();
                    if live_acc && !self.now_next.contains_key(&key) {
                        self.now_next.insert(key.clone(), vec![]);
                        self.spawn(move |tx| {
                            if let Some(l) = tv::now_next(&h) {
                                let _ = tx.send(Msg::NowNext { key, lines: l });
                            }
                        });
                    }
                }
            }
        }
        let in_rows = self.zone == Z::Rows;
        if let Some(h) = self.hero.clone() {
            self.draw_backdrop(ctx, p, full, &h, in_rows);
        }
        let vh = full.height();
        // where the rows are: the first just under the preview, or the focused one two-thirds down
        let row_h = |r: &RowS| -> f32 { 40.0 + if r.r.wide { 153.0 } else { 246.0 } + 34.0 };
        let mut tops = vec![];
        let mut acc = 0.0;
        for r in &self.rows {
            tops.push(acc);
            acc += row_h(r);
        }
        let base_hero = vh - 70.0;
        let target = if in_rows { tops.get(self.row).copied().unwrap_or(0.0) - (vh * 0.56 - base_hero) } else { 0.0 };
        if ease(&mut self.scroll, target, dt, 10.0) {
            ctx.request_repaint();
        }
        // the preview's words: low on the page with its buttons, or higher and smaller over the rows
        let hero_bottom = if in_rows { full.min.y + vh * 0.53 } else { full.min.y + vh - 150.0 };
        if self.page == "search" {
            self.draw_search_box(ui, p, full);
        } else if let Some(h) = self.hero.clone() {
            self.draw_hero_text(app, ctx, ui, p, full, &h, hero_bottom, !in_rows);
        } else if !self.status.is_empty() {
            lines(p, Pos2::new(full.min.x + 64.0, full.min.y + 150.0), &self.status, text(17.0), wa(0x99), full.width() - 128.0, 4);
        }
        if self.hero.is_some() && !self.status.is_empty() && self.rows.is_empty() {
            lines(p, Pos2::new(full.min.x + 64.0, full.min.y + 150.0), &self.status, text(17.0), wa(0x99), full.width() - 128.0, 4);
        }
        // the rows
        let clip_top = if in_rows { full.min.y + vh * 0.53 + 8.0 } else { full.min.y + 100.0 };
        let rp = p.with_clip_rect(Rect::from_min_max(Pos2::new(full.min.x, clip_top), full.max));
        let first = if self.page == "search" { full.min.y + 170.0 } else { full.min.y + base_hero };
        if !in_rows && self.page != "search" && !self.rows.is_empty() {
            line(p, Pos2::new(full.min.x + 64.0, first - 28.0), "Scroll down for more", text(13.0), wa(0x66), 300.0);
        }
        let mut pick: Option<(usize, usize, bool)> = None;
        let wheel = ui.input(|i| i.raw_scroll_delta);
        for ri in 0..self.rows.len() {
            // (a button on the preview may have changed the page this frame)
            let Some(top_of) = tops.get(ri).copied() else { break };
            let y = first + top_of - self.scroll;
            let h = row_h(&self.rows[ri]);
            if y > full.max.y || y + h < clip_top - 40.0 {
                continue;
            }
            let (title, wide, top10) = (self.rows[ri].r.title.clone(), self.rows[ri].r.wide, self.rows[ri].r.top10);
            line(&rp, Pos2::new(full.min.x + 64.0, y), &title, black(21.0), Color32::WHITE, full.width() - 128.0);
            let (tw, th) = if wide { (272.0, 153.0) } else { (164.0, 246.0) };
            let gap = 16.0;
            let numw = |i: usize| if top10 { if i == 9 { 130.0 } else { 78.0 } } else { 0.0 };
            // the row slides so the focused tile stays in sight
            let col = self.rows[ri].col;
            let mut xs = vec![];
            let mut x = 0.0;
            for i in 0..self.rows[ri].r.items.len() {
                x += numw(i);
                xs.push(x);
                x += tw + gap;
            }
            let avail = full.width() - 64.0 - 56.0;
            let want = (xs.get(col).copied().unwrap_or(0.0) + tw - avail + 40.0).max(0.0).min((x - avail).max(0.0));
            let want = if col == 0 { 0.0 } else { want.max(xs.get(col).copied().unwrap_or(0.0) - avail * 0.5).max(0.0).min(want.max(0.0)) };
            if ease(&mut self.rows[ri].x, want, dt, 12.0) {
                ctx.request_repaint();
            }
            let rx = self.rows[ri].x;
            let ty = y + 40.0;
            for (i, tx) in xs.iter().enumerate() {
                let x0 = full.min.x + 64.0 + tx - rx;
                if x0 > full.max.x || x0 + tw < full.min.x {
                    continue;
                }
                let r = Rect::from_min_size(Pos2::new(x0, ty), Vec2::new(tw, th));
                let on = in_rows && ri == self.row && i == col;
                if top10 {
                    let num = (i + 1).to_string();
                    let f = black(190.0);
                    let at = Pos2::new(x0 - numw(i) - 6.0, ty + th + 30.0);
                    for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                        rp.text(at + Vec2::new(dx, dy), Align2::LEFT_BOTTOM, &num, f.clone(), hex("#9A9A9A"));
                    }
                    rp.text(at, Align2::LEFT_BOTTOM, &num, f, hex("#0A0A0A"));
                }
                let resp = ui.interact(r.intersect(rp.clip_rect()), ui.id().with(("tvtile", ri, i)), Sense::click());
                if resp.hovered() && self.mouse_nav && (!in_rows || ri != self.row || i != col) {
                    pick = Some((ri, i, false));
                }
                if resp.clicked() {
                    pick = Some((ri, i, true));
                }
                if resp.secondary_clicked() {
                    let it = self.rows[ri].r.items[i].clone();
                    self.actions(&it);
                }
                let it = self.rows[ri].r.items[i].clone();
                self.tile(ctx, &rp, r, &it, on, wide);
            }
            // the wheel with Shift moves the row under the mouse
            if wheel.y != 0.0 && ui.input(|i| i.modifiers.shift) {
                if let Some(mp) = self.last_mouse {
                    if mp.y > ty && mp.y < ty + th {
                        let n = self.rows[ri].r.items.len();
                        let c = (self.rows[ri].col as i32 + if wheel.y < 0.0 { 1 } else { -1 }).clamp(0, n as i32 - 1) as usize;
                        self.rows[ri].col = c;
                    }
                }
            }
        }
        if let Some((ri, i, click)) = pick {
            if click {
                self.rows[ri].col = i;
                self.row = ri;
                let it = self.rows[ri].r.items[i].clone();
                let list = Some(self.rows[ri].r.items.clone());
                self.pick(app, it, list);
            } else {
                self.row = ri;
                self.rows[ri].col = i;
                self.zone = Z::Rows;
                self.focus = Some(self.rows[ri].r.items[i].clone());
                self.focus_at = Instant::now();
            }
        }
        // the wheel: the row above or below
        if wheel.y != 0.0 && !ui.input(|i| i.modifiers.shift) && self.wheel_at.elapsed() > Duration::from_millis(160) && !self.rows.is_empty() {
            self.wheel_at = Instant::now();
            if wheel.y < 0.0 {
                if self.zone != Z::Rows {
                    let c = self.rows[0].col;
                    self.focus_tile(0, c);
                } else if self.row + 1 < self.rows.len() {
                    let c = self.rows[self.row + 1].col;
                    self.focus_tile(self.row + 1, c);
                }
            } else if self.zone == Z::Rows {
                if self.row > 0 {
                    let c = self.rows[self.row - 1].col;
                    self.focus_tile(self.row - 1, c);
                } else {
                    self.zone = Z::Hero;
                    self.hero = self.focus.clone();
                }
            }
        }
    }
    fn draw_search_box(&mut self, ui: &mut egui::Ui, p: &egui::Painter, full: Rect) {
        let Some(s) = self.search.as_mut() else { return };
        let r = Rect::from_min_size(Pos2::new(full.min.x + 64.0, full.min.y + 100.0), Vec2::new((full.width() - 128.0).min(760.0), 54.0));
        p.rect_filled(r, CornerRadius::same(27), wa(if s.field { 0x2E } else { 0x1A }));
        if s.field {
            p.rect_stroke(r, CornerRadius::same(27), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
        }
        p.text(Pos2::new(r.min.x + 28.0, r.center().y), Align2::CENTER_CENTER, "\u{E721}", icon(18.0), wa(0xCC));
        let te = ui.put(
            Rect::from_min_max(Pos2::new(r.min.x + 50.0, r.min.y + 12.0), Pos2::new(r.max.x - 20.0, r.max.y - 12.0)),
            egui::TextEdit::singleline(&mut s.q).frame(false).font(text(19.0)).hint_text("Films, series, channels, people"),
        );
        if s.field && !te.has_focus() && self.zone == Z::Search {
            te.request_focus();
        }
        if te.changed() {
            s.changed = Instant::now();
        }
        let down = te.has_focus() && ui.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::Enter));
        if te.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            s.field = false;
            te.surrender_focus();
        }
        if down && !self.rows.is_empty() {
            s.field = false;
            te.surrender_focus();
            let c = self.rows[0].col;
            self.focus_tile(0, c);
        }
        if !self.status.is_empty() && self.rows.is_empty() {
            lines(p, Pos2::new(full.min.x + 64.0, r.max.y + 24.0), &self.status, text(16.0), wa(0x99), full.width() - 128.0, 3);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_hero_text(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, it: &It, bottom: f32, buttons: bool) {
        let x = full.min.x + 64.0;
        let (poster, kind, title, logo, plot, key) = {
            let r = it.r();
            (r.backdrop.is_empty() && !r.image.is_empty() && r.ext != "lowres" && matches!(r.kind.as_str(), "movie" | "series" | "episode" | "file"), r.kind.clone(), r.title.clone(), r.logo.clone(), r.plot.clone(), r.key())
        };
        let w = if poster { 560.0f32 } else { 740.0 }.min(full.width() - 128.0);
        // laid out from the bottom up
        let mut y = bottom;
        let bts = if buttons { self.hero_buttons() } else { vec![] };
        if !bts.is_empty() {
            y -= 52.0;
            let mut bx = x;
            let mut click = None;
            for (i, (what, glyph, label)) in bts.iter().enumerate() {
                let on = self.zone == Z::Hero && i == self.hero_btn;
                let g = galley(p, label, semi(17.0), Color32::BLACK, 400.0, 1);
                let bw = g.size().x + if glyph.is_empty() { 52.0 } else { 80.0 };
                let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 48.0));
                let r2 = if on { r.expand(3.0) } else { r };
                let resp = ui.interact(r, ui.id().with(("tvhero", i)), Sense::click());
                let primary = i == 0;
                let fill = if on { Color32::WHITE } else if primary { wa(0xE6) } else { Color32::from_rgba_unmultiplied(0x76, 0x76, 0x76, 0x59) };
                let fg = if on || primary { Color32::BLACK } else { Color32::WHITE };
                if on {
                    p.rect_filled(r2.translate(Vec2::new(0.0, 6.0)).expand(4.0), CornerRadius::same(30), ba(0x50));
                }
                p.rect_filled(r2, CornerRadius::same(26), fill);
                let mut tx = r2.min.x + 26.0;
                if !glyph.is_empty() {
                    p.text(Pos2::new(tx + 9.0, r2.center().y), Align2::CENTER_CENTER, *glyph, icon(17.0), fg);
                    tx += 28.0;
                }
                let g = galley(p, label, semi(17.0), fg, 400.0, 1);
                p.galley(Pos2::new(tx, r2.center().y - g.size().y / 2.0), g, fg);
                if resp.clicked() {
                    click = Some(*what);
                }
                if resp.hovered() && self.mouse_nav {
                    self.zone = Z::Hero;
                    self.hero_btn = i;
                }
                bx = r.max.x + 14.0;
            }
            if let Some(w) = click {
                play(Sfx::Select);
                self.hero_do(app, w);
                return;
            }
            y -= 24.0;
        }
        // the story (or what's on now, for a provider's channel)
        let nn = self.now_next.get(&key).filter(|l| !l.is_empty()).map(|l| format!("Now  {}{}", l[0], l.get(1).map(|n| format!("\nNext  {}", n)).unwrap_or_default()));
        let story = nn.unwrap_or(plot);
        if !story.is_empty() {
            let g = galley(p, &story, text(16.5), wa(0xEB), w, 3);
            y -= g.size().y;
            p.galley(Pos2::new(x, y), g, wa(0xEB));
            y -= 12.0;
        }
        let (parts, rating) = meta_parts(&it.r(), None, true);
        if !parts.is_empty() || rating.is_some() {
            let probe = {
                let mut j = LayoutJob::default();
                j.append(&parts.iter().map(|s| spaced(&s.to_uppercase())).collect::<Vec<_>>().join("   ·   "), 0.0, TextFormat { font_id: semi(14.5), ..Default::default() });
                j.wrap.max_width = w;
                j.wrap.max_rows = 2;
                p.layout_job(j).size().y
            };
            y -= probe;
            draw_meta(p, Pos2::new(x, y), &parts, rating, w);
            y -= 14.0;
        }
        // the logo, or the title
        let mut drew_logo = false;
        if !logo.is_empty() {
            if let Some(pc) = self.imgs.get(ctx, &logo, 700, 0) {
                let (id, sz) = (pc.tex.id(), pc.size);
                let (iw, ih) = (sz[0] as f32, sz[1] as f32);
                let k = (520.0 / iw).min(130.0 / ih);
                y -= ih * k;
                p.image(id, Rect::from_min_size(Pos2::new(x, y), Vec2::new(iw * k, ih * k)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                drew_logo = true;
            }
        }
        if !drew_logo {
            let g = galley(p, &title, black(if buttons { 56.0 } else { 44.0 }), Color32::WHITE, w, 2);
            y -= g.size().y;
            p.galley(Pos2::new(x, y), g, Color32::WHITE);
        }
        y -= 10.0;
        let kick = if self.featured.as_ref().map(|f| f.same(it)).unwrap_or(false) || (self.zone != Z::Rows && self.page == "home") {
            "Recommended".to_string()
        } else if self.zone == Z::Rows {
            self.rows.get(self.row).map(|r| r.r.title.split("  •  ").next().unwrap_or("").to_string()).unwrap_or_default()
        } else {
            String::new()
        };
        if !kick.is_empty() {
            let g = galley(p, &spaced(&kick.to_uppercase()), semi(13.5), wa(0xD9), w, 1);
            y -= g.size().y;
            p.galley(Pos2::new(x, y), g, wa(0xD9));
        }
        let _ = kind;
    }
    /// a tile: its picture (or its colours and name), how far you are, My list's star
    fn tile(&mut self, ctx: &egui::Context, p: &egui::Painter, r0: Rect, it: &It, on: bool, wide: bool) {
        let r = if on { r0.expand2(Vec2::new(r0.width() * 0.04, r0.height() * 0.04)) } else { r0 };
        let (kind, title, image, ext, group) = {
            let i = it.r();
            (i.kind.clone(), i.title.clone(), if wide && !i.backdrop.is_empty() && i.kind != "live" { i.backdrop.clone() } else { i.image.clone() }, i.ext.clone(), i.group.clone())
        };
        if on {
            p.rect_filled(r.translate(Vec2::new(0.0, 8.0)).expand(6.0), CornerRadius::same(16), ba(0x80));
        }
        let c1 = hex(PAL8[hash(&title) % PAL8.len()]);
        self.grad_rect(ctx, p, r, c1, hex("#0b1114"), 10);
        let logo_like = kind == "live" || ext == "lowres" && wide;
        let mut shown = false;
        if !image.is_empty() {
            let px = if logo_like { 300 } else if wide { 560 } else { 340 };
            if let Some(pc) = self.imgs.get(ctx, &image, px, 0) {
                let fade = if pc.from_disk { 1.0 } else { (pc.came.elapsed().as_secs_f32() / 0.25).min(1.0) };
                let (id, sz) = (pc.tex.id(), pc.size);
                let tint = Color32::from_white_alpha((fade * 255.0) as u8);
                if logo_like {
                    p.rect_filled(r, CornerRadius::same(10), hex("#16191d"));
                    pic_fit(p, r.shrink2(Vec2::new(r.width() * 0.18, r.height() * 0.2)), id, sz, tint);
                } else {
                    pic(p, r, id, sz, 10, tint);
                }
                shown = true;
            }
        }
        match kind.as_str() {
            "category" | "add" | "account" | "folder" | "addfolder" | "collection" if !shown => {
                let glyph = match kind.as_str() {
                    "category" => "\u{E8FD}",
                    "add" | "addfolder" => "\u{E710}",
                    "account" => "\u{E77B}",
                    "folder" => "\u{E8B7}",
                    _ => "\u{E8F1}",
                };
                p.text(Pos2::new(r.min.x + 22.0, r.min.y + 26.0), Align2::LEFT_CENTER, glyph, icon(20.0), wa(0xCC));
                lines(p, Pos2::new(r.min.x + 18.0, r.max.y - 60.0), &title, black(20.0), Color32::WHITE, r.width() - 36.0, 2);
            }
            _ if !shown => {
                let g = galley(p, &title, semi(if wide { 19.0 } else { 16.0 }), Color32::WHITE, r.width() - 24.0, 4);
                p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
            }
            _ => {}
        }
        // a channel: its name under the logo; an episode or a film without a poster: its name
        if shown && logo_like {
            lines(p, Pos2::new(r.min.x + 12.0, r.max.y - 26.0), &title, semi(13.0), wa(0xCC), r.width() - 24.0, 1);
        }
        let _ = group;
        if let Some(f) = progress_of(it) {
            let br = Rect::from_min_size(Pos2::new(r.min.x + 10.0, r.max.y - 10.0), Vec2::new(r.width() - 20.0, 4.0));
            p.rect_filled(br, CornerRadius::same(2), wa(0x4D));
            p.rect_filled(Rect::from_min_size(br.min, Vec2::new(br.width() * f as f32, 4.0)), CornerRadius::same(2), accent());
        }
        if is_fav(it) && !matches!(kind.as_str(), "category" | "add" | "account") {
            p.text(Pos2::new(r.max.x - 14.0, r.min.y + 14.0), Align2::CENTER_CENTER, "\u{E735}", icon(15.0), hex("#f2c230"));
        }
        if kind != "live" && watched(it) {
            let cr = Rect::from_min_size(Pos2::new(r.min.x + 8.0, r.min.y + 8.0), Vec2::new(26.0, 22.0));
            p.rect_filled(cr, CornerRadius::same(6), Color32::from_rgba_unmultiplied(16, 16, 18, 0xD9));
            p.text(cr.center(), Align2::CENTER_CENTER, "\u{E73E}", icon(12.0), Color32::WHITE);
        }
        if on {
            p.rect_stroke(r, CornerRadius::same(10), Stroke::new(3.0_f32, Color32::WHITE), StrokeKind::Outside);
        }
    }

    // ---------- a film's or series' page ----------
    fn draw_detail(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, dt: f32) {
        let Some(d) = self.detail.as_ref() else { return };
        let it = d.it.clone();
        // a series opens on the season of the episode that's next
        if !d.placed && it.r().episodes.is_some() {
            let next = next_episode(&it);
            let seasons = seasons_of(&it);
            let d = self.detail.as_mut().unwrap();
            d.placed = true;
            if let Some(n) = next {
                if let Some(k) = seasons.iter().position(|s| *s == n.r().season) {
                    d.season = k;
                    d.season_focus = k;
                    d.ep = season_eps(&it, k).iter().position(|e| e.same(&n)).unwrap_or(0);
                }
            }
        }
        let d = self.detail.as_ref().unwrap();
        let (row, btn_idx, season, season_focus, ep, more) = (d.row, d.btn, d.season, d.season_focus, d.ep, d.more.clone());
        let series = it.r().kind == "series";
        self.draw_backdrop(ctx, p, full, &it, false);
        vfade(p, Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + 150.0)), ba(0xB3), ba(0));
        // the mark (back), and the episode that's next
        let mk = self.mark(p, Pos2::new(full.min.x + 64.0, full.min.y + 30.0), 34.0);
        if ui.interact(mk, ui.id().with("tvdmark"), Sense::click()).clicked() {
            self.close_detail();
            return;
        }
        if series {
            if let Some(n) = next_episode(&it) {
                let t = format!("S{} E{}    |    {}", n.r().season, n.r().episode, n.r().title);
                let g = galley(p, &t, semi(15.0), wa(0xD9), 600.0, 1);
                p.galley(Pos2::new(full.max.x - 56.0 - g.size().x, full.min.y + 40.0), g, wa(0xD9));
            }
        }
        let compact = row >= 1;
        let x = full.min.x + 64.0;
        let w = 780.0f32.min(full.width() * 0.55);
        // from the bottom: episodes, seasons; then the words above them
        let eps = if series { season_eps(&it, season) } else { vec![] };
        let cards: Vec<It> = if series { eps.clone() } else { more.clone() };
        let (cw, ch) = if series { (272.0, 153.0) } else { (128.0, 192.0) };
        let mut y = full.max.y - 60.0;
        if !cards.is_empty() {
            let card_h = ch + if series { 64.0 } else { 34.0 };
            y -= card_h;
            let gap = if series { 20.0 } else { 16.0 };
            let avail = full.width() - 64.0 - 56.0;
            let want = if row == 2 { (ep as f32 * (cw + gap) + cw - avail + 40.0).max(0.0) } else { 0.0 };
            if let Some(d) = self.detail.as_mut() {
                if ease(&mut d.ep_x, want, dt, 12.0) {
                    ctx.request_repaint();
                }
            }
            let ex = self.detail.as_ref().map(|d| d.ep_x).unwrap_or(0.0);
            let all = it.r().episodes.clone();
            for (i, e) in cards.iter().enumerate() {
                let cx = x + i as f32 * (cw + gap) - ex;
                if cx > full.max.x || cx + cw < full.min.x {
                    continue;
                }
                let on = row == 2 && i == ep;
                let r0 = Rect::from_min_size(Pos2::new(cx, y), Vec2::new(cw, ch));
                let resp = ui.interact(r0, ui.id().with(("tvep", i)), Sense::click());
                if resp.hovered() && self.mouse_nav {
                    if let Some(d) = self.detail.as_mut() {
                        d.row = 2;
                        d.ep = i;
                    }
                }
                let r = if on { r0.expand2(r0.size() * 0.02) } else { r0 };
                if series {
                    let c1 = hex(PAL8[hash(&it.r().title) % 6]);
                    self.grad_rect(ctx, p, r, c1, hex("#0b1114"), 10);
                    let en = e.r().episode;
                    p.text(r.center(), Align2::CENTER_CENTER, format!("E{}", en), black(54.0), wa(0x26));
                    let art = Some(e.r().image.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| it.r().backdrop.clone());
                    if !art.is_empty() {
                        if let Some(pc) = self.imgs.get(ctx, &art, 480, 0) {
                            let (id, sz) = (pc.tex.id(), pc.size);
                            pic(p, r, id, sz, 10, Color32::WHITE);
                        }
                    }
                    vfade(p, Rect::from_min_max(Pos2::new(r.min.x, r.max.y - 64.0), r.max), ba(0), ba(0xB3));
                    let tag = format!("S{} E{}", e.r().season, en);
                    let tg = galley(p, &tag, semi(12.5), Color32::WHITE, 200.0, 1);
                    let tr = Rect::from_min_size(Pos2::new(r.min.x + 10.0, r.max.y - 10.0 - tg.size().y - 7.0), tg.size() + Vec2::new(16.0, 7.0));
                    p.rect_filled(tr, CornerRadius::same(6), Color32::from_rgba_unmultiplied(16, 16, 18, 0xD9));
                    p.galley(tr.min + Vec2::new(8.0, 3.0), tg, Color32::WHITE);
                    let at = resume_at(e);
                    let right = if watched(e) { "✓  Watched".to_string() } else if at > 0.0 { format!("{} in", time_text(at)) } else { e.r().duration.clone() };
                    if !right.is_empty() {
                        let g = galley(p, &right, semi(13.0), Color32::WHITE, 200.0, 1);
                        p.galley(Pos2::new(r.max.x - 12.0 - g.size().x, r.max.y - 12.0 - g.size().y), g, Color32::WHITE);
                    }
                    if let Some(f) = progress_of(e) {
                        p.rect_filled(Rect::from_min_size(Pos2::new(r.min.x, r.max.y - 4.0), Vec2::new(r.width() * f as f32, 4.0)), CornerRadius::ZERO, accent());
                    }
                    line(p, Pos2::new(r0.min.x + 3.0, r0.max.y + 10.0), &e.r().title, semi(16.0), Color32::WHITE, cw);
                    let pl = e.r().plot.clone();
                    if !pl.is_empty() {
                        lines(p, Pos2::new(r0.min.x + 3.0, r0.max.y + 32.0), &pl, text(13.0), wa(0x8C), cw, 2);
                    }
                } else {
                    let c1 = hex(PAL8[hash(&e.r().title) % 6]);
                    self.grad_rect(ctx, p, r, c1, hex("#0b1114"), 9);
                    let img = e.r().image.clone();
                    let mut ok = false;
                    if !img.is_empty() {
                        if let Some(pc) = self.imgs.get(ctx, &img, 260, 0) {
                            let (id, sz) = (pc.tex.id(), pc.size);
                            pic(p, r, id, sz, 9, Color32::WHITE);
                            ok = true;
                        }
                    }
                    if !ok {
                        let g = galley(p, &e.r().title, semi(14.0), Color32::WHITE, r.width() - 20.0, 4);
                        p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                    }
                    line(p, Pos2::new(r0.min.x + 3.0, r0.max.y + 8.0), &e.r().title, semi(13.5), wa(0xD9), cw);
                }
                if on {
                    p.rect_stroke(r, CornerRadius::same(10), Stroke::new(3.0_f32, Color32::WHITE), StrokeKind::Outside);
                }
                if resp.clicked() {
                    if series {
                        self.play(app, e.clone(), all.clone());
                    } else {
                        play(Sfx::Select);
                        self.open_detail(e.clone());
                    }
                    return;
                }
            }
            y -= 16.0;
        }
        // the seasons, as pills (or "More like this")
        if series {
            let seasons = seasons_of(&it);
            y -= 40.0;
            if it.r().episodes.is_none() {
                line(p, Pos2::new(x, y + 10.0), "Loading the episodes...", text(15.0), wa(0x99), 400.0);
            } else if seasons.is_empty() {
                line(p, Pos2::new(x, y + 10.0), "No episodes found.", text(15.0), wa(0x99), 400.0);
            }
            let mut px = x;
            for (k, s) in seasons.iter().enumerate() {
                let label = format!("Season {}", s);
                let on = row == 1 && k == season_focus;
                let cur = k == season;
                let g = galley(p, &label, semi(15.5), if on { Color32::BLACK } else if cur { Color32::WHITE } else { wa(0xB3) }, 200.0, 1);
                let r = Rect::from_min_size(Pos2::new(px, y), Vec2::new(g.size().x + 40.0, 38.0));
                let resp = ui.interact(r, ui.id().with(("tvseason", k)), Sense::click());
                p.rect_filled(r, CornerRadius::same(19), if on { Color32::WHITE } else if cur { wa(0x47) } else { wa(0x1A) });
                p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
                if resp.clicked() {
                    if let Some(d) = self.detail.as_mut() {
                        d.season = k;
                        d.season_focus = k;
                        d.ep = 0;
                        d.ep_x = 0.0;
                    }
                    play(Sfx::Select);
                }
                px = r.max.x + 10.0;
                if px > full.max.x - 100.0 {
                    break;
                }
            }
            y -= 22.0;
        } else if !more.is_empty() {
            y -= 34.0;
            line(p, Pos2::new(x, y), "More like this", black(19.0), Color32::WHITE, 400.0);
            y -= 10.0;
        }
        // the buttons: a big Play, then round ones; the caption under them
        let d = self.detail.as_ref().unwrap();
        let bts = Self::detail_buttons(d);
        if !compact {
            let cap_it = if series { next_episode(&it).unwrap_or(it.clone()) } else { it.clone() };
            let cap = bts.get(if row == 0 { btn_idx } else { 0 }).map(|b| Self::detail_tip(b.0, &cap_it)).unwrap_or_default();
            y -= 26.0;
            line(p, Pos2::new(x + 6.0, y + 4.0), &cap, text(13.5), wa(0x99), 600.0);
            y -= 54.0;
            let mut bx = x;
            let mut click = None;
            for (i, (what, glyph, label)) in bts.iter().enumerate() {
                let on = row == 0 && i == btn_idx;
                let round = label.is_empty();
                let g = galley(p, label, semi(17.0), Color32::BLACK, 400.0, 1);
                let bw = if round { 52.0 } else { g.size().x + 84.0 };
                let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 52.0));
                let r2 = if on { r.expand(3.0) } else { r };
                let resp = ui.interact(r, ui.id().with(("tvdbtn", i)), Sense::click());
                let primary = i == 0 && !round;
                let fill = if on { Color32::WHITE } else if primary { wa(0xE6) } else { Color32::from_rgba_unmultiplied(0x76, 0x76, 0x76, 0x59) };
                let fg = if on || primary { Color32::BLACK } else { Color32::WHITE };
                p.rect_filled(r2, CornerRadius::same(27), fill);
                if round {
                    p.text(r2.center(), Align2::CENTER_CENTER, *glyph, icon(19.0), fg);
                } else {
                    p.text(Pos2::new(r2.min.x + 34.0, r2.center().y), Align2::CENTER_CENTER, *glyph, icon(18.0), fg);
                    let g = galley(p, label, semi(17.0), fg, 400.0, 1);
                    p.galley(Pos2::new(r2.min.x + 56.0, r2.center().y - g.size().y / 2.0), g, fg);
                }
                if resp.clicked() {
                    click = Some(*what);
                }
                if resp.hovered() && self.mouse_nav {
                    if let Some(d) = self.detail.as_mut() {
                        d.row = 0;
                        d.btn = i;
                    }
                }
                bx = r.max.x + 12.0;
            }
            if let Some(wh) = click {
                play(Sfx::Select);
                self.detail_do(app, wh);
                return;
            }
            y -= 22.0;
            let plot = it.r().plot.clone();
            if !plot.is_empty() {
                let g = galley(p, &plot, text(16.5), wa(0xEB), w, if series { 2 } else { 4 });
                y -= g.size().y;
                p.galley(Pos2::new(x, y), g, wa(0xEB));
                y -= 12.0;
            }
            // the cast, on the right
            let cast = rows::cast_of(&it.r());
            let dir = it.r().director.clone();
            let mut people = String::new();
            if !cast.is_empty() {
                people = format!("Starring  {}", cast.iter().take(4).cloned().collect::<Vec<_>>().join(", "));
            }
            if !dir.is_empty() {
                people = if people.is_empty() { format!("Directed by {}", dir) } else { format!("{}\nDirected by {}", people, dir) };
            }
            if !people.is_empty() {
                let g = galley(p, &people, text(15.0), Color32::WHITE, 340.0, 4);
                p.galley(Pos2::new(full.max.x - 56.0 - 340.0, y - g.size().y + 40.0), g, Color32::WHITE);
            }
        }
        // the meta and the title (or its logo), the kicker
        let nseasons = seasons_of(&it).len();
        let extra = if nseasons > 0 { format!("{} {}", nseasons, if nseasons == 1 { "Season" } else { "Seasons" }) } else if series && it.r().episodes.is_none() { "Loading...".into() } else { String::new() };
        let mut mi = it.r().clone();
        if series {
            mi.duration.clear();
        }
        let (parts, rating) = meta_parts(&mi, Some(&extra), false);
        if !parts.is_empty() || rating.is_some() {
            y -= 24.0;
            draw_meta(p, Pos2::new(x, y), &parts, rating, w);
            y -= 14.0;
        }
        let logo = it.r().logo.clone();
        let mut drew = false;
        if !logo.is_empty() {
            if let Some(pc) = self.imgs.get(ctx, &logo, 700, 0) {
                let (id, sz) = (pc.tex.id(), pc.size);
                let maxh = if compact { 80.0 } else { 140.0 };
                let k = (520.0 / sz[0] as f32).min(maxh / sz[1] as f32);
                let s = Vec2::new(sz[0] as f32 * k, sz[1] as f32 * k);
                y -= s.y;
                p.image(id, Rect::from_min_size(Pos2::new(x, y), s), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                drew = true;
            }
        }
        if !drew {
            let size = if compact { 40.0 } else if series { 50.0 } else { 62.0 };
            let g = galley(p, &it.r().title, black(size), Color32::WHITE, w, 2);
            y -= g.size().y;
            p.galley(Pos2::new(x, y), g, Color32::WHITE);
        }
        y -= 12.0;
        let mut kick = vec![if series { "SHOWS".to_string() } else if it.r().kind == "live" { "LIVE".into() } else { "MOVIES".into() }];
        kick.extend(genres2(&it.r()).iter().map(|g| g.to_uppercase()));
        let ks = kick.iter().map(|k| spaced(k)).collect::<Vec<_>>().join("   ·   ");
        let g = galley(p, &ks, semi(13.5), wa(0xD9), w, 1);
        y -= g.size().y;
        p.galley(Pos2::new(x, y), g, wa(0xD9));
    }

    // ---------- browsing by category ----------
    fn draw_browse(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, dt: f32) {
        let chans = self.browse_chans();
        let list = self.browse_list();
        let Some(b) = self.browse.as_ref() else { return };
        let (cat, idx, in_grid, status) = (b.cat, b.idx, b.in_grid, b.status.clone());
        let groups: Vec<(String, usize)> = b.data.as_ref().map(|d| d.groups.iter().map(|g| (g.0.clone(), g.1.len())).collect()).unwrap_or_default();
        let top = full.min.y + 100.0;
        // the categories down the left
        let cw = 290.0;
        let cat_target = (cat as f32 * 48.0 - (full.height() - 100.0) * 0.4).max(0.0);
        let b = self.browse.as_mut().unwrap();
        ease(&mut b.cat_y, cat_target, dt, 12.0);
        let cy0 = b.cat_y;
        let cp = p.with_clip_rect(Rect::from_min_max(Pos2::new(full.min.x, top), Pos2::new(full.min.x + cw + 40.0, full.max.y)));
        let mut pick_cat = None;
        for (i, (name, n)) in groups.iter().enumerate() {
            let y = top + 4.0 + i as f32 * 48.0 - cy0;
            if y > full.max.y || y < top - 50.0 {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(full.min.x + 36.0, y), Vec2::new(cw - 10.0, 44.0));
            let on = i == cat;
            let focused = on && !in_grid && self.zone == Z::Browse;
            let resp = ui.interact(r.intersect(cp.clip_rect()), ui.id().with(("tvcat", i)), Sense::click());
            if focused {
                cp.rect_filled(r, CornerRadius::same(12), Color32::WHITE);
            } else if on {
                cp.rect_filled(r, CornerRadius::same(12), wa(0x2E));
            } else if resp.hovered() {
                cp.rect_filled(r, CornerRadius::same(12), wa(0x14));
            }
            let fg = if focused { Color32::BLACK } else if on { Color32::WHITE } else { wa(0xB3) };
            let ng = galley(&cp, &n.to_string(), semi(13.5), fg, 80.0, 1);
            let nw = ng.size().x;
            cp.galley(Pos2::new(r.max.x - 14.0 - nw, r.center().y - ng.size().y / 2.0), ng, fg);
            line(&cp, Pos2::new(r.min.x + 16.0, r.center().y - 11.0), name, semi(16.5), fg, r.width() - 40.0 - nw);
            if resp.clicked() {
                pick_cat = Some(i);
            }
        }
        if let Some(i) = pick_cat {
            if let Some(b) = self.browse.as_mut() {
                b.cat = i;
                b.idx = 0;
                b.grid_y = 0.0;
                b.in_grid = false;
            }
            self.zone = Z::Browse;
            play(Sfx::Move);
        }
        // what's in the picked one
        let gx = full.min.x + cw + 50.0;
        let gw = full.max.x - gx - 30.0;
        if let Some((name, _)) = groups.get(cat) {
            line(p, Pos2::new(gx + 8.0, top - 4.0), name, black(26.0), Color32::WHITE, gw);
        }
        if !status.is_empty() {
            lines(p, Pos2::new(gx + 8.0, top + 40.0), &status, text(16.0), wa(0x99), gw - 40.0, 4);
        }
        let (tw, th) = if chans { (204.0, 138.0) } else { (156.0, 234.0) };
        let gap = 16.0;
        let cols = ((gw + gap) / (tw + gap)).floor().max(1.0) as usize;
        BROWSE_COLS.with(|c| c.set(cols));
        let rowh = th + if chans { 16.0 } else { 46.0 };
        let gy0 = top + 46.0;
        let target = if in_grid { ((idx / cols) as f32 * rowh - (full.max.y - gy0) * 0.35).max(0.0) } else { self.browse.as_ref().map(|b| b.grid_y).unwrap_or(0.0).min(((idx / cols) as f32 * rowh).max(0.0)) };
        let b = self.browse.as_mut().unwrap();
        if ease(&mut b.grid_y, target, dt, 12.0) {
            ctx.request_repaint();
        }
        let gy = b.grid_y;
        let gp = p.with_clip_rect(Rect::from_min_max(Pos2::new(gx - 10.0, gy0 - 10.0), full.max));
        let mut act = None;
        for (i, it) in list.iter().enumerate() {
            let (c, rr) = (i % cols, i / cols);
            let y = gy0 + rr as f32 * rowh - gy;
            if y > full.max.y {
                break;
            }
            if y + rowh < gy0 - 20.0 {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(gx + c as f32 * (tw + gap), y), Vec2::new(tw, th));
            let on = in_grid && i == idx && self.zone == Z::Browse;
            let resp = ui.interact(r.intersect(gp.clip_rect()), ui.id().with(("tvgrid", i)), Sense::click());
            if resp.hovered() && self.mouse_nav && !(in_grid && i == idx) {
                if let Some(b) = self.browse.as_mut() {
                    b.in_grid = true;
                    b.idx = i;
                }
            }
            self.tile(ctx, &gp, r, it, on, chans);
            if !chans {
                line(&gp, Pos2::new(r.min.x + 3.0, r.max.y + 10.0), &it.r().title, semi(13.5), wa(0xD9), tw);
            }
            if resp.clicked() {
                act = Some(i);
            }
            if resp.secondary_clicked() {
                self.actions(it);
            }
        }
        if let Some(i) = act {
            if let Some(it) = list.get(i).cloned() {
                if let Some(b) = self.browse.as_mut() {
                    b.idx = i;
                    b.in_grid = true;
                }
                if chans {
                    self.play(app, it, Some(list.clone()));
                } else {
                    self.pick(app, it, Some(list.clone()));
                }
            }
        }
        // the wheel scrolls the grid
        let wheel = ui.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 {
            if let Some(b) = self.browse.as_mut() {
                let rows_n = list.len().div_ceil(cols);
                b.grid_y = (b.grid_y - wheel).clamp(0.0, (rows_n as f32 * rowh - 200.0).max(0.0));
            }
        }
    }

    // ---------- the TV guide ----------
    fn draw_guide(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, dt: f32) {
        let Some(g) = self.guide.as_ref() else { return };
        let (idx, status, chans, guide) = (g.idx, g.status.clone(), g.chans.clone(), g.guide.clone());
        let top = full.min.y + 110.0;
        line(p, Pos2::new(full.min.x + 64.0, top - 10.0), "TV Guide", black(26.0), Color32::WHITE, 400.0);
        let now = chrono::Local::now();
        line(p, Pos2::new(full.min.x + 64.0, top + 26.0), &format!("Now, {}", now.format("%H:%M")), text(14.0), wa(0x99), 400.0);
        if !status.is_empty() && chans.is_empty() {
            lines(p, Pos2::new(full.min.x + 64.0, top + 60.0), &status, text(16.0), wa(0x99), full.width() - 128.0, 3);
            return;
        }
        let rh = 76.0;
        let y0 = top + 60.0;
        let target = (idx as f32 * rh - (full.max.y - y0) * 0.4).max(0.0);
        let gy = {
            let g = self.guide.as_mut().unwrap();
            if ease(&mut g.y, target, dt, 12.0) {
                ctx.request_repaint();
            }
            g.y
        };
        let cp = p.with_clip_rect(Rect::from_min_max(Pos2::new(full.min.x, y0 - 6.0), full.max));
        let mut play_i = None;
        for (i, c) in chans.iter().enumerate() {
            let y = y0 + i as f32 * rh - gy;
            if y > full.max.y {
                break;
            }
            if y + rh < y0 - 10.0 {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(full.min.x + 56.0, y), Vec2::new(full.width() - 112.0, rh - 8.0));
            let on = i == idx && self.zone == Z::Guide;
            let resp = ui.interact(r.intersect(cp.clip_rect()), ui.id().with(("tvguide", i)), Sense::click());
            if resp.hovered() && self.mouse_nav {
                if let Some(g) = self.guide.as_mut() {
                    g.idx = i;
                }
                self.zone = Z::Guide;
            }
            cp.rect_filled(r, CornerRadius::same(12), if on { wa(0x2E) } else { wa(0x0D) });
            if on {
                cp.rect_stroke(r, CornerRadius::same(12), Stroke::new(2.0_f32, Color32::WHITE), StrokeKind::Inside);
            }
            // the logo and the name
            let lr = Rect::from_min_size(r.min + Vec2::new(10.0, 8.0), Vec2::new(92.0, r.height() - 16.0));
            cp.rect_filled(lr, CornerRadius::same(8), hex("#16191d"));
            let logo = c.r().image.clone();
            if !logo.is_empty() {
                if let Some(pc) = self.imgs.get(ctx, &logo, 200, 0) {
                    let (id, sz) = (pc.tex.id(), pc.size);
                    pic_fit(&cp, lr.shrink(8.0), id, sz, Color32::WHITE);
                }
            }
            line(&cp, Pos2::new(lr.max.x + 14.0, r.min.y + 14.0), &c.r().title, semi(16.0), Color32::WHITE, 230.0);
            if is_fav(c) {
                cp.text(Pos2::new(lr.max.x + 22.0, r.max.y - 18.0), Align2::CENTER_CENTER, "\u{E735}", icon(12.0), hex("#f2c230"));
            }
            // now and next
            let px = lr.max.x + 260.0;
            let pw = (r.max.x - px - 20.0) / 2.0;
            let progs = guide.as_ref().and_then(|g| tv_free::for_channel(g, &c.r()));
            match progs {
                Some(l) => {
                    let (now_p, next_p) = tv_free::now_and_next(&l);
                    if let Some(n) = now_p {
                        line(&cp, Pos2::new(px, r.min.y + 12.0), &n.title, semi(16.0), Color32::WHITE, pw - 20.0);
                        line(&cp, Pos2::new(px, r.min.y + 36.0), &format!("{} – {}", n.start.format("%H:%M"), n.stop.format("%H:%M")), text(13.0), wa(0x99), pw - 20.0);
                        let span = (n.stop - n.start).num_seconds().max(1) as f32;
                        let f = ((now - n.start).num_seconds() as f32 / span).clamp(0.0, 1.0);
                        let br = Rect::from_min_size(Pos2::new(px, r.max.y - 12.0), Vec2::new(pw - 30.0, 3.0));
                        cp.rect_filled(br, CornerRadius::same(1), wa(0x33));
                        cp.rect_filled(Rect::from_min_size(br.min, Vec2::new(br.width() * f, 3.0)), CornerRadius::same(1), accent());
                    } else {
                        line(&cp, Pos2::new(px, r.min.y + 24.0), "Nothing in the guide right now", text(14.0), wa(0x66), pw - 20.0);
                    }
                    if let Some(n) = next_p {
                        line(&cp, Pos2::new(px + pw, r.min.y + 12.0), &n.title, semi(15.0), wa(0xB3), pw - 10.0);
                        line(&cp, Pos2::new(px + pw, r.min.y + 36.0), &format!("Next, {}", n.start.format("%H:%M")), text(13.0), wa(0x80), pw - 10.0);
                    }
                }
                None => {
                    line(&cp, Pos2::new(px, r.min.y + 24.0), if guide.is_some() { "No guide for this channel" } else { "Loading the TV guide..." }, text(14.0), wa(0x66), pw * 2.0);
                }
            }
            if resp.clicked() {
                play_i = Some(i);
            }
        }
        if let Some(i) = play_i {
            if let Some(g) = self.guide.as_mut() {
                g.idx = i;
            }
            let c = chans[i].clone();
            self.play(app, c, Some(chans.clone()));
        }
        let wheel = ui.input(|i| i.raw_scroll_delta.y);
        if wheel != 0.0 && self.wheel_at.elapsed() > Duration::from_millis(90) {
            self.wheel_at = Instant::now();
            if let Some(g) = self.guide.as_mut() {
                g.idx = (g.idx as i32 + if wheel < 0.0 { 1 } else { -1 }).clamp(0, g.chans.len().saturating_sub(1) as i32) as usize;
            }
        }
    }

    // ---------- a menu (tracks, languages, an item's actions) ----------
    fn draw_menu(&mut self, app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, dt: f32) {
        let Some(m) = self.menu.as_mut() else { return };
        let w = 420.0;
        let rh = 46.0;
        let maxh = full.height() - 200.0;
        let h = (m.items.len() as f32 * rh + 80.0).min(maxh);
        let card = Rect::from_min_size(Pos2::new(full.max.x - w - 48.0, full.max.y - h - 120.0), Vec2::new(w, h));
        p.rect_filled(card.translate(Vec2::new(0.0, 10.0)).expand(6.0), CornerRadius::same(24), ba(0x80));
        p.rect_filled(card, CornerRadius::same(20), Color32::from_rgba_unmultiplied(20, 22, 26, 0xF2));
        line(p, card.min + Vec2::new(24.0, 20.0), &m.title, black(20.0), Color32::WHITE, w - 48.0);
        let list_top = card.min.y + 62.0;
        let vis = card.max.y - 12.0 - list_top;
        let target = (m.idx as f32 * rh - vis * 0.5 + rh / 2.0).clamp(0.0, (m.items.len() as f32 * rh - vis).max(0.0));
        ease(&mut m.y, target, dt, 14.0);
        let cp = p.with_clip_rect(Rect::from_min_max(Pos2::new(card.min.x, list_top), Pos2::new(card.max.x, card.max.y - 12.0)));
        let mut click = None;
        for (i, (label, on, _)) in m.items.iter().enumerate() {
            let y = list_top + i as f32 * rh - m.y;
            if y > card.max.y || y + rh < list_top {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(card.min.x + 12.0, y), Vec2::new(w - 24.0, rh - 2.0));
            let sel = i == m.idx;
            let resp = ui.interact(r.intersect(cp.clip_rect()), ui.id().with(("tvmenu", i)), Sense::click());
            if resp.hovered() && self.mouse_nav {
                m.idx = i;
            }
            cp.rect_filled(r, CornerRadius::same(10), if sel { Color32::WHITE } else { Color32::TRANSPARENT });
            let fg = if sel { Color32::BLACK } else { Color32::WHITE };
            if *on {
                cp.text(Pos2::new(r.min.x + 20.0, r.center().y), Align2::CENTER_CENTER, "\u{E73E}", icon(15.0), fg);
            }
            line(&cp, Pos2::new(r.min.x + 40.0, r.center().y - 11.0), label, semi(16.5), fg, r.width() - 52.0);
            if resp.clicked() {
                click = Some(i);
            }
        }
        if let Some(i) = click {
            m.idx = i;
            self.menu_input(app, None, "a");
        }
        let _ = app;
    }

    // ---------- the player ----------
    fn draw_player(&mut self, app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, p: &egui::Painter, full: Rect, _dt: f32) {
        let tools = self.tools();
        let Some(pl) = self.play.as_ref() else { return };
        // the picture, at its own shape
        if let Some(tex) = pl.tex {
            // mpv draws at the window's size and keeps the picture's shape itself (black bars where it's narrower)
            p.image(tex, full, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let (title, sub, live, started, paused, pos, dur, idle, loaded_at, tool, mini) = {
            let i = pl.it.r();
            let sub = match i.kind.as_str() {
                "live" => format!("LIVE{}", if i.group.is_empty() { String::new() } else { format!("  •  {}", i.group) }),
                "episode" => format!("{}{}", if i.season > 0 { format!("S{} E{}  •  ", i.season, i.episode) } else { String::new() }, i.group),
                _ => i.year.clone(),
            };
            let t = pl.zap_to.as_ref().map(|z| z.r().title.clone()).unwrap_or_else(|| i.title.clone());
            (t, sub, i.kind == "live", pl.started, pl.paused, pl.pos, pl.dur, pl.idle, pl.loaded_at, pl.tool, pl.mini)
        };
        // the mouse wakes the controls; a click on the picture pauses
        let moved = ui.input(|i| i.pointer.delta().length() > 1.0);
        if moved {
            if let Some(pl) = self.play.as_mut() {
                pl.awake_until = Instant::now() + Duration::from_secs(3);
            }
        }
        let up = self.play.as_ref().map(|x| x.awake_until > Instant::now()).unwrap_or(false) || paused || tool >= 0 || self.menu.is_some() || mini.is_some() || !started;
        ctx.set_cursor_icon(if up { egui::CursorIcon::Default } else { egui::CursorIcon::None });
        let bg = ui.interact(full, ui.id().with("tvvideo"), Sense::click());
        if bg.clicked() && up {
            self.pause();
        }
        if bg.double_clicked() {
            app.toggle_fullscreen(ctx);
        }
        if !started {
            let t = if idle && loaded_at.elapsed() > Duration::from_secs(2) { "" } else { "Loading..." };
            p.text(full.center(), Align2::CENTER_CENTER, t, semi(20.0), wa(0xCC));
        }
        if !up {
            return;
        }
        // the top: what's playing
        vfade(p, Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + 170.0)), ba(0xCC), ba(0));
        line(p, full.min + Vec2::new(40.0, 32.0), &title, black(30.0), Color32::WHITE, full.width() - 260.0);
        line(p, full.min + Vec2::new(42.0, 76.0), &sub, semi(15.0), wa(0xB3), full.width() - 260.0);
        let state = if !started { "Loading..." } else if paused { "Paused" } else if live || dur <= 0.0 { "● LIVE" } else { "" };
        if !state.is_empty() {
            let g = galley(p, state, semi(15.0), if state.starts_with('●') { accent() } else { Color32::WHITE }, 300.0, 1);
            p.galley(Pos2::new(full.max.x - 40.0 - g.size().x, full.min.y + 40.0), g, Color32::WHITE);
        }
        // the bottom: where you are, the buttons
        vfade(p, Rect::from_min_max(Pos2::new(full.min.x, full.max.y - 200.0), full.max), ba(0), ba(0xD9));
        if !live {
            let times = format!("{}  /  {}", time_text(pos), if dur > 0.0 { time_text(dur) } else { "–".into() });
            let tg = galley(p, &times, semi(15.0), Color32::WHITE, 300.0, 1);
            let bar = Rect::from_min_max(Pos2::new(full.min.x + 40.0, full.max.y - 128.0), Pos2::new(full.max.x - 58.0 - tg.size().x, full.max.y - 123.0));
            p.galley(Pos2::new(bar.max.x + 18.0, bar.center().y - tg.size().y / 2.0), tg, Color32::WHITE);
            let hit = bar.expand2(Vec2::new(0.0, 11.0));
            let resp = ui.interact(hit, ui.id().with("tvseek"), Sense::click_and_drag());
            let f = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
            p.rect_filled(bar, CornerRadius::same(3), wa(0x4D));
            p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height())), CornerRadius::same(3), accent());
            p.circle_filled(Pos2::new(bar.min.x + bar.width() * f, bar.center().y), 8.0, accent());
            if resp.clicked() || resp.dragged() {
                if let Some(mp) = resp.interact_pointer_pos() {
                    let ff = ((mp.x - bar.min.x) / bar.width()).clamp(0.0, 1.0);
                    if let Some(pl) = self.player.as_ref() {
                        pl.command(&["seek", &format!("{:.3}", ff * 100.0), "absolute-percent"]);
                    }
                    if let Some(x) = self.play.as_mut() {
                        x.pos = ff as f64 * dur;
                        x.seeking = true;
                    }
                }
            }
        }
        // the buttons: left the time ones, right the menus
        let y = full.max.y - 100.0;
        let mut lx = full.min.x + 30.0;
        let mut rights: Vec<(usize, &'static str, &'static str, &'static str)> = vec![];
        let mut click = None;
        for (i, (what, glyph, label)) in tools.iter().enumerate() {
            let left = matches!(*what, "pause" | "back10" | "fwd10" | "fwd30");
            if !left {
                rights.push((i, what, glyph, label));
                continue;
            }
            let r = self.tool_button(ui, p, Pos2::new(lx, y), i, glyph, label, tool == i as i32, *what == "pause", &mut click, what);
            lx = r.max.x + 8.0;
        }
        // the right ones, laid out from the right edge
        let mut widths = vec![];
        for (_, _, _, label) in &rights {
            let g = galley(p, label, semi(16.0), Color32::WHITE, 300.0, 1);
            widths.push(if label.is_empty() { 50.0 } else { g.size().x + 36.0 + 29.0 });
        }
        let mut rx = full.max.x - 30.0 - widths.iter().sum::<f32>() - 8.0 * rights.len() as f32;
        for (k, (i, what, glyph, label)) in rights.iter().enumerate() {
            let r = self.tool_button(ui, p, Pos2::new(rx, y), *i, glyph, label, tool == *i as i32, false, &mut click, what);
            rx = r.max.x + 8.0;
            let _ = k;
        }
        if let Some(w) = click {
            play(Sfx::Select);
            self.tool_do(app, w);
        }
        // the channel list (live)
        if let (Some(mi), Some(list)) = (mini, self.play.as_ref().and_then(|x| x.list.clone())) {
            let card = Rect::from_min_size(Pos2::new(full.min.x + 40.0, full.min.y + 120.0), Vec2::new(380.0, full.height() - 300.0));
            p.rect_filled(card, CornerRadius::same(20), Color32::from_rgba_unmultiplied(20, 22, 26, 0xF2));
            line(p, card.min + Vec2::new(22.0, 18.0), "Channels", black(20.0), Color32::WHITE, 300.0);
            let rh = 52.0;
            let top = card.min.y + 60.0;
            let vis = ((card.max.y - top - 10.0) / rh).floor().max(1.0) as usize;
            let first = mi.saturating_sub(vis / 2).min(list.len().saturating_sub(vis));
            let cur = self.play.as_ref().map(|x| x.it.key()).unwrap_or_default();
            for (k, c) in list.iter().enumerate().skip(first).take(vis) {
                let r = Rect::from_min_size(Pos2::new(card.min.x + 10.0, top + (k - first) as f32 * rh), Vec2::new(card.width() - 20.0, rh - 4.0));
                let on = k == mi;
                let resp = ui.interact(r, ui.id().with(("tvmini", k)), Sense::click());
                p.rect_filled(r, CornerRadius::same(10), if on { Color32::WHITE } else { Color32::TRANSPARENT });
                let fg = if on { Color32::BLACK } else { Color32::WHITE };
                line(p, Pos2::new(r.min.x + 14.0, r.center().y - 10.0), &format!("{}  {}", k + 1, c.r().title), semi(15.5), fg, r.width() - 50.0);
                if c.key() == cur {
                    p.circle_filled(Pos2::new(r.max.x - 18.0, r.center().y), 5.0, accent());
                }
                if resp.clicked() {
                    if let Some(x) = self.play.as_mut() {
                        x.mini = None;
                    }
                    let l = list.clone();
                    self.play(app, c.clone(), Some(l));
                    return;
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn tool_button(&mut self, ui: &mut egui::Ui, p: &egui::Painter, at: Pos2, i: usize, glyph: &str, label: &str, on: bool, big: bool, click: &mut Option<&'static str>, what: &'static str) -> Rect {
        let g = galley(p, label, semi(16.0), Color32::WHITE, 300.0, 1);
        let w = if label.is_empty() { 50.0 } else { g.size().x + 36.0 + 29.0 };
        let r = Rect::from_min_size(at, Vec2::new(w, 50.0));
        let resp = ui.interact(r, ui.id().with(("tvtool", i)), Sense::click());
        let r2 = if on { r.expand(2.0) } else { r };
        p.rect_filled(r2, CornerRadius::same(25), if on { Color32::WHITE } else if resp.hovered() { wa(0x33) } else { Color32::TRANSPARENT });
        let fg = if on { Color32::BLACK } else { Color32::WHITE };
        if label.is_empty() {
            p.text(r2.center(), Align2::CENTER_CENTER, glyph, icon(if big { 26.0 } else { 20.0 }), fg);
        } else {
            p.text(Pos2::new(r2.min.x + 28.0, r2.center().y), Align2::CENTER_CENTER, glyph, icon(20.0), fg);
            let g = galley(p, label, semi(16.0), fg, 300.0, 1);
            p.galley(Pos2::new(r2.min.x + 47.0, r2.center().y - g.size().y / 2.0), g, fg);
        }
        if resp.clicked() {
            *click = Some(what);
        }
        r
    }
}
