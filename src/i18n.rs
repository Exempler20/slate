#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "RU",
            Lang::En => "EN",
        }
    }
}

/// Small inline translator: keeps both languages next to the widget that uses them.
pub fn t(l: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match l {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

#[cfg(windows)]
pub fn detect() -> Lang {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    let id = unsafe { GetUserDefaultUILanguage() };
    if id & 0x3FF == 0x19 {
        Lang::Ru
    } else {
        Lang::En
    }
}

#[cfg(not(windows))]
pub fn detect() -> Lang {
    Lang::En
}
