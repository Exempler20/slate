#![allow(dead_code)]

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const CS2_REL: &str = "steamapps/common/Counter-Strike Global Offensive/game/bin/win64/cs2.exe";

pub fn steam_root() -> Option<PathBuf> {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
        if let Ok(p) = key.get_value::<String, _>("SteamPath") {
            let path = PathBuf::from(p.replace('/', "\\"));
            if path.exists() {
                return Some(path);
            }
        }
    }
    for guess in [
        "C:\\Program Files (x86)\\Steam",
        "C:\\Program Files\\Steam",
        "D:\\Steam",
    ] {
        let p = PathBuf::from(guess);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn library_roots(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    let vdf = root.join("steamapps\\libraryfolders.vdf");
    if let Ok(text) = fs::read_to_string(vdf) {
        for line in text.lines() {
            let t = line.trim();
            if !t.starts_with("\"path\"") {
                continue;
            }
            let mut parts = t.split('"');
            parts.next();
            let value = parts.nth(1).unwrap_or("");
            if !value.is_empty() {
                let p = PathBuf::from(value.replace("\\\\", "\\"));
                if p.exists() && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

pub fn cs2_exe() -> Option<PathBuf> {
    let root = steam_root()?;
    for lib in library_roots(&root) {
        let exe = lib.join(CS2_REL.replace('/', "\\"));
        if exe.exists() {
            return Some(exe);
        }
    }
    None
}

pub fn steam_running() -> bool {
    crate::processes::is_running("steam.exe")
}

/// Newest localconfig.vdf across all Steam accounts on this machine.
pub fn localconfig_path() -> Option<PathBuf> {
    let root = steam_root()?;
    let userdata = root.join("userdata");
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(userdata).ok()?.flatten() {
        let p = entry.path().join("config\\localconfig.vdf");
        if let Ok(meta) = fs::metadata(&p) {
            if let Ok(modified) = meta.modified() {
                if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                    best = Some((modified, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// CS2 writes its display mode into the active account's video config.
/// `1` is exclusive fullscreen, anything else is windowed or borderless.
pub fn video_config_path() -> Option<PathBuf> {
    if let Some(local) = localconfig_path() {
        if let Some(user) = local.parent().and_then(|p| p.parent()) {
            let p = user.join("730\\local\\cfg\\cs2_video.txt");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let root = steam_root()?;
    let userdata = root.join("userdata");
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(userdata).ok()?.flatten() {
        let p = entry.path().join("730\\local\\cfg\\cs2_video.txt");
        if let Ok(meta) = fs::metadata(&p) {
            if let Ok(modified) = meta.modified() {
                if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
                    best = Some((modified, p));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn is_windowed(_cs2: &Path) -> bool {
    let Some(path) = video_config_path() else {
        return false;
    };
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    let mode = text
        .lines()
        .find(|l| l.contains("\"setting.fullscreen\""))
        .and_then(|l| l.split('"').nth(3))
        .unwrap_or("1");
    mode.trim() != "1"
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum K {
    Str,
    Open,
    Close,
}

struct Tok {
    k: K,
    start: usize,
    end: usize,
    text: String,
}

fn lex(s: &str) -> Vec<Tok> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        match c {
            b'"' => {
                let start = i;
                i += 1;
                let mut val = String::new();
                while i < b.len() {
                    if b[i] == b'\\' && i + 1 < b.len() {
                        val.push(b[i + 1] as char);
                        i += 2;
                    } else if b[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        val.push(b[i] as char);
                        i += 1;
                    }
                }
                out.push(Tok {
                    k: K::Str,
                    start,
                    end: i,
                    text: val,
                });
            }
            b'{' => {
                out.push(Tok { k: K::Open, start: i, end: i + 1, text: "{".into() });
                i += 1;
            }
            b'}' => {
                out.push(Tok { k: K::Close, start: i, end: i + 1, text: "}".into() });
                i += 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn matching(toks: &[Tok], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for (i, t) in toks.iter().enumerate().skip(open) {
        match t.k {
            K::Open => depth += 1,
            K::Close => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            K::Str => {}
        }
    }
    None
}

fn find_key(toks: &[Tok], from: usize, to: usize, key: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut i = from;
    while i < to && i < toks.len() {
        match toks[i].k {
            K::Open => depth += 1,
            K::Close => depth -= 1,
            K::Str if depth == 0 && toks[i].text == key => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn escape(v: &str) -> String {
    v.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Rewrites `Software/Valve/Steam/apps/<id>/LaunchOptions` without touching the rest of the file.
pub fn set_launch_options(text: &str, app_id: &str, value: &str) -> Option<String> {
    let toks = lex(text);
    let apps = find_key(&toks, 0, toks.len(), "apps")?;
    let apps_open = apps + 1;
    if toks.get(apps_open)?.k != K::Open {
        return None;
    }
    let apps_close = matching(&toks, apps_open)?;

    let app = find_key(&toks, apps_open + 1, apps_close, app_id)?;
    let app_open = app + 1;
    if toks.get(app_open)?.k != K::Open {
        return None;
    }
    let app_close = matching(&toks, app_open)?;

    let quoted = format!("\"{}\"", escape(value));
    let out = if let Some(lo) = find_key(&toks, app_open + 1, app_close, "LaunchOptions") {
        match toks.get(lo + 1) {
            Some(t) if t.k == K::Str => {
                let mut s = String::with_capacity(text.len() + quoted.len());
                s.push_str(&text[..t.start]);
                s.push_str(&quoted);
                s.push_str(&text[t.end..]);
                s
            }
            _ => {
                let mut s = String::with_capacity(text.len() + quoted.len() + 2);
                s.push_str(&text[..toks[lo].end]);
                s.push('\t');
                s.push_str(&quoted);
                s.push_str(&text[toks[lo].end..]);
                s
            }
        }
    } else {
        let at = toks[app_open].end;
        let mut s = String::with_capacity(text.len() + quoted.len() + 24);
        s.push_str(&text[..at]);
        s.push_str("\n\t\t\t\t\t\t\"LaunchOptions\"\t\t");
        s.push_str(&quoted);
        s.push_str(&text[at..]);
        s
    };
    Some(out)
}

pub fn write_launch_options(value: &str) -> Result<PathBuf, String> {
    if steam_running() {
        return Err("Steam is running. Quit it completely, then apply".into());
    }
    let path = localconfig_path().ok_or("localconfig.vdf not found. Start Steam once")?;
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let next =
        set_launch_options(&text, "730", value).ok_or("could not find app 730 in localconfig.vdf")?;

    let backup = path.with_extension("vdf.latency-backup");
    let _ = fs::copy(&path, &backup);
    fs::write(&path, next).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn autoexec_path(cs2: &Path) -> Option<PathBuf> {
    let game = cs2.parent()?.parent()?.parent()?;
    Some(game.join("csgo\\cfg\\autoexec.cfg"))
}

/// Our own config lives next to the user's files and is never mixed with them.
pub fn cfg_path(cs2: &Path) -> Option<PathBuf> {
    let game = cs2.parent()?.parent()?.parent()?;
    Some(game.join("csgo\\cfg\\slate.cfg"))
}

pub fn write_cfg(cs2: &Path, body: &str) -> Result<PathBuf, String> {
    let path = cfg_path(cs2).ok_or("unexpected cs2.exe layout")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn remove_cfg(cs2: &Path) {
    if let Some(path) = cfg_path(cs2) {
        let _ = fs::remove_file(path);
    }
}

pub fn write_autoexec(cs2: &Path, body: &str) -> Result<PathBuf, String> {
    let path = autoexec_path(cs2).ok_or("unexpected cs2.exe layout")?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if path.exists() {
        let _ = fs::copy(&path, path.with_extension("cfg.bak"));
    }
    fs::write(&path, body).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Starts the game through Steam with per-run arguments. No config file edits.
pub fn launch(args: &str) -> Result<(), String> {
    let root = steam_root().ok_or("Steam not found")?;
    let exe = root.join("steam.exe");
    if !exe.exists() {
        return Err("steam.exe not found".into());
    }
    let mut cmd = Command::new(exe);
    cmd.arg("-applaunch").arg("730");
    for a in args.split_whitespace() {
        cmd.arg(a);
    }
    cmd.creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
