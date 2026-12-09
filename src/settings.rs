use std::fs;
use std::path::PathBuf;

use crate::i18n::Lang;

pub struct Settings {
    pub lang: Lang,
    pub ask_launch: bool,
    pub auto_revert: bool,
    pub close_apps: bool,
    pub off: Vec<String>,
    pub intro: bool,
    pub windowed: bool,
    pub auto_dwm: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: crate::i18n::detect(),
            ask_launch: true,
            auto_revert: true,
            close_apps: true,
            off: vec!["hags".to_string()],
            intro: true,
            windowed: false,
            auto_dwm: true,
        }
    }
}

fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Slate")
}

fn file() -> PathBuf {
    dir().join("settings.ini")
}

fn parse_bool(s: &str) -> bool {
    matches!(s.trim(), "1" | "true" | "yes" | "on")
}

impl Settings {
    pub fn load() -> Self {
        let mut s = Settings::default();
        let Ok(text) = fs::read_to_string(file()) else {
            return s;
        };
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "lang" => {
                    s.lang = if v == "en" { Lang::En } else { Lang::Ru };
                }
                "ask" => s.ask_launch = parse_bool(v),
                "revert" => s.auto_revert = parse_bool(v),
                "close" => s.close_apps = parse_bool(v),
                "intro" => s.intro = parse_bool(v),
                "windowed" => s.windowed = parse_bool(v),
                "autodwm" => s.auto_dwm = parse_bool(v),
                "off" => {
                    s.off = v
                        .split('|')
                        .map(|x| x.trim().to_string())
                        .filter(|x| !x.is_empty())
                        .collect();
                }
                _ => {}
            }
        }
        s
    }

    pub fn save(&self) -> bool {
        if fs::create_dir_all(dir()).is_err() {
            return false;
        }
        let text = format!(
            "lang={}\nask={}\nrevert={}\nclose={}\noff={}\nintro={}\nwindowed={}\nautodwm={}\n",
            match self.lang {
                Lang::Ru => "ru",
                Lang::En => "en",
            },
            self.ask_launch as u8,
            self.auto_revert as u8,
            self.close_apps as u8,
            self.off.join("|"),
            self.intro as u8,
            self.windowed as u8,
            self.auto_dwm as u8,
        );
        // Write-then-rename: a crash mid-save can never truncate the live file.
        let tmp = dir().join("settings.ini.tmp");
        if fs::write(&tmp, text).is_err() {
            return false;
        }
        fs::rename(&tmp, file()).is_ok()
    }
}
