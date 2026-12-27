//! Time to the router or to a server on the Internet, and lost answers. One ping per second, and nothing else.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{end_with_the_panel, Call, Scale};
use std::{collections::VecDeque, ffi::c_void, io::{self, Write}, net::Ipv4Addr, time::{Duration, Instant}};
type Handle = *mut c_void;

/// ICMP_ECHO_REPLY on 64 bits.
#[repr(C)] struct Reply { address: u32, status: u32, time: u32, size: u16, reserved: u16, data: *const c_void, options: [u64; 2] }
#[link(name = "iphlpapi")]
extern "system" {
    fn IcmpCreateFile() -> Handle;
    fn IcmpCloseHandle(handle: Handle) -> i32;
    fn IcmpSendEcho(handle: Handle, to: u32, data: *const c_void, size: u16, options: *const c_void, reply: *mut c_void, reply_size: u32, timeout: u32) -> u32;
    fn GetBestRoute(to: u32, from: u32, row: *mut [u32; 14]) -> u32;
}
/// Windows keeps the four bytes in the order of the address.
fn raw(a: Ipv4Addr) -> u32 { u32::from_ne_bytes(a.octets()) }
/// The way out to the Internet. None without a network.
fn router() -> Option<Ipv4Addr> {
    const NEXT_HOP: usize = 3;
    let mut row = [0; 14];
    // SAFETY: MIB_IPFORWARDROW is 14 numbers of 32 bits.
    let status = unsafe { GetBestRoute(raw(Ipv4Addr::new(1, 1, 1, 1)), 0, &mut row) };
    (status == 0 && row[NEXT_HOP] != 0).then(|| Ipv4Addr::from(row[NEXT_HOP].to_ne_bytes()))
}
struct Pinger(Handle);
impl Pinger {
    fn open() -> Option<Self> {
        // SAFETY: a call without arguments. Closed on drop.
        let handle = unsafe { IcmpCreateFile() };
        (handle as isize != -1 && !handle.is_null()).then_some(Self(handle))
    }
    /// Milliseconds, or None if there is no answer in one second.
    fn ping(&self, to: Ipv4Addr) -> Option<u32> {
        let (data, mut buffer) = (*b"taskmon", [0u64; 32]);
        // SAFETY: live handle, and buffers with their exact size: the answer has room for its data and for an error.
        let count = unsafe { IcmpSendEcho(self.0, raw(to), data.as_ptr().cast(), data.len() as u16, std::ptr::null(), buffer.as_mut_ptr().cast(), 256, 1000) };
        // SAFETY: the buffer is aligned to 8 bytes and larger than the structure of plain numbers.
        let reply = unsafe { &*buffer.as_ptr().cast::<Reply>() };
        (count > 0 && reply.status == 0).then_some(reply.time)
    }
}
impl Drop for Pinger {
    // SAFETY: closes its own handle once.
    fn drop(&mut self) { unsafe { IcmpCloseHandle(self.0); } }
}

const SERVERS: [(&str, Ipv4Addr); 3] = [("cloudflare", Ipv4Addr::new(1, 1, 1, 1)), ("google", Ipv4Addr::new(8, 8, 8, 8)), ("quad9", Ipv4Addr::new(9, 9, 9, 9))];
/// The last minute.
const RECENT: usize = 60;
fn lines(recent: &VecDeque<Option<u32>>, scale: &mut Scale, call: &Call) -> [String; 2] {
    let lost = recent.iter().filter(|p| p.is_none()).count() as f64 * 100.0 / recent.len().max(1) as f64;
    let time = match recent.back().copied().flatten() {
        Some(ms) => format!("{}|{:.0}", if ms == 0 { "<1 ms".into() } else { format!("{ms} ms") }, scale.level(u64::from(ms))),
        None => format!("{}|0", call.tr("no answer", "sin respuesta")),
    };
    [format!("data 0 Ping|{time}"), format!("data 1 {}|{lost:.0}%|{lost:.0}", call.tr("Lost", "Pérdida"))]
}

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    end_with_the_panel();
    let _ = run(&call);
}
fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 latency\nsymbol \u{e90a}\nname Latency|Latencia\nabout Sends a ping per second to your router, or to the server you choose|Envía un ping por segundo a tu router, o al servidor que elijas")?;
    // The router goes first: until the user chooses another, nothing leaves the house.
    writeln!(out, "option to {}|router=Router|cloudflare=1.1.1.1|google=8.8.8.8|quad9=9.9.9.9", call.tr("Ping to", "Ping a"))?;
    out.flush()?;
    let server = SERVERS.iter().find(|s| call.chosen("to", s.0)).map(|s| s.1);
    let (pinger, mut recent, mut scale) = (Pinger::open(), VecDeque::new(), Scale::new(50));
    loop {
        let start = Instant::now();
        let time = server.or_else(router).and_then(|to| pinger.as_ref()?.ping(to));
        if recent.len() == RECENT { recent.pop_front(); }
        recent.push_back(time);
        for line in lines(&recent, &mut scale, call) { writeln!(out, "{line}")?; }
        out.flush()?;
        std::thread::sleep(Duration::from_secs(1).saturating_sub(start.elapsed()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tells_the_time_and_the_lost_ones() {
        assert_eq!((std::mem::size_of::<Reply>(), raw(Ipv4Addr::new(1, 0, 0, 0))), (40, 1));
        let (call, mut s) = (Call::default(), Scale::new(50));
        assert_eq!(lines(&[Some(3), None, Some(20), Some(25)].into(), &mut s, &call), ["data 0 Ping|25 ms|50", "data 1 Lost|25%|25"]);
        assert_eq!(lines(&[None].into(), &mut s, &call), ["data 0 Ping|no answer|0", "data 1 Lost|100%|100"]);
        assert_eq!(lines(&[Some(0)].into(), &mut s, &call)[0], "data 0 Ping|<1 ms|0");
    }
}
