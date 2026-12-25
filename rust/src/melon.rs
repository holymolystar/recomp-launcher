// DS games with melonDS (Rom.Handoff "play"): your own .nds opens straight in it, full screen, on one screen.
// melonDS keeps its settings in a "portable" folder beside it (melonDS.toml), written once (Melon.cs).
use crate::data::{combine, roms, Game};
use crate::engine::q;
use std::path::Path;

pub fn is(g: &Game) -> bool {
    g.rom.handoff.as_deref() == Some("play")
}

/// the ROM to open, and full screen
pub fn args(g: &Game) -> Option<String> {
    if !is(g) {
        return None;
    }
    let rom = g.rom_path.clone().or_else(|| roms::get(&g.id))?;
    if rom.is_empty() || !Path::new(&rom).is_file() {
        return None;
    }
    setup(&g.dir);
    Some(format!("-f {}", q(&rom)))
}

pub fn setup(dir: &str) {
    if dir.is_empty() {
        return;
    }
    let port = combine(dir, "portable");
    let cfg = combine(&port, "melonDS.toml");
    if Path::new(&cfg).exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&port);
    let stick = |hat: i64, axis: i64, neg: i64| hat | 0x10000 | (axis << 24) | (neg << 20);
    let (up, down, right, left) = (stick(0x101, 1, 1), stick(0x104, 1, 0), stick(0x102, 0, 0), stick(0x108, 0, 1));
    let toml = format!(
        "[Instance0]\nJoystickID = 0\n\n[Instance0.Joystick]\nA = 1\nB = 0\nX = 3\nY = 2\nL = 4\nR = 5\nSelect = 6\nStart = 7\n\
Up = {up}\nDown = {down}\nLeft = {left}\nRight = {right}\nHK_SwapScreens = 9\n\n\
[Instance0.Keyboard]\nA = 88\nB = 90\nX = 83\nY = 65\nL = 81\nR = 87\nSelect = 16777219\nStart = 16777220\n\
Up = 16777235\nDown = 16777237\nLeft = 16777234\nRight = 16777236\nHK_SwapScreens = 16777217\nHK_FullscreenToggle = 16777274\n\n\
[Instance0.Window0]\nScreenLayout = 0\nScreenSizing = 4\nScreenSwap = false\nScreenGap = 0\nIntegerScaling = false\nShowOSD = true\n"
    );
    let _ = std::fs::write(cfg, toml);
}
