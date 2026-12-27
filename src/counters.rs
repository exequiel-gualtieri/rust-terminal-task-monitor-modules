//! Windows performance counters, the ones Task Manager reads. Read-only and without administrator rights.
use std::{ffi::c_void, mem::size_of, ptr::{null, null_mut}};
type Handle = *mut c_void;
const DOUBLE_NO_CAP: u32 = 0x8200;
const MORE_DATA: u32 = 0x8000_07d2;
#[repr(C)] struct Item { name: *const u16, status: u32, value: f64 }
#[repr(C)] struct Value { status: u32, value: f64 }

#[link(name = "pdh")]
extern "system" {
    fn PdhOpenQueryW(source: *const u16, user: usize, query: *mut Handle) -> u32;
    fn PdhAddEnglishCounterW(query: Handle, path: *const u16, user: usize, counter: *mut Handle) -> u32;
    fn PdhCollectQueryData(query: Handle) -> u32;
    fn PdhGetFormattedCounterValue(counter: Handle, format: u32, kind: *mut u32, value: *mut Value) -> u32;
    fn PdhGetFormattedCounterArrayW(counter: Handle, format: u32, bytes: *mut u32, count: *mut u32, items: *mut Item) -> u32;
    fn PdhCloseQuery(query: Handle) -> u32;
}

/// Several counters read at the same time. A counter that this Windows does not have gives None.
pub struct Counters { query: Handle, counters: Vec<Handle>, buffer: Vec<u64>, warm: bool }
impl Counters {
    pub fn open(paths: &[&str]) -> Option<Self> {
        let mut query = null_mut();
        // SAFETY: valid output. The query is closed on drop.
        if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != 0 { return None; }
        let counters = paths.iter().map(|path| {
            let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
            let mut counter = null_mut();
            // SAFETY: live query, null-terminated path and valid output.
            if unsafe { PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) } == 0 { counter } else { null_mut() }
        }).collect();
        let new = Self { query, counters, buffer: Vec::new(), warm: false };
        new.counters.iter().any(|c| !c.is_null()).then_some(new)
    }
    pub fn has(&self, counter: usize) -> bool { !self.counters[counter].is_null() }
    /// Reads them all. False until there are two readings to compare.
    pub fn collect(&mut self) -> bool {
        // SAFETY: live query owned by this object.
        let read = unsafe { PdhCollectQueryData(self.query) } == 0;
        std::mem::replace(&mut self.warm, read) && read
    }
    pub fn value(&self, counter: usize) -> Option<f64> {
        if !self.has(counter) { return None; }
        let mut value = Value { status: 0, value: 0.0 };
        // SAFETY: counter of this query, and an output with the C layout.
        let result = unsafe { PdhGetFormattedCounterValue(self.counters[counter], DOUBLE_NO_CAP, null_mut(), &mut value) };
        (result == 0 && value.status <= 1 && value.value.is_finite()).then_some(value.value)
    }
    /// Name and value of each instance of a counter with `*`.
    pub fn list(&mut self, counter: usize) -> Option<Vec<(String, f64)>> {
        if !self.has(counter) { return None; }
        for _ in 0..4 {
            let (mut bytes, mut count) = ((self.buffer.len() * 8) as u32, 0);
            let items = if bytes == 0 { null_mut() } else { self.buffer.as_mut_ptr().cast::<Item>() };
            // SAFETY: the buffer is aligned to 8 bytes and `bytes` is its exact size.
            let status = unsafe { PdhGetFormattedCounterArrayW(self.counters[counter], DOUBLE_NO_CAP, &mut bytes, &mut count, items) };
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
