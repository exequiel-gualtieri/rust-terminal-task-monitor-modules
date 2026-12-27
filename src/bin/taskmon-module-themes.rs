//! Color themes. It only sends them: they appear in Settings, in Colors, after those of the program.
use rust_terminal_task_monitor_modules::{wait_for_goodbye, Call};
use std::io::{self, Write};

/// Key, name, and background, panel, line, text, muted text, accent, selection, new process, and three colors for CPU, GPU and RAM from low to high load.
const THEMES: [(&str, &str, [&str; 17]); 4] = [
    ("forest", "Forest|Bosque", ["0d1510", "14201a", "31493b", "e3eee2", "8fa896", "9bd77a", "24432f", "d6f27a",
        "5fbf77", "d9c95b", "e8764f", "b98a4a", "dcb262", "f3dfa0", "4a9c8c", "72c2a4", "c3e6b0"]),
    ("dusk", "Dusk|Ocaso", ["17101f", "21182d", "4d3b61", "f3e8f2", "ab96b5", "ff9e7a", "46305c", "ffd479",
        "f2a65a", "f0746a", "e0457b", "c77dd6", "e39ae0", "ffd0ec", "7a7ff0", "a58bf5", "dda6f7"]),
    ("frost", "Frost|Escarcha", ["1b222c", "242d39", "465567", "e9eff6", "9fb0c2", "8ec7e6", "38495c", "a9dfb5",
        "7fc4b8", "e6cd85", "dd7f83", "d9a07e", "e8bd96", "f6dfc4", "7ea7dc", "a3b2ea", "c9b4e8"]),
    ("paper", "Paper|Papel", ["f6f3ec", "ebe6da", "c2b9a6", "2e2a24", "665d4e", "8a4b1f", "dccfb4", "3f7a34",
        "4c8a4a", "a37410", "b53a2c", "b8642c", "a14f22", "7c3516", "3f6fa8", "5c5cab", "8b4a94"]),
];

fn main() {
    if Call::read().action.is_some() { std::process::exit(2); } // this module has none
    if run().is_ok() { wait_for_goodbye(); }
}
fn run() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 themes\nname Themes|Temas\nabout Four more color themes, in Colors|Cuatro temas de color más, en Colores")?;
    for (key, name, colors) in THEMES { writeln!(out, "theme {key} {name}|{}", colors.join(","))?; }
    writeln!(out, "keep")?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Contrast of two colors as WCAG defines it, from 1 to 21.
    fn contrast(a: &str, b: &str) -> f64 {
        let light = |c: &str| [0.2126, 0.7152, 0.0722].iter().enumerate().map(|(i, k)| {
            let v = f64::from(u8::from_str_radix(&c[i * 2..i * 2 + 2], 16).unwrap()) / 255.0;
            k * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        }).sum::<f64>();
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    #[test]
    fn everything_can_be_read() {
        for (key, _, c) in THEMES {
            for back in [c[0], c[1]] {
                assert!(contrast(c[3], back) >= 7.0 && contrast(c[4], back) >= 4.5 && contrast(c[5], back) >= 4.5, "{key} {back}: {:.1} {:.1} {:.1}", contrast(c[3], back), contrast(c[4], back), contrast(c[5], back));
                for (i, color) in c[7..].iter().enumerate() { assert!(contrast(color, back) >= 3.0, "{key} {i} {color}: {:.1}", contrast(color, back)); }
            }
            assert!(contrast(c[3], c[6]) >= 5.0, "{key}: the selected row");
        }
    }
}
