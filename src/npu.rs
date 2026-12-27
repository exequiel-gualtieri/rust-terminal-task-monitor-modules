//! Which device is the NPU, and which counters are its own.
//! DXCore says it (Microsoft DirectX-Headers, dxcore_interface.h). The counters are those of graphics cards.
use std::{ffi::{c_char, c_void}, mem::{size_of, transmute}, ptr::null_mut};
type Handle = *mut c_void;
pub struct Npu { pub luid: u64, pub memory: u64 }
#[repr(C)] struct Guid(u32, u16, u16, [u8; 8]);
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, reserved: Handle, flags: u32) -> Handle;
    fn GetProcAddress(library: Handle, name: *const c_char) -> *const c_void;
}
fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

/// "pid_4_luid_0x00000000_0x0000D3F4_phys_0_eng_0_engtype_Compute": the device, and the engine without the process.
pub fn device(instance: &str) -> Option<(u64, &str)> {
    let rest = &instance[instance.find("luid_")?..];
    let mut parts = rest.split('_').skip(1).map(|x| u64::from_str_radix(x.strip_prefix("0x")?, 16).ok());
    Some((parts.next()?? << 32 | parts.next()??, rest))
}
/// The busiest engine, adding up its processes. Without any, the NPU is idle.
pub fn load(luid: u64, readings: &[(String, f64)]) -> f64 {
    let mut engines = std::collections::HashMap::<&str, f64>::new();
    for (name, value) in readings {
        let Some((id, engine)) = device(name) else { continue };
        if id == luid && value.is_finite() { *engines.entry(engine).or_default() += value.max(0.0); }
    }
    engines.into_values().fold(0.0, f64::max).min(100.0)
}
pub fn memory(luid: u64, readings: &[(String, f64)]) -> u64 {
    readings.iter().filter(|(name, _)| device(name).is_some_and(|d| d.0 == luid)).map(|r| r.1.max(0.0)).sum::<f64>() as u64
}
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
}
