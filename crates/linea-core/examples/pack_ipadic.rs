//! Packs Lindera's IPADIC for the romanization (`src/lang/romanize/ja.rs`): `pack_ipadic <dir of its files> <out>`. Of each
//! word it keeps the class, the class under it and the reading, as it is spoken; words that have the same share them.
//! `scripts/dictionaries/make-ipadic.sh` runs it.

use std::collections::HashMap;
use std::error::Error;
use std::io::Write;
use std::path::Path;

use flate2::{Compression, GzBuilder};

fn number(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize
}

/// The reading, but は, へ and を as they sound where they are a particle, or part of a word that has one (こんにちは).
fn spoken(class: &str, reading: &str, pronunciation: &str) -> String {
    let same_length = reading.chars().count() == pronunciation.chars().count();
    let said = |at: usize| pronunciation.chars().nth(at).filter(|_| same_length);
    let one = |(at, kana): (usize, char)| match (kana, said(at)) {
        ('ハ', Some('ワ')) => 'ワ',
        ('ヘ', Some('エ')) => 'エ',
        ('ヲ', _) if class == "助詞" => 'オ',
        _ => kana,
    };
    reading.chars().enumerate().map(one).collect()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, out] = args.as_slice() else { return Err("usage: pack_ipadic <dir> <out>".into()) };
    let read = |name: &str| std::fs::read(Path::new(dir).join(name));
    let (index, words) = (read("dict.wordsidx")?, read("dict.words")?);
    let (mut new_index, mut new_words) = (Vec::with_capacity(index.len()), Vec::new());
    let mut kept: HashMap<String, u32> = HashMap::new();
    for entry in (0..index.len()).step_by(4) {
        let at = number(&index, entry);
        let fields = std::str::from_utf8(&words[at + 4..at + 4 + number(&words, at)])?.split('\0').collect::<Vec<_>>();
        let field = |at: usize| fields.get(at).copied().unwrap_or("*");
        let word = [field(0), field(1), &spoken(field(0), field(7), field(8))].join("\0");
        let place = match kept.get(&word) {
            Some(place) => *place,
            None => {
                let place = u32::try_from(new_words.len())?;
                new_words.extend(u32::try_from(word.len())?.to_le_bytes());
                new_words.extend(word.as_bytes());
                kept.insert(word, place);
                place
            }
        };
        new_index.extend(place.to_le_bytes());
    }
    // In the order `ja.rs` reads them. No date nor name inside: the same dictionary always makes the same file.
    let mut packed = GzBuilder::new().write(std::fs::File::create(out)?, Compression::best());
    let files = [read("metadata.json")?, read("char_def.bin")?, read("unk.bin")?, read("matrix.mtx")?, read("dict.trie")?, read("dict.valsidx")?, read("dict.vals")?, new_index, new_words];
    for file in &files {
        packed.write_all(&u32::try_from(file.len())?.to_le_bytes())?;
        packed.write_all(file)?;
    }
    packed.finish()?;
    println!("{} words, {} bytes unpacked", index.len() / 4, files.iter().map(|file| file.len() + 4).sum::<usize>());
    Ok(())
}
