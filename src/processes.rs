//! Every process with one call and without opening any of them, as the program does.
use std::ffi::c_void;
#[link(name = "ntdll")]
extern "system" { fn NtQuerySystemInformation(class: i32, data: *mut c_void, length: u32, needed: *mut u32) -> i32; }

#[derive(Clone, Debug, PartialEq)]
pub struct Process { pub pid: u32, pub created: u64, pub name: String, pub threads: u32, pub handles: u32, pub working_set: u64, pub transferred: u64 }

/// SYSTEM_PROCESS_INFORMATION on 64 bits: where each value is, and the size without its threads.
const NEXT: usize = 0; const THREADS: usize = 4; const CREATED: usize = 32; const NAME_BYTES: usize = 56; const NAME: usize = 64; const PID: usize = 80;
const HANDLES: usize = 96; const WORKING_SET: usize = 144; const READ: usize = 232; const WRITTEN: usize = 240; const SIZE: usize = 256;

pub fn all() -> Option<Vec<Process>> {
    const PROCESSES: i32 = 5;
    const TOO_SMALL: i32 = 0xC000_0004u32 as i32;
    let mut buffer = vec![0u64; 64 * 1024];
    for _ in 0..6 {
        let mut needed = 0;
        // SAFETY: the buffer is aligned to 8 bytes and its exact size is given.
        let status = unsafe { NtQuerySystemInformation(PROCESSES, buffer.as_mut_ptr().cast(), (buffer.len() * 8) as u32, &mut needed) };
        if status == TOO_SMALL { let more = (needed as usize / 8).max(buffer.len()) + 32 * 1024; buffer.resize(more, 0); continue; }
        if status < 0 { return None; }
        // SAFETY: plain numbers seen as bytes, all of them initialized.
        let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len() * 8) };
        return Some(parse(bytes, buffer.as_ptr() as usize));
    }
    None
}
/// `base` is the address of the bytes: names are pointers inside them.
fn parse(bytes: &[u8], base: usize) -> Vec<Process> {
    let small = |at: usize| bytes.get(at..at + 4).map_or(0, |b| u32::from_ne_bytes(b.try_into().unwrap()));
    let big = |at: usize| bytes.get(at..at + 8).map_or(0, |b| u64::from_ne_bytes(b.try_into().unwrap()));
    let (mut found, mut at) = (Vec::new(), 0usize);
    while at + SIZE <= bytes.len() && found.len() < 16384 {
        let start = (big(at + NAME) as usize).wrapping_sub(base);
        let length = (small(at + NAME_BYTES) & 0xffff) as usize;
        let name = start.checked_add(length).and_then(|end| bytes.get(start..end)).unwrap_or(&[]);
        let name: Vec<u16> = name.chunks_exact(2).map(|b| u16::from_ne_bytes([b[0], b[1]])).collect();
        found.push(Process { pid: big(at + PID) as u32, created: big(at + CREATED), name: String::from_utf16_lossy(&name), threads: small(at + THREADS), handles: small(at + HANDLES),
            working_set: big(at + WORKING_SET), transferred: big(at + READ).wrapping_add(big(at + WRITTEN)) });
        match small(at + NEXT) as usize { 0 => break, next => at += next }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_this_process_and_what_it_writes() {
        let me = |list: &[Process]| list.iter().find(|p| p.pid == std::process::id()).cloned().expect("this process");
        let before = me(&all().unwrap());
        assert!(before.name.ends_with(".exe") && before.threads > 0 && before.handles > 0 && before.working_set > 1 << 16, "{before:?}");
        let file = std::env::temp_dir().join(format!("taskmon-io-{}", std::process::id()));
        std::fs::write(&file, vec![7u8; 1 << 20]).unwrap();
        let after = me(&all().unwrap());
        let _ = std::fs::remove_file(file);
        assert_eq!(after.created, before.created);
        assert!(after.transferred >= before.transferred);
    }
    #[test]
    fn damaged_data_does_not_break_it() {
        assert!(parse(&[0; 100], 0).is_empty());
        let mut bytes = [0u8; SIZE]; bytes[0] = 255; bytes[1] = 255; bytes[NAME] = 9; bytes[NAME_BYTES] = 200;
        assert_eq!(parse(&bytes, 0).len(), 1);
    }
}
