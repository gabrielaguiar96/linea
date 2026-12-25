//! How the lyrics in a file read: `romanize <file>`, a line of lyrics on each. Prints every line with its reading under it,
//! and on stderr the language and how long it took, the dictionaries' first use apart.

use std::error::Error;
use std::time::Instant;

use linea_core::lang::{language_of, romanize::romanize_line};

fn main() -> Result<(), Box<dyn Error>> {
    let file = std::env::args().nth(1).ok_or("usage: romanize <file>")?;
    let text = std::fs::read_to_string(file)?;
    let lines: Vec<&str> = text.lines().collect();
    let language = language_of(&lines);
    let all = || lines.iter().map(|line| romanize_line(language, line)).collect::<Vec<_>>();
    let (first, readings) = (Instant::now(), all());
    let first = first.elapsed();
    let again = Instant::now();
    all();
    eprintln!("{language:?}, {} lines: {first:.1?} the first time, {:.1?} after", lines.len(), again.elapsed());
    for (line, reading) in lines.iter().zip(readings) {
        println!("{line}\n    {}", reading.unwrap_or_default());
    }
    Ok(())
}
