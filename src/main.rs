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
    use std::time::{Duration, Instant};
    let started = Instant::now();

    for _ in 0..30 {
        if processes::running_pid("cs2.exe").is_some() {
            break;
        }
        std::thread::sleep(Duration::from_secs(2));
    }

    while processes::running_pid("cs2.exe").is_some() {
        if started.elapsed() > Duration::from_secs(12 * 3600) {
            break;
        }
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
