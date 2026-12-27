//! What Windows knows of a battery: its driver, the energy mode, and the history of the report that Windows itself makes.
use std::{ffi::{c_char, c_void}, mem::{size_of, transmute, zeroed}, os::windows::process::CommandExt, path::{Path, PathBuf}, process::{Child, Command, Stdio}, ptr::{null, null_mut}, sync::Mutex};
type Handle = *mut c_void;
#[repr(C)] #[derive(Clone, Copy, Default, PartialEq)] struct Guid(u32, u16, u16, [u8; 8]);

/// SYSTEM_BATTERY_STATE. Capacities in mWh and the rate in mW, negative while it is being used.
#[repr(C)] #[derive(Clone, Copy, Default, Debug)]
pub struct State { pub on_line: u8, pub present: u8, pub charging: u8, pub discharging: u8, pub spare: [u8; 3], pub tag: u8, pub max: u32, pub remaining: u32, pub rate: i32, pub seconds: u32, pub alert1: u32, pub alert2: u32 }
#[repr(C)] #[derive(Default)] struct PowerStatus { line: u8, flag: u8, percent: u8, saver: u8, seconds: u32, full: u32 }
/// BATTERY_QUERY_INFORMATION, BATTERY_INFORMATION, BATTERY_WAIT_STATUS and BATTERY_STATUS of poclass.h.
#[repr(C)] struct Question { tag: u32, level: i32, rate: i32 }
#[repr(C)] #[derive(Default)] struct Information { capabilities: u32, technology: u8, reserved: [u8; 3], chemistry: [u8; 4], designed: u32, full: u32, alert1: u32, alert2: u32, bias: u32, cycles: u32 }
#[repr(C)] struct Wait { tag: u32, timeout: u32, state: u32, low: u32, high: u32 }
#[repr(C)] #[derive(Default)] struct Status { state: u32, capacity: u32, voltage: u32, rate: i32 }
#[repr(C)] struct Interface { size: u32, class: Guid, flags: u32, reserved: usize }
#[repr(C)] #[derive(Clone, Copy, Default)] struct SystemTime { year: u16, month: u16, weekday: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16 }
const _: () = assert!(size_of::<State>() == 32 && size_of::<Information>() == 36 && size_of::<Interface>() == 32);

#[link(name = "powrprof")]
extern "system" { fn CallNtPowerInformation(level: i32, input: *mut c_void, input_len: u32, output: *mut c_void, output_len: u32) -> i32; }
#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(class: *const Guid, enumerator: *const u16, parent: Handle, flags: u32) -> Handle;
    fn SetupDiEnumDeviceInterfaces(set: Handle, device: *const c_void, class: *const Guid, index: u32, interface: *mut Interface) -> i32;
    fn SetupDiGetDeviceInterfaceDetailW(set: Handle, interface: *const Interface, detail: *mut u32, size: u32, needed: *mut u32, device: *mut c_void) -> i32;
    fn SetupDiDestroyDeviceInfoList(set: Handle) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn DeviceIoControl(device: Handle, code: u32, input: *const c_void, input_len: u32, output: *mut c_void, output_len: u32, returned: *mut u32, overlapped: *mut c_void) -> i32;
    fn GetSystemPowerStatus(status: *mut PowerStatus) -> i32;
    fn GetLocalTime(time: *mut SystemTime);
    fn LoadLibraryExW(name: *const u16, reserved: Handle, flags: u32) -> Handle;
    fn GetProcAddress(library: Handle, name: *const c_char) -> *const c_void;
}
const INVALID: isize = -1;

pub fn state() -> Option<State> {
    const BATTERY_STATE: i32 = 5;
    let mut b = State::default();
    // SAFETY: no input, and an output with the C layout and its exact size.
    let status = unsafe { CallNtPowerInformation(BATTERY_STATE, null_mut(), 0, (&mut b as *mut State).cast(), size_of::<State>() as u32) };
    (status == 0 && b.present != 0 && b.max > 0).then_some(b)
}
/// Whether the energy saver of Windows is on.
pub fn saver() -> Option<bool> {
    let mut s = PowerStatus::default();
    // SAFETY: valid output with the C layout.
    (unsafe { GetSystemPowerStatus(&mut s) } != 0).then_some(s.saver == 1)
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Efficiency, Balanced, Better, Best }
/// The energy mode of Settings, the one in use now. This function has no documentation, so it is looked for and can be missing.
pub fn mode() -> Option<Mode> {
    const SYSTEM32: u32 = 0x800;
    let name: Vec<u16> = "powrprof.dll".encode_utf16().chain([0]).collect();
    // SAFETY: null-terminated names. The function writes one GUID and returns an error number.
    let guid = unsafe {
        let library = LoadLibraryExW(name.as_ptr(), null_mut(), SYSTEM32);
        if library.is_null() { return None; }
        let get = GetProcAddress(library, c"PowerGetEffectiveOverlayScheme".as_ptr());
        if get.is_null() { return None; }
        let get: unsafe extern "system" fn(*mut Guid) -> u32 = transmute(get);
        let mut guid = Guid::default();
        if get(&mut guid) != 0 { return None; }
        guid
    };
    match guid.0 { 0 => Some(Mode::Balanced), 0x961c_c777 => Some(Mode::Efficiency), 0x3af9_b8d9 => Some(Mode::Better), 0xded5_74b5 => Some(Mode::Best), _ => None }
}

/// What the driver of the first battery says. A zero is something it does not know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details { pub designed: u32, pub full: u32, pub cycles: u32, pub chemistry: String, pub maker: String, pub serial: String, pub millivolts: u32, pub celsius: Option<f64> }
struct Owned(Handle);
impl Drop for Owned {
    // SAFETY: closes its own handle once.
    fn drop(&mut self) { unsafe { CloseHandle(self.0); } }
}
/// The documented way: https://learn.microsoft.com/windows/win32/power/enumerating-battery-devices
fn device() -> Option<Owned> {
    const BATTERY: Guid = Guid(0x7263_1e54, 0x78a4, 0x11d0, [0xbc, 0xf7, 0x00, 0xaa, 0x00, 0xb7, 0xb3, 0x2a]);
    const PRESENT_INTERFACES: u32 = 0x12;
    // SAFETY: valid class; the list is destroyed below. The detail buffer is aligned and its size is given;
    // Windows writes the path after the first four bytes, ended in zero.
    unsafe {
        let set = SetupDiGetClassDevsW(&BATTERY, null(), null_mut(), PRESENT_INTERFACES);
        if set as isize == INVALID { return None; }
        let mut found = None;
        for index in 0..8 {
            let mut interface: Interface = zeroed();
            interface.size = size_of::<Interface>() as u32;
            if SetupDiEnumDeviceInterfaces(set, null(), &BATTERY, index, &mut interface) == 0 { break; }
            let mut detail = [0u32; 512];
            detail[0] = 8; // size of SP_DEVICE_INTERFACE_DETAIL_DATA_W on 64 bits
            if SetupDiGetDeviceInterfaceDetailW(set, &interface, detail.as_mut_ptr(), size_of::<[u32; 512]>() as u32, null_mut(), null_mut()) == 0 { continue; }
            const READ_WRITE: u32 = 0xC000_0000;
            let handle = CreateFileW(detail.as_ptr().cast::<u16>().add(2), READ_WRITE, 3, null(), 3, 0, null_mut());
            if handle as isize != INVALID { found = Some(Owned(handle)); break; }
        }
        SetupDiDestroyDeviceInfoList(set);
        found
    }
}
/// Sends a question to the driver. Returns the bytes it has answered.
/// # Safety
/// Both types must be the ones of that code.
unsafe fn ask<Q, A>(device: &Owned, code: u32, question: &Q, answer: &mut A) -> Option<u32> {
    let mut bytes = 0;
    (DeviceIoControl(device.0, code, (question as *const Q).cast(), size_of::<Q>() as u32, (answer as *mut A).cast(), size_of::<A>() as u32, &mut bytes, null_mut()) != 0).then_some(bytes)
}
pub fn details() -> Option<Details> {
    const TAG: u32 = 0x29_4040; const INFORMATION: u32 = 0x29_4044; const STATUS: u32 = 0x29_404c;
    const GENERAL: i32 = 0; const TEMPERATURE: i32 = 2; const MAKER: i32 = 6; const SERIAL: i32 = 8;
    const UNKNOWN: u32 = u32::MAX;
    let device = device()?;
    let (mut tag, mut info, mut status) = (0u32, Information::default(), Status::default());
    // SAFETY: each question and its answer have the types that poclass.h gives for that code.
    unsafe {
        ask(&device, TAG, &0u32, &mut tag)?;
        if tag == 0 { return None; }
        let question = |level| Question { tag, level, rate: 0 };
        ask(&device, INFORMATION, &question(GENERAL), &mut info)?;
        let _ = ask(&device, STATUS, &Wait { tag, timeout: 0, state: 0, low: 0, high: 0 }, &mut status);
        let mut tenths = 0u32; // of a kelvin
        let celsius = ask(&device, INFORMATION, &question(TEMPERATURE), &mut tenths).map(|_| f64::from(tenths) / 10.0 - 273.15).filter(|t| (-20.0..100.0).contains(t));
        let text = |level| {
            let mut text = [0u16; 128];
            ask(&device, INFORMATION, &question(level), &mut text).map_or(String::new(), |n| String::from_utf16_lossy(&text[..(n as usize / 2).min(128)]).trim_end_matches('\0').trim().into())
        };
        let (maker, serial) = (text(MAKER), text(SERIAL));
        let known = |n: u32| if n == UNKNOWN { 0 } else { n };
        Some(Details { designed: known(info.designed), full: known(info.full), cycles: known(info.cycles), chemistry: chemistry(&info.chemistry), maker, serial, millivolts: known(status.voltage), celsius })
    }
}
fn chemistry(code: &[u8; 4]) -> String {
    let text: String = code.iter().take_while(|b| **b != 0).map(|b| *b as char).filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    match text.to_uppercase().as_str() { "LION" | "LI-I" => "Li-ion".into(), "LIP" | "LIPO" => "Li-Po".into(), "NIMH" => "NiMH".into(), "NICD" => "NiCd".into(), "PBAC" => "Pb".into(), _ => text }
}

/// A moment of the history: local time in seconds, charge from 0 to 100, and whether it was plugged in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment { pub at: i64, pub percent: f64, pub plugged: bool }
/// Days since 1970 of a date (Howard Hinnant, days_from_civil).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let (yoe, doy) = (y - era * 400, (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1);
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
pub fn now() -> i64 {
    let mut t = SystemTime::default();
    // SAFETY: valid output with the C layout.
    unsafe { GetLocalTime(&mut t) };
    days(t.year.into(), t.month.into(), t.day.into()) * 86_400 + i64::from(t.hour) * 3600 + i64::from(t.minute) * 60 + i64::from(t.second)
}
/// "2026-12-27T20:05:11"
fn time(text: &str) -> Option<i64> {
    let n = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    Some(days(n(0, 4)?, n(5, 7)?, n(8, 10)?) * 86_400 + n(11, 13).unwrap_or(0) * 3600 + n(14, 16).unwrap_or(0) * 60 + n(17, 19).unwrap_or(0))
}
fn value(entry: &str, name: &str) -> Option<String> {
    let from = entry.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(entry[from..from + entry[from..].find('"')?].to_string())
}
/// A length of time in seconds. As "P1DT2H3M4S", "26:03:04" or a number of 100 ns.
fn length(text: &str) -> Option<f64> {
    if let Some(rest) = text.strip_prefix('P') {
        let (mut total, mut number, mut after_t) = (0.0, String::new(), false);
        for c in rest.chars() {
            if c == 'T' { after_t = true; continue; }
            if c.is_ascii_digit() || c == '.' { number.push(c); continue; }
            let each = match (c, after_t) { ('D', _) => 86_400.0, ('H', _) => 3600.0, ('M', true) => 60.0, ('S', _) => 1.0, ('W', _) => 604_800.0, _ => return None };
            total += std::mem::take(&mut number).parse::<f64>().ok()? * each;
        }
        return Some(total);
    }
    if text.contains(':') { return text.split(':').try_fold(0.0, |sum, n| Some(sum * 60.0 + n.parse::<f64>().ok()?)); }
    text.parse::<f64>().ok().map(|n| n / 1e7)
}
/// A day or a week of the history that Windows keeps: how much fitted in the battery (100 is new), and what was used without the charger, in mWh and seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Period { pub at: i64, pub health: f64, pub used: f64, pub seconds: f64 }
pub fn parse_history(xml: &str) -> Vec<Period> {
    let Some(from) = xml.find("<History") else { return vec![] };
    let part = &xml[from..xml[from..].find("</History>").map_or(xml.len(), |n| from + n)];
    let mut found: Vec<Period> = part.split('<').skip(1).filter_map(|rest| {
        let entry = &rest[..rest.find('>')?].replace(['\r', '\n', '\t'], " ");
        let number = |name| value(entry, name).and_then(|v| v.parse::<f64>().ok());
        let (full, new) = (number("FullChargeCapacity")?, number("DesignCapacity")?);
        if full <= 0.0 || new <= 0.0 { return None; }
        let at = time(&value(entry, "LocalStartDate").or_else(|| value(entry, "StartDate"))?)?;
        Some(Period { at, health: full * 100.0 / new, used: number("ActiveDcEnergy").unwrap_or(0.0), seconds: value(entry, "ActiveDcTime").and_then(|v| length(&v)).unwrap_or(0.0) })
    }).collect();
    found.sort_by_key(|p| p.at);
    found
}
/// Average power in mW while it was used without the charger in the last days, if that was at least half an hour.
pub fn average(periods: &[Period], now: i64, days: i64) -> Option<f64> {
    let (used, seconds) = periods.iter().filter(|p| p.at >= now - days * 86_400 && p.used > 0.0 && p.seconds > 0.0).fold((0.0, 0.0), |a, p| (a.0 + p.used, a.1 + p.seconds));
    // Outside of this no laptop is right: better nothing than a wrong number.
    Some(used * 3600.0 / seconds).filter(|w| seconds >= 1800.0 && (200.0..300_000.0).contains(w))
}
/// Months since the year 0 of a moment, to group by them.
pub fn month(at: i64) -> i64 {
    // civil_from_days, of the same author
    let z = at.div_euclid(86_400) + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mp = (5 * (doe - (365 * yoe + yoe / 4 - yoe / 100)) + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + z.div_euclid(146_097) * 400 + i64::from(m <= 2)) * 12 + m - 1
}
/// Health at the end of each of the last months, with the month of the first one. A month without data is like the one before.
pub fn months(periods: &[Period], most: usize) -> Option<(i64, Vec<f64>)> {
    let last = month(periods.last()?.at);
    let first = month(periods[0].at).max(last + 1 - most as i64);
    Some((first, (first..=last).filter_map(|m| periods.iter().rev().find(|p| month(p.at) <= m).map(|p| p.health)).collect()))
}
/// The recent use in the XML report of powercfg: one entry each time something changes.
pub fn parse(xml: &str) -> Vec<Moment> {
    let mut found: Vec<Moment> = xml.split("<UsageEntry").skip(1).filter_map(|rest| {
        let entry = &rest[..rest.find('>')?];
        let entry = &entry.replace(['\r', '\n', '\t'], " ");
        let number = |name| value(entry, name)?.parse::<f64>().ok();
        let (charge, full) = (number("ChargeCapacity")?, number("FullChargeCapacity")?);
        if full <= 0.0 { return None; }
        Some(Moment { at: time(&value(entry, "LocalTimestamp")?)?, percent: (charge * 100.0 / full).clamp(0.0, 100.0), plugged: value(entry, "Ac").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) })
    }).collect();
    found.sort_by_key(|m| m.at);
    found
}
/// The report being made, and its file.
static REPORT: Mutex<Option<(Child, PathBuf)>> = Mutex::new(None);
fn ours(name: &str) -> bool { name.strip_prefix("battery-").and_then(|n| n.strip_suffix(".xml")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())) }
/// Deletes the reports that were left when the program was closed at once. One being made now is recent, and stays.
pub fn clean(folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let old = file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 60));
        if old && file.file_name().to_str().is_some_and(ours) { let _ = std::fs::remove_file(file.path()); }
    }
}
/// Before ending: a report half made would stay, with the serial number of the battery and the name of the PC.
pub fn cancel() {
    if let Some((mut child, file)) = REPORT.lock().ok().and_then(|mut r| r.take()) { let _ = child.kill(); let _ = child.wait(); let _ = std::fs::remove_file(file); }
}
/// Asks Windows for its report. It writes one file in that folder, which is deleted after reading it.
pub fn history(folder: &Path) -> Option<(Vec<Moment>, Vec<Period>)> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let tool = Path::new(&std::env::var_os("SystemRoot")?).join(r"System32\powercfg.exe");
    let file = folder.join(format!("battery-{}.xml", std::process::id()));
    let child = Command::new(tool).args(["/batteryreport", "/xml", "/duration", "2", "/output"]).arg(&file).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn().ok()?;
    *REPORT.lock().ok()? = Some((child, file.clone()));
    // Without holding the lock, so that it can be cancelled.
    let done = loop {
        std::thread::sleep(std::time::Duration::from_millis(50));
        match REPORT.lock().ok()?.as_mut()?.0.try_wait() { Ok(None) => {} Ok(Some(status)) => break status.success(), Err(_) => break false }
    };
    let bytes = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    if let Ok(mut report) = REPORT.lock() { *report = None; }
    if !done { return None; }
    let bytes = bytes.ok()?;
    let text = if bytes.starts_with(&[0xff, 0xfe]) { String::from_utf16_lossy(&bytes[2..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&bytes).into_owned() };
    Some((parse(&text), parse_history(&text))).filter(|(m, p)| !m.is_empty() || !p.is_empty())
}
/// The charge at the end of each of the last hours, following a straight line between two moments. None before the first one.
pub fn hours(moments: &[Moment], now: i64, count: i64) -> Vec<Option<Moment>> {
    (0..count).map(|i| {
        let at = now - (count - 1 - i) * 3600;
        let after = moments.partition_point(|m| m.at <= at);
        let a = moments.get(after.checked_sub(1)?)?;
        let percent = moments.get(after).map_or(a.percent, |b| a.percent + (b.percent - a.percent) * (at - a.at) as f64 / (b.at - a.at).max(1) as f64);
        Some(Moment { at, percent, plugged: a.plugged })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_report_of_windows() {
        let xml = r#"<RecentUsage><UsageEntry Timestamp="2026-12-27T18:00:00Z" LocalTimestamp="2026-12-27T19:00:00" Duration="1" Ac="0" EntryType="Active" ChargeCapacity="40000" Discharge="0" FullChargeCapacity="50000" />
            <UsageEntry
                LocalTimestamp="2026-12-27T21:00:00" Ac="1" ChargeCapacity="20000" FullChargeCapacity="50000"/><UsageEntry LocalTimestamp="x" Ac="1"/></RecentUsage>"#;
        let m = parse(xml);
        assert_eq!((m.len(), m[0].percent, m[0].plugged, m[1].percent, m[1].plugged, m[1].at - m[0].at), (2, 80.0, false, 40.0, true, 7200));
        let h = hours(&m, m[1].at, 4);
        assert_eq!(h.iter().map(|x| x.map(|x| x.percent)).collect::<Vec<_>>(), [None, Some(80.0), Some(60.0), Some(40.0)]);
        assert_eq!(hours(&m, m[1].at + 3600, 1)[0].unwrap().percent, 40.0);
    }
    #[test]
    fn reads_the_months_and_the_real_use() {
        let xml = r#"<History><HistoryEntry LocalStartDate="2026-09-28T00:00:00" DesignCapacity="50000" FullChargeCapacity="49000" ActiveDcTime="PT0S" ActiveDcEnergy="0" />
            <HistoryEntry StartDate="2026-11-30" DesignCapacity="50000" FullChargeCapacity="47000" ActiveDcTime="PT1H30M" ActiveDcEnergy="9000"/>
            <HistoryEntry StartDate="2026-12-20" DesignCapacity="50000" FullChargeCapacity="46000" ActiveDcTime="P1DT30M" ActiveDcEnergy="147000"/></History><Other DesignCapacity="1" FullChargeCapacity="1" StartDate="2026-12-20"/>"#;
        let p = parse_history(xml);
        assert_eq!((p.len(), p[0].health, p[2].seconds), (3, 98.0, 88_200.0));
        let now = time("2026-12-27T12:00:00").unwrap();
        assert_eq!((average(&p, now, 30), average(&p, now, 2)), (Some(6000.0), None));
        let (first, health) = months(&p, 24).unwrap();
        assert_eq!((first, health), (2026 * 12 + 8, vec![98.0, 98.0, 94.0, 92.0]));
        assert_eq!(months(&p, 2).unwrap().1, [94.0, 92.0]);
        assert_eq!((length("26:03:04"), length("36000000000"), length("P1Y")), (Some(93_784.0), Some(3600.0), None));
        assert_eq!((month(0), month(days(2028, 2, 29) * 86_400), month(days(2027, 1, 1) * 86_400)), (1970 * 12, 2028 * 12 + 1, 2027 * 12));
        assert!(parse_history("").is_empty() && months(&[], 24).is_none());
    }
    #[test]
    fn dates_and_names() {
        assert_eq!((days(1970, 1, 1), days(2000, 3, 1), time("2026-12-27T00:00:10").map(|t| t % 86_400)), (0, 11017, Some(10)));
        assert_eq!((chemistry(b"LION"), chemistry(b"LiP\0")), ("Li-ion".into(), "Li-Po".into()));
        assert!(ours("battery-12840.xml") && !ours("battery-.xml") && !ours("battery-a.xml") && !ours("bateria.xml"));
        assert!(now() > days(2024, 1, 1) * 86_400);
        // Whatever this PC has, asking does not fail.
        let _ = (state(), saver(), mode(), details());
    }
}
