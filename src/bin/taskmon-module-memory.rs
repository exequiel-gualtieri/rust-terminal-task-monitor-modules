//! What the percentage of RAM does not tell. The compressed memory goes on the graph of the RAM, and the rest in a box.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{end_with_the_panel, processes, size, Call};
use std::{io::{self, Write}, mem::{size_of, zeroed}, time::Duration};

/// PERFORMANCE_INFORMATION, in pages.
#[repr(C)]
struct Info { cb: u32, commit: usize, commit_limit: usize, commit_peak: usize, physical: usize, available: usize, cache: usize, kernel: usize, kernel_paged: usize, kernel_nonpaged: usize, page: usize, handles: u32, processes: u32, threads: u32 }
#[link(name = "psapi")]
extern "system" { fn GetPerformanceInfo(info: *mut Info, size: u32) -> i32; }
struct Memory { commit: u64, limit: u64, cache: u64, physical: u64 }
fn read() -> Option<Memory> {
    // SAFETY: a structure of plain numbers, where zero is valid.
    let mut i: Info = unsafe { zeroed() };
    i.cb = size_of::<Info>() as u32;
    // SAFETY: an output with the C layout and its exact size.
    if unsafe { GetPerformanceInfo(&mut i, i.cb) } == 0 { return None; }
    let bytes = |pages: usize| pages as u64 * i.page as u64;
    Some(Memory { commit: bytes(i.commit), limit: bytes(i.commit_limit), cache: bytes(i.cache), physical: bytes(i.physical) })
}
/// Windows keeps what it has compressed in a process of its own.
fn compressed() -> Option<u64> {
    processes::all()?.iter().find(|p| p.name == "Memory Compression" || p.name == "MemCompression").map(|p| p.working_set)
}
/// "18.2 / 36.0 GiB": short, so the graph also fits in a narrow box.
fn both(a: u64, b: u64) -> String { let gib = |n: u64| n as f64 / 1073741824.0; format!("{:.1} / {:.1} GiB", gib(a), gib(b)) }
fn lines(m: &Memory, compressed: Option<u64>, call: &Call) -> [String; 3] {
    let percent = |a: u64, b: u64| (a as f64 * 100.0 / b.max(1) as f64).min(100.0);
    [format!("data 0 {}|{}|{:.0}", call.tr("Committed", "Reservada"), both(m.commit, m.limit), percent(m.commit, m.limit)),
        format!("data 1 {}|{}|{:.0}", call.tr("Cached", "En caché"), size(m.cache), percent(m.cache, m.physical)),
        compressed.filter(|c| *c >= 1 << 20).map_or("detail ram".into(), |c| format!("detail ram {} {}", size(c), call.tr("compressed", "comprimida")))]
}

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    end_with_the_panel();
    let _ = run(&call);
}
fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 memory\nsymbol \u{e922}\nname Memory|Memoria\nabout Committed, cached and compressed memory|Memoria reservada, en caché y comprimida")?;
    loop {
        match read() { Some(m) => for line in lines(&m, compressed(), call) { writeln!(out, "{line}")?; }, None => writeln!(out, "data 0 {}|--\ndata 1", call.tr("Committed", "Reservada"))? }
        out.flush()?;
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_memory_and_fits_in_its_place() {
        let m = read().unwrap();
        assert!(m.commit > 0 && m.commit <= m.limit && m.physical > 0);
        let m = Memory { commit: 18 << 30, limit: 36 << 30, cache: 8 << 30, physical: 32 << 30 };
        let l = lines(&m, Some(3 << 29), &Call::default());
        assert_eq!(l, ["data 0 Committed|18.0 / 36.0 GiB|50", "data 1 Cached|8.0 GiB|25", "detail ram 1.5 GiB compressed"]);
        assert_eq!(lines(&m, None, &Call::default())[2], "detail ram");
    }
}
