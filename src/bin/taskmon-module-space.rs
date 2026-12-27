//! Free space of the fixed drives.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{end_with_the_panel, size, Call};
use std::{io::{self, Write}, time::Duration};

#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(root: *const u16, available: *mut u64, total: *mut u64, free: *mut u64) -> i32;
}
/// Letter, free bytes and size of each fixed drive.
fn drives() -> Vec<(char, u64, u64)> {
    const FIXED: u32 = 3;
    // SAFETY: a call without arguments.
    let mask = unsafe { GetLogicalDrives() };
    ('A'..='Z').enumerate().filter(|(i, _)| mask >> i & 1 == 1).filter_map(|(_, letter)| {
        let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
        let (mut free, mut total) = (0, 0);
        // SAFETY: null-terminated root and valid outputs; the last one is optional.
        let ok = unsafe { GetDriveTypeW(root.as_ptr()) == FIXED && GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) != 0 };
        (ok && total > 0).then_some((letter, free, total))
    }).collect()
}
/// The bar tells what is used, like in File Explorer.
fn line(slot: usize, (letter, free, total): (char, u64, u64), word: &str) -> String {
    format!("data {slot} {letter}:|{} {word}|{:.0}", size(free), 100.0 - free as f64 * 100.0 / total as f64)
}
/// A box as low as the others: the fullest drives go first.
const MOST: usize = 4;

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    end_with_the_panel();
    let _ = run(&call);
}
fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 space\nsymbol \u{e909}\nname Disk space|Espacio en disco\nabout What is free on each drive|Lo que queda libre en cada unidad")?;
    let mut before = 0;
    loop {
        let mut all = drives();
        if all.len() > MOST { all.sort_by(|a, b| (a.1 as f64 / a.2 as f64).total_cmp(&(b.1 as f64 / b.2 as f64))); all.truncate(MOST); all.sort_unstable(); }
        for (slot, drive) in all.iter().enumerate() { writeln!(out, "{}", line(slot, *drive, call.tr("free", "libres")))?; }
        let mut count = all.len();
        // With only one, its size fills the second line, like in the other boxes.
        if let [(_, _, total)] = all[..] { writeln!(out, "data 1 {}|{}", call.tr("Size", "Total"), size(total))?; count = 2; }
        for slot in count..before { writeln!(out, "data {slot}")?; } // a drive has gone
        before = count;
        out.flush()?;
        std::thread::sleep(Duration::from_secs(4));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_drive_of_windows() {
        let all = drives();
        assert!(all.iter().all(|(_, free, total)| free <= total), "{all:?}");
        assert_eq!(line(1, ('C', 25 << 30, 100 << 30), "free"), "data 1 C:|25.0 GiB free|75");
    }
}
