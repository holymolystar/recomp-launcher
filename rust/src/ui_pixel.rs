// Pixel art (PixelArt.cs): draw a game's icon yourself, pixel by pixel, with the controller or the mouse. It opens on
// the game with its own icon turned into 32 x 32 pixels to start from, and saves to icons\<id>.png (with a .pixel
// file beside it so it's shown sharp), the picture the launcher shows for that game everywhere. Every game drawn this
// way shares the same grid and palette, so a row of them looks like one set.
// Controller: the stick / d-pad moves; A paints (hold A while moving to draw a line), X erases (hold it too), Y fills
// the area, LB / RB pick the colour, RT takes the colour under the cursor, LT undoes, View clears, Menu saves,
// B leaves (twice when there are changes). Mouse: left paints, right erases, the wheel picks the colour.
// Keyboard: arrows, Space paint, Delete erase, F fill, Q / E colour, Ctrl+Z undo, Ctrl+S save, Escape leave.
use super::*;
use crate::sound::{play, Sfx};

const N: usize = 32;
const CELL: f32 = 16.0;
// 32 colours: greys, then warm to cool, light and dark of each
const PALETTE: [&str; 32] = [
    "#00000000", "#000000", "#3b3b4f", "#6b6b85", "#a3a3b8", "#ffffff", "#5a2d1e", "#9c5a3c", "#e8a57c", "#ffd9b8", "#7a1f2b", "#d8323c", "#ff7a7a", "#c24d00", "#ff8a1c", "#ffc94d", "#fff27a", "#2b5a1e", "#3fa34d",
    "#8ce06b", "#0f4a4a", "#1fa6a0", "#7fe3d6", "#1c2f7a", "#2f6ae0", "#6fb4ff", "#b8e4ff", "#3d1f6e", "#7b4ce0", "#c49cff", "#a1246e", "#ff6ec7",
];

pub struct Pixel {
    pub g: usize,
    data: Vec<[u8; 4]>,
    undo: Vec<Vec<[u8; 4]>>,
    x: usize,
    y: usize,
    color: usize,
    changed: bool,
    leave_asked: bool,
    clear_asked: bool,
    msg: String,
    tex: Option<egui::TextureHandle>,
    dirty: bool,
    mouse_down: bool,
}

fn rgba(hex_s: &str) -> [u8; 4] {
    let c = hex(hex_s);
    if hex_s.len() == 9 {
        [0, 0, 0, 0]
    } else {
        [c.r(), c.g(), c.b(), 255]
    }
}

impl Pixel {
    fn undo_point(&mut self) {
        self.undo.push(self.data.clone());
        if self.undo.len() > 60 {
            self.undo.remove(0);
        }
        self.clear_asked = false;
    }
    fn set(&mut self, x: usize, y: usize, c: [u8; 4]) {
        if x >= N || y >= N || self.data[y * N + x] == c {
            return;
        }
        self.data[y * N + x] = c;
        self.changed = true;
        self.leave_asked = false;
        self.dirty = true;
    }
    fn paint(&mut self, erase: bool) {
        let c = if erase || self.color == 0 { [0, 0, 0, 0] } else { rgba(PALETTE[self.color]) };
        self.set(self.x, self.y, c);
    }
    /// the area of one colour under the cursor, filled with the picked colour
    fn fill(&mut self) {
        let from = self.data[self.y * N + self.x];
        let to = if self.color == 0 { [0, 0, 0, 0] } else { rgba(PALETTE[self.color]) };
        if from == to {
            play(Sfx::Bump);
            return;
        }
        self.undo_point();
        let mut todo = vec![self.y * N + self.x];
        while let Some(i) = todo.pop() {
            if self.data[i] != from {
                continue;
            }
            self.data[i] = to;
            let (x, y) = (i % N, i / N);
            if x > 0 {
                todo.push(i - 1);
            }
            if x < N - 1 {
                todo.push(i + 1);
            }
            if y > 0 {
                todo.push(i - N);
            }
            if y < N - 1 {
                todo.push(i + N);
            }
        }
        self.changed = true;
        self.leave_asked = false;
        self.dirty = true;
        play(Sfx::Select);
    }
    fn undo(&mut self) {
        match self.undo.pop() {
            Some(d) => {
                self.data = d;
                self.changed = true;
                self.dirty = true;
                play(Sfx::Back);
            }
            None => play(Sfx::Bump),
        }
    }
    fn eyedrop(&mut self) {
        let c = self.data[self.y * N + self.x];
        let mut best = 0;
        if c[3] != 0 {
            let mut bd = f64::MAX;
            for (i, h) in PALETTE.iter().enumerate().skip(1) {
                let p = rgba(h);
                let d: f64 = (0..3).map(|k| (p[k] as f64 - c[k] as f64).powi(2)).sum();
                if d < bd {
                    bd = d;
                    best = i;
                }
            }
        }
        self.color = best;
        play(Sfx::Select);
    }
    fn clear(&mut self) {
        if !self.clear_asked {
            self.clear_asked = true;
            self.msg = "Start again with an empty picture? Press it again to clear.".into();
            play(Sfx::Bump);
            return;
        }
        self.clear_asked = false;
        self.undo_point();
        self.data = vec![[0; 4]; N * N];
        self.changed = true;
        self.dirty = true;
        self.msg = "Cleared. LT (or Undo) brings it back.".into();
        play(Sfx::Select);
    }
    fn pick_color(&mut self, i: i64) {
        let n = PALETTE.len() as i64;
        self.color = (((i % n) + n) % n) as usize;
    }
}

impl App {
    pub fn open_pixel_art(&mut self, g: usize) {
        if g >= self.games.len() {
            play(Sfx::Bump);
            return;
        }
        // the game's icon as 32 x 32 pixels: the colour from the middle of each block (sharp, as pixel art is)
        let face = crate::icons::load(&self.games[g], false, || {});
        let mut data = vec![[0u8; 4]; N * N];
        let (w, h) = (face.w, face.h);
        if w > 0 && h > 0 && face.rgba.len() >= w * h * 4 {
            let sz = w.min(h);
            let (ox, oy) = ((w - sz) / 2, (h - sz) / 2);
            for y in 0..N {
                for x in 0..N {
                    let sx = (ox + ((x as f64 + 0.5) * sz as f64 / N as f64) as usize).min(w - 1);
                    let sy = (oy + ((y as f64 + 0.5) * sz as f64 / N as f64) as usize).min(h - 1);
                    let i = (sy * w + sx) * 4;
                    let c = &face.rgba[i..i + 4];
                    data[y * N + x] = if c[3] < 0x60 { [0, 0, 0, 0] } else { [c[0], c[1], c[2], 255] };
                }
            }
        }
        self.pixel = Some(Pixel {
            g,
            data,
            undo: vec![],
            x: N / 2,
            y: N / 2,
            color: 5,
            changed: false,
            leave_asked: false,
            clear_asked: false,
            msg: String::new(),
            tex: None,
            dirty: true,
            mouse_down: false,
        });
        play(Sfx::Open);
    }
    fn pixel_leave(&mut self) {
        let Some(px) = self.pixel.as_mut() else { return };
        if px.changed && !px.leave_asked {
            px.leave_asked = true;
            px.msg = "Not saved yet. Press B again to leave without saving, or Menu to save.".into();
            play(Sfx::Bump);
            return;
        }
        self.pixel = None;
        play(Sfx::Back);
    }
    /// saved as a sharp 256 x 256 picture: icons\<id>.png, which the launcher uses for the game from then on
    fn pixel_save(&mut self) {
        let Some(px) = self.pixel.as_mut() else { return };
        let g = &self.games[px.g];
        let (id, name) = (g.id.clone(), g.name.clone());
        let res = (|| -> Result<(), String> {
            const S: usize = 256;
            let k = S / N;
            let mut big = Vec::with_capacity(S * S * 4);
            for y in 0..S {
                for x in 0..S {
                    big.extend_from_slice(&px.data[(y / k) * N + x / k]);
                }
            }
            let dir = data::paths().root.join("icons");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for ext in ["jpg", "jpeg"] {
                let old = dir.join(format!("{}.{}", id, ext));
                if old.is_file() {
                    let _ = std::fs::rename(&old, dir.join(format!("{}.{}.before-pixel-art", id, ext)));
                }
            }
            image::RgbaImage::from_raw(S as u32, S as u32, big).ok_or("bad picture")?.save(dir.join(format!("{}.png", id))).map_err(|e| e.to_string())?;
            std::fs::write(dir.join(format!("{}.pixel", id)), "drawn in Pixel art: shown sharp").map_err(|e| e.to_string())?;
            Ok(())
        })();
        match res {
            Ok(()) => {
                px.changed = false;
                px.leave_asked = false;
                px.msg = format!("Saved: {} shows your pixel art now.", name);
                play(Sfx::Select);
                let gi = px.g;
                self.reload_face(gi);
                let teal = self.pal.teal();
                self.set_step(format!("{}: your pixel art is its icon now (icons\\{}.png).", name, id), teal);
            }
            Err(e) => {
                px.msg = format!("Couldn't save: {}", e);
                play(Sfx::Bump);
            }
        }
    }
    /// held on the controller or the keyboard while moving: a line
    fn held(&self, ctx: &egui::Context, south: bool) -> bool {
        let key = ctx.input(|i| if south { i.key_down(egui::Key::Space) } else { i.key_down(egui::Key::Delete) });
        key || self.gilrs.as_ref().map(|g| g.gamepads().any(|(_, p)| p.is_pressed(if south { gilrs::Button::South } else { gilrs::Button::West }))).unwrap_or(false)
    }
    pub fn pixel_input(&mut self, mv: Option<crate::app::Dir>, act: Option<&str>, ctx: &egui::Context) {
        use crate::app::Dir;
        if let Some(a) = act {
            match a {
                "b" => self.pixel_leave(),
                "menu" => self.pixel_save(),
                "view" => {
                    if let Some(p) = self.pixel.as_mut() {
                        p.clear();
                    }
                }
                "full" => self.toggle_fullscreen(ctx),
                _ => {
                    let Some(p) = self.pixel.as_mut() else { return };
                    match a {
                        "lb" | "rb" => {
                            p.pick_color(p.color as i64 + if a == "lb" { -1 } else { 1 });
                            play(Sfx::Move);
                        }
                        "lt" => p.undo(),
                        "rt" => p.eyedrop(),
                        "y" => p.fill(),
                        "a" | "x" => {
                            p.undo_point();
                            p.paint(a == "x");
                        }
                        _ => {}
                    }
                }
            }
            return;
        }
        let Some(d) = mv else { return };
        let (hold_a, hold_x) = (self.held(ctx, true), self.held(ctx, false));
        let Some(p) = self.pixel.as_mut() else { return };
        let (dx, dy): (i32, i32) = match d {
            Dir::Left => (-1, 0),
            Dir::Right => (1, 0),
            Dir::Up => (0, -1),
            Dir::Down => (0, 1),
        };
        let nx = (p.x as i32 + dx).clamp(0, N as i32 - 1) as usize;
        let ny = (p.y as i32 + dy).clamp(0, N as i32 - 1) as usize;
        if nx == p.x && ny == p.y {
            play(Sfx::Bump);
            return;
        }
        p.x = nx;
        p.y = ny;
        if hold_a {
            p.paint(false);
        } else if hold_x {
            p.paint(true);
        } else {
            play(Sfx::Move);
        }
    }
}

fn checker(p: &egui::Painter, r: Rect) {
    p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(0x2a, 0x2c, 0x3a));
    let mut y = r.min.y;
    let mut row = 0;
    while y < r.max.y {
        let mut x = r.min.x + if row % 2 == 0 { 0.0 } else { 8.0 };
        while x < r.max.x {
            p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::splat(8.0)).intersect(r), CornerRadius::ZERO, Color32::from_rgb(0x22, 0x24, 0x30));
            x += 16.0;
        }
        y += 8.0;
        row += 1;
    }
}

pub fn draw(app: &mut App, ctx: &egui::Context) {
    let pal = app.pal;
    // keys of its own
    let keys = ctx.input_mut(|i| {
        [
            i.consume_key(egui::Modifiers::CTRL, egui::Key::Z),
            i.consume_key(egui::Modifiers::CTRL, egui::Key::S),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Delete),
            i.consume_key(egui::Modifiers::NONE, egui::Key::F),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Q),
            i.consume_key(egui::Modifiers::NONE, egui::Key::E),
        ]
    });
    let acts = ["lt", "menu", "x", "y", "lb", "rb"];
    for (k, a) in keys.iter().zip(acts) {
        if *k {
            app.pixel_input(None, Some(a), ctx);
        }
    }
    let full = ctx.content_rect();
    let mut act: Option<&str> = None;
    egui::Area::new(egui::Id::new("pixel")).order(egui::Order::Foreground).fixed_pos(full.min).show(ctx, |ui| {
        ui.set_min_size(full.size());
        ui.interact(full, ui.id().with("px-block"), Sense::click());
        let p = ui.painter().clone();
        p.rect_filled(full, CornerRadius::ZERO, hex("#090C0F"));
        // a soft glow behind it
        for k in 0..12 {
            let f = 1.0 - k as f32 / 12.0;
            p.circle_filled(full.center(), full.width() * 0.45 * f, alpha(pal.accent, (4.0 + (1.0 - f) * 4.0) as u8));
        }
        let gname = app.games.get(app.pixel.as_ref().map(|x| x.g).unwrap_or(0)).map(|g| (g.name.clone(), g.accent.clone(), g.accent2.clone())).unwrap_or_default();
        let Some(px) = app.pixel.as_mut() else { return };
        if px.dirty || px.tex.is_none() {
            let flat: Vec<u8> = px.data.iter().flatten().copied().collect();
            let img = egui::ColorImage::from_rgba_unmultiplied([N, N], &flat);
            match &mut px.tex {
                Some(t) => t.set(img, egui::TextureOptions::NEAREST),
                None => px.tex = Some(ctx.load_texture("pixel-art", img, egui::TextureOptions::NEAREST)),
            }
            px.dirty = false;
        }
        let side = N as f32 * CELL;
        let total_w = side + 28.0 + 46.0 + 400.0;
        let x0 = full.center().x - total_w / 2.0;
        let frame = Rect::from_min_size(Pos2::new(x0, full.center().y - side / 2.0 - 14.0), Vec2::splat(side + 28.0));
        p.rect_filled(frame.translate(Vec2::new(0.0, 6.0)).expand(4.0), CornerRadius::same(20), Color32::from_black_alpha(60));
        p.rect_filled(frame, CornerRadius::same(18), Color32::from_white_alpha(0x30));
        p.rect_stroke(frame, CornerRadius::same(18), Stroke::new(1.2_f32, Color32::from_white_alpha(0x40)), StrokeKind::Inside);
        let canvas = Rect::from_min_size(frame.min + Vec2::splat(14.0), Vec2::splat(side));
        checker(&p, canvas);
        if let Some(t) = &px.tex {
            p.image(t.id(), canvas, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let line = Color32::from_white_alpha(0x22);
        for k in 0..N {
            let o = k as f32 * CELL;
            p.line_segment([Pos2::new(canvas.min.x + o, canvas.min.y), Pos2::new(canvas.min.x + o, canvas.max.y)], Stroke::new(1.0_f32, line));
            p.line_segment([Pos2::new(canvas.min.x, canvas.min.y + o), Pos2::new(canvas.max.x, canvas.min.y + o)], Stroke::new(1.0_f32, line));
        }
        // the mouse: left paints, right erases, the wheel picks the colour
        let resp = ui.interact(canvas, ui.id().with("px-canvas"), Sense::click_and_drag());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            let wheel = ui.input(|i| i.raw_scroll_delta.y);
            if wheel != 0.0 {
                px.pick_color(px.color as i64 + if wheel < 0.0 { 1 } else { -1 });
            }
        }
        if let Some(pos) = resp.hover_pos().or(resp.interact_pointer_pos()) {
            let (cx, cy) = (((pos.x - canvas.min.x) / CELL) as i32, ((pos.y - canvas.min.y) / CELL) as i32);
            if (0..N as i32).contains(&cx) && (0..N as i32).contains(&cy) {
                let (l, r) = ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
                if (l || r) && resp.contains_pointer() || px.mouse_down && (l || r) {
                    if !px.mouse_down {
                        px.mouse_down = true;
                        px.undo_point();
                    }
                    px.x = cx as usize;
                    px.y = cy as usize;
                    px.paint(r);
                } else if !l && !r {
                    px.mouse_down = false;
                    px.x = cx as usize;
                    px.y = cy as usize;
                }
            }
        }
        if !ui.input(|i| i.pointer.any_down()) {
            px.mouse_down = false;
        }
        // the cursor
        let cr = Rect::from_min_size(canvas.min + Vec2::new(px.x as f32 * CELL, px.y as f32 * CELL), Vec2::splat(CELL)).expand(2.0);
        if px.color != 0 {
            p.rect_filled(cr, CornerRadius::ZERO, alpha(hex(PALETTE[px.color]), 115));
        }
        p.rect_stroke(cr, CornerRadius::ZERO, Stroke::new(4.5_f32, Color32::from_black_alpha(120)), StrokeKind::Middle);
        p.rect_stroke(cr, CornerRadius::ZERO, Stroke::new(2.5_f32, Color32::WHITE), StrokeKind::Middle);

        // ---------- the side ----------
        let sx = frame.max.x + 46.0;
        let mut y = full.center().y - 270.0;
        p.text(Pos2::new(sx, y), Align2::LEFT_TOP, "PIXEL ART", semi(11.0), pal.teal());
        y += 16.0;
        let tr = p.text(Pos2::new(sx, y), Align2::LEFT_TOP, elide(&gname.0, 28), semi(26.0), pal.text());
        y = tr.max.y + 16.0;
        // how the icon looks on Home
        let pr = Rect::from_min_size(Pos2::new(sx, y), Vec2::splat(132.0));
        p.rect_filled(pr.translate(Vec2::new(0.0, 5.0)), CornerRadius::same(31), Color32::from_black_alpha(90));
        let (a1, a2) = (hex(if gname.1.is_empty() { "#2f6ae0" } else { &gname.1 }), hex(if gname.2.is_empty() { "#7b4ce0" } else { &gname.2 }));
        p.rect_filled(pr, CornerRadius::same(31), mix(a1, a2, 0.5));
        if let Some(t) = &px.tex {
            let mut m = egui::Mesh::with_texture(t.id());
            m.add_rect_with_uv(pr, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            p.add(egui::Shape::mesh(m));
        }
        y = pr.max.y + 22.0;
        for (i, h) in PALETTE.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(sx + (i % 8) as f32 * 44.0, y + (i / 8) as f32 * 44.0), Vec2::splat(36.0));
            if i == 0 {
                checker(&p, r);
                p.text(r.center(), Align2::CENTER_CENTER, "\u{E75C}", icon(15.0), hex("#e06c5b"));
            } else {
                p.rect_filled(r, CornerRadius::same(10), hex(h));
            }
            if i == px.color {
                p.rect_stroke(r, CornerRadius::same(10), Stroke::new(3.0_f32, Color32::WHITE), StrokeKind::Inside);
            }
            let rs = ui.interact(r, ui.id().with(("px-sw", i)), Sense::click());
            if i == 0 {
                rs.clone().on_hover_text("Eraser");
            }
            if rs.clicked() {
                px.color = i;
                play(Sfx::Select);
            }
        }
        y += 4.0 * 44.0 + 14.0;
        let mut bx = sx;
        for (k, label) in [("save", "Save"), ("undo", "Undo"), ("fill", "Fill"), ("clear", "Start again"), ("leave", "Leave")] {
            let w = 30.0 + 7.6 * label.len() as f32;
            let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(w, 38.0));
            let rs = ui.interact(r, ui.id().with(("px-btn", k)), Sense::click());
            p.rect_filled(r, CornerRadius::same(19), if rs.hovered() { pal.n(0.22) } else { pal.n(0.14) });
            p.text(r.center(), Align2::CENTER_CENTER, label, semi(14.0), pal.text());
            if rs.clicked() {
                act = Some(k);
            }
            bx += w + 10.0;
        }
        y += 52.0;
        for l in ["A paint (hold it to draw)   X erase   Y fill", "LB / RB colour   RT take a colour   LT undo", "View start again   Menu save   B leave"] {
            p.text(Pos2::new(sx, y), Align2::LEFT_TOP, l, text(12.5), pal.muted());
            y += 20.0;
        }
        if !px.msg.is_empty() {
            wrap(&p, Pos2::new(sx, y + 12.0), &px.msg, semi(13.0), pal.gold(), 400.0);
        }
    });
    match act {
        Some("save") => app.pixel_save(),
        Some("undo") => app.pixel_input(None, Some("lt"), ctx),
        Some("fill") => app.pixel_input(None, Some("y"), ctx),
        Some("clear") => app.pixel_input(None, Some("view"), ctx),
        Some("leave") => app.pixel_leave(),
        _ => {}
    }
}
