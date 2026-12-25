// The controller browser (Browser.cs): Browser on Home opens a card of four shortcuts (YouTube's TV view, made for
// controllers, Google, Twitch, Spotify; X changes one to a site of your own) that open in your browser (Settings >
// General > Browser: Edge, Chrome, Firefox or Brave, whichever are installed), maximised. While a browser window is in
// front the controller works it like a mouse and keyboard (pad_mouse.rs):
//   left stick: the pointer   right stick: scroll   d-pad: arrow keys   A: click (hold to drag)   X: right-click
//   B: back   Y: the on-screen keyboard   LB / RB: tabs   Menu: the address bar   View: full screen
//   Xbox / PS / Home button, or View + Menu: back to the launcher
// Cove.exe can also show the pages inside its own window (BrowserView.cs, WebView2); this build always uses the
// browser installed, as Cove.exe does on a PC without WebView2.
use crate::data::settings;
use std::path::PathBuf;

const DEFAULT_PICKS: [(&str, &str); 4] = [("YouTube", "https://www.youtube.com/tv"), ("Google", "https://www.google.com"), ("Twitch", "https://www.twitch.tv"), ("Spotify", "https://open.spotify.com")];

/// the four shortcuts: yours (Settings "BrowserPicks": name|address lines) where set, else these
pub fn picks() -> Vec<(String, String)> {
    let mine = settings::get("BrowserPicks");
    let mine: Vec<&str> = mine.split('\n').collect();
    (0..DEFAULT_PICKS.len())
        .map(|i| {
            let parts: Vec<&str> = mine.get(i).map(|l| l.split('|').collect()).unwrap_or_default();
            if parts.len() == 2 && !parts[0].trim().is_empty() && !parts[1].trim().is_empty() {
                (parts[0].trim().to_string(), parts[1].trim().to_string())
            } else {
                (DEFAULT_PICKS[i].0.to_string(), DEFAULT_PICKS[i].1.to_string())
            }
        })
        .collect()
}
pub fn default_name(i: usize) -> &'static str {
    DEFAULT_PICKS[i.min(3)].0
}
/// a shortcut changed (an empty name puts the launcher's own back)
pub fn save_pick(i: usize, name: &str, url: &str) {
    let mut all = picks();
    all[i] = if name.trim().is_empty() || url.trim().is_empty() {
        (DEFAULT_PICKS[i].0.to_string(), DEFAULT_PICKS[i].1.to_string())
    } else {
        let mut u = url.trim().to_string();
        if !u.contains("://") {
            u = format!("https://{}", u);
        }
        (name.trim().replace('|', " "), u)
    };
    let lines: Vec<String> = all.iter().enumerate().map(|(k, (n, u))| if *n == DEFAULT_PICKS[k].0 && *u == DEFAULT_PICKS[k].1 { String::new() } else { format!("{}|{}", n, u) }).collect();
    settings::set("BrowserPicks", &lines.join("\n"));
    settings::save();
}
/// the browsers installed: (id, name, program)
pub fn installed() -> Vec<(&'static str, &'static str, PathBuf)> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].iter().filter_map(|v| std::env::var(v).ok()).map(PathBuf::from).collect();
    let known = [
        ("edge", "Edge", "Microsoft\\Edge\\Application\\msedge.exe"),
        ("chrome", "Chrome", "Google\\Chrome\\Application\\chrome.exe"),
        ("firefox", "Firefox", "Mozilla Firefox\\firefox.exe"),
        ("brave", "Brave", "BraveSoftware\\Brave-Browser\\Application\\brave.exe"),
    ];
    known.iter().filter_map(|(id, name, rel)| roots.iter().map(|r| r.join(rel)).find(|f| f.is_file()).map(|f| (*id, *name, f))).collect()
}
/// the browser picked in Settings > General, else the first one installed
fn picked() -> Option<(&'static str, &'static str, PathBuf)> {
    let all = installed();
    let want = settings::get("Browser");
    let i = all.iter().position(|b| b.0 == want).unwrap_or(0);
    all.into_iter().nth(i)
}
/// opens the page in the browser, maximised, and lets the controller work it
pub fn start(url: &str) -> Result<(), String> {
    match picked() {
        None => crate::win::shell_execute(url, None, None, false)?,
        Some(("firefox", _, exe)) => crate::win::shell_execute(&exe.to_string_lossy(), Some(&format!("-new-window \"{}\"", url)), None, false)?,
        Some((_, _, exe)) => crate::win::shell_execute(&exe.to_string_lossy(), Some(&format!("--new-window --start-maximized \"{}\"", url)), None, false)?,
    }
    crate::pad_mouse::browser_mode(true);
    Ok(())
}
