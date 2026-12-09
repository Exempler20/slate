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
    let mut swapped: Vec<PathBuf> = Vec::new();
    for (name, bytes) in ASSETS {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        let backup = backup_of(&path);
        let slot = fs::read(&path).unwrap_or_default();
        if slot == bytes {
            // Already our clip (earlier run). Backup stays untouched.
            swapped.push(path);
            continue;
        }
        if backup.exists() {
            // Slot differs from both our clip and the backup: the game was
            // updated underneath us. Refresh the backup from the live slot
            // instead of resurrecting a stale original on restore.
            let bak = fs::read(&backup).unwrap_or_default();
            if bak != slot {
                if let Err(e) = fs::copy(&path, &backup) {
                    rollback(&swapped);
                    return Err(format!("{} backup: {}", name, e));
                }
            }
        } else if let Err(e) = fs::copy(&path, &backup) {
            rollback(&swapped);
            return Err(format!("{} backup: {}", name, e));
        }
        if let Err(e) = fs::write(&path, bytes) {
            // Never leave the slot half-done: put the originals back,
            // including assets swapped earlier in this loop.
            let _ = fs::copy(&backup, &path);
            rollback(&swapped);
            return Err(format!("{} write: {}", name, e));
        }
        swapped.push(path);
    }
    if swapped.is_empty() {
        return Err("intro files missing".into());
    }
    // The .slate-orig files themselves are the record; a failed flag write
    // loses nothing.
    let _ = store::record_flag("INTRO");
    Ok(())
}

fn rollback(swapped: &[PathBuf]) {
    for path in swapped {
        let _ = fs::copy(backup_of(path), path);
    }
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
