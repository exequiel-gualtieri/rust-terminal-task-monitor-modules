//! Use of the neural processor. It reads the same performance counters as Task Manager, without administrator rights.
//! DXCore says which device is the NPU (Microsoft DirectX-Headers, dxcore_interface.h) and PDH gives its counters.
use rust_terminal_task_monitor_modules::{end_with_the_panel, wait_for_goodbye, Call};
use std::io::{self, Write};
use std::time::Duration;

struct Npu { luid: u64, memory: u64 }
struct Reading { load: f64, memory: Option<u64> }

/// "pid_4_luid_0x00000000_0x0000D3F4_phys_0_eng_0_engtype_Compute": the device, and the engine without the process.
fn device(instance: &str) -> Option<(u64, &str)> {
    let rest = &instance[instance.find("luid_")?..];
    let mut parts = rest.split('_').skip(1).map(|x| u64::from_str_radix(x.strip_prefix("0x")?, 16).ok());
    Some((parts.next()?? << 32 | parts.next()??, rest))
}
/// The busiest engine, adding up its processes. Without any, the NPU is idle.
fn load(luid: u64, readings: &[(String, f64)]) -> f64 {
    let mut engines = std::collections::HashMap::<&str, f64>::new();
    for (name, value) in readings {
        let Some((id, engine)) = device(name) else { continue };
        if id == luid && value.is_finite() { *engines.entry(engine).or_default() += value.max(0.0); }
    }
    engines.into_values().fold(0.0, f64::max).min(100.0)
}
fn memory(luid: u64, readings: &[(String, f64)]) -> u64 {
    readings.iter().filter(|(name, _)| device(name).is_some_and(|d| d.0 == luid)).map(|r| r.1.max(0.0)).sum::<f64>() as u64
}
fn line(reading: Option<Reading>, total: u64, of: &str) -> String {
    let Some(Reading { load, memory }) = reading else { return "graph 0 NPU|--|0||4fd1c5".into() };
    let gib = |n: u64| n as f64 / 1073741824.0;
    let note = memory.filter(|_| total > 0).map_or(String::new(), |used| format!("{:.1} {of} {:.1} GiB", gib(used), gib(total)));
    format!("graph 0 NPU|{load:.1}%|{load:.1}|{note}|4fd1c5")
}

#[cfg(windows)]
mod platform {
    use super::{load, memory, Npu, Reading};
    use std::{ffi::{c_char, c_void}, mem::{size_of, transmute}, ptr::{null, null_mut}};
    type Handle = *mut c_void;
    #[repr(C)] struct Guid(u32, u16, u16, [u8; 8]);
    #[repr(C)] struct Item { name: *const u16, status: u32, value: f64 }

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(name: *const u16, reserved: Handle, flags: u32) -> Handle;
        fn GetProcAddress(library: Handle, name: *const c_char) -> *const c_void;
    }
    #[link(name = "pdh")]
    extern "system" {
        fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut Handle) -> u32;
        fn PdhAddEnglishCounterW(query: Handle, path: *const u16, user: usize, counter: *mut Handle) -> u32;
        fn PdhCollectQueryData(query: Handle) -> u32;
        fn PdhGetFormattedCounterArrayW(counter: Handle, format: u32, bytes: *mut u32, count: *mut u32, items: *mut Item) -> u32;
        fn PdhCloseQuery(query: Handle) -> u32;
    }
    fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

    const FACTORY: Guid = Guid(0x78ee_5945, 0xc36e, 0x4b13, [0xa6, 0x69, 0x00, 0x5d, 0xd1, 0x1c, 0x0f, 0x06]);
    const LIST: Guid = Guid(0x526c_7776, 0x40e9, 0x459b, [0xb7, 0x11, 0xf3, 0x2a, 0xd7, 0x6d, 0xfc, 0x28]);
    const ADAPTER: Guid = Guid(0xf0db_4c7f, 0xfe5a, 0x42a2, [0xbd, 0x62, 0xf2, 0xa6, 0xcf, 0x6f, 0xc8, 0x3e]);
    const GRAPHICS: Guid = Guid(0x0c9e_ce4d, 0x2f6e, 0x4f01, [0x8c, 0x96, 0xe8, 0x9e, 0x33, 0x1b, 0x47, 0xb1]);
    /// The device says it is an NPU. Older versions of Windows do not know this one: there, a device that computes but does not draw.
    const NPU: Guid = Guid(0xd461_40c4, 0xadd7, 0x451b, [0x9e, 0x56, 0x06, 0xfe, 0x8c, 0x3b, 0x58, 0xed]);
    const MACHINE_LEARNING: Guid = Guid(0xb71b_0d41, 0x1088, 0x422f, [0xa2, 0x7c, 0x02, 0x50, 0xb7, 0xd3, 0xa9, 0x88]);
    const COMPUTE: Guid = Guid(0x248e_2800, 0xa793, 0x4724, [0xab, 0xaa, 0x23, 0xa6, 0xde, 0x1b, 0xe0, 0x90]);
    const LUID: u32 = 0;
    const DEDICATED: u32 = 7;
    const SHARED: u32 = 9;
    const IS_HARDWARE: u32 = 11;

    /// COM object released on drop.
    struct Com(Handle);
    impl Com {
        /// # Safety
        /// `index` must exist in the interface of this object.
        unsafe fn method(&self, index: usize) -> *const c_void { *(*self.0.cast::<*const *const c_void>()).add(index) }
        /// # Safety
        /// The object must be an IDXCoreAdapter, and T the documented type of the property.
        unsafe fn property<T: Default>(&self, property: u32) -> Option<T> {
            let get: unsafe extern "system" fn(Handle, u32, usize, *mut c_void) -> i32 = transmute(self.method(6));
            let mut value = T::default();
            (get(self.0, property, size_of::<T>(), (&mut value as *mut T).cast()) >= 0).then_some(value)
        }
    }
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: Release is always the third method, and this is the only reference.
            unsafe { transmute::<*const c_void, unsafe extern "system" fn(Handle) -> u32>(self.method(2))(self.0); }
        }
    }

    pub fn find() -> Option<Npu> {
        const SYSTEM32: u32 = 0x800;
        // SAFETY: null-terminated names. dxcore.dll is missing before Windows 10 2004, so it is not linked.
        let create = unsafe {
            let library = LoadLibraryExW(wide("dxcore.dll").as_ptr(), null_mut(), SYSTEM32);
            if library.is_null() { return None; }
            GetProcAddress(library, c"DXCoreCreateAdapterFactory".as_ptr())
        };
        if create.is_null() { return None; }
        // SAFETY: types and positions of the published interfaces, which never change. Every object is checked before use.
        unsafe {
            let create: unsafe extern "system" fn(*const Guid, *mut Handle) -> i32 = transmute(create);
            let mut raw = null_mut();
            if create(&FACTORY, &mut raw) < 0 || raw.is_null() { return None; }
            let factory = Com(raw);
            let list_of: unsafe extern "system" fn(Handle, u32, *const Guid, *const Guid, *mut Handle) -> i32 = transmute(factory.method(3));
            for kind in [&NPU, &MACHINE_LEARNING, &COMPUTE] {
                let mut raw = null_mut();
                if list_of(factory.0, 1, kind, &LIST, &mut raw) < 0 || raw.is_null() { continue; }
                let list = Com(raw);
                let count = transmute::<*const c_void, unsafe extern "system" fn(Handle) -> u32>(list.method(4))(list.0);
                let get: unsafe extern "system" fn(Handle, u32, *const Guid, *mut Handle) -> i32 = transmute(list.method(3));
                for i in 0..count.min(16) {
                    let mut raw = null_mut();
                    if get(list.0, i, &ADAPTER, &mut raw) < 0 || raw.is_null() { continue; }
                    let adapter = Com(raw);
                    let supports: unsafe extern "system" fn(Handle, *const Guid) -> u8 = transmute(adapter.method(4));
                    if supports(adapter.0, &GRAPHICS) != 0 || adapter.property::<u8>(IS_HARDWARE) != Some(1) { continue; }
                    // LUID: the low half comes first, so it reads as one number.
                    let Some(luid) = adapter.property::<u64>(LUID) else { continue };
                    let (own, shared) = (adapter.property::<u64>(DEDICATED).unwrap_or(0), adapter.property::<u64>(SHARED).unwrap_or(0));
                    return Some(Npu { luid, memory: own + shared });
                }
            }
        }
        None
    }

    pub struct Counters { query: Handle, engines: Handle, memory: [Handle; 2], buffer: Vec<u64>, warm: bool }
    impl Counters {
        pub fn open() -> Option<Self> {
            let mut query = null_mut();
            // SAFETY: valid output. The query is closed on drop.
            if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 { return None; }
            let mut counters = Self { query, engines: null_mut(), memory: [null_mut(); 2], buffer: Vec::new(), warm: false };
            let add = |path: &str| {
                let mut counter = null_mut();
                // SAFETY: live query, null-terminated path and valid output.
                (unsafe { PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, &mut counter) } == 0).then_some(counter)
            };
            counters.engines = add(r"\GPU Engine(*)\Utilization Percentage")?;
            // Memory is optional: null means not available.
            counters.memory = [r"\GPU Adapter Memory(*)\Dedicated Usage", r"\GPU Adapter Memory(*)\Shared Usage"].map(|p| add(p).unwrap_or(null_mut()));
            Some(counters)
        }
        /// None if there is no reading. The first one has nothing to compare with.
        pub fn read(&mut self, luid: u64) -> Option<Reading> {
            // SAFETY: live query owned by this object.
            if unsafe { PdhCollectQueryData(self.query) } != 0 { self.warm = false; return None; }
            if !std::mem::replace(&mut self.warm, true) { return None; }
            let load = load(luid, &self.values(self.engines)?);
            let used: Vec<u64> = self.memory.into_iter().filter_map(|c| Some(memory(luid, &self.values(c)?))).collect();
            Some(Reading { load, memory: (!used.is_empty()).then(|| used.iter().sum()) })
        }
        fn values(&mut self, counter: Handle) -> Option<Vec<(String, f64)>> {
            const DOUBLE_NO_CAP: u32 = 0x8200;
            const MORE_DATA: u32 = 0x8000_07d2;
            if counter.is_null() { return None; }
            for _ in 0..4 {
                let (mut bytes, mut count) = ((self.buffer.len() * 8) as u32, 0);
                let items = if bytes == 0 { null_mut() } else { self.buffer.as_mut_ptr().cast::<Item>() };
                // SAFETY: the buffer is aligned to 8 bytes and `bytes` is its exact size.
                let status = unsafe { PdhGetFormattedCounterArrayW(counter, DOUBLE_NO_CAP, &mut bytes, &mut count, items) };
                if status == MORE_DATA { self.buffer.resize(bytes as usize / 8 + 512, 0); continue; }
                if status != 0 || count as usize * size_of::<Item>() > self.buffer.len() * 8 { return None; }
                // SAFETY: Windows has just written `count` items, and their names, inside the buffer.
                let items = unsafe { std::slice::from_raw_parts(self.buffer.as_ptr().cast::<Item>(), count as usize) };
                return Some(items.iter().filter(|i| i.status <= 1).map(|i| {
                    // SAFETY: null-terminated name inside the buffer.
                    let name = unsafe { let n = (0..1024).take_while(|&k| *i.name.add(k) != 0).count(); std::slice::from_raw_parts(i.name, n) };
                    (String::from_utf16_lossy(name), i.value)
                }).collect());
            }
            None
        }
    }
    impl Drop for Counters {
        // SAFETY: closes its own query once, with all its counters.
        fn drop(&mut self) { unsafe { PdhCloseQuery(self.query); } }
    }
    const _: () = assert!(size_of::<Item>() == 24);
}
#[cfg(not(windows))]
mod platform {
    use super::{Npu, Reading};
    pub fn find() -> Option<Npu> { None }
    pub struct Counters;
    impl Counters { pub fn open() -> Option<Self> { None } pub fn read(&mut self, _: u64) -> Option<Reading> { None } }
}

fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 npu")?;
    writeln!(out, "name NPU\nabout Use and memory of the neural processor|Uso y memoria del procesador neuronal")?;
    let (Some(mut npu), Some(mut counters)) = (platform::find(), platform::Counters::open()) else {
        writeln!(out, "note {}\nkeep", call.tr("Windows finds no NPU in this PC", "Windows no encuentra una NPU en este PC"))?;
        out.flush()?;
        wait_for_goodbye();
        std::process::exit(0);
    };
    counters.read(npu.luid);
    for second in 1u64.. {
        std::thread::sleep(Duration::from_secs(1));
        // Its identifier changes if the driver restarts.
        if second % 30 == 0 { if let Some(found) = platform::find() { npu = found; } }
        writeln!(out, "{}", line(counters.read(npu.luid), npu.memory, call.tr("of", "de")))?;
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
    fn list(rows: &[(&str, f64)]) -> Vec<(String, f64)> { rows.iter().map(|r| (r.0.to_string(), r.1)).collect() }
    #[test]
    fn counts_only_the_npu_and_its_busiest_engine() {
        let rows = list(&[("pid_1_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_Compute", 20.0), ("pid_2_luid_0x00000000_0x0000AAAA_phys_0_eng_0_engtype_Compute", 15.5),
            ("pid_2_luid_0x00000000_0x0000AAAA_phys_0_eng_1_engtype_Copy", 30.0), ("pid_2_luid_0x00000000_0x0000BBBB_phys_0_eng_0_engtype_3D", 99.0), ("_Total", 99.0)]);
        assert_eq!((load(0xaaaa, &rows), load(0xcccc, &rows)), (35.5, 0.0));
        assert_eq!(memory(0x1_0000_aaaa, &list(&[("luid_0x00000001_0x0000AAAA_phys_0", 5.0), ("luid_0x00000000_0x0000AAAA_phys_0", 7.0)])), 5);
    }
    #[test]
    fn writes_its_graph() {
        let reading = |memory| Some(Reading { load: 12.34, memory });
        assert_eq!(line(reading(Some(1 << 29)), 16 << 30, "de"), "graph 0 NPU|12.3%|12.3|0.5 de 16.0 GiB|4fd1c5");
        assert_eq!(line(reading(None), 0, "of"), "graph 0 NPU|12.3%|12.3||4fd1c5");
        assert_eq!(line(None, 1, "of"), "graph 0 NPU|--|0||4fd1c5");
    }
}
