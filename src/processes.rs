#![allow(dead_code)]

use std::collections::HashSet;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use crate::msg::Msg;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Cat {
    Overlay,
    Launcher,
    Sync,
    Capture,
    Browser,
    Voice,
}

pub struct Known {
    pub image: &'static str,
    pub cat: Cat,
    /// Safe to terminate without losing user work (no open documents).
    pub safe: bool,
}

pub const KNOWN: &[Known] = &[
    Known { image: "Discord.exe", cat: Cat::Overlay, safe: true },
    Known { image: "NVIDIA Overlay.exe", cat: Cat::Overlay, safe: true },
    Known { image: "NVIDIA Share.exe", cat: Cat::Overlay, safe: true },
    Known { image: "NVIDIA App.exe", cat: Cat::Launcher, safe: true },
    Known { image: "MSIAfterburner.exe", cat: Cat::Overlay, safe: true },
    Known { image: "RTSS.exe", cat: Cat::Overlay, safe: true },
    Known { image: "Overwolf.exe", cat: Cat::Overlay, safe: true },
    Known { image: "wallpaper64.exe", cat: Cat::Capture, safe: true },
    Known { image: "wallpaper32.exe", cat: Cat::Capture, safe: true },
    Known { image: "flux.exe", cat: Cat::Capture, safe: true },
    Known { image: "iCUE.exe", cat: Cat::Launcher, safe: true },
    Known { image: "NZXT CAM.exe", cat: Cat::Launcher, safe: true },
    Known { image: "lghub.exe", cat: Cat::Launcher, safe: true },
    Known { image: "RazerCortex.exe", cat: Cat::Launcher, safe: true },
    Known { image: "EpicGamesLauncher.exe", cat: Cat::Launcher, safe: true },
    Known { image: "Battle.net.exe", cat: Cat::Launcher, safe: true },
    Known { image: "UbisoftConnect.exe", cat: Cat::Launcher, safe: true },
    Known { image: "EADesktop.exe", cat: Cat::Launcher, safe: true },
    Known { image: "OneDrive.exe", cat: Cat::Sync, safe: true },
    Known { image: "Creative Cloud.exe", cat: Cat::Sync, safe: false },
    Known { image: "GameBar.exe", cat: Cat::Overlay, safe: true },
    Known { image: "GameBarFTServer.exe", cat: Cat::Overlay, safe: true },
    Known { image: "PhoneExperienceHost.exe", cat: Cat::Sync, safe: true },
    Known { image: "Teams.exe", cat: Cat::Voice, safe: false },
    Known { image: "ms-teams.exe", cat: Cat::Voice, safe: false },
    Known { image: "slack.exe", cat: Cat::Voice, safe: false },
    Known { image: "Telegram.exe", cat: Cat::Voice, safe: false },
    Known { image: "obs64.exe", cat: Cat::Capture, safe: false },
    Known { image: "chrome.exe", cat: Cat::Browser, safe: false },
    Known { image: "firefox.exe", cat: Cat::Browser, safe: false },
    Known { image: "msedge.exe", cat: Cat::Browser, safe: false },
    Known { image: "opera.exe", cat: Cat::Browser, safe: false },
    Known { image: "brave.exe", cat: Cat::Browser, safe: false },
];

/// Overlay and capture agents that inject frames or hooks and are safe to
/// terminate. Sync tools, chat, browsers and editors are never listed here.
pub const AUTO_CLOSE: &[&str] = &[
    "NVIDIA Overlay.exe",
    "NVIDIA Share.exe",
    "MSIAfterburner.exe",
    "RTSS.exe",
    "Overwolf.exe",
    "wallpaper64.exe",
    "wallpaper32.exe",
    "GameBar.exe",
    "GameBarFTServer.exe",
];

pub fn auto_close() -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for row in running() {
        if !row.safe || !AUTO_CLOSE.iter().any(|n| n.eq_ignore_ascii_case(row.image)) {
            continue;
        }
        for pid in row.pids {
            out.push((row.image.to_string(), pid));
        }
    }
    out
}

pub struct Running {
    pub image: &'static str,
    pub cat: Cat,
    pub safe: bool,
    pub pids: Vec<u32>,
}

fn tasklist() -> Vec<(String, u32)> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;

    #[repr(C)]
    struct ProcessEntry32W {
        dw_size: u32,
        cnt_usage: u32,
        th32_process_id: u32,
        th32_default_heap_id: usize,
        th32_module_id: u32,
        cnt_threads: u32,
        th32_parent_process_id: u32,
        pc_pri_class_base: i32,
        dw_flags: u32,
        sz_exe_file: [u16; 260],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut core::ffi::c_void;
        fn Process32FirstW(handle: *mut core::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(handle: *mut core::ffi::c_void, entry: *mut ProcessEntry32W) -> i32;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }

    let mut rows = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap as isize == -1 {
            return rows;
        }
        let mut entry: ProcessEntry32W = std::mem::zeroed();
        entry.dw_size = std::mem::size_of::<ProcessEntry32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .sz_exe_file
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(entry.sz_exe_file.len());
                let name = OsString::from_wide(&entry.sz_exe_file[..len])
                    .to_string_lossy()
                    .into_owned();
                rows.push((name, entry.th32_process_id));
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    rows
}

pub fn running() -> Vec<Running> {
    let rows = tasklist();
    let mut map: Vec<Running> = Vec::new();
    for known in KNOWN {
        let pids: Vec<u32> = rows
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(known.image))
            .map(|(_, p)| *p)
            .collect();
        if !pids.is_empty() {
            map.push(Running {
                image: known.image,
                cat: known.cat,
                safe: known.safe,
                pids,
            });
        }
    }
    map.sort_by(|a, b| a.image.to_lowercase().cmp(&b.image.to_lowercase()));
    map
}

pub fn running_set() -> HashSet<String> {
    tasklist()
        .into_iter()
        .map(|(n, _)| n.to_lowercase())
        .collect()
}

pub fn is_running(image: &str) -> bool {
    let rows = tasklist();
    rows.iter().any(|(n, _)| n.eq_ignore_ascii_case(image))
}

pub fn pid_of(image: &str) -> Option<u32> {
    tasklist()
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(image))
        .map(|(_, pid)| pid)
}

fn kill(pid: u32, force: bool) -> bool {
    let mut c = Command::new("taskkill");
    c.args(["/PID", &pid.to_string()]);
    if force {
        c.args(["/F", "/T"]);
    }
    matches!(c.creation_flags(CREATE_NO_WINDOW).status(), Ok(s) if s.success())
}

fn alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn GetExitCodeProcess(handle: *mut core::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0;
        CloseHandle(h);
        ok && code == STILL_ACTIVE
    }
}

/// One snapshot, one pid: cheaper than is_running + pid_of for the watcher.
pub fn running_pid(image: &str) -> Option<u32> {
    tasklist()
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(image))
        .map(|(_, pid)| pid)
}

/// Polite close first, hard terminate only for survivors.
pub fn close_apps(apps: Vec<(String, u32)>, tx: Sender<Msg>) {
    thread::spawn(move || {
        // Revalidate name+pid against a fresh snapshot before every kill:
        // PIDs from the UI list may already belong to another process.
        let still_there = |name: &str, pid: u32| {
            tasklist()
                .iter()
                .any(|(n, p)| n.eq_ignore_ascii_case(name) && *p == pid)
        };
        for (name, pid) in &apps {
            if still_there(name, *pid) {
                kill(*pid, false);
            }
        }
        thread::sleep(Duration::from_millis(900));
        let mut forced = 0usize;
        for (name, pid) in &apps {
            if still_there(name, *pid) {
                kill(*pid, true);
                forced += 1;
            }
        }
        // Let terminated trees actually tear down before judging survivors.
        thread::sleep(Duration::from_millis(300));
        let mut left = Vec::new();
        for (name, pid) in &apps {
            if still_there(name, *pid) {
                left.push(name.clone());
            }
        }
        let total = apps.len();
        let msg = if left.is_empty() {
            format!("closed {} app(s), {} forced", total, forced)
        } else {
            format!(
                "closed {} app(s), {} forced, still up: {}",
                total - left.len(),
                forced,
                left.join(", ")
            )
        };
        let _ = tx.send(Msg::Log(msg));
    });
}
