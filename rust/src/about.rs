// What a game is about, for its page: a few words of our own per game in games.json (about.txt), and for Steam games
// the store's own text (kept in cache\about, asked for once a month at most).
use crate::app::{App, Msg};
use crate::data::Game;
use serde_json::Value;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct About {
    pub year: String,
    pub maker: String,
    pub genre: String,
    pub text: String,
}

const OURS: &str = include_str!("about.txt");
/// our own words: "id|year|maker|genre|text", or "id|=other" for the same game under another id
pub fn ours(id: &str) -> Option<About> {
    let line = |id: &str| OURS.lines().find_map(|l| l.strip_prefix(id).and_then(|r| r.strip_prefix('|')));
    let mut l = line(id)?;
    if let Some(of) = l.strip_prefix('=') {
        l = line(of.trim())?;
    }
    let mut p = l.splitn(4, '|');
    Some(About { year: p.next()?.into(), maker: p.next()?.into(), genre: p.next()?.into(), text: p.next()?.trim().into() })
}
fn file(appid: &str) -> std::path::PathBuf {
    crate::data::paths().root.join("cache").join("about").join(format!("{}.json", appid))
}
/// what Steam's store says, out of its answer
pub fn read_steam(v: &Value, appid: &str) -> Option<About> {
    let d = v.get(appid)?.get("data")?;
    let first = |k: &str| d.get(k).and_then(|a| a.as_array()).and_then(|a| a.first()).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let genres: Vec<&str> = d.get("genres").and_then(|a| a.as_array()).into_iter().flatten().filter_map(|g| g.get("description")?.as_str()).filter(|g| *g != "Free To Play").take(2).collect();
    let date = d.pointer("/release_date/date").and_then(|x| x.as_str()).unwrap_or("");
    let year = regex::Regex::new(r"\b(19|20)\d\d\b").unwrap().find(date).map(|m| m.as_str().to_string()).unwrap_or_default();
    let text = crate::online::plain(d.get("short_description").and_then(|x| x.as_str()).unwrap_or(""), 420).replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&nbsp;", " ");
    (!text.is_empty()).then(|| About { year, maker: first("developers"), genre: genres.join(", "), text })
}
fn steam(appid: &str) -> Option<About> {
    let f = file(appid);
    let kept = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let old = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|a| a.as_secs() > 30 * 86400).unwrap_or(true);
    if let Some(v) = kept.as_ref().filter(|_| !old) {
        return read_steam(v, appid);
    }
    match crate::online::get_json(&format!("https://store.steampowered.com/api/appdetails?appids={}&l=english", appid)) {
        Ok(v) if v.get(appid).is_some() => {
            let _ = std::fs::create_dir_all(f.parent()?);
            let _ = std::fs::write(&f, v.to_string());
            read_steam(&v, appid)
        }
        _ => read_steam(kept.as_ref()?, appid),
    }
}

impl App {
    /// what a game is about; a Steam game's is looked up in the background the first time
    pub fn about(&mut self, i: usize) -> Option<About> {
        let g: &Game = &self.games[i];
        if let Some(a) = self.abouts.get(&g.id) {
            return a.clone();
        }
        let a = ours(&g.id);
        let id = g.id.clone();
        if let (None, Some(appid)) = (&a, g.steam.clone()) {
            let (tx, ctx, id) = (self.tx.clone(), self.ctx.clone(), id.clone());
            std::thread::spawn(move || {
                let _ = tx.send(Msg::About(id, steam(&appid)));
                ctx.request_repaint();
            });
        }
        self.abouts.insert(id, a.clone());
        a
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_line_reads() {
        let mut n = 0;
        for l in OURS.lines().filter(|l| !l.trim().is_empty()) {
            let a = ours(l.split('|').next().unwrap()).unwrap_or_else(|| panic!("{}", l));
            assert!(a.year.len() == 4 && !a.maker.is_empty() && !a.genre.is_empty() && a.text.len() > 40, "{}", l);
            n += 1;
        }
        assert!(n > 200);
        assert_eq!(ours("longshot"), ours("oot"));
        assert_eq!(ours("nothing"), None);
    }
}
