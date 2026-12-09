#![allow(dead_code)]

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use winreg::enums::RegType;
use winreg::enums::*;
use winreg::RegValue;

use crate::store::{self, Hive};

const SYSTEM_PROFILE: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile";
const MMCSS_GAMES: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile\\Tasks\\Games";
const PRIORITY_CONTROL: &str = "SYSTEM\\CurrentControlSet\\Control\\PriorityControl";
const GAME_DVR: &str = "System\\GameConfigStore";
const GAME_DVR2: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\GameDVR";
const LAYERS: &str = "Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Layers";
const GPU_KEY: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
const GRAPHICS: &str = "SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers";
const POWER_THROTTLE: &str = "SYSTEM\\CurrentControlSet\\Control\\Power\\PowerThrottling";
const GAME_BAR: &str = "Software\\Microsoft\\GameBar";
const MOUSE: &str = "Control Panel\\Mouse";
const DEFENDER_EXCL: &str = "SOFTWARE\\Microsoft\\Windows Defender\\Exclusions\\Paths";

const USB_SUSPEND_SUB: &str = "2a737441-1930-4402-8d77-b2bebba308a3";
const USB_SUSPEND_SET: &str = "48e6b7a6-50f5-4782-a5d4-53bb8f07e226";

/// Throwaway scheme used only while a session is live.
const SESSION_SCHEME: &str = "5f3a9c1e-7b2d-4c6a-9e01-8d4f2b6c7a10";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Latency,
    Windows,
    Gpu,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum TweakId {
    PowerPlan,
    GameDvr,
    SystemProfile,
    PrioritySeparation,
    Mmcss,
    FullscreenOpt,
    GpuPrefs,
    MouseAccel,
    Hags,
    PowerThrottling,
    GameMode,
    DefenderExcl,
}

pub const ALL: [TweakId; 12] = [
    TweakId::PowerPlan,
    TweakId::GameDvr,
    TweakId::SystemProfile,
    TweakId::PrioritySeparation,
    TweakId::Mmcss,
    TweakId::FullscreenOpt,
    TweakId::GpuPrefs,
    TweakId::MouseAccel,
    TweakId::Hags,
    TweakId::PowerThrottling,
    TweakId::GameMode,
    TweakId::DefenderExcl,
];

impl TweakId {
    pub fn group(self) -> Group {
        match self {
            TweakId::PowerPlan
            | TweakId::GameDvr
            | TweakId::SystemProfile
            | TweakId::PrioritySeparation
            | TweakId::Mmcss
            | TweakId::MouseAccel => Group::Latency,
            TweakId::Hags | TweakId::PowerThrottling | TweakId::GameMode => Group::Windows,
            TweakId::FullscreenOpt | TweakId::GpuPrefs | TweakId::DefenderExcl => Group::Gpu,
        }
    }

    pub fn recommended(self) -> bool {
        !matches!(self, TweakId::Hags)
    }

    pub fn needs_reboot(self) -> bool {
        matches!(self, TweakId::Hags)
    }

    pub fn needs_cs2(self) -> bool {
        matches!(
            self,
            TweakId::FullscreenOpt | TweakId::GpuPrefs | TweakId::DefenderExcl
        )
    }

    pub fn key(self) -> &'static str {
        match self {
            TweakId::PowerPlan => "power_plan",
            TweakId::GameDvr => "game_dvr",
            TweakId::SystemProfile => "system_profile",
            TweakId::PrioritySeparation => "priority_sep",
            TweakId::Mmcss => "mmcss",
            TweakId::FullscreenOpt => "fullscreen",
            TweakId::GpuPrefs => "gpu_prefs",
            TweakId::MouseAccel => "mouse_accel",
            TweakId::Hags => "hags",
            TweakId::PowerThrottling => "power_throttling",
            TweakId::GameMode => "game_mode",
            TweakId::DefenderExcl => "defender",
        }
    }

    pub fn from_key(s: &str) -> Option<TweakId> {
        ALL.iter().copied().find(|id| id.key() == s)
    }
}

fn bytes_sz(s: &str) -> Vec<u8> {
    let mut b: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
    b.extend_from_slice(&[0, 0]);
    b
}

pub fn get_dword(hive: Hive, path: &str, name: &str) -> Option<u32> {
    let k = hive.root().open_subkey(path).ok()?;
    k.get_value::<u32, _>(name).ok()
}

pub fn get_str(hive: Hive, path: &str, name: &str) -> Option<String> {
    let k = hive.root().open_subkey(path).ok()?;
    k.get_value::<String, _>(name).ok()
}

fn put(hive: Hive, path: &str, name: &str, bytes: Vec<u8>, vtype: RegType) -> Result<(), String> {
    let (k, _) = hive
        .root()
        .create_subkey(path)
        .map_err(|e| format!("{}: {}", path, e))?;
    let prev = k.get_raw_value(name).ok();
    // No backup, no write: an unrecorded change could never be rolled back.
    store::record(hive, path, name, prev.as_ref())?;
    k.set_raw_value(name, &RegValue { bytes, vtype })
        .map_err(|e| format!("{}: {}", name, e))
}

fn dword(hive: Hive, path: &str, name: &str, v: u32) -> Result<(), String> {
    put(hive, path, name, v.to_le_bytes().to_vec(), REG_DWORD)
}

fn string(hive: Hive, path: &str, name: &str, v: &str) -> Result<(), String> {
    put(hive, path, name, bytes_sz(v), REG_SZ)
}

pub fn regtype(v: u32) -> RegType {
    match v {
        0 => REG_NONE,
        2 => REG_EXPAND_SZ,
        3 => REG_BINARY,
        4 => REG_DWORD,
        5 => REG_DWORD_BIG_ENDIAN,
        6 => REG_LINK,
        7 => REG_MULTI_SZ,
        11 => REG_QWORD,
        _ => REG_SZ,
    }
}

fn powercfg(args: &[&str]) -> Result<(), String> {
    let out = Command::new("powercfg")
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn powershell(cmd: &str) -> Result<(), String> {
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            cmd,
        ])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            "powershell returned an error".into()
        } else {
            err
        })
    }
}

/// Folder that holds game/, csgo/ and the binaries, excluded as a whole.
fn game_root(cs2: &Path) -> Option<String> {
    let p = cs2.parent()?.parent()?.parent()?;
    Some(p.to_string_lossy().trim_end_matches('\\').to_string())
}

pub fn defender_excluded(path: &str) -> bool {
    let Ok(k) = Hive::Hklm.root().open_subkey(DEFENDER_EXCL) else {
        return false;
    };
    let want = path.trim_end_matches('\\').to_ascii_lowercase();
    k.enum_keys()
        .flatten()
        .any(|n| n.trim_end_matches('\\').to_ascii_lowercase() == want)
}

pub fn remove_defender_exclusion(path: &str) -> Result<(), String> {
    if !defender_excluded(path) {
        return Ok(());
    }
    powershell(&format!(
        "Remove-MpPreference -ExclusionPath \"{}\" -ErrorAction Stop",
        path
    ))?;
    for _ in 0..10 {
        if !defender_excluded(path) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    Err("exclusion is still listed".into())
}

impl TweakId {
pub fn apply(self, cs2: Option<&Path>) -> Result<(), String> {
    match self {
        TweakId::PowerPlan => {
            let prev = active_scheme_guid().ok_or("cannot read the active power scheme")?;
            // Re-applying while already on our scheme must not record the
            // session scheme as the user's previous one.
            if !prev.eq_ignore_ascii_case(SESSION_SCHEME) {
                store::record_flag_value("POWERPLAN", &prev)?;
            }

            // Build a separate scheme so the user's own plans stay untouched.
            // Delete-first does not work: powercfg refuses to delete the
            // active scheme, and duplicating onto an existing GUID fails too.
            if !scheme_exists(SESSION_SCHEME) {
                powercfg(&["/duplicatescheme", "SCHEME_MIN", SESSION_SCHEME])?;
            }
            powercfg(&[
                "/setacvalueindex",
                SESSION_SCHEME,
                "SUB_PROCESSOR",
                "CPMINCORES",
                "100",
            ])?;
            powercfg(&[
                "/setacvalueindex",
                SESSION_SCHEME,
                "SUB_PROCESSOR",
                "PERFBOOSTMODE",
                "2",
            ])?;
            powercfg(&[
                "/setacvalueindex",
                SESSION_SCHEME,
                "SUB_PCIEXPRESS",
                "ASPM",
                "0",
            ])?;
            powercfg(&[
                "/setacvalueindex",
                SESSION_SCHEME,
                USB_SUSPEND_SUB,
                USB_SUSPEND_SET,
                "0",
            ])?;
            powercfg(&["/setactive", SESSION_SCHEME])?;
            Ok(())
        }
        TweakId::GameDvr => {
            dword(Hive::Hkcu, GAME_DVR, "GameDVR_Enabled", 0)?;
            dword(Hive::Hkcu, GAME_DVR2, "AppCaptureEnabled", 0)?;
            dword(Hive::Hkcu, GAME_DVR2, "HistoricalCaptureEnabled", 0)?;
            Ok(())
        }
        TweakId::SystemProfile => {
            dword(Hive::Hklm, SYSTEM_PROFILE, "SystemResponsiveness", 10)?;
            dword(Hive::Hklm, SYSTEM_PROFILE, "NetworkThrottlingIndex", 0xFFFF_FFFF)?;
            Ok(())
        }
        TweakId::PrioritySeparation => dword(Hive::Hklm, PRIORITY_CONTROL, "Win32PrioritySeparation", 26),
        TweakId::Mmcss => {
            dword(Hive::Hklm, MMCSS_GAMES, "GPU Priority", 8)?;
            dword(Hive::Hklm, MMCSS_GAMES, "Priority", 6)?;
            string(Hive::Hklm, MMCSS_GAMES, "Scheduling Category", "High")?;
            string(Hive::Hklm, MMCSS_GAMES, "SFIO Priority", "High")?;
            dword(Hive::Hklm, MMCSS_GAMES, "Clock Rate", 10000)?;
            Ok(())
        }
        TweakId::FullscreenOpt => {
            let exe = cs2.ok_or("cs2.exe not found")?;
            let path = exe.to_string_lossy().to_string();
            let token = "~ DISABLEDXMAXIMIZEDWINDOWEDMODE";
            let current = get_str(Hive::Hkcu, LAYERS, &path).unwrap_or_default();
            if current
                .split_whitespace()
                .any(|t| t.eq_ignore_ascii_case(token))
            {
                return Ok(());
            }
            let next = if current.trim().is_empty() {
                token.to_string()
            } else {
                format!("{} {}", current.trim(), token)
            };
            string(Hive::Hkcu, LAYERS, &path, &next)
        }
        TweakId::GpuPrefs => {
            let exe = cs2.ok_or("cs2.exe not found")?;
            string(
                Hive::Hkcu,
                GPU_KEY,
                &exe.to_string_lossy(),
                "GpuPreference=2;",
            )?;
            let cur = get_str(Hive::Hkcu, GPU_KEY, "DirectXUserGlobalSettings").unwrap_or_default();
            if !cur.contains("SwapEffectUpgradeEnable=1") {
                let mut next = cur.trim().trim_end_matches(';').to_string();
                if !next.is_empty() {
                    next.push(';');
                }
                next.push_str("SwapEffectUpgradeEnable=1;");
                string(Hive::Hkcu, GPU_KEY, "DirectXUserGlobalSettings", &next)?;
            }
            Ok(())
        }
        TweakId::MouseAccel => {
            string(Hive::Hkcu, MOUSE, "MouseSpeed", "0")?;
            string(Hive::Hkcu, MOUSE, "MouseThreshold1", "0")?;
            string(Hive::Hkcu, MOUSE, "MouseThreshold2", "0")?;
            Ok(())
        }
        TweakId::Hags => dword(Hive::Hklm, GRAPHICS, "HwSchMode", 2),
        TweakId::PowerThrottling => dword(Hive::Hklm, POWER_THROTTLE, "PowerThrottlingOff", 1),
        TweakId::GameMode => {
            dword(Hive::Hkcu, GAME_BAR, "AllowAutoGameMode", 0)?;
            dword(Hive::Hkcu, GAME_BAR, "AutoGameModeEnabled", 0)
        }
        TweakId::DefenderExcl => {
            let exe = cs2.ok_or("cs2.exe not found")?;
            let root = game_root(exe).ok_or("unexpected cs2.exe layout")?;
            if defender_excluded(&root) {
                // Heal an exclusion left behind without its backup flag
                // (crash between Add-MpPreference and recording).
                if !store::has_flag("MPEXCL") {
                    store::record_flag_value("MPEXCL", &root)?;
                }
                return Ok(());
            }
            // Record first: if recording fails nothing is excluded, and if
            // adding fails afterwards the recorded path is a harmless no-op
            // on restore.
            store::record_flag_value("MPEXCL", &root)?;
            powershell(&format!(
                "Add-MpPreference -ExclusionPath \"{}\" -ErrorAction Stop",
                root
            ))?;
            Ok(())
        }
    }
}

pub fn active(self, cs2: Option<&Path>) -> bool {
    match self {
        TweakId::PowerPlan => active_scheme_guid()
            .map(|g| g.eq_ignore_ascii_case(SESSION_SCHEME))
            .unwrap_or(false),
        TweakId::GameDvr => get_dword(Hive::Hkcu, GAME_DVR, "GameDVR_Enabled") == Some(0)
            && get_dword(Hive::Hkcu, GAME_DVR2, "AppCaptureEnabled") == Some(0)
            && get_dword(Hive::Hkcu, GAME_DVR2, "HistoricalCaptureEnabled") == Some(0),
        TweakId::SystemProfile => {
            get_dword(Hive::Hklm, SYSTEM_PROFILE, "SystemResponsiveness") == Some(10)
                && get_dword(Hive::Hklm, SYSTEM_PROFILE, "NetworkThrottlingIndex")
                    == Some(0xFFFF_FFFF)
        }
        TweakId::PrioritySeparation => {
            get_dword(Hive::Hklm, PRIORITY_CONTROL, "Win32PrioritySeparation") == Some(26)
        }
        TweakId::Mmcss => {
            get_dword(Hive::Hklm, MMCSS_GAMES, "GPU Priority") == Some(8)
                && get_dword(Hive::Hklm, MMCSS_GAMES, "Priority") == Some(6)
                && get_str(Hive::Hklm, MMCSS_GAMES, "Scheduling Category").as_deref()
                    == Some("High")
                && get_str(Hive::Hklm, MMCSS_GAMES, "SFIO Priority").as_deref() == Some("High")
                && get_dword(Hive::Hklm, MMCSS_GAMES, "Clock Rate") == Some(10000)
        }
        TweakId::FullscreenOpt => cs2
            .and_then(|p| get_str(Hive::Hkcu, LAYERS, &p.to_string_lossy()))
            .map(|v| v.contains("DISABLEDXMAXIMIZEDWINDOWEDMODE"))
            .unwrap_or(false),
        TweakId::GpuPrefs => cs2
            .and_then(|p| get_str(Hive::Hkcu, GPU_KEY, &p.to_string_lossy()))
            .map(|v| v.contains("GpuPreference=2"))
            .unwrap_or(false)
            && get_str(Hive::Hkcu, GPU_KEY, "DirectXUserGlobalSettings")
                .map(|v| v.contains("SwapEffectUpgradeEnable=1"))
                .unwrap_or(false),
        TweakId::MouseAccel => get_str(Hive::Hkcu, MOUSE, "MouseSpeed").as_deref() == Some("0")
            && get_str(Hive::Hkcu, MOUSE, "MouseThreshold1").as_deref() == Some("0")
            && get_str(Hive::Hkcu, MOUSE, "MouseThreshold2").as_deref() == Some("0"),
        TweakId::Hags => get_dword(Hive::Hklm, GRAPHICS, "HwSchMode") == Some(2),
        TweakId::PowerThrottling => {
            get_dword(Hive::Hklm, POWER_THROTTLE, "PowerThrottlingOff") == Some(1)
        }
        TweakId::GameMode => {
            get_dword(Hive::Hkcu, GAME_BAR, "AutoGameModeEnabled") == Some(0)
                && get_dword(Hive::Hkcu, GAME_BAR, "AllowAutoGameMode") == Some(0)
        }
        TweakId::DefenderExcl => cs2
            .and_then(game_root)
            .map(|root| defender_excluded(&root))
            .unwrap_or(false),
    }
}
}

fn guid_in(text: &str) -> Option<String> {
    for raw in text.split(|c: char| !(c.is_ascii_hexdigit() || c == '-')) {
        let bytes = raw.as_bytes();
        if bytes.len() != 36 {
            continue;
        }
        let dash = |i: usize| bytes[i] == b'-';
        if dash(8)
            && dash(13)
            && dash(18)
            && dash(23)
            && raw.chars().enumerate().all(|(i, c)| {
                matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit()
            })
        {
            return Some(raw.to_string());
        }
    }
    None
}

pub fn active_scheme_guid() -> Option<String> {
    let out = Command::new("powercfg")
        .args(["/getactivescheme"])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    guid_in(&String::from_utf8_lossy(&out.stdout))
}

fn scheme_exists(guid: &str) -> bool {
    let out = Command::new("powercfg")
        .args(["/list"])
        .creation_flags(0x0800_0000)
        .output();
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout)
            .to_ascii_lowercase()
            .contains(&guid.to_ascii_lowercase()),
        Err(_) => false,
    }
}

/// Returns to the scheme that was active before the session and drops ours.
pub fn restore_power_plan(prev: &str) -> Result<(), String> {
    let target = if prev.eq_ignore_ascii_case("SCHEME_BALANCED")
        || prev.eq_ignore_ascii_case(SESSION_SCHEME)
    {
        "SCHEME_BALANCED"
    } else {
        prev
    };
    let r = match powercfg(&["/setactive", target]) {
        Ok(()) => Ok(()),
        // The recorded previous scheme no longer exists. Balanced is the
        // sane floor; failing here would strand the user on ours forever
        // because the session scheme cannot be deleted while active.
        Err(e) => match powercfg(&["/setactive", "SCHEME_BALANCED"]) {
            Ok(()) => Ok(()),
            Err(_) => Err(e),
        },
    };
    let _ = powercfg(&["/delete", SESSION_SCHEME]);
    r
}

/// Startup safety net: if a session scheme is still active without a backup, get off it.
pub fn cleanup_power_scheme() {
    let ours = active_scheme_guid()
        .map(|g| g.eq_ignore_ascii_case(SESSION_SCHEME))
        .unwrap_or(false);
    if ours {
        let _ = powercfg(&["/setactive", "SCHEME_BALANCED"]);
    }
    let _ = powercfg(&["/delete", SESSION_SCHEME]);
}

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetTickCount64() -> u64;
}

/// Milliseconds since Windows booted. A long uptime is what makes the
/// windowed compositor drift on some machines.
pub fn uptime_secs() -> u64 {
    unsafe { GetTickCount64() / 1000 }
}

/// Restarts the desktop compositor. Windows starts it again on its own.
/// Open windows survive; the screen flickers once.
pub fn refresh_dwm_async() {
    std::thread::spawn(|| {
        let _ = refresh_dwm();
        std::thread::sleep(std::time::Duration::from_millis(800));
    });
}

pub fn refresh_dwm() -> Result<(), String> {
    let out = Command::new("taskkill")
        .args(["/F", "/IM", "dwm.exe"])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Raises the system timer to 1 ms for the lifetime of the process.
/// Windows 10 2004+ honours this per-process, Windows 11 keeps the finer tick for the session.
pub fn timer_resolution_on() {
    unsafe {
        timeBeginPeriod(1);
    }
}

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        op: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn elevate() -> bool {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let wide = |s: &str| -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    };
    let op = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    r as usize > 32
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
    fn SetPriorityClass(handle: *mut core::ffi::c_void, class: u32) -> i32;
    fn SetProcessInformation(
        handle: *mut core::ffi::c_void,
        class: i32,
        info: *mut core::ffi::c_void,
        size: u32,
    ) -> i32;
    fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
}

#[repr(C)]
struct PowerThrottlingState {
    version: u32,
    control_mask: u32,
    state_mask: u32,
}

pub fn boost_process(pid: u32) -> bool {
    const PROCESS_SET_INFORMATION: u32 = 0x0200;
    const HIGH_PRIORITY_CLASS: u32 = 0x0080;
    const PROCESS_POWER_THROTTLING: i32 = 4;
    const THROTTLING_EXECUTION_SPEED: u32 = 1;
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = SetPriorityClass(h, HIGH_PRIORITY_CLASS) != 0;

        // Keep the process out of EcoQoS: no efficiency-core demotion mid-round.
        let mut state = PowerThrottlingState {
            version: 1,
            control_mask: THROTTLING_EXECUTION_SPEED,
            state_mask: 0,
        };
        let _ = SetProcessInformation(
            h,
            PROCESS_POWER_THROTTLING,
            &mut state as *mut PowerThrottlingState as *mut core::ffi::c_void,
            std::mem::size_of::<PowerThrottlingState>() as u32,
        );

        CloseHandle(h);
        ok
    }
}
