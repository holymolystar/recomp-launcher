// XCI to NSP (XciToNsp.cs): a game card dump (.xci) as a package (.nsp), for emulators that only take NSPs, or to
// install. No keys needed: a card's "secure" part holds the game's NCA files as they are, and an NSP is those same
// files in a simpler box (PFS0). So the files are copied out unchanged, and each is checked against the hash the card
// keeps. Settings > Switch tools: choose one or more .xci files; each gets an .nsp next to it (the .xci stays).
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

struct Entry {
    name: String,
    offset: u64,
    size: u64,
    hashed: u32,
    hash: [u8; 32],
}
fn rd<const N: usize>(f: &mut File) -> std::io::Result<[u8; N]> {
    let mut b = [0u8; N];
    f.read_exact(&mut b)?;
    Ok(b)
}
fn bad(s: impl Into<String>) -> String {
    s.into()
}
/// HFS0: "HFS0", count, string table size, reserved; then 0x40 per file; then the names; then the files
fn read_hfs0(f: &mut File, at: u64) -> Result<Vec<Entry>, String> {
    let io = |e: std::io::Error| e.to_string();
    f.seek(SeekFrom::Start(at)).map_err(io)?;
    if &rd::<4>(f).map_err(io)? != b"HFS0" {
        return Err(bad("the card's file table isn't where it should be"));
    }
    let n = i32::from_le_bytes(rd::<4>(f).map_err(io)?);
    let str_size = i32::from_le_bytes(rd::<4>(f).map_err(io)?);
    rd::<4>(f).map_err(io)?;
    if n <= 0 || n > 10000 || !(0..=1 << 20).contains(&str_size) {
        return Err(bad("the card's file table is damaged"));
    }
    let mut l = vec![];
    let mut name_at = vec![];
    for _ in 0..n {
        let offset = u64::from_le_bytes(rd::<8>(f).map_err(io)?);
        let size = u64::from_le_bytes(rd::<8>(f).map_err(io)?);
        name_at.push(u32::from_le_bytes(rd::<4>(f).map_err(io)?) as usize);
        let hashed = u32::from_le_bytes(rd::<4>(f).map_err(io)?);
        rd::<8>(f).map_err(io)?;
        let hash = rd::<32>(f).map_err(io)?;
        l.push(Entry { name: String::new(), offset, size, hashed, hash });
    }
    let mut names = vec![0u8; str_size as usize];
    f.read_exact(&mut names).map_err(io)?;
    let data = at + 16 + n as u64 * 0x40 + str_size as u64;
    for (e, a) in l.iter_mut().zip(name_at) {
        let b = names[a.min(names.len())..].iter().position(|&c| c == 0).map(|p| a + p).unwrap_or(names.len());
        e.name = String::from_utf8_lossy(&names[a.min(b)..b]).to_string();
        e.offset += data;
    }
    Ok(l)
}
/// the game's files on the card (the secure part), or why it can't be read
fn secure_files(f: &mut File) -> Result<Vec<Entry>, String> {
    let io = |e: std::io::Error| e.to_string();
    let len = f.metadata().map_err(io)?.len();
    let mut base = None;
    // some dumps keep the card's key area (0x1000 bytes) in front
    for at in [0x100u64, 0x1100] {
        if len < at + 0x40 {
            continue;
        }
        f.seek(SeekFrom::Start(at)).map_err(io)?;
        if &rd::<4>(f).map_err(io)? == b"HEAD" {
            base = Some(at - 0x100);
            break;
        }
    }
    let Some(base) = base else {
        f.seek(SeekFrom::Start(0)).map_err(io)?;
        let m = rd::<4>(f).unwrap_or_default();
        return Err(if &m == b"PFS0" {
            "it's already an NSP (only named .xci)".into()
        } else if &m == b"Rar!" || m.starts_with(b"PK") || m.starts_with(b"7z") {
            "it's an archive renamed to .xci: unpack it first".into()
        } else {
            "it isn't a Switch game card dump".into()
        });
    };
    f.seek(SeekFrom::Start(base + 0x130)).map_err(io)?;
    let root = u64::from_le_bytes(rd::<8>(f).map_err(io)?);
    let parts = read_hfs0(f, base + root)?;
    let secure = parts.iter().find(|p| p.name == "secure").ok_or("the card has no game part (secure)")?;
    let files = read_hfs0(f, secure.offset)?;
    if !files.iter().any(|x| x.name.to_lowercase().ends_with(".nca")) {
        return Err(bad("the card's game part is empty"));
    }
    let end = files.iter().map(|x| x.offset + x.size).max().unwrap_or(0);
    if end > len {
        return Err(format!("the dump is incomplete ({:.1} of {:.1} GB): download or dump it again", len as f64 / 1073741824.0, end as f64 / 1073741824.0));
    }
    Ok(files)
}

/// writes the NSP (via a .part file, so a stopped conversion never leaves a broken NSP); progress: done, total
pub fn convert(xci: &Path, nsp: &Path, progress: &mut dyn FnMut(u64, u64), stop: &AtomicBool) -> Result<(), String> {
    let part = PathBuf::from(format!("{}.part", nsp.display()));
    let r = (|| {
        let io = |e: std::io::Error| e.to_string();
        let mut s = File::open(xci).map_err(io)?;
        let files = secure_files(&mut s)?;
        let total: u64 = files.iter().map(|x| x.size).sum();
        // PFS0: "PFS0", count, string table size, reserved; 0x18 per file; the names, padded so the files start on 0x20
        let mut names = vec![];
        let mut name_at = vec![];
        for x in &files {
            name_at.push(names.len() as u32);
            names.extend_from_slice(x.name.as_bytes());
            names.push(0);
        }
        let head = 16 + files.len() as u64 * 0x18 + names.len() as u64;
        let pad = match (0x20 - head % 0x20) % 0x20 {
            0 => 0x20,
            p => p,
        };
        names.extend(std::iter::repeat(0).take(pad as usize));
        let dir = nsp.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(free) = crate::win::free_space(&dir) {
            if free < total + (64 << 20) {
                return Err(format!("not enough room on {}: it needs {:.1} GB, {:.1} GB is free", dir.get(..2).unwrap_or(""), total as f64 / 1073741824.0, free as f64 / 1073741824.0));
            }
        }
        let mut o = std::io::BufWriter::with_capacity(1 << 20, File::create(&part).map_err(io)?);
        o.write_all(b"PFS0").map_err(io)?;
        o.write_all(&(files.len() as u32).to_le_bytes()).map_err(io)?;
        o.write_all(&(names.len() as u32).to_le_bytes()).map_err(io)?;
        o.write_all(&0u32.to_le_bytes()).map_err(io)?;
        let mut off = 0u64;
        for (x, a) in files.iter().zip(&name_at) {
            o.write_all(&off.to_le_bytes()).map_err(io)?;
            o.write_all(&x.size.to_le_bytes()).map_err(io)?;
            o.write_all(&a.to_le_bytes()).map_err(io)?;
            o.write_all(&0u32.to_le_bytes()).map_err(io)?;
            off += x.size;
        }
        o.write_all(&names).map_err(io)?;
        let mut buf = vec![0u8; 4 << 20];
        let mut done = 0u64;
        for x in &files {
            s.seek(SeekFrom::Start(x.offset)).map_err(io)?;
            let mut left = x.size;
            let mut first = true;
            while left > 0 {
                if stop.load(Ordering::Relaxed) {
                    return Err("stopped".into());
                }
                let want = (buf.len() as u64).min(left) as usize;
                let n = s.read(&mut buf[..want]).map_err(io)?;
                if n == 0 {
                    return Err(bad("the dump ended early"));
                }
                // the card's hash covers the start of each file (its header): a check that it's the right data
                if first && x.hashed > 0 && x.hashed as usize <= n {
                    let h = crate::mpv::sha2_lite::sha256_hex(&buf[..x.hashed as usize]);
                    let want: String = x.hash.iter().map(|b| format!("{:02x}", b)).collect();
                    if h != want {
                        return Err(format!("{} doesn't match the card's hash: the dump is damaged", x.name));
                    }
                }
                first = false;
                o.write_all(&buf[..n]).map_err(io)?;
                left -= n as u64;
                done += n as u64;
                progress(done, total);
            }
        }
        o.flush().map_err(io)?;
        drop(o);
        let _ = std::fs::remove_file(nsp);
        std::fs::rename(&part, nsp).map_err(io)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    r
}

// ---------- the Settings rows' state ----------
pub struct Job {
    pub status: String,
    /// 0 plain, 1 good, 2 warning, 3 bad
    pub tone: u8,
    pub running: bool,
    pub log: Vec<(String, bool)>,
}
pub static JOB: Mutex<Job> = Mutex::new(Job { status: String::new(), tone: 0, running: false, log: vec![] });
pub static STOP: AtomicBool = AtomicBool::new(false);
fn job() -> std::sync::MutexGuard<'static, Job> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn running() -> bool {
    job().running
}
pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}
pub fn convert_all(list: Vec<PathBuf>) {
    {
        let mut j = job();
        if j.running {
            return;
        }
        j.running = true;
    }
    STOP.store(false, Ordering::Relaxed);
    std::thread::spawn(move || {
        let (mut ok, mut badl) = (0, vec![]);
        let count = list.len();
        for (i, x) in list.iter().enumerate() {
            if STOP.load(Ordering::Relaxed) {
                break;
            }
            let name = x.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let dir = x.parent().map(Path::to_path_buf).unwrap_or_default();
            let mut to = dir.join(format!("{}.nsp", name));
            let mut k = 2;
            while to.exists() {
                to = dir.join(format!("{} ({}).nsp", name, k));
                k += 1;
            }
            let of = if count > 1 { format!("  ({} of {})", i + 1, count) } else { String::new() };
            let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
            let r = convert(
                x,
                &to,
                &mut |done, total| {
                    if last.elapsed().as_millis() < 250 && done < total {
                        return;
                    }
                    last = std::time::Instant::now();
                    let mut j = job();
                    j.status = format!("{}{}:  {:.0}%   {:.1} of {:.1} GB", name, of, 100.0 * done as f64 / total.max(1) as f64, done as f64 / 1073741824.0, total as f64 / 1073741824.0);
                    j.tone = 0;
                },
                &STOP,
            );
            match r {
                Ok(()) => {
                    ok += 1;
                    job().log.push((format!("XCI to NSP: {} is ready, next to the .xci", to.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()), true));
                }
                Err(_) if STOP.load(Ordering::Relaxed) => break,
                Err(e) => {
                    job().log.push((format!("XCI to NSP: {} couldn't be converted: {}", name, e), false));
                    badl.push(format!("{}: {}", name, e));
                }
            }
        }
        let mut j = job();
        j.running = false;
        if STOP.load(Ordering::Relaxed) {
            j.status = format!("Stopped.{}", if ok > 0 { format!(" {} NSP{} made before that.", ok, if ok == 1 { " was" } else { "s were" }) } else { String::new() });
            j.tone = 2;
        } else if badl.is_empty() {
            j.status = format!("\u{2713}  {}, next to the .xci{}.", if ok == 1 { "The NSP is ready".to_string() } else { format!("{} NSPs are ready", ok) }, if ok == 1 { "" } else { " files" });
            j.tone = 1;
        } else {
            j.status = format!("{}{}", if ok > 0 { format!("{} converted. ", ok) } else { String::new() }, badl.join("\n"));
            j.tone = 3;
        }
    });
}
