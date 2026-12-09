#![allow(dead_code)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use winreg::enums::*;
use winreg::{RegKey, RegValue};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    Hkcu,
    Hklm,
}

impl Hive {
    pub fn tag(self) -> &'static str {
        match self {
            Hive::Hkcu => "HKCU",
            Hive::Hklm => "HKLM",
        }
    }

    pub fn root(self) -> RegKey {
        match self {
            Hive::Hkcu => RegKey::predef(HKEY_CURRENT_USER),
            Hive::Hklm => RegKey::predef(HKEY_LOCAL_MACHINE),
        }
    }

    pub fn parse(s: &str) -> Option<Hive> {
        match s {
            "HKCU" => Some(Hive::Hkcu),
            "HKLM" => Some(Hive::Hklm),
            _ => None,
        }
    }
}

enum Entry {
    Reg {
        hive: Hive,
        path: String,
        name: String,
        existed: bool,
        vtype: u32,
        data: Vec<u8>,
    },
    Flag {
        name: String,
        value: Option<String>,
    },
}

impl Entry {
    fn to_line(&self) -> String {
        match self {
            Entry::Reg {
                hive,
                path,
                name,
                existed,
                vtype,
                data,
            } => {
                let id = reg_id(*hive, path, name);
                if *existed {
                    format!("R\t{}\tD\t{}\t{}", id, vtype, hex(data))
                } else {
                    format!("R\t{}\tA", id)
                }
            }
            Entry::Flag { name, value } => match value {
                Some(v) => format!("F\t{}\t{}", name, v),
                None => format!("F\t{}", name),
            },
        }
    }
}

pub fn dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Slate")
}

fn file() -> PathBuf {
    dir().join("backup.db")
}

fn ensure_dir() -> std::io::Result<()> {
    fs::create_dir_all(dir())
}

fn hex(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 2);
    for b in data {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(s.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    Some(out)
}

fn raw() -> String {
    fs::read_to_string(file()).unwrap_or_default()
}

fn append(line: String) -> Result<(), String> {
    ensure_dir().map_err(|e| format!("backup dir: {}", e))?;
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(file())
        .map_err(|e| format!("backup file: {}", e))?;
    writeln!(f, "{}", line).map_err(|e| format!("backup write: {}", e))
}

fn reg_id(hive: Hive, path: &str, name: &str) -> String {
    format!(
        "{}\t{}\t{}",
        hive.tag(),
        path.replace('\t', " "),
        name.replace('\t', " ")
    )
}

/// Saves the previous state exactly once per registry value.
/// Err means the previous state was NOT saved; callers must not apply the
/// new value in that case, or it could never be rolled back.
pub fn record(hive: Hive, path: &str, name: &str, prev: Option<&RegValue>) -> Result<(), String> {
    let id = reg_id(hive, path, name);
    let needle = format!("R\t{}\t", id);
    if raw().lines().any(|l| l == needle.trim_end() || l.starts_with(&needle)) {
        return Ok(());
    }
        let line = match prev {
        Some(v) => format!(
            "R\t{}\tD\t{}\t{}",
            id,
            v.vtype.clone() as u32,
            hex(&v.bytes)
        ),
        None => format!("R\t{}\tA", id),
    };
    append(line)
}

pub fn record_flag(flag: &str) -> Result<(), String> {
    let needle = format!("F\t{}", flag);
    if raw()
        .lines()
        .any(|l| l == needle || l.starts_with(&format!("{}\t", needle)))
    {
        return Ok(());
    }
    append(needle)
}

pub fn record_flag_value(flag: &str, value: &str) -> Result<(), String> {
    let needle = format!("F\t{}", flag);
    if raw()
        .lines()
        .any(|l| l == needle || l.starts_with(&format!("{}\t", needle)))
    {
        return Ok(());
    }
    append(format!("{}\t{}", needle, value))
}

pub fn has_flag(flag: &str) -> bool {
    let needle = format!("F\t{}", flag);
    raw()
        .lines()
        .any(|l| l == needle || l.starts_with(&format!("{}\t", needle)))
}

pub fn flag_value(flag: &str) -> Option<String> {
    let needle = format!("F\t{}\t", flag);
    raw()
        .lines()
        .find_map(|l| l.strip_prefix(&needle).map(|v| v.to_string()))
}

fn parse() -> Vec<Entry> {
    let mut out = Vec::new();
    for line in raw().lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        match parts.first().copied() {
            Some("R") if parts.len() >= 5 => {
                let hive = match Hive::parse(parts[1]) {
                    Some(h) => h,
                    None => continue,
                };
                let existed = parts[4] == "D" && parts.len() >= 7;
                let (vtype, data) = if existed {
                    let vtype = parts[5].parse::<u32>().unwrap_or(1);
                    let data = unhex(parts[6]).unwrap_or_default();
                    (vtype, data)
                } else {
                    (1u32, Vec::new())
                };
                out.push(Entry::Reg {
                    hive,
                    path: parts[2].to_string(),
                    name: parts[3].to_string(),
                    existed,
                    vtype,
                    data,
                });
            }
            Some("F") if parts.len() >= 2 => out.push(Entry::Flag {
                name: parts[1].to_string(),
                value: parts.get(2).filter(|v| !v.is_empty()).map(|v| v.to_string()),
            }),
            _ => {}
        }
    }
    out
}

pub fn has_backup() -> bool {
    !parse().is_empty()
}

/// Restores every recorded value. Entries that fail stay on disk for a retry.
pub fn restore_all() -> (usize, Vec<String>) {
    let entries = parse();
    let mut ok = 0usize;
    let mut errors = Vec::new();
    let mut failed: Vec<Entry> = Vec::new();
    for e in entries {
        match &e {
            Entry::Reg {
                hive,
                path,
                name,
                existed,
                vtype,
                data,
            } => {
                if *existed {
                    let res = hive
                        .root()
                        .create_subkey(path)
                        .map_err(|e| e.to_string())
                        .and_then(|(k, _)| {
                            k.set_raw_value(
                                name,
                                &RegValue {
                                    bytes: data.clone(),
                                    vtype: crate::tweaks::regtype(*vtype),
                                },
                            )
                            .map_err(|e| e.to_string())
                        });
                    match res {
                        Ok(_) => ok += 1,
                        Err(e) => {
                            errors.push(format!("{} {}\\{} -> {}", hive.tag(), path, name, e));
                            failed.push(e_entry(hive, path, name, existed, vtype, data));
                        }
                    }
                } else {
                    match hive.root().open_subkey_with_flags(path, KEY_SET_VALUE) {
                        Ok(k) => match k.delete_value(name) {
                            Ok(_) => ok += 1,
                            Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => ok += 1,
                            Err(e) => {
                                errors.push(format!("{} {}\\{} -> {}", hive.tag(), path, name, e));
                                failed.push(e_entry(hive, path, name, existed, vtype, data));
                            }
                        },
                        // Key itself is gone: the value is gone with it.
                        Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => ok += 1,
                        Err(e) => {
                            errors.push(format!("{} {}\\{} -> {}", hive.tag(), path, name, e));
                            failed.push(e_entry(hive, path, name, existed, vtype, data));
                        }
                    }
                }
            }
            Entry::Flag { name, value } => {
                if name == "POWERPLAN" {
                    let res = match value {
                        Some(prev) => crate::tweaks::restore_power_plan(prev),
                        None => crate::tweaks::restore_power_plan("SCHEME_BALANCED"),
                    };
                    match res {
                        Ok(()) => ok += 1,
                        Err(e) => {
                            errors.push(format!("power plan -> {}", e));
                            failed.push(Entry::Flag {
                                name: name.clone(),
                                value: value.clone(),
                            });
                        }
                    }
                } else if name == "MPEXCL" {
                    match value {
                        Some(path) => match crate::tweaks::remove_defender_exclusion(path) {
                            Ok(()) => ok += 1,
                            Err(e) => {
                                errors.push(format!("defender exclusion -> {}", e));
                                failed.push(Entry::Flag {
                                    name: name.clone(),
                                    value: value.clone(),
                                });
                            }
                        },
                        None => ok += 1,
                    }
                } else {
                    ok += 1;
                }
            }
        }
    }
    if failed.is_empty() {
        let _ = fs::remove_file(file());
    } else {
        let mut text = String::new();
        for e in &failed {
            text.push_str(&e.to_line());
            text.push('\n');
        }
        let _ = fs::write(file(), text);
    }
    (ok, errors)
}

fn e_entry(
    hive: &Hive,
    path: &str,
    name: &str,
    existed: &bool,
    vtype: &u32,
    data: &[u8],
) -> Entry {
    Entry::Reg {
        hive: *hive,
        path: path.to_string(),
        name: name.to_string(),
        existed: *existed,
        vtype: *vtype,
        data: data.to_vec(),
    }
}
