// JSON the way Cove.exe reads and writes it: files may start with a BOM, values are read loosely (a number or a
// string where a string is wanted), and files are written indented, through a .tmp file that replaces the old one.
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

pub type Obj = Map<String, Value>;

pub fn parse(text: &str) -> Option<Value> {
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

pub fn read_file(path: &Path) -> Option<Obj> {
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    match parse(&text)? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

pub fn write_file(path: &Path, v: &Obj) -> std::io::Result<()> {
    let tmp = path.with_file_name(format!(
        "{}.tmp",
        path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
    ));
    let text = serde_json::to_string_pretty(v).unwrap_or_else(|_| "{}".into());
    fs::write(&tmp, text.as_bytes())?;
    // File.Replace / File.Move: the old file only goes once the new one is complete
    fs::rename(&tmp, path)
}

pub fn to_string(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "True".into() } else { "False".into() }),
        Value::Number(n) => Some(n.to_string()),
        other => Some(other.to_string()),
    }
}

pub fn str_(d: Option<&Obj>, key: &str) -> Option<String> {
    d?.get(key).and_then(to_string)
}

pub fn bool_(d: Option<&Obj>, key: &str) -> bool {
    match d.and_then(|d| d.get(key)) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => s.eq_ignore_ascii_case("true"),
        _ => false,
    }
}

pub fn num(d: Option<&Obj>, key: &str) -> f64 {
    match d.and_then(|d| d.get(key)) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

pub fn strings(d: Option<&Obj>, key: &str) -> Vec<String> {
    match d.and_then(|d| d.get(key)) {
        None | Some(Value::Null) => vec![],
        Some(Value::Array(a)) => a.iter().map(|x| to_string(x).unwrap_or_default()).collect(),
        Some(v) => vec![to_string(v).unwrap_or_default()],
    }
}

pub fn obj<'a>(d: Option<&'a Obj>, key: &str) -> Option<&'a Obj> {
    d?.get(key)?.as_object()
}

pub fn arr<'a>(d: Option<&'a Obj>, key: &str) -> Vec<&'a Obj> {
    match d.and_then(|d| d.get(key)) {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_object()).collect(),
        _ => vec![],
    }
}
