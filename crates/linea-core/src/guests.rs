//! The guests of a song, as its title says them. YouTube Music writes that credit in the person's language
//! ("Levitating (part. DaBaby)", "(con DaBaby)", "（合作音乐人：DaBaby）"), and the lyrics' catalogs have it as "(feat. DaBaby)".
//! Without this one, a duet was looked for by its bare name, and got the lyrics of its version for one voice.

/// How the credit opens, lowercased, in YouTube Music's languages (`music/get_queue` asked in 31 of them, 2026-12-24).
/// "with" is not here: YouTube Music gives it only where the song's own title has it, and the catalogs then do too.
const OPENINGS: [&str; 22] = [
    "feat. ", "feat ", "ft. ", "ft ", "featuring ", "part. ", "com ", "con ", "avec ", "mit ", "met ", "med ", "cu ", "mukana ", "cùng với ",
    "合作音乐人：", "合作演出：", "بمشاركة ", "कलाकार. ", "ร่วมกับ ", "за участю виконавців ", "עם ",
];
/// The ones that name one guest or several in different words.
const GREEK_OPENINGS: [&str; 2] = ["συμμετέχει: ", "συμμετέχουν: "];
/// Hungarian says it after the names.
const CLOSING: &str = " részvételével";
/// "and" before the last guest, in the same languages.
const AND: [&str; 20] = [
    " & ", " e ", " y ", " et ", " und ", " en ", " i ", " и ", " ve ", " och ", " og ", " và ", " और ", " และ ", " і ", " a ", " ja ", " și ", " és ", " και ",
];
/// The openings that are a common word too: YouTube Music writes the credit's in small letters, and a title its own with a
/// capital ("Música (Com Amor)").
const COMMON_WORDS: [&str; 7] = ["com ", "con ", "avec ", "mit ", "met ", "med ", "cu "];
/// The artists with a comma in their name, small letters: it parts no two guests.
pub(crate) const WITH_A_COMMA: [&str; 3] = ["tyler, the creator", "earth, wind & fire", "crosby, stills & nash"];
/// The artists whose name is two that "and", or a comma, joins, and neither half of which is an artist of its own. Any other two
/// joined so are two artists ("Eminem & Rihanna"), or one and who plays with him ("Bob Marley & The Wailers").
pub(crate) const ONE_NAME: [&str; 40] = [
    "tyler, the creator", "earth, wind & fire", "crosby, stills & nash", "crosby, stills, nash & young", "emerson, lake & palmer", "peter, paul & mary",
    "peter, bjorn & john", "blood, sweat & tears", "simon & garfunkel", "belle & sebastian", "florence & the machine", "mumford & sons", "iron & wine",
    "of monsters & men", "echo & the bunnymen", "kool & the gang", "kc & the sunshine band", "hootie & the blowfish", "derek & the dominos", "hall & oates",
    "daryl hall & john oates", "brooks & dunn", "dan & shay", "she & him", "tegan & sara", "coheed & cambria", "above & beyond", "chase & status", "years & years",
    "zion & lennox", "chitãozinho & xororó", "zezé di camargo & luciano", "jorge & mateus", "henrique & juliano", "maiara & maraisa", "simone & simaria",
    "bruno & marrone", "victor & leo", "matheus & kauan", "zé neto & cristiano",
];
/// The openings the song's own title may have in English: there a lone "a" or "i" is a name's, unless it ends a list.
const ENGLISH: usize = 5;

/// `title` with its guests' credit as the catalogs write it ("(feat. A, B & C)"), and the guests. A title with no such
/// credit is given back as it is, with none.
pub(crate) fn plain_guests(title: &str) -> (String, Vec<String>) {
    // Arabic titles come with a mark of their direction.
    let title = title.trim_matches(|c: char| matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'));
    for (open, close) in [('(', ')'), ('[', ']'), ('（', '）')] {
        for (at, _) in title.match_indices(open) {
            let inside = &title[at + open.len_utf8()..];
            let Some(end) = inside.find(close) else { continue };
            let Some((names, english)) = guests_text(&inside[..end]) else { continue };
            let guests = split_guests(names, english);
            let Some((last, others)) = guests.split_last() else { continue };
            let list = if others.is_empty() { last.clone() } else { format!("{} & {last}", others.join(", ")) };
            let after = inside[end + close.len_utf8()..].trim();
            let song = format!("{} (feat. {list}) {after}", title[..at].trim());
            return (song.trim().to_string(), guests);
        }
    }
    (title.to_string(), Vec::new())
}

/// `artist` with the word that joins its last name as the catalogs write it: YouTube Music says "ROSÉ e Bruno Mars", they
/// say "ROSÉ & Bruno Mars". `None` without such a word. A duo may have it in its own name, so it is a second one to ask for.
pub(crate) fn plain_joiner(artist: &str) -> Option<String> {
    let joined = AND.iter().filter(|and| **and != " & ").chain(&[" ו-"]).filter_map(|and| artist.rsplit_once(and));
    joined.max_by_key(|(names, _)| names.len()).map(|(names, last)| format!("{} & {}", names.trim(), last.trim()))
}

/// The names in a credit's brackets, and whether it is written in English; `None` for any other text in brackets.
fn guests_text(inside: &str) -> Option<(&str, bool)> {
    let inside = inside.trim();
    if let Some(names) = inside.strip_suffix(CLOSING) {
        return Some((names, false));
    }
    let opening = |opening: &str| {
        let mut rest = inside.char_indices();
        // Letter by letter: a lowercased text may have another length.
        opening.chars().all(|wanted| rest.next().is_some_and(|(_, c)| c.to_lowercase().eq(wanted.to_lowercase()))).then(|| rest.as_str().trim())
    };
    let small = inside.starts_with(char::is_lowercase);
    let known = OPENINGS.iter().chain(&GREEK_OPENINGS).enumerate().filter(|(_, words)| small || !COMMON_WORDS.contains(words));
    known.filter_map(|(nth, words)| Some((opening(words)?, nth < ENGLISH))).find(|(names, _)| !names.is_empty())
}

fn split_guests(names: &str, english: bool) -> Vec<String> {
    // Same length in small letters: only ASCII changes.
    let small = names.to_ascii_lowercase();
    if let Some((at, whole)) = WITH_A_COMMA.iter().find_map(|name| Some((small.find(name)?, *name))) {
        let (before, after) = (&names[..at], &names[at + whole.len()..]);
        let mut guests = split_list(before, english);
        guests.push(names[at..at + whole.len()].to_string());
        guests.extend(split_list(after, english));
        return guests;
    }
    split_list(names.trim(), english)
}

/// The names of a list. Its spaces tell an "and" at either end: after a last comma, or beside a name taken out of it.
fn split_list(names: &str, english: bool) -> Vec<String> {
    let (firsts, end) = names.rsplit_once(',').map_or(("", names), |(firsts, end)| (firsts, end));
    let and = AND.iter().filter(|and| !english || !firsts.is_empty() || **and == " & ");
    let last = and.filter_map(|and| end.rsplit_once(and)).next().or_else(|| end.rsplit_once(" ו-"));
    let ends = match last {
        Some((one, other)) => vec![one, other],
        None => vec![end],
    };
    firsts.split(',').chain(ends).map(|name| name.trim().to_string()).filter(|name| !name.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::{plain_guests, plain_joiner};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_guest_is_told_in_every_language_of_youtube_music() {
        // `music/get_queue`'s own answers for one song, by language (2026-12-24).
        for title in [
            "Levitating (feat. DaBaby)", "Levitating (part. DaBaby)", "Levitating (com DaBaby)", "Levitating (con DaBaby)", "Levitating (avec DaBaby)",
            "Levitating (mit DaBaby)", "Levitating (met DaBaby)", "Levitating（feat. DaBaby）", "Levitating（合作音乐人：DaBaby）", "Levitating (合作演出：DaBaby)",
            "Levitating (med DaBaby)", "Levitating (cùng với DaBaby)", "\u{202b}Levitating (بمشاركة DaBaby)", "Levitating (कलाकार. DaBaby)",
            "Levitating (ร่วมกับ DaBaby)", "Levitating (за участю виконавців DaBaby)", "Levitating (mukana DaBaby)", "Levitating (cu DaBaby)",
            "Levitating (DaBaby részvételével)", "Levitating (συμμετέχει: DaBaby)", "Levitating (עם DaBaby)", "Levitating [Ft. DaBaby]",
        ] {
            assert_eq!(plain_guests(title), ("Levitating (feat. DaBaby)".into(), names(&["DaBaby"])), "{title}");
        }
    }

    #[test]
    fn a_list_of_guests_is_told_apart_whatever_the_language_says_and() {
        let guests = names(&["Justin Bieber", "Chance the Rapper", "Quavo"]);
        for (opening, and) in [
            ("feat.", " & "), ("part.", " e "), ("con", " y "), ("avec", " et "), ("mit", " & "), ("met", " en "), ("feat.", " i "), ("feat.", ", "), ("feat.", " и "),
            ("feat.", " ve "), ("med", " och "), ("cùng với", " và "), ("कलाकार.", " और "), ("ร่วมกับ", " และ "), ("за участю виконавців", " і "), ("feat.", " a "),
            ("med", " og "), ("mukana", " ja "), ("cu", " și "), ("συμμετέχουν:", " και "), ("עם", " ו-"),
        ] {
            let title = format!("No Brainer ({opening} Justin Bieber, Chance the Rapper{and}Quavo)");
            assert_eq!(plain_guests(&title), ("No Brainer (feat. Justin Bieber, Chance the Rapper & Quavo)".into(), guests.clone()), "{title}");
        }
        let title = "No Brainer (Justin Bieber, Chance the Rapper és Quavo részvételével)";
        assert_eq!(plain_guests(title).1, guests);
    }

    #[test]
    fn the_word_that_joins_the_artists_is_the_catalogs() {
        for artist in ["ROSÉ e Bruno Mars", "ROSÉ y Bruno Mars", "ROSÉ et Bruno Mars", "ROSÉ и Bruno Mars", "ROSÉ ו-Bruno Mars"] {
            assert_eq!(plain_joiner(artist).as_deref(), Some("ROSÉ & Bruno Mars"), "{artist}");
        }
        assert_eq!(plain_joiner("Anitta, J Balvin e MC Zaac").as_deref(), Some("Anitta, J Balvin & MC Zaac"));
        assert_eq!(plain_joiner("Shawn Mendes & Camila Cabello"), None);
        assert_eq!(plain_joiner("Beyoncé"), None);
    }

    #[test]
    fn what_is_no_credit_stays_as_it_is() {
        for title in ["expectations", "Hello (Live from Rehearsal)", "Song (with Ariana Grande)", "Компас (Remix)", "Amor (Contigo)", "Música (Com Amor)", "Canción (Con Orquesta)", "Lied (Mit dir)", "Partition (Part. )", "Open (feat. X"] {
            assert_eq!(plain_guests(title), (title.to_string(), vec![]), "{title}");
        }
        // One guest, whose name has the word that is "and" elsewhere.
        assert_eq!(plain_guests("Song (feat. Post i Malone)").1, names(&["Post i Malone"]));
        assert_eq!(plain_guests("Song (feat. Ana, Bia, & Caio)").1, names(&["Ana", "Bia", "Caio"]));
        // A name with a comma is one guest, alone or with others.
        assert_eq!(plain_guests("Song (part. Tyler, The Creator)"), ("Song (feat. Tyler, The Creator)".into(), names(&["Tyler, The Creator"])));
        let (song, guests) = plain_guests("Song (part. Ana, Tyler, The Creator e Bia)");
        assert_eq!((song.as_str(), guests), ("Song (feat. Ana, Tyler, The Creator & Bia)", names(&["Ana", "Tyler, The Creator", "Bia"])));
        assert_eq!(plain_guests("Song (com Ana e Tyler, The Creator)").1, names(&["Ana", "Tyler, The Creator"]));
        // What follows the credit is kept.
        assert_eq!(plain_guests("Song (part. Ana) (Ao Vivo)").0, "Song (feat. Ana) (Ao Vivo)");
    }
}
