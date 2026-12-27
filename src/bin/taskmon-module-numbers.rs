//! Large figures for the graphs. It only sends its drawings: taskmon has the values and the place.
use rust_terminal_task_monitor_modules::{wait_for_goodbye, Call};
use std::io::{self, Write};

const CHARACTERS: &str = "0123456789.%";
/// From small to large; taskmon takes the largest that fits. Each size has a line per row of dots, with the characters in the order above.
const SIZES: [&[&str]; 3] = [
    &[
        "### .#. ### ### #.# ### ### ### ### ### . #.#",
        "#.# ##. ..# ..# #.# #.. #.. ..# #.# #.# . ..#",
        "#.# .#. ..# .## #.# ### ### ..# ### #.# . .#.",
        "#.# .#. ### ..# ### ..# #.# .#. #.# ### . .#.",
        "#.# .#. #.. ..# ..# ..# #.# .#. #.# ..# . #..",
        "### ### ### ### ..# ### ### .#. ### ### # #.#",
    ],
    &[
        ".###. ..##. .###. .###. ...## ##### .###. ##### .###. .###. .. ##..#",
        "##.## .###. ##.## ##.## ..### ##... ##.## ##### ##.## ##.## .. ##..#",
        "##.## ####. ...## ...## .#.## ##... ##... ...## ##.## ##.## .. ...#.",
        "##.## ..##. ...## ..##. ##.## ####. ####. ...## .###. ##.## .. ..#..",
        "##.## ..##. ..##. ...## ##### ...## ##.## ..##. ##.## .#### .. ..#..",
        "##.## ..##. .##.. ...## ##### ...## ##.## ..##. ##.## ...## .. .#...",
        "##.## ..##. ##... ##.## ...## ##.## ##.## .##.. ##.## ##.## ## #..##",
        ".###. .#### ##### .###. ...## .###. .###. .##.. .###. .###. ## #..##",
    ],
    &[
        ".#####. ..###.. .#####. .#####. ##...## ####### .#####. ####### .#####. .#####. .. ##...##",
        "####### .####.. ####### ####### ##...## ####### ####### ####### ####### ####### .. ##...##",
        "##...## ..###.. ##...## ##...## ##...## ##..... ##..... .....## ##...## ##...## .. ....##.",
        "##...## ..###.. .....## .....## ##...## ##..... ##..... ....##. ##...## ##...## .. ....##.",
        "##...## ..###.. ....##. ..####. ####### ######. ######. ....##. .#####. ####### .. ...##..",
        "##...## ..###.. ...##.. ..####. ####### ####### ####### ...##.. .#####. .###### .. ...##..",
        "##...## ..###.. ..##... .....## .....## .....## ##...## ...##.. ##...## .....## .. ..##...",
        "##...## ..###.. .##.... ##...## .....## ##...## ##...## ..##... ##...## .....## .. ..##...",
        "####### ####### ####### ####### .....## ####### ####### ..##... ####### ####### ## ##...##",
        ".#####. ####### ####### .#####. .....## .#####. .#####. ..##... .#####. .#####. ## ##...##",
    ],
];

/// The same for the ASCII style, as on a calculator: its seven lines are top, upper left, upper right, middle, lower left, lower right and bottom.
const LINES: [&str; 10] = ["1110111", "0010010", "1011101", "1011011", "0111010", "1101011", "1101111", "1010010", "1111111", "1111011"];
/// Width and height of each half, in characters.
const ASCII: [(usize, usize); 2] = [(1, 1), (3, 2)];
fn ascii() -> impl Iterator<Item = String> {
    ASCII.iter().enumerate().flat_map(|(size, &(wide, half))| {
        let digits = LINES.iter().enumerate().map(move |(digit, lines)| {
            let on = |i: usize, ch: &'static str| if lines.as_bytes()[i] == b'1' { ch } else { " " };
            let mut rows = vec![format!(" {} ", on(0, "_").repeat(wide))];
            for (left, right, end) in [(1, 2, 3), (4, 5, 6)] {
                for row in 1..=half { rows.push(format!("{}{}{}", on(left, "|"), if row == half { on(end, "_") } else { " " }.repeat(wide), on(right, "|"))); }
            }
            format!("ascii {size} {digit} {}", rows.join(","))
        });
        let height = half * 2 + 1;
        let signs = [format!("ascii {size} . {}.", " ,".repeat(height - 1)), format!("ascii {size} % {}", if half == 1 { "   ,o /,/ o" } else { "     ,o   /,   / ,  /  , /  o" })];
        digits.chain(signs)
    })
}

fn glyphs() -> impl Iterator<Item = String> {
    SIZES.iter().enumerate().flat_map(|(size, rows)| CHARACTERS.chars().enumerate().map(move |(i, ch)| {
        let drawing: Vec<_> = rows.iter().map(|row| row.split(' ').nth(i).unwrap_or(".")).collect();
        format!("glyph {size} {ch} {}", drawing.join("/"))
    }))
}

fn run() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "TASKMON/2 numbers")?;
    writeln!(out, "name Large numbers|Números grandes\nabout The percentage of each graph in large figures|El porcentaje de cada gráfico en grande")?;
    for line in glyphs().chain(ascii()) { writeln!(out, "{line}")?; }
    // Nothing else to say: what has been sent stays valid.
    writeln!(out, "large cpu gpu ram modules\nkeep")?;
    out.flush()
}

fn main() {
    if Call::read().action.is_some() { std::process::exit(2); } // this module has none
    if run().is_ok() { wait_for_goodbye(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_character_is_a_clean_rectangle() {
        for rows in SIZES {
            let widths = |row: &str| row.split(' ').map(str::len).collect::<Vec<_>>();
            assert!(rows.iter().all(|r| widths(r) == widths(rows[0]) && widths(r).len() == CHARACTERS.len()));
            assert!(rows.iter().all(|r| r.bytes().all(|b| matches!(b, b'#' | b'.' | b' '))));
        }
        let all: Vec<_> = glyphs().collect();
        assert_eq!((all.len(), all[1].as_str()), (36, "glyph 0 1 .#./##./.#./.#./.#./###"));
        assert!(all.iter().all(|l| l.len() < 256));
        let text: Vec<_> = ascii().collect();
        assert_eq!((text.len(), text[2].as_str(), text[4].as_str()), (24, "ascii 0 2  _ , _|,|_ ", "ascii 0 4    ,|_|,  |"));
        assert_eq!((text[12].as_str(), text[10].as_str()), ("ascii 1 0  ___ ,|   |,|   |,|   |,|___|", "ascii 0 .  , ,."));
    }
}
