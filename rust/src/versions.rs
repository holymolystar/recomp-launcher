// Comparing releases with what is installed (Engine.cs Versions).
use crate::data::{parse_time, Installed, Release};
use regex::Regex;

/// System.Version: up to four numbers; a missing part is -1 (so "1.2" < "1.2.0")
pub type Ver = [i64; 4];

fn make(parts: &[i64]) -> Ver {
    let mut v = [-1i64; 4];
    for (i, p) in parts.iter().take(4).enumerate() {
        v[i] = *p;
    }
    v
}

/// "v0.4.1-alpha.4", "v.0.9.5", "0.3.7+0f65b4e" -> a comparable version; None for names like "low-vram"
pub fn parse(s: &str) -> Option<Ver> {
    if s.is_empty() {
        return None;
    }
    // a release named after its date ("2026-10-23-9d9230c2") compares as 2026.10.23
    let date = Regex::new(r"^v?(\d{4})-(\d{2})-(\d{2})(\D|$)").unwrap();
    if let Some(c) = date.captures(s) {
        return Some(make(&[c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?]));
    }
    let t = Regex::new(r"^[^\d]*").unwrap().replace(s, "").to_string();
    let t = Regex::new(r"[+-].*$").unwrap().replace(&t, "").trim_end_matches('.').to_string();
    if !Regex::new(r"^\d+(\.\d+){0,3}$").unwrap().is_match(&t) {
        return None;
    }
    let mut parts: Vec<i64> = t.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    if parts.len() == 1 {
        parts.push(0);
    }
    if parts.iter().any(|p| *p > i32::MAX as i64) {
        return None;
    }
    Some(make(&parts))
}

fn norm(s: &str) -> String {
    s.trim().trim_start_matches(['v', 'V']).to_lowercase()
}

/// Whether a release is newer than what is installed. Numbers are compared when both are numbers; projects that
/// name their releases are newer when the tag differs and the release came out after it was installed.
pub fn is_newer(latest: Option<&Release>, inst: Option<&Installed>) -> bool {
    let (Some(latest), Some(inst)) = (latest, inst) else { return false };
    if tool_newer(Some(latest), Some(inst)) {
        return true;
    }
    let a = parse(&latest.tag);
    let b = parse(&inst.version);
    if let (Some(a), Some(b)) = (a, b) {
        return a > b;
    }
    let tag = inst.tag.clone().unwrap_or_else(|| inst.version.clone());
    if norm(&latest.tag) == norm(&tag) {
        return false;
    }
    if let (Some(when), Some(pub_)) = (inst.when, latest.date.as_deref().and_then(parse_time)) {
        return pub_ > when;
    }
    a.is_some() || b.is_none()
}

pub fn tool_newer(latest: Option<&Release>, inst: Option<&Installed>) -> bool {
    let (Some(latest), Some(inst)) = (latest, inst) else { return false };
    let (Some(tt), Some(iv)) = (latest.tool_tag.as_deref(), inst.tool_version.as_deref()) else { return false };
    let (Some(t), Some(i)) = (parse(tt), parse(iv)) else { return false };
    // "1.3" (the file's version, its ".0" dropped) is the same as "v1.3.0"
    let three = |v: Ver| [v[0], v[1], v[2].max(0)];
    three(t) > three(i)
}

/// every release newer than what is installed, newest first (the latest alone when nothing is installed)
pub fn missed(latest: Option<&Release>, inst: Option<&Installed>) -> Vec<Release> {
    let mut r = vec![];
    let Some(l) = latest else { return r };
    r.push(l.clone());
    if inst.is_none() || !is_newer(latest, inst) {
        return r;
    }
    for o in &l.older {
        if !is_newer(Some(o), inst) {
            break;
        }
        r.push(o.clone());
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses() {
        assert_eq!(parse("v0.4.1-alpha.4"), Some([0, 4, 1, -1]));
        assert_eq!(parse("v.0.9.5"), Some([0, 9, 5, -1]));
        assert_eq!(parse("0.3.7+0f65b4e"), Some([0, 3, 7, -1]));
        assert_eq!(parse("low-vram"), None);
        assert_eq!(parse("2026-10-23-9d9230c2"), Some([2026, 10, 23, -1]));
        assert_eq!(parse("5"), Some([5, 0, -1, -1]));
        assert!(parse("1.2.0").unwrap() > parse("1.2").unwrap());
    }
    #[test]
    fn newer() {
        let inst = Installed { version: "0.5.0".into(), ..Default::default() };
        let rel = Release { tag: "v0.5.1".into(), ..Default::default() };
        assert!(is_newer(Some(&rel), Some(&inst)));
        let same = Release { tag: "v0.5.0".into(), ..Default::default() };
        assert!(!is_newer(Some(&same), Some(&inst)));
    }
}
