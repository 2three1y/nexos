//! Software updates: check for a newer NexOS, show what changed, install it.
//!
//! There is no network stack yet, so the update source is a small manifest in
//! the filesystem, system/update.txt (key=value lines; notes separated by ;).
//! With no manifest, no update is offered. To test from the shell:
//!   write system/update.txt version=0.5.2 notes=Fixes;Braille box
//! Output is plain ASCII and at most 20 cells wide, for Braille displays.

use crate::{fs, println, timer};
use core::sync::atomic::{AtomicBool, Ordering};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const MANIFEST: &str = "system/update.txt";
const APPLIED: &str = "system/update-applied.txt";
/// Width of the update box in Braille cells.
const CELLS: usize = 20;
/// Text width inside the box: "| " and " |" take four cells.
const INNER: usize = CELLS - 4;

/// True after an update was offered, so the next /update installs it.
static OFFERED: AtomicBool = AtomicBool::new(false);

pub struct Update {
    pub version: String,
    pub notes: Vec<String>,
}

fn field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.trim().trim_start_matches('v').split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Replace anything outside printable ASCII with '?'.
fn ascii(s: &str) -> String {
    s.chars().map(|c| if (' '..='~').contains(&c) { c } else { '?' }).collect()
}

/// Word-wrap text to `width` cells. Words longer than a line are split.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let text = ascii(text);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut word = word;
        loop {
            if cur.is_empty() {
                if word.len() <= width {
                    cur.push_str(word);
                    break;
                }
                cur.push_str(&word[..width]);
                lines.push(core::mem::take(&mut cur));
                word = &word[width..];
            } else if cur.len() + 1 + word.len() <= width {
                cur.push(' ');
                cur.push_str(word);
                break;
            } else {
                lines.push(core::mem::take(&mut cur));
            }
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Draw body lines inside a +---+ / | | box exactly CELLS wide.
fn box_lines(body: &[String]) -> Vec<String> {
    let edge = format!("+{}+", "-".repeat(CELLS - 2));
    let mut out = Vec::new();
    out.push(edge.clone());
    for line in body {
        out.push(format!("| {:<w$} |", line, w = INNER));
    }
    out.push(edge);
    out
}

/// The update on offer: a newer version than this build that is not yet applied.
pub fn check() -> Option<Update> {
    let text = fs::read(MANIFEST)?;
    let version = field(&text, "version")?;
    let offered = parse_version(&version)?;
    if parse_version(CURRENT)? >= offered {
        return None;
    }
    if let Some(done) = fs::read(APPLIED) {
        if parse_version(&done).map_or(false, |d| d >= offered) {
            return None;
        }
    }
    let notes: Vec<String> = field(&text, "notes")
        .unwrap_or_default()
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    Some(Update { version, notes })
}

fn no_update() {
    println!("No update found. Type /retry to check again.");
}

fn show_box(u: &Update) {
    let mut body: Vec<String> = Vec::new();
    body.extend(wrap("Update found", INNER));
    body.extend(wrap(&format!("NexOS v{} available.", u.version), INNER));
    body.extend(wrap(&format!("You have v{}.", CURRENT), INNER));
    body.extend(wrap("Type /info for release notes.", INNER));
    body.extend(wrap("Type /update to install and apply.", INNER));
    for line in box_lines(&body) {
        println!("{}", line);
    }
}

/// /retry, and the first /update: check, then offer the update in a box.
pub fn check_and_offer() {
    match check() {
        None => {
            OFFERED.store(false, Ordering::Relaxed);
            no_update();
        }
        Some(u) => {
            OFFERED.store(true, Ordering::Relaxed);
            show_box(&u);
        }
    }
}

/// /update: the first call offers the update; the next call installs it.
pub fn update() {
    if !OFFERED.load(Ordering::Relaxed) {
        check_and_offer();
        return;
    }
    OFFERED.store(false, Ordering::Relaxed);
    let Some(u) = check() else {
        no_update();
        return;
    };
    println!("Installing NexOS v{}. Please wait.", u.version);
    timer::sleep_ms(250);
    println!("Checking the update. OK.");
    timer::sleep_ms(250);
    fs::write(APPLIED, &format!("{}\n", u.version));
    println!("Installed NexOS v{}.", u.version);
    println!("Restart to run it. Type reboot.");
    timer::install_chime();
}

/// /info: release notes for the update on offer.
pub fn info() {
    match check() {
        Some(u) => {
            println!("NexOS v{} release notes:", u.version);
            if u.notes.is_empty() {
                println!("No notes for this update.");
            }
            for note in &u.notes {
                for line in wrap(&format!("- {}", note), CELLS) {
                    println!("{}", line);
                }
            }
            println!("Type /update to install and apply.");
        }
        None => println!("No update to describe. Type /retry to check again."),
    }
}
