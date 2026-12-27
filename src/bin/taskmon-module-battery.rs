//! Battery monitor: a box with the charge and the power, and a detailed view with its health and its last day.
//! Without administrator rights. It writes nothing except the report it asks Windows for, which it deletes at once.
#![cfg(windows)]
use rust_terminal_task_monitor_modules::{battery::{self, Details, Mode, Moment, Period, State}, wait_for_goodbye, Call, Scale};
use std::{collections::VecDeque, io::{self, Write}, sync::{Arc, Mutex}, time::{Duration, Instant}};

/// "3 h 05 min"
fn time(seconds: u32) -> String { let m = seconds / 60; if m >= 60 { format!("{} h {:02} min", m / 60, m % 60) } else { format!("{m} min") } }
fn watts(mw: u32) -> String { format!("{:.1} W", f64::from(mw) / 1000.0) }
fn energy(mwh: u32) -> f64 { f64::from(mwh) / 1000.0 }
fn percent(b: &State) -> f64 { (f64::from(b.remaining) * 100.0 / f64::from(b.max.max(1))).min(100.0) }
/// Power now, if it is known.
fn power(b: &State) -> Option<u32> { (b.rate != 0 && b.rate != i32::MIN).then(|| b.rate.unsigned_abs()) }
/// Until it is full or empty. Windows only says the second.
fn left(b: &State) -> Option<u32> {
    if b.charging != 0 { power(b).map(|w| (u64::from(b.max.saturating_sub(b.remaining)) * 3600 / u64::from(w)) as u32) }
    else if b.discharging != 0 && b.seconds != u32::MAX && b.seconds > 0 { Some(b.seconds) } else { None }.filter(|s| *s < 48 * 3600)
}

/// Two lines, like Disk and Network: the charge with the time, and the power.
fn lines(b: &State, scale: &mut Scale, call: &Call) -> [String; 2] {
    let charge = left(b).map_or(format!("{:.0}%", percent(b)), |s| format!("{:.0}%  {}", percent(b), time(s)));
    let label = if b.charging != 0 { call.tr("Charging", "Cargando") } else if b.on_line != 0 { call.tr("Plugged in", "Enchufado") } else { call.tr("Using", "Consumo") };
    let (value, level) = power(b).map_or(("--".into(), 0.0), |w| (watts(w), scale.level(u64::from(w))));
    [format!("data 0 {}|{charge}|{:.0}", call.tr("Charge", "Carga"), percent(b)), format!("data 1 {label}|{value}|{level:.0}")]
}
fn state_name(b: &State, call: &Call) -> &'static str {
    if b.charging != 0 { call.tr("Charging", "Cargando") } else if b.on_line != 0 && percent(b) >= 99.5 { call.tr("Plugged in, full", "Enchufado, llena") } else if b.on_line != 0 { call.tr("Plugged in", "Enchufado") } else { call.tr("On battery", "Con batería") }
}
fn mode_name(mode: Mode, call: &Call) -> &'static str {
    match mode {
        Mode::Efficiency => call.tr("Best efficiency", "Máxima eficiencia"), Mode::Balanced => call.tr("Balanced", "Equilibrado"),
        Mode::Better => call.tr("Better performance", "Mejor rendimiento"), Mode::Best => call.tr("Best performance", "Máximo rendimiento"),
    }
}
fn saver_name(on: bool, call: &Call) -> &'static str { if on { call.tr("On", "Activado") } else { call.tr("Off", "Desactivado") } }
/// Health: what fits now of what fitted when it was new, in mWh.
fn health(b: &State, d: &Details) -> Option<(f64, u32)> { let full = if d.full > 0 { d.full } else { b.max }; (d.designed > 0).then(|| (f64::from(full) * 100.0 / f64::from(d.designed), full)) }
/// The cards of the detailed view: "title|line|line" or "title|line||percent". What the PC does not say is left out.
fn cards(b: &State, d: &Details, mode: Option<Mode>, saver: Option<bool>, real: Option<f64>, call: &Call) -> [Option<String>; 5] {
    let join = |parts: Vec<String>| parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ");
    let volts = if d.millivolts > 0 { format!("{:.2} V", f64::from(d.millivolts) / 1000.0) } else { String::new() };
    let time_left = left(b).map_or(String::new(), |s| format!("({})", time(s)));
    let cycles = if d.cycles > 0 { format!("{}: {}", call.tr("Cycles", "Ciclos"), d.cycles) } else { String::new() };
    let saving = saver.map_or(String::new(), |on| format!("{}: {}", call.tr("Saver", "Ahorro"), saver_name(on, call)));
    [
        Some(format!("{}|{}|{}", call.tr("State", "Estado"), join(vec![state_name(b, call).into(), time_left]), join(vec![power(b).map_or(String::new(), watts), volts, d.chemistry.clone()]))),
        Some(format!("{}|{:.1} / {:.1} Wh  ({:.0}%)||{:.0}", call.tr("Energy", "Energía"), energy(b.remaining), energy(b.max), percent(b), percent(b))),
        health(b, d).map(|(h, full)| format!("{}|{h:.0}%  ({:.1} / {:.1} Wh)|{cycles}", call.tr("Health", "Salud"), energy(full), energy(d.designed))),
        real.map(|w| format!("{}|{} {}|{} {}", call.tr("Real use", "Uso real"), watts(w as u32), call.tr("on average", "de media"), call.tr("Full lasts", "Llena dura"), lasts(b, d, w))),
        (mode.is_some() || saver.is_some()).then(|| format!("{}|{}|{saving}", call.tr("Energy mode", "Modo de energía"), mode.map_or("--", |m| mode_name(m, call)))),
    ]
}
/// How long a full battery lasts with that power, in mW.
fn lasts(b: &State, d: &Details, mw: f64) -> String { let full = if d.full > 0 { d.full } else { b.max }; time((f64::from(full) * 3600.0 / mw.max(1.0)).min(99.0 * 3600.0) as u32) }
/// The real use is the one of the last days without the charger, as Windows keeps it.
const REAL_DAYS: i64 = 30;
/// The three groups of facts below the charts.
const EACH: usize = 8;
fn facts(b: &State, d: &Details, mode: Option<Mode>, saver: Option<bool>, real: Option<f64>, call: &Call) -> [(&'static str, Vec<(&'static str, String)>); 3] {
    let full = if d.full > 0 { d.full } else { b.max };
    let wh = |n: u32| format!("{:.1} Wh", energy(n));
    let mut now = vec![(call.tr("State", "Estado"), state_name(b, call).to_string()), (call.tr("Charge now", "Carga actual"), wh(b.remaining)), (call.tr("Full charge", "Carga completa"), wh(full))];
    if let Some(s) = left(b) { now.push((if b.charging != 0 { call.tr("Full in", "Llena en") } else { call.tr("Time left", "Tiempo restante") }, time(s))); }
    if let Some(w) = power(b).filter(|_| b.discharging != 0) { now.push((call.tr("Full, at this rate", "Llena, a este ritmo"), lasts(b, d, w.into()))); }
    if let Some(w) = real { now.push((call.tr("Full, real use", "Llena, uso real"), lasts(b, d, w))); }
    let mut battery = vec![];
    if d.designed > 0 { battery.push((call.tr("Capacity when new", "Capacidad de fábrica"), wh(d.designed))); }
    if let Some((h, _)) = health(b, d) { battery.push((call.tr("Wear", "Desgaste"), format!("{:.1}%", (100.0 - h).max(0.0)))); }
    if d.cycles > 0 { battery.push((call.tr("Charge cycles", "Ciclos de carga"), d.cycles.to_string())); }
    if !d.chemistry.is_empty() { battery.push((call.tr("Type", "Tipo"), d.chemistry.clone())); }
    if !d.maker.is_empty() { battery.push((call.tr("Maker", "Fabricante"), d.maker.clone())); }
    if !d.serial.is_empty() { battery.push((call.tr("Serial number", "Número de serie"), d.serial.chars().take(24).collect())); }
    let mut use_of = vec![];
    if let Some(w) = power(b) { use_of.push((if b.charging != 0 { call.tr("Charging at", "Carga a") } else { call.tr("Using", "Consumo") }, watts(w))); }
    if let Some(w) = real { use_of.push((call.tr("Average, 30 days", "Media, 30 días"), watts(w as u32))); }
    if d.millivolts > 0 {
        use_of.push((call.tr("Voltage", "Voltaje"), format!("{:.2} V", f64::from(d.millivolts) / 1000.0)));
        if let Some(w) = power(b) { use_of.push((call.tr("Current", "Corriente"), format!("{:.2} A", f64::from(w) / f64::from(d.millivolts)))); }
    }
    if let Some(t) = d.celsius { use_of.push((call.tr("Temperature", "Temperatura"), format!("{t:.0} °C"))); }
    if let Some(m) = mode { use_of.push((call.tr("Energy mode", "Modo de energía"), mode_name(m, call).into())); }
    if let Some(on) = saver { use_of.push((call.tr("Energy saver", "Ahorro de energía"), saver_name(on, call).into())); }
    [(call.tr("Energy", "Energía"), now), (call.tr("Battery", "Batería"), battery), (call.tr("Power", "Potencia"), use_of)]
}
/// Average with the values around each one, to see where they go.
fn trend(values: &[f64], around: usize) -> String {
    (0..values.len()).map(|i| { let near = &values[i.saturating_sub(around)..(i + around + 1).min(values.len())]; format!("{:.0}", near.iter().sum::<f64>() / near.len() as f64) }).collect::<Vec<_>>().join(",")
}
/// The last day, one bar per hour, like in Settings. The bar of an hour without data stays empty.
const DAY: i64 = 24;
fn day(moments: &[Moment], now: i64, level: f64, call: &Call) -> String {
    let hours = battery::hours(moments, now, DAY);
    let bars: Vec<_> = hours.iter().map(|m| m.map_or("0".into(), |m| format!("{:.0}{}", m.percent, if m.plugged { "+" } else { "" }))).collect();
    let labels: Vec<_> = (0..=4).map(|i| { let t = (now - (4 - i) * DAY / 4 * 3600).rem_euclid(86_400); format!("{}:{:02}", t / 3600, t / 60 % 60) }).collect();
    format!("chart 0 {}|{level:.0}%|100%,75%,50%,25%,0%|{}|{}|{},{}\n{}", call.tr("Charge, last 24 h", "Carga, últimas 24 h"), labels.join(","), bars.join(","), call.tr("on battery", "con batería"), call.tr("plugged in", "enchufado"),
        // Only with the whole day: an hour without data is not a charge of zero.
        if hours.iter().all(Option::is_some) { format!("trend 0 {}", trend(&hours.iter().flatten().map(|m| m.percent).collect::<Vec<_>>(), 2)) } else { "trend 0 0".into() })
}
/// Health along the months that Windows remembers, one bar each. Nothing without that history.
const MONTHS: usize = 24;
fn ageing(periods: &[Period], call: &Call) -> String {
    let Some((first, health)) = battery::months(periods, MONTHS) else { return "chart 2".into() };
    // Above half, the scale starts there: a few points less in a year have to be seen.
    let base = if health.iter().all(|h| *h >= 50.0) { 50.0 } else { 0.0 };
    let name = |i: usize| { let m = first + i as i64; format!("{}/{:02}", m % 12 + 1, m / 12 % 100) };
    let last = health.len() - 1;
    let labels = if last == 0 { name(0) } else if last < 4 { format!("{},{}", name(0), name(last)) } else { format!("{},{},{}", name(0), name(last / 2), name(last)) };
    let before = if last == 0 { String::new() } else { format!("  {:.0}% {} {}", health[0], call.tr("in", "en"), name(0)) };
    let bars: Vec<_> = health.iter().map(|h| format!("{:.0}", ((h - base) * 100.0 / (100.0 - base)).clamp(0.0, 100.0))).collect();
    format!("chart 2 {}|{:.0}%{before}|100%,{:.0}%,{base:.0}%|{labels}|{}", call.tr("Health by month", "Salud por meses"), health[last], (100.0 + base) / 2.0, bars.join(","))
}
/// Power of the last minutes: a point every few seconds, since the module started.
const POINTS: usize = 40;
const POINT: Duration = Duration::from_secs(15);
fn recent(points: &VecDeque<(u32, bool)>, now: Option<u32>, call: &Call) -> String {
    // A scale that is easy to read: 5, 10, 20, 50, 100 W.
    let most = points.iter().map(|p| p.0).max().unwrap_or(0);
    let top = [5, 10, 20, 50, 100, 200].into_iter().find(|w| w * 1000 >= most).unwrap_or(500);
    let levels: Vec<f64> = points.iter().map(|(w, _)| (f64::from(*w) / f64::from(top) / 10.0).min(99.0)).collect();
    let empty = std::iter::repeat_n("0".to_string(), POINTS - points.len());
    let bars: Vec<_> = empty.chain(points.iter().zip(&levels).map(|((_, charging), level)| format!("{level:.0}{}", if *charging { "+" } else { "" }))).collect();
    format!("chart 1 {}|{}  {} {}|{top} W,{} W,0 W|-10 min,-5 min,{}|{}|{},{}\ntrend 1 {}", call.tr("Power", "Potencia"), now.map_or("--".into(), watts), call.tr("max", "máx"), watts(most), f64::from(top) / 2.0, call.tr("now", "ahora"), bars.join(","), call.tr("using", "consumo"), call.tr("charging", "cargando"),
        if levels.len() == POINTS { trend(&levels, 4) } else { "0".into() })
}

fn main() {
    let call = Call::read();
    if call.action.is_some() { std::process::exit(2); } // this module has none
    std::thread::spawn(|| { wait_for_goodbye(); battery::cancel(); std::process::exit(0); });
    if let Ok(folder) = std::env::current_dir() { battery::clean(&folder); }
    let _ = run(&call);
}
fn run(call: &Call) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 battery\nsymbol \u{e908}\nname Battery monitor|Monitor de batería\nabout Charge, power, health and the last day|Carga, consumo, salud y el último día")?;
    if battery::state().is_none() {
        writeln!(out, "note {}\nkeep", call.tr("This PC has no battery", "Este PC no tiene batería"))?;
        out.flush()?;
        wait_for_goodbye();
        std::process::exit(0);
    }
    // The report takes a moment, so it is asked for apart and only from time to time.
    let day_before = Arc::new(Mutex::new((Vec::<Moment>::new(), Vec::<Period>::new())));
    let writer = Arc::clone(&day_before);
    std::thread::spawn(move || loop {
        if let Some(found) = std::env::current_dir().ok().and_then(|folder| battery::history(&folder)) { if let Ok(mut slot) = writer.lock() { *slot = found; } }
        std::thread::sleep(Duration::from_secs(1800));
    });
    let (mut scale, mut points, mut own, mut next) = (Scale::new(30_000), VecDeque::new(), Vec::<Moment>::new(), Instant::now());
    loop {
        if let Some(b) = battery::state() {
            for line in lines(&b, &mut scale, call) { writeln!(out, "{line}")?; }
            let now = battery::now();
            if Instant::now() >= next {
                next += POINT;
                if points.len() == POINTS { points.pop_front(); }
                points.push_back((power(&b).unwrap_or(0), b.charging != 0));
                own.push(Moment { at: now, percent: percent(&b), plugged: b.on_line != 0 });
                own.retain(|m| m.at > now - DAY * 3600);
            }
            // The report, and what has been seen since it was made.
            let (mut all, periods) = day_before.lock().map(|d| d.clone()).unwrap_or_default();
            let last = all.last().map_or(i64::MIN, |m| m.at);
            all.extend(own.iter().filter(|m| m.at > last));
            writeln!(out, "{}\n{}\n{}", day(&all, now, percent(&b), call), recent(&points, power(&b), call), ageing(&periods, call))?;
            let real = battery::average(&periods, now, REAL_DAYS);
            let (details, mode, saver) = (battery::details().unwrap_or_default(), battery::mode(), battery::saver());
            for (slot, card) in cards(&b, &details, mode, saver, real, call).iter().enumerate() { writeln!(out, "card {slot}{}", card.as_ref().map_or(String::new(), |c| format!(" {c}")))?; }
            for (g, (title, facts)) in facts(&b, &details, mode, saver, real, call).iter().enumerate() {
                writeln!(out, "group {g} {title}")?;
                for i in 0..EACH { writeln!(out, "fact {}{}", g * EACH + i, facts.get(i).map_or(String::new(), |(label, value)| format!(" {label}|{value}")))?; }
            }
        } else { writeln!(out, "data 0 {}|--\ndata 1", call.tr("Charge", "Carga"))?; }
        out.flush()?;
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn using() -> State { State { present: 1, discharging: 1, max: 50_000, remaining: 40_000, rate: -6_200, seconds: 11_100, ..State::default() } }
    #[test]
    fn tells_what_is_left_and_what_it_uses() {
        let call = Call::default(); let mut p = Scale::new(30_000);
        assert_eq!(lines(&using(), &mut p, &call), ["data 0 Charge|80%  3 h 05 min|80", "data 1 Using|6.2 W|21"]);
        let b = State { on_line: 1, charging: 1, discharging: 0, rate: 20_000, ..using() };
        assert_eq!(lines(&b, &mut p, &call), ["data 0 Charge|80%  30 min|80", "data 1 Charging|20.0 W|67"]);
        let full = State { present: 1, on_line: 1, max: 50_000, remaining: 51_000, seconds: u32::MAX, ..State::default() };
        assert_eq!(lines(&full, &mut p, &call), ["data 0 Charge|100%|100", "data 1 Plugged in|--|0"]);
    }
    #[test]
    fn the_view_fits_in_the_format() {
        let mut args = Call::default();
        for spanish in [false, true] {
            args.spanish = spanish;
            let d = Details { designed: 57_000, full: 52_440, cycles: 213, chemistry: "Li-ion".into(), maker: "SMP".into(), serial: "0123456789".into(), millivolts: 12_350, celsius: Some(31.2) };
            let f = facts(&using(), &d, Some(Mode::Best), Some(false), Some(6_800.0), &args);
            let all: Vec<_> = f.iter().flat_map(|g| g.1.clone()).collect();
            assert!(all.len() == 19 && f.iter().all(|g| g.1.len() <= EACH) && all.iter().all(|(a, b)| a.chars().count() <= 24 && b.chars().count() <= 24 && a.chars().count() + b.chars().count() <= 40), "{f:?}");
            let c = cards(&using(), &d, Some(Mode::Best), Some(false), Some(6_800.0), &args);
            assert!(c.iter().flatten().count() == 5 && c.iter().flatten().all(|c| (3..=4).contains(&c.split('|').count()) && c.split('|').all(|p| p.chars().count() <= 26)), "{c:?}");
            if !spanish {
                assert_eq!(c[0].as_deref(), Some("State|On battery  (3 h 05 min)|6.2 W  12.35 V  Li-ion"));
                assert_eq!(c[2].as_deref(), Some("Health|92%  (52.4 / 57.0 Wh)|Cycles: 213"));
                for fact in [("Wear", "8.0%"), ("Full, at this rate", "8 h 27 min"), ("Full, real use", "7 h 42 min"), ("Serial number", "0123456789"), ("Current", "0.50 A")] { assert!(all.contains(&(fact.0, fact.1.into())), "{fact:?} {all:?}"); }
            }
            let nothing = (Details::default(), State { rate: 0, seconds: u32::MAX, ..using() });
            assert_eq!(facts(&nothing.1, &nothing.0, None, None, None, &args).map(|g| g.1.len()), [3, 0, 0]);
            assert_eq!(cards(&nothing.1, &nothing.0, None, None, None, &args).iter().flatten().count(), 2);
            let long: Vec<_> = (0..30).map(|i| Moment { at: i * 3600, percent: 100.0, plugged: true }).collect();
            let points: VecDeque<_> = (0..POINTS).map(|_| (200_000, true)).collect();
            assert_eq!(ageing(&[], &args), "chart 2");
            let years: Vec<_> = (0..900).map(|i| Period { at: 1_700_000_000 + i * 86_400, health: 100.0, used: 0.0, seconds: 0.0 }).collect();
            if !spanish {
                assert_eq!(ageing(&[Period { health: 98.0, ..years[0] }, Period { health: 92.0, ..years[40] }], &args), "chart 2 Health by month|92%  98% in 11/23|100%,75%,50%|11/23,12/23|96,84");
                assert!(ageing(&[Period { health: 40.0, ..years[0] }], &args).ends_with("|40%|100%,50%,0%|11/23|40"));
            }
            for line in [ageing(&years, &args), day(&long, 29 * 3600, 100.0, &args), recent(&points, Some(123_456), &args)].iter().flat_map(|l| l.lines()) { assert!(line.len() <= 256, "{} {line}", line.len()); }
        }
    }
}
