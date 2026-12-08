//! Session intro: swaps CS2's own intro videos for the Slate animation while a
//! session is live, and puts Valve's files back byte for byte afterwards.

use std::fs;
use std::path::{Path, PathBuf};

use crate::steam;
use crate::store;

const ASSETS: [(&str, &[u8]); 2] = [
    ("intro.webm", include_bytes!("../assets/intro.webm")),
    ("intro720p.webm", include_bytes!("../assets/intro720p.webm")),
];

/// Original file sits next to ours with this suffix, so a restore never needs
/// the backup database to be intact.
const BACKUP_SUFFIX: &str = ".slate-orig";

pub fn videos_dir(cs2: &Path) -> Option<PathBuf> {
    let game = cs2.parent()?.parent()?.parent()?;
    Some(game.join("csgo\\panorama\\videos"))
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(BACKUP_SUFFIX);
    path.with_file_name(name)
}

/// True while Valve's files are moved aside, i.e. our intro is in the slot.
pub fn installed(cs2: &Path) -> bool {
    let Some(dir) = videos_dir(cs2) else {
        return false;
    };
    ASSETS
        .iter()
        .any(|(name, _)| backup_of(&dir.join(name)).exists())
}

/// Copies our two clips over the game's intro slots, keeping the originals.
/// Returns Err when nothing could be written, so the caller can fall back to
/// `-novid` instead of showing Valve's intro.
pub fn install(cs2: &Path) -> Result<(), String> {
    let dir = videos_dir(cs2).ok_or("unexpected cs2.exe layout")?;
    if !dir.is_dir() {
        return Err("videos folder not found".into());
    }
    let mut wrote = 0usize;
    for (name, bytes) in ASSETS {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        let backup = backup_of(&path);
        if !backup.exists() {
            fs::copy(&path, &backup).map_err(|e| format!("{} backup: {}", name, e))?;
        }
        if let Err(e) = fs::write(&path, bytes) {
            // Never leave the slot half-done: put the original back right away.
            let _ = fs::copy(&backup, &path);
            return Err(format!("{} write: {}", name, e));
        }
        wrote += 1;
    }
    if wrote == 0 {
        return Err("intro files missing".into());
    }
    store::record_flag("INTRO");
    Ok(())
}

/// Puts the originals back. Returns how many files were restored.
pub fn restore(cs2: &Path) -> usize {
    let Some(dir) = videos_dir(cs2) else {
        return 0;
    };
    let mut done = 0usize;
    for (name, _) in ASSETS {
        let path = dir.join(name);
        let backup = backup_of(&path);
        if !backup.exists() {
            continue;
        }
        if fs::copy(&backup, &path).is_ok() {
            let _ = fs::remove_file(&backup);
            done += 1;
        }
    }
    done
}

/// Restore using whatever cs2.exe can be found; harmless when nothing is installed.
pub fn restore_any() -> usize {
    match steam::cs2_exe() {
        Some(cs2) => restore(&cs2),
        None => 0,
    }
}
