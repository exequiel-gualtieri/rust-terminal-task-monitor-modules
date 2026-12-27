// Taskmon optional Windows network module. No sockets, packet capture or files.
// Windows SDK 10.0.19041.0 shared/netioapi.h: MIB_IF_ROW2 and MIB_IF_TABLE2.
// Counts up hardware interfaces; if none exist (e.g. VM), up non-filter,
// non-loopback, non-tunnel interfaces are used as fallback.
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::c_void, ptr, slice};

    #[repr(C)]
    struct Guid { a: u32, b: u16, c: u16, d: [u8; 8] }

    #[repr(C)]
    struct Row {
        luid: u64,
        index: u32,
        guid: Guid,
        alias: [u16;257],
        description: [u16;257],
        physical_address_length: u32,
        physical_address: [u8;32],
        permanent_address: [u8;32],
        mtu: u32,
        if_type: u32,
        tunnel_type: u32,
        media_type: u32,
        physical_medium_type: u32,
        access_type: u32,
        direction_type: u32,
        flags: u8,
        oper_status: u32,
        admin_status: u32,
        media_connect_state: u32,
        network_guid: Guid,
        connection_type: u32,
        transmit_link_speed: u64,
        receive_link_speed: u64,
        in_octets: u64,
        in_ucast_pkts: u64,
        in_nucast_pkts: u64,
        in_discards: u64,
        in_errors: u64,
        in_unknown_protos: u64,
        in_ucast_octets: u64,
        in_multicast_octets: u64,
        in_broadcast_octets: u64,
        out_octets: u64,
        out_ucast_pkts: u64,
        out_nucast_pkts: u64,
        out_discards: u64,
        out_errors: u64,
        out_ucast_octets: u64,
        out_multicast_octets: u64,
        out_broadcast_octets: u64,
        out_q_len: u64,
    }
    #[repr(C)]
    struct Table { count: u32, table: [Row;1] }

    #[link(name = "iphlpapi")]
    extern "system" {
        fn GetIfTable2(table: *mut *mut Table) -> u32;
        fn FreeMibTable(table: *mut c_void);
    }
    struct OwnedTable(*mut Table);
    impl Drop for OwnedTable {
        fn drop(&mut self) {
            // SAFETY: this pointer came from GetIfTable2 and is freed exactly once.
            unsafe { FreeMibTable(self.0.cast()); }
        }
    }

    pub fn snapshot() -> Option<Snapshot> {
        let mut table = ptr::null_mut();
        // SAFETY: GetIfTable2 initializes a caller-owned pointer; the API
        // supplies a correctly aligned MIB_IF_TABLE2 allocation on success.
        let status = unsafe { GetIfTable2(&mut table) };
        if status != 0 || table.is_null() { return None; }
        let owned = OwnedTable(table);
        // SAFETY: the count field is in the valid allocation just returned.
        let count = unsafe { (*owned.0).count as usize };
        if count == 0 || count > 4096 { return None; }
        // SAFETY: API supplies 'count' consecutive rows starting with the
        // aligned Table member, which is not necessarily at byte offset 4.
        // Row reproduces the Windows SDK's C ABI; all fields accept all bit
        // patterns. The slice cannot outlive OwnedTable.
        let rows = unsafe {
            slice::from_raw_parts(ptr::addr_of!((*owned.0).table).cast::<Row>(), count)
        };
        let mut physical = BTreeMap::new();
        let mut fallback = BTreeMap::new();
        for row in rows {
            // IF_OPER_STATUS Up=1; filter flag=bit1; SOFT_LOOPBACK=24,
            // TUNNEL=131. Only numeric counters and opaque LUID are retained.
            if row.oper_status != 1 || row.flags & 0x02 != 0 ||
               row.if_type == 24 || row.if_type == 131 {
                continue;
            }
            if row.flags & 0x01 != 0 {
                physical.insert(row.luid, (row.in_octets, row.out_octets));
            } else {
                fallback.insert(row.luid, (row.in_octets, row.out_octets));
            }
        }
        let values = if physical.is_empty() { fallback } else { physical };
        if values.is_empty() { None } else {
            Some(Snapshot { timestamp: Instant::now(), values })
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn snapshot() -> Option<Snapshot> { None }
}

#[derive(Debug)]
struct Snapshot {
    timestamp: Instant,
    values: BTreeMap<u64, (u64, u64)>,
}

fn throughput(old: &Snapshot, new: &Snapshot) -> Option<(u64,u64)> {
    let elapsed = new.timestamp.checked_duration_since(old.timestamp)?.as_nanos();
    if elapsed == 0 { return None; }
    let mut received = 0u128;
    let mut sent = 0u128;
    let mut matched = false;
    for (id, &(rx, tx)) in &new.values {
        if let Some(&(prev_rx, prev_tx)) = old.values.get(id) {
            // Replaced or reset counter: restart that interface's baseline.
            if rx < prev_rx || tx < prev_tx { continue; }
            matched = true;
            received += u128::from(rx - prev_rx);
            sent += u128::from(tx - prev_tx);
        }
    }
    if !matched { return None; }
    let per_second = |bytes:u128| -> u64 {
        (bytes.saturating_mul(1_000_000_000) / elapsed)
            .min(u128::from(u64::MAX)) as u64
    };
    Some((per_second(received), per_second(sent)))
}

fn samples_limit() -> Result<Option<u32>, &'static str> {
    let mut args = std::env::args().skip(1);
    let result = match args.next().as_deref() {
        None => None,
        Some("--once") => Some(1),
        Some("--samples") => {
            let count = args.next().and_then(|v| v.parse::<u32>().ok())
                .filter(|&v| v > 0 && v <= 3600).ok_or("invalid sample count")?;
            Some(count)
        },
        _ => return Err("usage: taskmon-module-network [--once | --samples N]"),
    };
    if args.next().is_some() { return Err("unexpected argument"); }
    Ok(result)
}

fn run<W: Write>(mut out: W, limit: Option<u32>) -> io::Result<()> {
    writeln!(out, "TASKMON/1 network")?;
    out.flush()?;
    let mut previous = platform::snapshot();
    let mut completed = 0u32;
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let current = platform::snapshot();
        let result = previous.as_ref().zip(current.as_ref())
            .and_then(|(old,new)| throughput(old,new));
        match result {
            Some((rx,tx)) => writeln!(out, "network {} {}", rx,tx)?,
            None => writeln!(out, "network unavailable")?,
        }
        out.flush()?;
        previous = current;
        if let Some(n) = limit {
            completed += 1;
            if completed >= n { break; }
        }
    }
    Ok(())
}

fn main() {
    match samples_limit() {
        Ok(limit) => if let Err(e) = run(io::stdout().lock(), limit) {
            if e.kind() != io::ErrorKind::BrokenPipe { std::process::exit(1); }
        },
        Err(message) => { eprintln!("{}", message); std::process::exit(2); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snap(timestamp: Instant, rows: &[(u64,u64,u64)]) -> Snapshot {
        Snapshot {
            timestamp,
            values: rows.iter().map(|&(id,rx,tx)|(id,(rx,tx))).collect(),
        }
    }
    #[test]
    fn sums_existing_adapters_and_normalizes_duration() {
        let t = Instant::now();
        let old = snap(t, &[(1,100,200),(2,200,300),(4,50,80)]);
        let new = snap(t+Duration::from_secs(2), &[(1,300,600),(2,400,700),(3,9999,9999)]);
        assert_eq!(throughput(&old,&new), Some((200,400)));
    }
    #[test]
    fn resets_do_not_create_spikes() {
        let t=Instant::now();
        let old=snap(t,&[(1,100,200),(2,20,20)]);
        let new=snap(t+Duration::from_secs(1),&[(1,20,40),(2,30,50)]);
        assert_eq!(throughput(&old,&new),Some((10,30)));
        let reset=snap(t+Duration::from_secs(1),&[(1,20,40)]);
        assert_eq!(throughput(&old,&reset),None);
    }
    #[test]
    fn same_counters_mean_zero() {
        let t=Instant::now();
        let old=snap(t,&[(1,100,200)]);
        let new=snap(t+Duration::from_secs(1),&[(1,100,200)]);
        assert_eq!(throughput(&old,&new),Some((0,0)));
    }
}
