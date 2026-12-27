//! One more column in the list of processes. The user chooses which, and it is sorted and drawn like the others.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{counters::Counters, end_with_the_panel, npu, processes, Call};
use std::{collections::HashMap, ffi::c_void, io::{self, Write}, time::{Duration, Instant}};

#[link(name = "iphlpapi")]
extern "system" { fn GetExtendedTcpTable(table: *mut c_void, size: *mut u32, order: i32, family: u32, class: i32, reserved: u32) -> u32; }
/// Open connections of each process, without counting the ports that only wait.
fn connections() -> HashMap<u32, f64> {
    const ESTABLISHED: u32 = 5;
    const ALL_WITH_PID: i32 = 5;
    // Family, size of a row, and place of the state and the PID, in numbers of 32 bits: MIB_TCPROW_OWNER_PID and MIB_TCP6ROW_OWNER_PID.
    const TABLES: [(u32, usize, usize, usize); 2] = [(2, 6, 0, 5), (23, 14, 12, 13)];
    let mut found = HashMap::new();
    for (family, row, state, pid) in TABLES {
        let mut buffer = vec![0u32; 16 * 1024];
        for _ in 0..4 {
            let mut size = (buffer.len() * 4) as u32;
            // SAFETY: aligned buffer with its exact size.
            let status = unsafe { GetExtendedTcpTable(buffer.as_mut_ptr().cast(), &mut size, 0, family, ALL_WITH_PID, 0) };
            if status == 122 { buffer.resize(size as usize / 4 + 4096, 0); continue; } // it needs more room
            if status == 0 { for r in buffer[1..].chunks_exact(row).take(buffer[0] as usize) { if r[state] == ESTABLISHED { *found.entry(r[pid]).or_default() += 1.0; } } }
            break;
        }
    }
    found
}
/// "pid_1234_luid_..."
fn pid(instance: &str) -> Option<u32> { instance.strip_prefix("pid_")?.split('_').next()?.parse().ok() }

/// "1.2 M/s": up to nine characters.
fn short(bytes: f64, end: &str) -> String {
    let (n, unit) = if bytes >= 1073741824.0 { (bytes / 1073741824.0, "G") } else if bytes >= 1048576.0 { (bytes / 1048576.0, "M") } else if bytes >= 1024.0 { (bytes / 1024.0, "K") } else { (bytes, "B") };
    if unit == "B" || n >= 100.0 { format!("{n:.0} {unit}{end}") } else { format!("{n:.1} {unit}{end}") }
}
/// "9.6 Mb/s", counted in thousands.
fn short_bits(bytes: f64) -> String {
    let b = bytes * 8.0;
    let (n, unit) = if b >= 1e9 { (b / 1e9, "Gb/s") } else if b >= 1e6 { (b / 1e6, "Mb/s") } else if b >= 1e3 { (b / 1e3, "kb/s") } else { (b, "b/s") };
    if unit == "b/s" || n >= 99.95 { format!("{n:.0} {unit}") } else { format!("{n:.1} {unit}") }
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Transfer, GpuMemory, Npu, Connections, Threads, Handles }
const KINDS: [(&str, Kind); 6] = [("io", Kind::Transfer), ("gpu-memory", Kind::GpuMemory), ("npu", Kind::Npu), ("connections", Kind::Connections), ("threads", Kind::Threads), ("handles", Kind::Handles)];
impl Kind {
    fn title(self, call: &Call) -> &'static str {
        match self { Self::Transfer => call.tr("I/O", "E/S"), Self::GpuMemory => call.tr("GPU mem", "Mem GPU"), Self::Npu => "NPU", Self::Connections => call.tr("Conns", "Conex."), Self::Threads => call.tr("Threads", "Hilos"), Self::Handles => "Handles" }
    }
    fn text(self, n: f64, bits: bool) -> String {
        match self { Self::Transfer if bits => short_bits(n), Self::Transfer => short(n, "/s"), Self::GpuMemory => short(n, ""), Self::Npu => format!("{n:.1}%"), _ => format!("{n:.0}") }
    }
}

struct Source { kind: Kind, counters: Option<Counters>, luid: u64, last: HashMap<(u32, u64), u64>, at: Instant }
impl Source {
    fn new(kind: Kind) -> Self {
        let paths: &[&str] = match kind { Kind::GpuMemory => &[r"\GPU Process Memory(*)\Dedicated Usage", r"\GPU Process Memory(*)\Shared Usage"], Kind::Npu => &[r"\GPU Engine(*)\Utilization Percentage"], _ => &[] };
        let luid = if kind == Kind::Npu { npu::find().map_or(0, |n| n.luid) } else { 0 };
        let counters = if paths.is_empty() || kind == Kind::Npu && luid == 0 { None } else { Counters::open(paths) };
        Self { kind, counters, luid, last: HashMap::new(), at: Instant::now() }
    }
    /// Whether this PC has it.
    fn works(&self) -> bool { self.counters.is_some() || !matches!(self.kind, Kind::GpuMemory | Kind::Npu) }
    /// Value of every process. None: there is nothing to compare with yet.
    fn read(&mut self) -> Option<Vec<(u32, f64)>> {
        let list = processes::all()?;
        let seconds = std::mem::replace(&mut self.at, Instant::now()).elapsed().as_secs_f64().max(0.001);
        let mut by = HashMap::<u32, f64>::new();
        match self.kind {
            Kind::Transfer => {
                let now: HashMap<_, _> = list.iter().map(|p| ((p.pid, p.created), p.transferred)).collect();
                let last = std::mem::replace(&mut self.last, now);
                if last.is_empty() { return None; }
                for p in &list { if let Some(old) = last.get(&(p.pid, p.created)) { by.insert(p.pid, p.transferred.saturating_sub(*old) as f64 / seconds); } }
            }
            Kind::Threads => by = list.iter().map(|p| (p.pid, f64::from(p.threads))).collect(),
            Kind::Handles => by = list.iter().map(|p| (p.pid, f64::from(p.handles))).collect(),
            Kind::Connections => by = connections(),
            Kind::GpuMemory | Kind::Npu => {
                let counters = self.counters.as_mut()?;
                if !counters.collect() { return None; }
                for counter in 0..if self.kind == Kind::Npu { 1 } else { 2 } {
                    for (name, value) in counters.list(counter).unwrap_or_default() {
                        let Some(pid) = pid(&name) else { continue };
                        if self.kind == Kind::Npu {
                            // Its busiest engine, like the GPU column.
                            if npu::device(&name).is_some_and(|d| d.0 == self.luid) { let most = by.entry(pid).or_default(); *most = most.max(value.clamp(0.0, 100.0)); }
                        } else { *by.entry(pid).or_default() += value.max(0.0); }
                    }
                }
            }
        }
        Some(list.iter().map(|p| (p.pid, by.get(&p.pid).copied().unwrap_or(0.0))).collect())
    }
}

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    end_with_the_panel();
    let _ = run(&call);
}
fn run(call: &Call) -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(out, "TASKMON/2 processes\nname Extra column|Columna extra\nabout One more column in the list, the one you choose|Una columna más en la lista, la que elijas")?;
    writeln!(out, "option show {}|io={}|gpu-memory={}|npu=NPU|connections={}|threads={}|handles={}", call.tr("Extra column", "Columna extra"), call.tr("Read and written", "Leído y escrito"),
        call.tr("GPU memory", "Memoria de GPU"), call.tr("Connections", "Conexiones"), call.tr("Threads", "Hilos"), call.tr("Handles", "Identificadores"))?;
    let kind = KINDS.iter().find(|k| call.chosen("show", k.0)).map_or(Kind::Transfer, |k| k.1);
    let bits = call.units().is_some_and(|u| u(1).ends_with("bit/s"));
    let mut source = Source::new(kind);
    if !source.works() {
        writeln!(out, "note {}", call.tr("This PC does not have it: choose another", "Este PC no lo tiene: elige otra"))?;
        loop { writeln!(out, "column")?; out.flush()?; std::thread::sleep(Duration::from_secs(2)); }
    }
    // Something to compare with from the first second.
    source.read();
    writeln!(out, "column {}", kind.title(call))?;
    out.flush()?;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        if let Some(cells) = source.read() {
            for (pid, n) in cells { writeln!(out, "cell {pid} {}|{n:.1}", kind.text(n, bits))?; }
            writeln!(out, "show")?;
        }
        out.flush()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn texts_fit_in_the_column() {
        assert_eq!([short(0.0, "/s"), short(1536.0, "/s"), short(150.0 * 1048576.0, "/s"), short(2.5 * 1073741824.0, "")], ["0 B/s", "1.5 K/s", "150 M/s", "2.5 G"]);
        for n in [0.0, 999.0, 1023.9, 99.96 * 1024.0, 1048575.0, 1e9, 9e12] { assert!(short(n, "/s").len() <= 9 && short_bits(n.min(1e12)).len() <= 9, "{n}"); }
        assert_eq!([short_bits(0.0), short_bits(1.2e6), short_bits(5e7)], ["0 b/s", "9.6 Mb/s", "400 Mb/s"]);
        for (_, k) in KINDS { assert!(k.title(&Call::default()).len() <= 9); }
        assert_eq!((pid("pid_42_luid_0x0"), pid("_Total")), (Some(42), None));
    }
    #[test]
    fn every_source_gives_all_the_processes_or_says_it_cannot() {
        for (_, kind) in KINDS {
            let mut s = Source::new(kind);
            if !s.works() { continue; }
            s.read(); std::thread::sleep(Duration::from_millis(50));
            if let Some(list) = s.read() { assert!(list.iter().any(|p| p.0 == std::process::id()) && list.iter().all(|p| p.1.is_finite() && p.1 >= 0.0), "{kind:?}"); }
        }
    }
}
