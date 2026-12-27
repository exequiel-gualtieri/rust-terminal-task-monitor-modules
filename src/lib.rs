//! What every module shares: its arguments and a few texts. The format is documented in
//! docs/modules.md of the main project.

/// `run --lang es --host 1234`, or `do ACTION --lang es --host 1234`.
#[derive(Debug, Default, PartialEq)]
pub struct Call { pub action: Option<String>, pub spanish: bool, pub host: Option<u32>, options: Vec<(String, String)> }
impl Call {
    pub fn read() -> Self { Self::parse(std::env::args().skip(1)) }
    fn parse(mut args: impl Iterator<Item = String>) -> Self {
        let mut call = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "do" => call.action = args.next(),
                "--lang" => call.spanish = args.next().as_deref() == Some("es"),
                "--host" => call.host = args.next().and_then(|n| n.parse().ok()),
                "--option" => if let Some((key, value)) = args.next().as_deref().and_then(|a| a.split_once('=')) { call.options.push((key.into(), value.into())); },
                _ => {} // later versions may add more
            }
        }
        call
    }
    /// Whether the user has chosen that value. For the default one, ask for the others.
    pub fn chosen(&self, key: &str, value: &str) -> bool { self.options.iter().any(|o| o.0 == key && o.1 == value) }
    pub fn tr(&self, en: &'static str, es: &'static str) -> &'static str { if self.spanish { es } else { en } }
}

/// Returns when the panel closes the input: it is how it says goodbye, and it also happens if the panel disappears.
pub fn wait_for_goodbye() { let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink()); }
/// For modules that have nothing to undo.
pub fn end_with_the_panel() { std::thread::spawn(|| { wait_for_goodbye(); std::process::exit(0); }); }

/// "3.4 MiB/s"
pub fn rate(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1048576.0 { format!("{:.1} GiB/s", b / 1073741824.0) }
    else if b >= 1048576.0 { format!("{:.1} MiB/s", b / 1048576.0) }
    else if b >= 1024.0 { format!("{:.1} KiB/s", b / 1024.0) }
    else { format!("{bytes} B/s") }
}
/// "27.3 Mbit/s", counted in thousands like Internet lines.
pub fn bit_rate(bytes: u64) -> String {
    let b = bytes as f64 * 8.0;
    if b >= 1e9 { format!("{:.2} Gbit/s", b / 1e9) } else if b >= 1e6 { format!("{:.1} Mbit/s", b / 1e6) } else { format!("{:.1} kbit/s", b / 1e3) }
}
/// Percentage of the recent maximum, which slowly forgets old peaks. Below `floor` everything looks small.
pub struct Scale { peak: f64, floor: f64 }
impl Scale {
    pub fn new(floor: u64) -> Self { Self { peak: floor as f64, floor: floor as f64 } }
    pub fn level(&mut self, value: u64) -> f64 {
        self.peak = (self.peak * 0.97).max(value as f64).max(self.floor);
        value as f64 / self.peak * 100.0
    }
}
/// The line of one reading, or an empty value if Windows has not given it.
pub fn data(slot: usize, label: &str, value: Option<u64>, scale: &mut Scale, unit: fn(u64) -> String) -> String {
    match value { Some(v) => format!("data {slot} {label}|{}|{:.0}", unit(v), scale.level(v)), None => format!("data {slot} {label}|--") }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn reads_its_arguments_and_skips_new_ones() {
        let call = |s: &str| Call::parse(s.split(' ').map(str::to_owned));
        assert_eq!(call("run --lang es --host 12"), Call { action: None, spanish: true, host: Some(12), options: vec![] });
        assert!(call("run --option unit=bits --option a=b=c").chosen("unit", "bits") && !call("run").chosen("unit", "bits"));
        assert_eq!([bit_rate(0), bit_rate(125_000), bit_rate(200_000_000)], ["0.0 kbit/s", "1.0 Mbit/s", "1.60 Gbit/s"]);
        assert_eq!(call("do install --new x --lang en --host y"), Call { action: Some("install".into()), spanish: false, host: None, options: vec![] });
    }
    #[test] fn rates_and_levels() {
        assert_eq!([rate(0), rate(1536), rate(5 << 20), rate(3 << 30)], ["0 B/s", "1.5 KiB/s", "5.0 MiB/s", "3.0 GiB/s"]);
        let mut s = Scale::new(100);
        assert_eq!((s.level(50), s.level(200)), (50.0, 100.0));
        for _ in 0..200 { s.level(0); }
        assert_eq!(s.level(50), 50.0);
        assert_eq!(data(1, "Read", None, &mut s, rate), "data 1 Read|--");
    }
}
