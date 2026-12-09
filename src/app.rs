use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Id, Layout, Order, Pos2, Rect, RichText, Sense, Stroke,
    TextureHandle, Ui, Vec2,
};

use crate::i18n::{t, Lang};
use crate::intro;
use crate::links;
use crate::msg::Msg;
use crate::processes;
use crate::settings::Settings;
use crate::steam;
use crate::store;
use crate::theme::{self, *};
use crate::tweaks::{self, Group, TweakId};
use crate::widgets::{self, Btn};

const LAUNCH_ARGS: &str =
    "-nojoy -high +fps_max 0 +engine_low_latency_sleep_after_client_tick true +exec slate";

/// Skipping Valve's intro is only needed when our own clip is not in the slot.
const SKIP_INTRO: &str = "-novid ";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modal {
    Launch,
    Restore,
    Dwm,
}

pub struct App {
    settings: Settings,
    screen: Screen,
    cs2: Option<PathBuf>,
    steam: Option<PathBuf>,
    admin: bool,
    in_game: bool,
    launching_at: Option<Instant>,
    applied: Vec<TweakId>,
    backup: bool,
    running: Vec<processes::Running>,
    last_scan: Instant,
    stars: Option<u32>,
    stars_at: Option<Instant>,
    log: Vec<String>,
    toast: Option<(String, Instant, bool)>,
    modal: Option<Modal>,
    dont_ask: bool,
    watching: Arc<AtomicBool>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    titlebar: bool,
    mark: TextureHandle,
    star_tex: TextureHandle,
    /// CS2's own video.txt says windowed; refreshed with the process scan
    /// instead of re-reading the filesystem on every frame.
    fs_windowed: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        tweaks::timer_resolution_on();

        let settings = Settings::load();
        let cs2 = steam::cs2_exe();
        let (tx, rx) = channel();
        links::spawn_star_fetch(tx.clone());
        let watching = Arc::new(AtomicBool::new(true));
        spawn_watcher(tx.clone(), watching.clone());
        let mark = cc.egui_ctx.load_texture(            "slate-mark",
            egui::ColorImage::from_rgba_unmultiplied(
                [64, 64],
                include_bytes!("../assets/icon64.rgba"),
            ),
            egui::TextureOptions::LINEAR,
        );
        let star_tex = widgets::star_texture(&cc.egui_ctx);
        let fs_windowed = cs2.as_deref().map(steam::is_windowed).unwrap_or(false);

        let mut app = Self {
            screen: Screen::Home,
            cs2,
            steam: steam::steam_root(),
            admin: tweaks::is_admin(),
            in_game: processes::is_running("cs2.exe"),
            launching_at: None,
            applied: Vec::new(),
            backup: store::has_backup(),
            running: Vec::new(),
            last_scan: Instant::now()
                .checked_sub(Duration::from_secs(60))
                .unwrap_or_else(Instant::now),
            stars: None,
            stars_at: Some(Instant::now()),
            log: Vec::new(),
            toast: None,
            modal: None,
            dont_ask: false,
            watching,
            tx,
            rx,
            titlebar: false,
            mark,
            star_tex,
            fs_windowed,
            settings,
        };
        app.refresh_running();
        if app.settings.auto_revert && app.backup && !app.in_game {
            // A previous session left the system tuned. Put it back before anything else.
            let (_, errors) = store::restore_all();
            if !store::has_flag("POWERPLAN") {
                tweaks::cleanup_power_scheme();
            }
            intro::restore_any();
            if let Some(cs2) = app.cs2.clone() {
                steam::remove_cfg(&cs2);
            }
            app.backup = store::has_backup();
            app.push_log(t(
                app.settings.lang,
                "Хвосты прошлой сессии откачены",
                "Leftovers from the last session rolled back",
            ));
            for e in errors {
                app.push_log(format!("restore: {}", e));
            }
        } else if !app.backup {
            // No backup but a leftover session scheme would keep the CPU pinned.
            tweaks::cleanup_power_scheme();
        }
        app.push_log(t(
            app.settings.lang,
            "Slate запущен",
            "Slate started",
        ));
        app
    }

    fn lang(&self) -> Lang {
        self.settings.lang
    }

    /// True when the game is set to windowed or borderless. The fullscreen
    /// optimization tweak only helps exclusive fullscreen; in windowed mode
    /// it forces the slow compositor path.
    fn windowed(&self) -> bool {
        self.settings.windowed || self.fs_windowed
    }

    fn save(&mut self) {
        if !self.settings.save() {
            self.push_log("settings save failed".to_string());
        }
    }

    fn push_log(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
        if self.log.len() > 80 {
            self.log.remove(0);
        }
    }

    fn toast(&mut self, text: impl Into<String>, err: bool) {
        let text = text.into();
        self.push_log(text.clone());
        self.toast = Some((text, Instant::now(), err));
    }

    fn refresh_running(&mut self) {
        self.running = processes::running();
        self.last_scan = Instant::now();
        // Pick up a Steam/CS2 install that appeared after launch, and keep
        // the windowed flag in sync without per-frame filesystem reads.
        if self.cs2.is_none() {
            self.cs2 = steam::cs2_exe();
        }
        if self.steam.is_none() {
            self.steam = steam::steam_root();
        }
        self.fs_windowed = self
            .cs2
            .as_deref()
            .map(steam::is_windowed)
            .unwrap_or(false);
    }

    fn armed(&self) -> Vec<TweakId> {
        let windowed = self.windowed();
        tweaks::ALL
            .iter()
            .copied()
            .filter(|id| !self.settings.off.iter().any(|k| k == id.key()))
            .filter(|id| !(windowed && *id == TweakId::FullscreenOpt))
            .collect()
    }

    fn auto_running(&self) -> Vec<(String, u32)> {
        self.running
            .iter()
            .filter(|r| {
                r.safe
                    && processes::AUTO_CLOSE
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(r.image))
            })
            .flat_map(|r| {
                r.pids
                    .iter()
                    .map(|pid| (r.image.to_string(), *pid))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn is_busy(&self) -> bool {
        self.launching_at.is_some()
    }

    // ---------------------------------------------------------------- actions

    fn request_start(&mut self) {
        if self.cs2.is_none() {
            self.toast(
                t(
                    self.lang(),
                    "cs2.exe не найден. Проверьте Steam.",
                    "cs2.exe not found. Check the Steam install.",
                ),
                true,
            );
            return;
        }
        if !self.settings.ask_launch {
            self.start_session();
            return;
        }
        self.dont_ask = false;
        self.modal = Some(Modal::Launch);
    }

    fn request_restore(&mut self) {
        if !self.settings.ask_launch {
            self.restore_session();
            return;
        }
        self.dont_ask = false;
        self.modal = Some(Modal::Restore);
    }

    /// Session config. Written next to the user's own cfg files and removed
    /// when the game closes; nothing here changes visuals or graphics quality.
    fn cfg_text(&self) -> String {
        String::from(
            "// slate - written for this session\n\
             fps_max 0\n\
             r_low_latency 2\n\
             engine_no_focus_sleep 0\n\
             engine_low_latency_sleep_after_client_tick true\n\
             cl_net_buffer_ticks 0\n",
        )
    }

    fn apply_tweaks(&mut self) {
        let Some(cs2) = self.cs2.clone() else {
            return;
        };
        let armed = self.armed();
        let mut applied = Vec::new();
        let mut errors = Vec::new();
        for id in &armed {
            if id.needs_cs2() && self.cs2.is_none() {
                continue;
            }
            match id.apply(Some(&cs2)) {
                Ok(()) if id.active(Some(&cs2)) => applied.push(*id),
                Ok(()) => errors.push(format!("{}: write did not stick", id.key())),
                Err(e) => errors.push(format!("{}: {}", id.key(), e)),
            }
        }
        self.applied = applied;
        self.backup = store::has_backup();
        for e in &errors {
            self.push_log(format!("tweak failed: {}", e));
        }
    }

    fn start_session(&mut self) {
        let Some(cs2) = self.cs2.clone() else {
            return;
        };
        // Stale modal / double click must never launch Steam twice.
        if self.in_game || self.launching_at.is_some() {
            return;
        }

        // Windowed mode goes through DWM. After a long uptime the compositor
        // can hold extra frames; drop it before the game opens, never during.
        // Off the UI thread: taskkill plus a settle wait would freeze the
        // window, and Steam takes seconds to open the game anyway.
        if self.settings.auto_dwm && self.windowed() && tweaks::uptime_secs() >= 3 * 3600 {
            tweaks::refresh_dwm_async();
            self.push_log("dwm refresh requested before launch".to_string());
        }

        self.apply_tweaks();
        if self.windowed() {
            self.push_log("windowed mode: fullscreen optimization stays on".to_string());
        }

        if let Err(e) = steam::write_cfg(&cs2, &self.cfg_text()) {
            self.push_log(format!("config: {}", e));
        }

        // Our clip goes into CS2's own intro slot; when that fails the run
        // still starts clean, with Valve's intro skipped as before.
        if self.settings.intro {
            if let Err(e) = intro::install(&cs2) {
                self.push_log(format!("intro: {}", e));
            }
        } else if intro::installed(&cs2) {
            intro::restore(&cs2);
        }
        let mut args = String::new();
        if !intro::installed(&cs2) {
            args.push_str(SKIP_INTRO);
        }
        args.push_str(LAUNCH_ARGS);

        if self.settings.close_apps {
            let list = self.auto_running();
            if !list.is_empty() {
                let n = list.len();
                processes::close_apps(list, self.tx.clone());
                self.push_log(format!("closing {} background app(s)", n));
            }
        }

        match steam::launch(&args) {
            Ok(()) => {
                self.launching_at = Some(Instant::now());
                self.toast(
                    t(
                        self.lang(),
                        "Запуск: Steam открывает CS2",
                        "Launching: Steam is starting CS2",
                    ),
                    false,
                );
            }
            Err(e) => {
                self.toast(
                    format!("{}: {}", t(self.lang(), "Запуск не удался", "Launch failed"), e),
                    true,
                );
                if self.settings.auto_revert {
                    self.restore_session();
                }
            }
        }
        self.refresh_running();
    }

    fn restore_session(&mut self) {
        let (ok, errors) = store::restore_all();
        if !store::has_flag("POWERPLAN") {
            tweaks::cleanup_power_scheme();
        }
        self.backup = store::has_backup();
        self.applied.clear();
        if let Some(cs2) = self.cs2.clone() {
            steam::remove_cfg(&cs2);
            intro::restore(&cs2);
        }
        for e in &errors {
            self.push_log(format!("restore: {}", e));
        }
        if errors.is_empty() {
            self.toast(
                format!(
                    "{} ({} {})",
                    t(self.lang(), "Система возвращена как была", "System restored"),
                    ok,
                    t(self.lang(), "значений", "values")
                ),
                false,
            );
        } else {
            self.toast(
                format!(
                    "{} ({} {})",
                    t(self.lang(), "Часть значений не вернулась", "Some values did not revert"),
                    errors.len(),
                    t(self.lang(), "ошибок", "errors")
                ),
                true,
            );
        }
        self.refresh_running();
    }

    fn poll(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {            match msg {
                Msg::Log(s) => {
                    self.push_log(s);
                    self.refresh_running();
                }
                Msg::Stars(n) => {
                    self.stars = Some(n);
                    self.stars_at = Some(Instant::now());
                }
                Msg::Cs2Started(pid) => {
                    self.launching_at = None;
                    self.in_game = true;
                    if self.applied.is_empty() {
                        // Game started outside the launcher; tune for the session anyway.
                        self.apply_tweaks();
                        if let Some(cs2) = self.cs2.clone() {
                            let _ = steam::write_cfg(&cs2, &self.cfg_text());
                        }
                        self.push_log("game detected, system tuned".to_string());
                    }
                    let boosted = tweaks::boost_process(pid);
                    self.push_log(format!(
                        "cs2.exe up (pid {}){}",
                        pid,
                        if boosted { ", priority high" } else { "" }
                    ));
                    self.toast(
                        t(
                            self.lang(),
                            "CS2 запущена, сессия активна",
                            "CS2 is up, session live",
                        ),
                        false,
                    );
                    self.refresh_running();
                }
                Msg::Cs2Stopped => {
                    self.in_game = false;
                    self.launching_at = None;
                    self.push_log("cs2.exe closed".to_string());
                    // cfg/intro on disk count too: if every tweak failed to
                    // stick there is no backup, but slate.cfg may still sit
                    // in the game folder.
                    let cfg_there = self
                        .cs2
                        .as_deref()
                        .and_then(steam::cfg_path)
                        .map(|p| p.exists())
                        .unwrap_or(false);
                    let intro_there = self
                        .cs2
                        .as_deref()
                        .map(intro::installed)
                        .unwrap_or(false);
                    if self.settings.auto_revert
                        && (!self.applied.is_empty() || self.backup || cfg_there || intro_there)
                    {
                        self.restore_session();
                    } else {
                        self.refresh_running();
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- chrome

    fn dark_titlebar(&mut self) {
        if self.titlebar {
            return;
        }
        TARGET_PID.store(std::process::id(), Ordering::Relaxed);
        FOUND_HWND.store(0, Ordering::Relaxed);
        unsafe {
            EnumWindows(enum_proc, 0);
        }
        let raw = FOUND_HWND.load(Ordering::Relaxed);
        if raw == 0 {
            return;
        }
        let hwnd = raw as *mut core::ffi::c_void;
        let on: i32 = 1;
        unsafe {
            DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const core::ffi::c_void, 4);
            let color: u32 = 0x0010_0C0B;
            DwmSetWindowAttribute(
                hwnd,
                35,
                &color as *const u32 as *const core::ffi::c_void,
                4,
            );
        }
        self.titlebar = true;
    }

    fn header(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("slate-header")
            .exact_height(64.0)
            .frame(
                egui::Frame::none()
                    .fill(SIDEBAR)
                    .inner_margin(theme::pad2(22.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 64.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        widgets::logo(ui, &self.mark, 25.0);
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Slate")
                                .font(theme::display(18.5))
                                .color(TEXT),
                        );
                        ui.add_space(26.0);
                        if widgets::tab(ui, t(self.lang(), "Главная", "Home"), self.screen == Screen::Home)
                            .clicked()
                        {
                            self.screen = Screen::Home;
                        }
                        if widgets::tab(
                            ui,
                            t(self.lang(), "Настройки", "Settings"),
                            self.screen == Screen::Settings,
                        )
                        .clicked()
                        {
                            self.screen = Screen::Settings;
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let l = self.lang();
                            for lang in [Lang::En, Lang::Ru] {
                                if widgets::tab(ui, lang.code(), self.settings.lang == lang).clicked()
                                    && self.settings.lang != lang
                                {
                                    self.settings.lang = lang;
                                    self.save();
                                }
                            }
                            ui.add_space(10.0);
                            let star = widgets::star_count(
                                ui,
                                &self.star_tex,
                                Id::new("gh-star"),
                                self.stars,
                            )
                                .on_hover_text(t(l, "Поставить звезду", "Star the repository"));
                            if star.clicked() {
                                links::open(links::STAR);
                            }
                            let repo = widgets::button(ui, "GitHub", Btn::Quiet, true, 0.0)
                                .on_hover_text(t(
                                    l,
                                    "Репозиторий Slate на GitHub",
                                    "Slate repository on GitHub",
                                ));
                            if repo.clicked() {
                                links::open(links::REPO);
                            }
                        });
                    },
                );
            });
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(theme::pad2(24.0, 20.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(match self.screen {
                        Screen::Home => "slate-home",
                        Screen::Settings => "slate-settings",
                    })
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = ui.available_width().min(760.0);
                        let pad = ((ui.available_width() - width) / 2.0).max(0.0);
                        ui.horizontal_top(|ui| {
                            ui.add_space(pad);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                match self.screen {
                                    Screen::Home => self.home(ui),
                                    Screen::Settings => self.settings_ui(ui),
                                }
                            });
                        });
                    });
            });
    }

    // ---------------------------------------------------------------- home

    fn home(&mut self, ui: &mut Ui) {
        let l = self.lang();
        ui.add_space(6.0);

        let (status, status_color) = if self.in_game {
            (
                t(l, "СЕССИЯ АКТИВНА", "SESSION LIVE"),
                GREEN,
            )
        } else if self.is_busy() {
            (t(l, "ЗАПУСК", "STARTING"), MUTED)
        } else {
            (t(l, "ГОТОВО", "READY"), TEXT)
        };

        card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::dot(ui, status_color, 10.0);
                ui.add_space(2.0);
                ui.label(
                    RichText::new(status)
                        .font(FontId::proportional(10.5))
                        .color(status_color),
                );
            });
            ui.add_space(10.0);
            let (title, sub) = if self.in_game {
                (
                    t(l, "Counter-Strike 2 запущена", "Counter-Strike 2 is running"),
                    t(
                        l,
                        "Твики активны. После выхода всё вернётся само.",
                        "Tweaks are live. Everything rolls back on exit.",
                    ),
                )
            } else if self.is_busy() {
                (
                    t(l, "Steam запускает игру", "Steam is starting the game"),
                    t(
                        l,
                        "Твики применены, конфиг записан. Ждём cs2.exe.",
                        "Tweaks applied, config written. Waiting for cs2.exe.",
                    ),
                )
            } else {
                (
                    t(l, "Готово", "Ready"),
                    t(
                        l,
                        "Одна кнопка: твики, конфиг, чистый фон, запуск CS2.",
                        "One button: tweaks, config, clean background, launch.",
                    ),
                )
            };
            ui.label(RichText::new(title).font(theme::display(27.0)).color(TEXT));
            ui.add_space(4.0);
            ui.label(
                RichText::new(sub)
                    .font(FontId::proportional(13.0))
                    .color(MUTED),
            );
            ui.add_space(18.0);

            if self.in_game {
                if widgets::big_button(ui, t(l, "Вернуть систему", "Restore system"), true, 50.0)
                    .clicked()
                {
                    self.request_restore();
                }
            } else {
                let label = if self.is_busy() {
                    t(l, "Запускаем…", "Starting…")
                } else {
                    t(l, "Запустить CS2", "Start CS2")
                };
                if widgets::big_button(ui, label, !self.is_busy() && self.cs2.is_some(), 50.0)
                    .clicked()
                {
                    self.request_start();
                }
            }
        });

        let uptime = tweaks::uptime_secs();
        if self.windowed() && uptime >= 3 * 3600 && !self.in_game && !self.is_busy() {
            egui::Frame::none()
                .fill(INSET)
                .rounding(theme::rad(10.0))
                .stroke(Stroke::new(1.0_f32, mix(STROKE, RED, 0.35)))
                .inner_margin(theme::pad2(16.0, 12.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        widgets::dot(ui, RED, 8.0);
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(t(l, "Долгая сессия Windows", "Long Windows session"))
                                .font(FontId::proportional(12.5))
                                .color(TEXT),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "{} {}. {}",
                            t(l, "ПК работает", "PC uptime"),
                            uptime_text(uptime, l),
                            t(
                                l,
                                if self.settings.auto_dwm {
                                    "В оконном режиме композитор копит задержку ввода. Slate обновит DWM перед запуском."
                                } else {
                                    "В оконном режиме композитор копит задержку ввода. Перезапуск DWM сбрасывает её."
                                },
                                if self.settings.auto_dwm {
                                    "In windowed mode the compositor accumulates input latency. Slate refreshes DWM before launch."
                                } else {
                                    "In windowed mode the compositor accumulates input latency. Restarting DWM clears it."
                                }
                            )
                        ))
                        .font(FontId::proportional(11.5))
                        .color(MUTED),
                    );
                    ui.add_space(10.0);
                    if widgets::button(
                        ui,
                        t(l, "Перезапустить DWM", "Restart DWM"),
                        Btn::Ghost,
                        true,
                        0.0,
                    )
                    .clicked()
                    {
                        self.modal = Some(Modal::Dwm);
                    }
                });
            ui.add_space(12.0);
        }

        if self.backup && !self.in_game {
            egui::Frame::none()
                .fill(INSET)
                .rounding(theme::rad(10.0))
                .stroke(Stroke::new(1.0_f32, STROKE))
                .inner_margin(theme::pad2(16.0, 11.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t(
                                l,
                                "Изменения всё ещё применены",
                                "Changes are still applied",
                            ))
                            .font(FontId::proportional(12.0))
                            .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if widgets::button(
                                ui,
                                t(l, "Откатить", "Roll back"),
                                Btn::Ghost,
                                true,
                                0.0,
                            )
                            .clicked()
                            {
                                self.request_restore();
                            }
                        });
                    });
                });
            ui.add_space(12.0);
        }

        let armed = self.armed().len();
        let queued = self.auto_running().len();
        let w = (ui.available_width() - 20.0) / 3.0;
        ui.horizontal(|ui| {
            stat_card(
                ui,
                w,
                t(l, "Твики", "Tweaks"),
                &format!("{} / {}", armed, tweaks::ALL.len()),
                t(l, "в сессии", "in the session"),
                TEXT,
            );
            stat_card(
                ui,
                w,
                t(l, "Фон", "Background"),
                &format!("{}", queued),
                t(l, "закроется при старте", "closing on start"),
                if queued > 0 { RED } else { GREEN },
            );
            stat_card(
                ui,
                w,
                t(l, "Игра", "Game"),
                if self.cs2.is_some() {
                    t(l, "Есть", "Found")
                } else {
                    t(l, "Нет", "Missing")
                },
                if self.cs2.is_some() {
                    t(l, "Steam найден", "Steam located")
                } else {
                    t(l, "проверьте Steam", "check Steam")
                },
                if self.cs2.is_some() { GREEN } else { RED },
            );
        });
        ui.add_space(16.0);

        card(ui, |ui| {
            ui.label(
                RichText::new(t(l, "Что произойдёт", "What happens"))
                    .font(theme::display(16.0))
                    .color(TEXT),
            );
            ui.add_space(10.0);
            plan_line(
                ui,
                armed > 0,
                &format!(
                    "{} {} {}",
                    t(l, "Применить", "Apply"),
                    armed,
                    t(l, "системных настроек", "system tweaks")
                ),
            );
            plan_line(
                ui,
                self.cs2.is_some(),
                t(l, "Записать конфиг Slate в папку игры", "Write the Slate config into the game folder"),
            );
            let close_n = self.auto_running().len();
            let close_text = if self.settings.close_apps {
                format!(
                    "{} ({})",
                    t(l, "Снять фоновые оверлеи", "Clear background overlays"),
                    close_n
                )
            } else {
                t(l, "Фон не трогаем", "Background untouched").to_string()
            };
            plan_line(
                ui,
                self.settings.close_apps,
                &close_text,
            );
            plan_line(
                ui,
                self.cs2.is_some(),
                t(l, "Запустить Counter-Strike 2 через Steam", "Launch Counter-Strike 2 through Steam"),
            );
        });

        if !self.log.is_empty() {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t(l, "Последние действия", "Recent activity"))
                            .font(theme::display(15.0))
                            .color(TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(ui, t(l, "Настройки", "Settings"), Btn::Quiet, true, 0.0)
                            .clicked()
                        {
                            self.screen = Screen::Settings;
                        }
                    });
                });
                ui.add_space(6.0);
                widgets::hairline(ui);
                ui.add_space(6.0);
                for line in self.log.iter().rev().take(4) {
                    ui.label(
                        RichText::new(line)
                            .font(FontId::proportional(11.5))
                            .color(MUTED),
                    );
                }
            });
        }
    }

    // ---------------------------------------------------------------- settings

    fn settings_ui(&mut self, ui: &mut Ui) {
        let l = self.lang();
        ui.add_space(6.0);
        ui.label(
            RichText::new(t(l, "Настройки", "Settings"))
                .font(theme::display(25.0))
                .color(TEXT),
        );
        ui.add_space(18.0);

        widgets::section(ui, t(l, "Поведение", "Behaviour"));
        card(ui, |ui| {
            let mut ask = self.settings.ask_launch;
            if toggle_line(
                ui,
                Id::new("set-ask"),
                t(l, "Спрашивать перед действием", "Ask before acting"),
                t(
                    l,
                    "Подтверждение перед запуском.",
                    "A confirmation before launch.",
                ),
                &mut ask,
            ) && ask != self.settings.ask_launch
            {
                self.settings.ask_launch = ask;
                self.save();
            }
            widgets::hairline(ui);
            let mut revert = self.settings.auto_revert;
            if toggle_line(
                ui,
                Id::new("set-revert"),
                t(l, "Всё возвращать после выхода из CS2", "Roll everything back when CS2 closes"),
                t(
                    l,
                    "Система вернётся к состоянию до запуска.",
                    "The system returns to its pre-launch state.",
                ),
                &mut revert,
            ) && revert != self.settings.auto_revert
            {
                self.settings.auto_revert = revert;
                self.save();
            }
            widgets::hairline(ui);
            let mut close = self.settings.close_apps;
            if toggle_line(
                ui,
                Id::new("set-close"),
                t(l, "Закрывать фоновые программы при старте", "Close background apps on start"),
                t(
                    l,
                    "Только оверлеи и захват.",
                    "Overlays and capture agents only.",
                ),
                &mut close,
            ) && close != self.settings.close_apps
            {
                self.settings.close_apps = close;
                self.save();
            }
            widgets::hairline(ui);
            let mut windowed = self.settings.windowed;
            if toggle_line(
                ui,
                Id::new("set-windowed"),
                t(l, "Играю в оконном режиме", "I play in windowed mode"),
                t(
                    l,
                    "Slate не отключает оптимизацию полного экрана и включает Reflex Boost.",
                    "Slate keeps fullscreen optimization on and enables Reflex Boost.",
                ),
                &mut windowed,
            ) && windowed != self.settings.windowed
            {
                self.settings.windowed = windowed;
                self.save();
            }
            widgets::hairline(ui);
            let mut auto_dwm = self.settings.auto_dwm;
            if toggle_line(
                ui,
                Id::new("set-autodwm"),
                t(l, "Обновлять DWM перед запуском", "Refresh DWM before launch"),
                t(
                    l,
                    "В оконном режиме после 3 ч работы ПК сбрасывает накопленную задержку композитора.",
                    "In windowed mode, after 3 h of uptime, clears accumulated compositor latency.",
                ),
                &mut auto_dwm,
            ) && auto_dwm != self.settings.auto_dwm
            {
                self.settings.auto_dwm = auto_dwm;
                self.save();
            }
        });

        widgets::section(ui, t(l, "Интро", "Intro"));
        card(ui, |ui| {
            let mut intro_on = self.settings.intro;
            if toggle_line(
                ui,
                Id::new("set-intro"),
                t(l, "Заставка Slate при старте игры", "Slate intro on game start"),
                t(
                    l,
                    "Заменяет интро CS2 на время сессии. Файлы Valve возвращаются после выхода.",
                    "Replaces the CS2 intro for the session. Valve's files return on exit.",
                ),
                &mut intro_on,
            ) && intro_on != self.settings.intro
            {
                self.settings.intro = intro_on;
                self.save();
            }
        });

        widgets::section(ui, t(l, "Системные настройки", "System tweaks"));
        for (group, label) in [
            (Group::Latency, t(l, "Задержка", "Latency")),
            (Group::Windows, t(l, "Windows", "Windows")),
            (Group::Gpu, t(l, "GPU", "GPU")),
        ] {
            card(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .font(FontId::proportional(10.5))
                        .color(DIM),
                );
                ui.add_space(2.0);
                for id in tweaks::ALL.iter().copied().filter(|id| id.group() == group) {
                    let mut on = !self.settings.off.iter().any(|k| k == id.key());
                    if tweak_line(ui, id, l, &mut on) {
                        self.settings.off.retain(|k| k != id.key());
                        if !on {
                            self.settings.off.push(id.key().to_string());
                        }
                        self.save();
                    }
                    widgets::hairline(ui);
                }
            });
        }

        widgets::section(ui, t(l, "Система", "System"));
        card(ui, |ui| {
            ui.label(
                RichText::new(t(
                    l,
                    "«Вернуть систему» откатывает все записанные значения назад.",
                    "“Restore system” rolls every recorded value back.",
                ))
                .font(FontId::proportional(12.0))
                .color(MUTED),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if widgets::button(
                    ui,
                    t(l, "Вернуть систему", "Restore system"),
                    Btn::Ghost,
                    self.backup,
                    0.0,
                )
                .clicked()
                {
                    self.request_restore();
                }
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        self.applied.len(),
                        t(l, "изменений активно", "changes active")
                    ))
                    .font(FontId::proportional(11.5))
                    .color(DIM),
                );
            });
        });

        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} {} · {}",
                    "Slate",
                    env!("CARGO_PKG_VERSION"),
                    if self.admin { "administrator" } else { "limited" }
                ))
                .font(FontId::proportional(10.5))
                .color(DIM),
            );
            if !self.cs2.is_some() {
                ui.label(
                    RichText::new(t(
                        l,
                        "cs2.exe не найден",
                        "cs2.exe not found",
                    ))
                    .font(FontId::proportional(10.5))
                    .color(RED),
                );
            } else if let Some(s) = &self.steam {
                ui.label(
                    RichText::new(s.to_string_lossy().to_string())
                        .font(FontId::proportional(10.0))
                        .color(DIM),
                );
            }
        });
        ui.add_space(10.0);
    }

    // ---------------------------------------------------------------- overlay

    fn modal_ui(&mut self, ctx: &egui::Context) {
        let Some(modal) = self.modal else {
            return;
        };
        let l = self.lang();
        let armed = self.armed().len();
        let queued = self.auto_running().len();

        egui::Area::new(Id::new("slate-dim"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter().rect_filled(
                    screen,
                    egui::Rounding::ZERO,
                    Color32::from_black_alpha(168),
                );
            });

        let mut confirm = false;
        let mut cancel = false;
        let mut dont = self.dont_ask;

        let (title, body) = match modal {
            Modal::Launch => {
                let mut body = String::new();
                body.push_str(&format!(
                    "·  {} {} {}\n",
                    t(l, "применить", "apply"),
                    armed,
                    t(l, "системных настроек", "system tweaks")
                ));
                body.push_str(&format!(
                    "·  {}\n",
                    t(l, "записать конфиг slate.cfg", "write slate.cfg")
                ));
                if self.settings.close_apps && queued > 0 {
                    body.push_str(&format!(
                        "·  {} ({})\n",
                        t(l, "снять фоновые оверлеи", "clear background overlays"),
                        queued
                    ));
                }
                body.push_str(&format!(
                    "·  {}\n",
                    t(l, "запустить CS2 через Steam", "launch CS2 through Steam")
                ));
                (
                    t(l, "Начать сессию?", "Start the session?"),
                    body,
                )
            }
            Modal::Restore => (
                t(l, "Вернуть систему?", "Restore the system?"),
                format!(
                    "{}\n",
                    t(
                        l,
                        "Все значения вернутся к состоянию до запуска. План питания станет Balanced.",
                        "Every value returns to its pre-launch state. Power plan becomes Balanced."
                    )
                ),
            ),
            Modal::Dwm => (
                t(l, "Перезапустить DWM?", "Restart DWM?"),
                format!(
                    "{}\n",
                    t(
                        l,
                        "Экран мигнёт на секунду. Открытые окна останутся на месте.",
                        "The screen flickers for a second. Open windows stay in place."
                    )
                ),
            ),
        };

        egui::Area::new(Id::new("slate-modal"))
            .order(Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(CARD)
                    .rounding(theme::rad(14.0))
                    .stroke(Stroke::new(1.0_f32, STROKE_HI))
                    .inner_margin(theme::pad(20.0))
                    .show(ui, |ui| {
                        ui.set_width(460.0);
                ui.label(RichText::new(title).font(theme::display(19.0)).color(TEXT));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(body.trim_end().to_string())
                        .font(FontId::proportional(12.5))
                        .color(mix(TEXT, MUTED, 0.25)),
                );
                if modal == Modal::Launch {
                    ui.add_space(14.0);
                    widgets::hairline(ui);
                    ui.add_space(12.0);
                    widgets::checkbox_row(
                        ui,
                        t(l, "Больше не спрашивать", "Don't ask again"),
                        &mut dont,
                    );
                }
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::button(
                            ui,
                            match modal {
                                Modal::Launch => t(l, "Начать", "Start"),
                                Modal::Restore => t(l, "Вернуть", "Restore"),
                                Modal::Dwm => t(l, "Перезапустить", "Restart"),
                            },
                            Btn::Primary,
                            true,
                            104.0,
                        )
                        .clicked()
                        {
                            confirm = true;
                        }
                        if widgets::button(ui, t(l, "Отмена", "Cancel"), Btn::Ghost, true, 92.0)
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });
                    });
            });

        self.dont_ask = dont;
        if cancel {
            self.modal = None;
        }
        if confirm {
            self.modal = None;
            if self.dont_ask {
                self.settings.ask_launch = false;
                self.dont_ask = false;
                self.save();
            }
            match modal {
                Modal::Launch => self.start_session(),
                Modal::Restore => self.restore_session(),
                Modal::Dwm => {
                    if self.in_game || self.launching_at.is_some() {
                        self.toast(
                            t(l, "Игра уже запущена", "Game is already running"),
                            true,
                        );
                    } else {
                        match tweaks::refresh_dwm() {
                            Ok(()) => self.toast(t(l, "DWM перезапущен", "DWM restarted"), false),
                            Err(e) => self.toast(
                                format!(
                                    "{}: {}",
                                    t(l, "Не удалось перезапустить DWM", "Could not restart DWM"),
                                    e
                                ),
                                true,
                            ),
                        }
                    }
                }
            }
        }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((msg, at, err)) = self.toast.clone() else {
            return;
        };
        let age = at.elapsed().as_secs_f32();
        if age > 4.0 {
            self.toast = None;
            return;
        }
        let alpha = if age > 3.2 { 1.0 - (age - 3.2) / 0.8 } else { 1.0 };
        egui::Area::new(Id::new("slate-toast"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-24.0, -22.0))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(CARD.gamma_multiply(alpha))
                    .rounding(theme::rad(10.0))
                    .stroke(Stroke::new(
                        1.0_f32,
                        if err { RED } else { STROKE_HI }.gamma_multiply(alpha),
                    ))
                    .inner_margin(theme::pad2(16.0, 10.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(msg)
                                .font(FontId::proportional(12.5))
                                .color(TEXT.gamma_multiply(alpha)),
                        );
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(80));
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.dark_titlebar();
        self.poll();

        if self
            .stars_at
            .map(|t| t.elapsed() > Duration::from_secs(600))
            .unwrap_or(false)
        {
            self.stars_at = Some(Instant::now());
            links::spawn_star_fetch(self.tx.clone());
        }

        if self.last_scan.elapsed() > Duration::from_secs(6) {
            self.refresh_running();
        }
        if let Some(at) = self.launching_at {
            if at.elapsed() > Duration::from_secs(180) {
                self.launching_at = None;
                // CS2 may have appeared between watcher polls; never roll
                // back a session that is actually live.
                if !processes::is_running("cs2.exe")
                    && self.settings.auto_revert
                    && self.backup
                {
                    self.restore_session();
                }
                self.toast(
                    t(
                        self.lang(),
                        "Steam не сообщил о запуске игры",
                        "Steam did not report the game",
                    ),
                    true,
                );
            }
        }

        self.header(ctx);
        self.central(ctx);
        self.modal_ui(ctx);
        self.toast_ui(ctx);

        let wait = if self.in_game && !ctx.input(|i| i.focused) {
            2000
        } else if self.is_busy() {
            120
        } else {
            500
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.watching.store(false, Ordering::Relaxed);
        if self.settings.auto_revert && (!self.applied.is_empty() || self.backup) {
            if self.in_game || self.launching_at.is_some() {
                // Closing Slate mid-session must not strand the system: a tiny
                // helper waits for cs2.exe to exit, then rolls everything back.
                // Same while Steam is still launching: restoring now would
                // undo the session before the game even exists.
                spawn_revert_helper();
            } else {
                let _ = store::restore_all();
                if !store::has_flag("POWERPLAN") {
                    tweaks::cleanup_power_scheme();
                }
                if let Some(cs2) = self.cs2.clone() {
                    steam::remove_cfg(&cs2);
                }
                intro::restore_any();
            }
        }
    }
}

fn spawn_revert_helper() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .arg("--revert-on-exit")
            .creation_flags(0x0800_0000)
            .spawn();
    }
}

// -------------------------------------------------------------------- helpers

fn spawn_watcher(tx: Sender<Msg>, flag: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut was = false;
        while flag.load(Ordering::Relaxed) {
            let pid = processes::running_pid("cs2.exe");
            let now = pid.is_some();
            if now && !was {
                if let Some(pid) = pid {
                    let _ = tx.send(Msg::Cs2Started(pid));
                }
            } else if !now && was {
                let _ = tx.send(Msg::Cs2Stopped);
            }
            was = now;
            std::thread::sleep(Duration::from_millis(600));
        }
    });
}

fn uptime_text(total: u64, l: Lang) -> String {
    let h = total / 3600;
    let m = (total % 3600) / 60;
    match l {
        Lang::Ru => format!("{} ч {} мин", h, m),
        Lang::En => format!("{} h {} min", h, m),
    }
}

fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(CARD)
        .rounding(theme::rad(12.0))
        .stroke(Stroke::new(1.0_f32, STROKE))
        .inner_margin(theme::pad(18.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Min), add);
        });
    ui.add_space(12.0);
}

fn stat_card(ui: &mut Ui, w: f32, label: &str, value: &str, hint: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 92.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, theme::rad(12.0), CARD);
    p.rect_stroke(rect, theme::rad(12.0), Stroke::new(1.0_f32, STROKE));
    p.text(
        rect.min + Vec2::new(15.0, 13.0),
        Align2::LEFT_TOP,
        label.to_uppercase(),
        FontId::proportional(10.0),
        DIM,
    );
    p.text(
        rect.min + Vec2::new(15.0, 32.0),
        Align2::LEFT_TOP,
        value,
        theme::display(23.0),
        color,
    );
    p.text(
        rect.min + Vec2::new(15.0, 68.0),
        Align2::LEFT_TOP,
        hint,
        FontId::proportional(10.5),
        MUTED,
    );
}

fn plan_line(ui: &mut Ui, on: bool, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        if on {
            let c = rect.center();
            let s = Stroke::new(1.6_f32, GREEN);
            ui.painter().line_segment(
                [c + Vec2::new(-4.0, 0.0), c + Vec2::new(-1.0, 3.5)],
                s,
            );
            ui.painter().line_segment(
                [c + Vec2::new(-1.0, 3.5), c + Vec2::new(4.5, -3.5)],
                s,
            );
        } else {
            ui.painter()
                .circle_filled(rect.center(), 1.8, DIM);
        }
        ui.label(
            RichText::new(text)
                .font(FontId::proportional(12.5))
                .color(if on { TEXT } else { DIM }),
        );
    });
    ui.add_space(4.0);
}

fn toggle_line(ui: &mut Ui, id: Id, title: &str, desc: &str, on: &mut bool) -> bool {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 52.0), Sense::hover());
    let p = ui.painter();
    p.text(
        rect.min + Vec2::new(0.0, 7.0),
        Align2::LEFT_TOP,
        title,
        FontId::proportional(13.0),
        TEXT,
    );
    p.text(
        rect.min + Vec2::new(0.0, 27.0),
        Align2::LEFT_TOP,
        desc,
        FontId::proportional(10.8),
        MUTED,
    );
    let sr = Rect::from_min_size(
        Pos2::new(rect.right() - 44.0, rect.center().y - 12.0),
        Vec2::new(44.0, 24.0),
    );
    widgets::switch_at(ui, sr, id, on).clicked()
}

fn tweak_line(ui: &mut Ui, id: TweakId, l: Lang, on: &mut bool) -> bool {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
    let p = ui.painter();
    p.text(
        rect.min + Vec2::new(0.0, 8.0),
        Align2::LEFT_TOP,
        tweak_name(l, id),
        FontId::proportional(13.0),
        TEXT,
    );
    p.text(
        rect.min + Vec2::new(0.0, 28.0),
        Align2::LEFT_TOP,
        tweak_desc(l, id),
        FontId::proportional(10.8),
        MUTED,
    );
    if id.needs_reboot() {
        p.text(
            Pos2::new(rect.right() - 54.0, rect.center().y),
            Align2::RIGHT_CENTER,
            t(l, "ПЕРЕЗАПУСК", "RESTART"),
            FontId::proportional(9.0),
            DIM,
        );
    }
    let sr = Rect::from_min_size(
        Pos2::new(rect.right() - 44.0, rect.center().y - 12.0),
        Vec2::new(44.0, 24.0),
    );
    widgets::switch_at(ui, sr, Id::new(("tw", id.key())), on).clicked()
}

fn tweak_name(l: Lang, id: TweakId) -> &'static str {
    match id {
        TweakId::PowerPlan => t(l, "План питания High performance", "High performance power plan"),
        TweakId::GameDvr => t(l, "Game DVR и захват выключены", "Game DVR and capture off"),
        TweakId::SystemProfile => t(l, "MMCSS: без резерва CPU", "MMCSS: no CPU reservation"),
        TweakId::PrioritySeparation => t(l, "Квант CPU под форграунд", "Foreground CPU quantum"),
        TweakId::Mmcss => t(l, "Задача Games: High priority", "Games task: high priority"),
        TweakId::FullscreenOpt => t(l, "Оптимизация полного экрана выключена", "Fullscreen optimization off"),
        TweakId::GpuPrefs => t(l, "GPU preference + flip model", "GPU preference + flip model"),
        TweakId::MouseAccel => t(l, "Ускорение мыши выключено", "Mouse acceleration off"),
        TweakId::Hags => t(l, "Аппаратное планирование GPU (HAGS)", "Hardware GPU scheduling (HAGS)"),
        TweakId::PowerThrottling => t(l, "Отключение power throttling", "Power throttling off"),
        TweakId::GameMode => t(l, "Игровой режим Windows выключен", "Windows Game Mode off"),
        TweakId::DefenderExcl => t(l, "Папка игры вне антивируса", "Game folder excluded from Defender"),
    }
}

fn tweak_desc(l: Lang, id: TweakId) -> &'static str {
    match id {
        TweakId::PowerPlan => t(
            l,
            "Ядра не паркуются, USB не засыпает, частоты держатся.",
            "Cores stay unparked, USB stays awake, clocks hold.",
        ),
        TweakId::GameDvr => t(
            l,
            "Убирает фоновую запись и оверлей Xbox.",
            "Removes background recording and the Xbox overlay.",
        ),
        TweakId::SystemProfile => t(
            l,
            "SystemResponsiveness 10, NetworkThrottlingIndex off.",
            "SystemResponsiveness 10, NetworkThrottlingIndex off.",
        ),
        TweakId::PrioritySeparation => t(
            l,
            "Короткий квант с бустом для активного окна.",
            "Short quantum with a boost for the active window.",
        ),
        TweakId::Mmcss => t(
            l,
            "Scheduling Category High, SFIO High, GPU Priority 8.",
            "Scheduling Category High, SFIO High, GPU Priority 8.",
        ),
        TweakId::FullscreenOpt => t(
            l,
            "Только для полного экрана. В оконном режиме Slate её не применяет.",
            "Exclusive fullscreen only. Slate skips it in windowed mode.",
        ),
        TweakId::GpuPrefs => t(
            l,
            "Дискретная карта для cs2.exe, SwapEffectUpgrade включён.",
            "Discrete adapter for cs2.exe, SwapEffectUpgrade enabled.",
        ),
        TweakId::MouseAccel => t(
            l,
            "Pointer Precision off. Влияет на меню и десктоп.",
            "Pointer Precision off. Affects menus and the desktop.",
        ),
        TweakId::Hags => t(
            l,
            "Нужна перезагрузка. На части сборок стабилизирует фреймтайм.",
            "Reboot required. Stabilises frametime on many builds.",
        ),
        TweakId::PowerThrottling => t(
            l,
            "Windows не душит частоты фоновым приложениям.",
            "Windows stops throttling efficiency cores in the background.",
        ),
        TweakId::GameMode => t(
            l,
            "Снимает приоритеты игрового режима и его оверлей.",
            "Drops Game Mode scheduling and its overlay.",
        ),
        TweakId::DefenderExcl => t(
            l,
            "Defender не сканирует папку игры. Меньше рывков при подгрузке карт.",
            "Defender skips the game folder. Fewer hitches while maps load.",
        ),
    }
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: extern "system" fn(*mut core::ffi::c_void, isize) -> i32, lparam: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: *mut core::ffi::c_void, pid: *mut u32) -> u32;
    fn IsWindowVisible(hwnd: *mut core::ffi::c_void) -> i32;
    fn GetWindowTextLengthW(hwnd: *mut core::ffi::c_void) -> i32;
}

static TARGET_PID: AtomicU32 = AtomicU32::new(0);
static FOUND_HWND: AtomicIsize = AtomicIsize::new(0);

extern "system" fn enum_proc(hwnd: *mut core::ffi::c_void, _lparam: isize) -> i32 {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == TARGET_PID.load(Ordering::Relaxed)
            && IsWindowVisible(hwnd) != 0
            && GetWindowTextLengthW(hwnd) > 0
            && FOUND_HWND.load(Ordering::Relaxed) == 0
        {
            FOUND_HWND.store(hwnd as isize, Ordering::Relaxed);
        }
    }
    1
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: *mut core::ffi::c_void,
        attr: u32,
        data: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}
