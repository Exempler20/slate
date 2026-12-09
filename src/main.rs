#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod i18n;
mod intro;
mod links;
mod msg;
mod processes;
mod settings;
mod steam;
mod store;
mod theme;
mod tweaks;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--revert-on-exit") {
        revert_on_exit();
        return Ok(());
    }
    // Second instance would fight over settings.ini and backup.db with stale
    // in-memory state. Fail open: any mutex error lets the app start anyway.
    if !acquire_single_instance() {
        return Ok(());
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([980.0, 690.0])
        .with_min_inner_size([880.0, 620.0])
        .with_title("Slate");

    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon256.png")) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Slate",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}

/// Hidden helper started when Slate is closed during a live session.
/// Waits for cs2.exe to leave, then rolls the system back even though
/// the UI is gone. Inherits the elevated token, so no extra prompt.
fn revert_on_exit() {
    use std::time::Duration;

    for _ in 0..30 {
        if processes::running_pid("cs2.exe").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }

    // No time cap: restoring mid-match after N hours is worse than waiting.
    // The helper exits as soon as the game does.
    while processes::running_pid("cs2.exe").is_some() {
        std::thread::sleep(Duration::from_secs(2));
    }
    std::thread::sleep(Duration::from_secs(2));

    let _ = store::restore_all();
    if !store::has_flag("POWERPLAN") {
        tweaks::cleanup_power_scheme();
    }
    if let Some(cs2) = steam::cs2_exe() {
        steam::remove_cfg(&cs2);
    }
    intro::restore_any();
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateMutexW(
        attrs: *mut core::ffi::c_void,
        initial_owner: i32,
        name: *const u16,
    ) -> *mut core::ffi::c_void;
    fn GetLastError() -> u32;
}

/// True when this process is the only Slate instance (or the check could
/// not be performed). The returned handle is deliberately never closed:
/// the mutex lives as long as the process does.
fn acquire_single_instance() -> bool {
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = "Local\\SlateSingleInstance"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        return true;
    }
    let err = unsafe { GetLastError() };
    err != ERROR_ALREADY_EXISTS
}
