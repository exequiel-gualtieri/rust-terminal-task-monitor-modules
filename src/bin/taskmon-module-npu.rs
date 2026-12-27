//! Use of the neural processor. It reads the same performance counters as Task Manager, without administrator rights.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{counters::Counters, end_with_the_panel, npu, wait_for_goodbye, Call};
use std::io::{self, Write};
use std::time::Duration;

struct Reading { load: f64, memory: Option<u64> }
/// None if there is no reading. The first one has nothing to compare with.
fn read(counters: &mut Counters, luid: u64) -> Option<Reading> {
    if !counters.collect() { return None; }
    let load = npu::load(luid, &counters.list(0)?);
    let used: Vec<u64> = [1, 2].into_iter().filter_map(|c| Some(npu::memory(luid, &counters.list(c)?))).collect();
    Some(Reading { load, memory: (!used.is_empty()).then(|| used.iter().sum()) })
}
fn line(reading: Option<Reading>, total: u64, of: &str) -> String {
    let Some(Reading { load, memory }) = reading else { return "graph 0 NPU|--|0||4fd1c5".into() };
    let gib = |n: u64| n as f64 / 1073741824.0;
    let note = memory.filter(|_| total > 0).map_or(String::new(), |used| format!("{:.1} {of} {:.1} GiB", gib(used), gib(total)));
    format!("graph 0 NPU|{load:.1}%|{load:.1}|{note}|4fd1c5")
}

fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 npu\nsymbol \u{e907}")?;
    writeln!(out, "name NPU\nabout Use and memory of the neural processor|Uso y memoria del procesador neuronal")?;
    let counters = Counters::open(&[r"\GPU Engine(*)\Utilization Percentage", r"\GPU Adapter Memory(*)\Dedicated Usage", r"\GPU Adapter Memory(*)\Shared Usage"]);
    let (Some(mut device), Some(mut counters)) = (npu::find(), counters) else {
        writeln!(out, "note {}\nkeep", call.tr("Windows finds no NPU in this PC", "Windows no encuentra una NPU en este PC"))?;
        out.flush()?;
        wait_for_goodbye();
        std::process::exit(0);
    };
    read(&mut counters, device.luid);
    for second in 1u64.. {
        std::thread::sleep(Duration::from_secs(1));
        // Its identifier changes if the driver restarts.
        if second % 30 == 0 { if let Some(found) = npu::find() { device = found; } }
        writeln!(out, "{}", line(read(&mut counters, device.luid), device.memory, call.tr("of", "de")))?;
        out.flush()?;
    }
    Ok(())
}

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    end_with_the_panel();
    let _ = run(&call);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_its_graph() {
        let reading = |memory| Some(Reading { load: 12.34, memory });
        assert_eq!(line(reading(Some(1 << 29)), 16 << 30, "de"), "graph 0 NPU|12.3%|12.3|0.5 de 16.0 GiB|4fd1c5");
        assert_eq!(line(reading(None), 0, "of"), "graph 0 NPU|12.3%|12.3||4fd1c5");
        assert_eq!(line(None, 1, "of"), "graph 0 NPU|--|0||4fd1c5");
    }
}
