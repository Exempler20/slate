//! Where the app sends people when they click the GitHub controls.

use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::Sender;

use crate::msg::Msg;

pub const REPO: &str = "https://github.com/ofj82/slate";
pub const STAR: &str = "https://github.com/ofj82/slate/stargazers";

const REPO_API: &str = "https://api.github.com/repos/ofj82/slate";

/// Opens a URL in the default browser without a console flash.
pub fn open(url: &str) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", url])
        .creation_flags(0x0800_0000)
        .spawn();
}

/// Reads the public star count on a worker thread. curl ships with Windows,
/// so this needs no extra crate and no TLS stack of our own.
pub fn spawn_star_fetch(tx: Sender<Msg>) {
    std::thread::spawn(move || {
        let out = Command::new("curl")
            .args([
                "-s",
                "--max-time",
                "6",
                "-H",
                "Accept: application/vnd.github+json",
                REPO_API,
            ])
            .creation_flags(0x0800_0000)
            .output();
        let Ok(out) = out else {
            return;
        };
        if let Some(n) = parse_stars(&String::from_utf8_lossy(&out.stdout)) {
            let _ = tx.send(Msg::Stars(n));
        }
    });
}

fn parse_stars(body: &str) -> Option<u32> {
    const KEY: &str = "\"stargazers_count\":";
    let rest = body.split_once(KEY)?.1.trim_start();
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    rest[..end].parse().ok()
}
