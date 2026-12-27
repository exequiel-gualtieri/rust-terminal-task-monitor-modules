#![cfg(windows)]
use std::ffi::c_void;
use std::io::{self, Write};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

type Handle = *mut c_void;
const PDH_FMT_LARGE: u32 = 0x400;
const PDH_FMT_NOSCALE: u32 = 0x1000;
const PDH_FMT_NOCAP100: u32 = 0x8000;

#[repr(C)]
union CounterValue {
    large_value: i64,
    double_value: f64,
    long_value: i32,
    string_value: *const u16,
}
#[repr(C)]
struct FormattedValue {
    status: u32,
    value: CounterValue,
}

#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, user_data: usize, query: *mut Handle) -> i32;
    fn PdhAddEnglishCounterW(query: Handle, path: *const u16, user_data: usize, counter: *mut Handle) -> i32;
    fn PdhCollectQueryData(query: Handle) -> i32;
    fn PdhGetFormattedCounterValue(counter: Handle, format: u32, kind: *mut u32, value: *mut FormattedValue) -> i32;
    fn PdhCloseQuery(query: Handle) -> i32;
}

struct Query {
    handle: Handle,
    read: Handle,
    write: Handle,
    primed: bool,
}
impl Query {
    fn new() -> Option<Self> {
        let mut handle = null_mut();
        // SAFETY: null source selects local real-time counters; handle points to writable storage.
        let result = unsafe { PdhOpenQueryW(null(), 0, &mut handle) };
        if result != 0 || handle.is_null() {
            return None;
        }
        let mut query = Self { handle, read: null_mut(), write: null_mut(), primed: false };
        query.read = query.add(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec")?;
        query.write = query.add(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec")?;
        // SAFETY: query owns a live PDH handle; collection does not retain Rust references.
        query.primed = unsafe { PdhCollectQueryData(query.handle) } == 0;
        Some(query)
    }
    fn add(&self, path: &str) -> Option<Handle> {
        let name: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let mut counter = null_mut();
        // SAFETY: self.handle is live, name is NUL-terminated for the call, output is writable.
        let result = unsafe { PdhAddEnglishCounterW(self.handle, name.as_ptr(), 0, &mut counter) };
        if result == 0 && !counter.is_null() { Some(counter) } else { None }
    }
    fn collect(&mut self) -> Option<(u64, u64)> {
        // SAFETY: this live handle belongs to self and is only used on this thread.
        let ok = unsafe { PdhCollectQueryData(self.handle) } == 0;
        if !ok {
            self.primed = false;
            return None;
        }
        let ready = self.primed;
        self.primed = true;
        if !ready {
            return None;
        }
        Some((Self::read_value(self.read)?, Self::read_value(self.write)?))
    }
    fn read_value(counter: Handle) -> Option<u64> {
        let mut value = FormattedValue { status: 0, value: CounterValue { large_value: 0 } };
        // SAFETY: counter belongs to the live query, value matches PDH_FMT_COUNTERVALUE C ABI.
        let result = unsafe {
            PdhGetFormattedCounterValue(counter, PDH_FMT_LARGE | PDH_FMT_NOSCALE | PDH_FMT_NOCAP100, null_mut(), &mut value)
        };
        if result != 0 || (value.status != 0 && value.status != 1) {
            return None;
        }
        // SAFETY: successful PDH_FMT_LARGE formats the union's large_value field.
        u64::try_from(unsafe { value.value.large_value }).ok()
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: self uniquely owns a live query; close also releases its counter handles.
        unsafe { PdhCloseQuery(self.handle); }
    }
}

fn run(samples: Option<usize>) -> io::Result<()> {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    writeln!(out, "TASKMON/1 disk")?;
    out.flush()?;
    let mut query = Query::new();
    let mut remaining = samples;
    let mut retry = 0u8;
    loop {
        thread::sleep(Duration::from_secs(1));
        if query.is_none() {
            if retry == 0 {
                query = Query::new();
                retry = 4;
            } else {
                retry -= 1;
            }
        }
        let sample = query.as_mut().and_then(Query::collect);
        match sample {
            Some((read, write)) => writeln!(out, "disk {read} {write}")?,
            None => {
                writeln!(out, "disk unavailable")?;
                if let Some(q) = &query {
                    if !q.primed {
                        query = None;
                        retry = 4;
                    }
                }
            }
        }
        out.flush()?;
        if let Some(n) = remaining.as_mut() {
            *n -= 1;
            if *n == 0 {
                return Ok(());
            }
        }
    }
}

fn parse_samples() -> Result<Option<usize>, ()> {
    let mut args = std::env::args_os().skip(1);
    let count = match args.next() {
        None => None,
        Some(arg) if arg == "--once" => Some(1),
        Some(arg) if arg == "--samples" => {
            let n = args.next().ok_or(())?;
            Some(n.to_str().ok_or(())?.parse::<usize>().ok().filter(|n| *n > 0).ok_or(())?)
        }
        _ => return Err(()),
    };
    if args.next().is_some() { return Err(()); }
    Ok(count)
}

fn main() {
    let samples = parse_samples().unwrap_or_else(|_| {
        eprintln!("Usage: taskmon-module-disk [--once | --samples N]");
        std::process::exit(2);
    });
    if let Err(error) = run(samples) {
        if error.kind() != io::ErrorKind::BrokenPipe {
            eprintln!("disk module output error: {error}");
            std::process::exit(1);
        }
    }
}