//! Whether two names are of the same artist: the one owner of that. Titles have another rule ([`crate::text::names_overlap`]): two of a
//! song share most of their words, and two artists may ("The Weeknd" and "The Killers", "Lil Baby" and "Lil Durk").
use crate::text::{has_name, same_name, words};

/// What parts one name from the next in a credit.
const BETWEEN: [&str; 22] = [
    ",", ";", "/", "|", "×", "•", "·", "、", "，", "[", "]", "(", ")", "（", "）", " x ", " vs. ", " feat. ", " ft. ", " feat ", " ft ", " featuring ",
];
/// What joins two names, or the two halves of one ("Belle and Sebastian", "Florence + The Machine"): "and" and "with", in the
/// languages YouTube Music joins two names in.
const AND: [&str; 12] = ["&", "+", " and ", " with ", " et ", " und ", " en ", " ve ", " och ", " og ", " com ", " con "];
/// The ones of a letter: a capital one is a word of the name ("Men I Trust").
const SHORT_AND: [&str; 4] = [" e ", " y ", " i ", " и "];
/// The marks of the two kinds in a credit once parted.
const PARTS: char = '\n';
const JOINS: char = '\u{1}';
/// What a channel, or a video's title, adds to its artist's name.
const OF_A_CHANNEL: [&str; 14] = ["live", "official", "oficial", "music", "musica", "tv", "channel", "canal", "vevo", "topic", "band", "banda", "videos", "records"];
/// Of one letter ("O Rappa") there is none here: it is a letter of more names than an article ("O-Zone", "A").
const ARTICLES: [&str; 3] = ["the", "os", "as"];

/// Whether `left` and `right`, each an artist or several as a player, a channel or a catalog writes them, have an artist in
/// common. Names in two scripts say nothing of each other, and are not the same here. The names alone do not tell an artist
/// beside another ("Queen & David Bowie") from one with such a name ("Florence + The Machine"): the first of the two is taken
/// for an artist, and a lone word after it is not.
pub(crate) fn same_artist(left: &str, right: &str) -> bool {
    if same_name(left, right) {
        return true;
    }
    let (lefts, rights) = (credited(left), credited(right));
    let any = |names: &[Vec<String>], others: &[Vec<String>]| names.iter().any(|name| others.iter().any(|other| name.concat() == other.concat()));
    // A name of two words or more inside of the other, with nothing between them that tells where it ends.
    let within = |names: &[Vec<String>], whole: &str| names.iter().any(|name| name.len() > 1 && has_name(whole, &name.join(" ")));
    any(&lefts, &rights) || within(&lefts, right) || within(&rights, left)
}

/// Whether `credit` has a name that is none of `artists`, nor in the song's `title`: a guest nobody spoke of, and so another
/// version of the song (a remix, a cover with its singer). A name in a script none of the artists is written in says nothing: it
/// may be how one of them is written there ("IU" and "아이유").
pub(crate) fn credits_another(credit: &str, title: &str, artists: &[&str]) -> bool {
    if artists.iter().any(|artist| same_name(credit, artist)) {
        return false;
    }
    let is_known = |name: &str| {
        has_name(title, name) || artists.iter().any(|artist| same_artist(name, artist) || has_name(artist, name)) || !artists.iter().any(|artist| crate::text::comparable(name, artist))
    };
    // Of "Beatles, The" an article is nobody, nor is what only says whose channel it is.
    let is_name = |name: &&str| words(name).iter().any(|word| ![&OF_A_CHANNEL[..], &ARTICLES].concat().contains(&word.as_str()));
    parted(credit).split([PARTS, JOINS]).map(str::trim).filter(is_name).any(|name| !is_known(name))
}

/// `credit` in small letters, with a mark between its names. The names known to have a comma of their own stay whole.
fn parted(credit: &str) -> String {
    let joins = JOINS.to_string();
    let joined = SHORT_AND.iter().fold(credit.to_string(), |credit, and| credit.replace(and, &joins)).to_lowercase();
    let whole = crate::guests::WITH_A_COMMA.iter().fold(joined, |credit, name| credit.replace(name, &name.replace([',', '&'], "")));
    let parted = BETWEEN.iter().fold(whole, |credit, between| credit.replace(between, &PARTS.to_string()));
    AND.iter().fold(parted, |credit, and| credit.replace(and, &joins))
}

/// The one of a name's two writings ("GEM鄧紫棋", "IVE 아이브", "BTS (방탄소년단)") a catalog is asked for first: what is out of
/// brackets, in the script of the song when one of them is. Two names with something between them are two artists.
pub(crate) fn one_writing(artist: &str, song: &str) -> String {
    if glued(artist).is_some() {
        return artist.to_string();
    }
    let outside = crate::track_normalization::strip_all_parenthetical(artist);
    let outside = if outside.trim().is_empty() { artist } else { outside.trim() };
    let runs = crate::text::script_runs(outside);
    let one_name = runs.first().is_some_and(|first| first.ends_with(char::is_alphanumeric));
    match runs.iter().find(|run| crate::text::main_script(run) == crate::text::main_script(song)).or(runs.first()) {
        // Of three, it is one name with letters of both: "Official髭男dism".
        Some(run) if runs.len() == 2 && one_name => run.clone(),
        _ => outside.to_string(),
    }
}

/// The brackets of a name with a letter of the same script right beside them, which are a part of it ("f(x)", "(G)I-DLE"): what
/// is before them, in them and after.
fn glued(name: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = name.split_once('(')?;
    let (inside, after) = rest.split_once(')')?;
    let beside = |one: Option<char>, other: Option<char>| {
        one.zip(other).is_some_and(|(one, other)| one.is_alphanumeric() && other.is_alphanumeric() && crate::text::comparable(&one.to_string(), &other.to_string()))
    };
    (beside(before.chars().last(), inside.chars().next()) || beside(inside.chars().last(), after.chars().next())).then_some((before, inside, after))
}

/// The words of each name in a credit, without its article nor what only a channel's has; and of the whole.
fn credited(credit: &str) -> Vec<Vec<String>> {
    if let Some((before, inside, after)) = glued(credit) {
        // With what is in them, and without: never what is in them alone.
        return [format!("{before}{inside}{after}"), format!("{before}{after}")].iter().flat_map(|credit| credited(credit)).collect();
    }
    let mut names: Vec<Vec<String>> = Vec::new();
    let mut push = |name: Vec<String>| {
        // "Kenshi Yonezu 米津玄師", "GEM鄧紫棋": the same artist, twice.
        let scripts = name.chunk_by(|a, b| crate::text::comparable(a, b)).map(<[String]>::to_vec).collect::<Vec<_>>();
        let twice = scripts.len() == 2;
        if scripts.len() > 1 {
            names.extend(scripts.into_iter().map(plain).filter(|name| twice || name.concat().chars().count() > 1));
        }
        names.push(plain(name));
    };
    for part in parted(credit).split(PARTS) {
        for (nth, name) in part.split(JOINS).enumerate() {
            let name = words(name);
            // "Sebastian", "The Machine"; and "Queen Official" is somebody.
            if nth == 0 || name.iter().filter(|word| !is_article(word)).count() > 1 {
                push(name);
            }
        }
        push(words(&part.replace(JOINS, " ")));
    }
    push(words(credit));
    // Of "Beatles, The", an article alone is nobody.
    names.retain(|name| !name.is_empty() && !(name.len() == 1 && is_article(&name[0])));
    names.sort();
    names.dedup();
    names
}

fn is_article(word: &str) -> bool {
    ARTICLES.contains(&word)
}

fn plain(mut words: Vec<String>) -> Vec<String> {
    let of_a_channel = |word: &String| OF_A_CHANNEL.contains(&word.as_str());
    while words.len() > 1 && words.last().is_some_and(of_a_channel) && !(words.len() == 2 && is_article(&words[0])) {
        words.pop();
    }
    if words.iter().all(|word| is_article(word)) {
        return words; // "The The"
    }
    if words.len() > 1 && is_article(&words[0]) {
        words.remove(0);
    } else if words.len() > 1 && words.last().is_some_and(|last| last == "the") {
        words.pop(); // "Beatles, The"
    }
    words
}

#[cfg(test)]
mod tests {
    use super::{credits_another, one_writing, same_artist};

    #[test]
    fn two_artists_with_a_word_in_common_are_two() {
        for (left, right) in [
            ("The Weeknd", "The Killers"), ("Lil Baby", "Lil Durk"), ("MC Livinho", "MC Kevinho"), ("John Legend", "John Mayer"), ("Queen", "Queen Latifah"),
            ("Prince", "Prince Royce"), ("The Band", "The Band Perry"), ("Banda Eva", "Banda Uó"), ("DJ Snake", "DJ Khaled"), ("Ado", "Adele"),
            ("Nando & Beto", "Nando Reis"), ("Kings of Leon", "Kings of Convenience"), ("王海", "王月"), ("Mara Vale", ""),
        ] {
            assert!(!same_artist(left, right) && !same_artist(right, left), "{left} / {right}");
        }
    }

    #[test]
    fn an_artist_is_the_same_however_it_is_credited() {
        for (left, right) in [
            ("The Beatles", "Beatles, The"), ("The Beatles", "beatles"), ("Queen", "Queen & David Bowie"), ("Queen, David Bowie", "Queen"), ("Rammstein", "Rammstein Official"),
            ("Tyler, The Creator", "Tyler, The Creator"), ("ROSÉ e Bruno Mars", "Rosé, Bruno Mars"), ("Florence + The Machine", "Florence and the Machine"),
            ("Kenshi Yonezu  米津玄師", "米津玄師"), ("GEM鄧紫棋", "G.E.M. 邓紫棋"), ("Wiz Khalifa Charlie Puth", "Charlie Puth"), ("Tate Mc Rae", "Tate McRae"),
            ("Major Lazer Official", "Major Lazer, DJ Snake, MØ"), ("이지금 [IU Official]", "IU"), ("Fueled By Ramen and Panic! At The Disco", "Panic! At The Disco"),
            ("Eminem Music", "Eminem"), ("Vaundy LIVE", "Vaundy"), ("Henrique e Juliano", "Henrique & Juliano"), ("Jorge & Mateus Oficial", "Jorge & Mateus"),
        ] {
            assert!(same_artist(left, right) && same_artist(right, left), "{left} / {right}");
        }
    }

    #[test]
    fn names_in_two_scripts_are_not_told_to_be_the_same() {
        assert!(!same_artist("IU", "아이유"));
        assert!(!same_artist("Kino", "Кино"));
    }

    #[test]
    fn a_guest_nobody_spoke_of_is_told() {
        assert!(credits_another("Kanye West, Stromae", "Alors on danse", &["Stromae"]));
        assert!(credits_another("Ludovico Einaudi feat. Alessia Tondo", "Experience", &["Ludovico Einaudi"]));
        for (credit, known) in [
            ("Stromae", "Stromae"), ("Major Lazer, DJ Snake, MØ", "Major Lazer & DJ Snake feat. MØ"), ("Tyler, The Creator", "Tyler, The Creator"),
            ("Florence + The Machine", "Florence and the Machine"), ("IU, 아이유", "IU"), ("Queen", "Queen & David Bowie"),
        ] {
            assert!(!credits_another(credit, "", &[known]), "{credit} / {known}");
        }
    }

    #[test]
    fn a_name_in_two_scripts_is_asked_for_in_one() {
        for (artist, song, one) in [
            ("GEM鄧紫棋", "光年之外", "鄧紫棋"), ("IVE 아이브", "I AM", "IVE"), ("BTS (방탄소년단)", "봄날", "BTS"), ("陳奕迅 Eason Chan", "十年", "陳奕迅"),
            ("Mara Vale", "Glass", "Mara Vale"), ("(G)I-DLE", "Queencard", "(G)I-DLE"), ("Miyagi & Эндшпиль", "Glass", "Miyagi & Эндшпиль"), ("BTS / 방탄소년단", "봄날", "BTS / 방탄소년단"), ("Official髭男dism", "Pretender", "Official髭男dism"),
        ] {
            assert_eq!(one_writing(artist, song), one);
        }
    }

    /// Small letters may be longer or shorter than the capitals, and the two may even each other out.
    #[test]
    fn a_credit_is_parted_whatever_its_letters_are() {
        for (left, right) in [("İ&ẞ", "İ"), ("İrem & Ömer GROẞ", "Ömer GROẞ"), ("İrem Derici FEAT. Mustafa Ceceli", "Mustafa Ceceli"), ("İrem Derici FEAT. Mustafa Ceceli", "İrem Derici")] {
            assert!(same_artist(left, right) && same_artist(right, left), "{left} / {right}");
        }
    }

    #[test]
    fn a_part_of_an_artists_name_is_not_the_artist() {
        for (left, right) in [
            ("Men I Trust", "Of Monsters and Men"), ("Men I Trust", "The Men"), ("Men I Trust", "Trust"), ("Tyler, The Creator", "Creator"), ("Tyler, The Creator", "Tyler"),
            ("f(x)", "X"), ("Earth, Wind & Fire", "Earth"), ("Earth, Wind & Fire", "Fire"), ("Florence + The Machine", "The Machine"), ("Belle and Sebastian", "Sebastian"),
            ("O-Zone", "ZONE"), ("Simon & Garfunkel", "Garfunkel"),
        ] {
            assert!(!same_artist(left, right) && !same_artist(right, left), "{left} / {right}");
        }
    }

    /// Nothing in the names tells these from the artist beside another ("Queen & David Bowie"), or from an artist's channel
    /// ("Eminem Music"): they are taken for one, and the song's title has to be the same too.
    #[test]
    fn what_the_names_alone_cannot_tell() {
        assert!(same_artist("Roxy Music", "Roxy"));
        assert!(same_artist("Florence + The Machine", "Florence"));
    }

    #[test]
    fn a_short_name_is_a_name() {
        for (left, right) in [("ARASHI 嵐", "嵐"), ("Rain 비", "비"), ("V 뷔", "V"), ("V 뷔", "뷔"), ("A", "A & B"), ("The The", "The The Official"), ("f(x)", "f(x) 에프엑스"), ("(G)I-DLE", "(여자)아이들 (G)I-DLE")] {
            assert!(same_artist(left, right) && same_artist(right, left), "{left} / {right}");
        }
    }

    #[test]
    fn a_guest_is_told_whatever_the_script_of_the_title() {
        assert!(credits_another("DJ Fake", "夜に駆ける", &["YOASOBI"]));
        // It may be how the artist is written there: "아이유" is IU.
        assert!(!credits_another("別の歌手", "夜に駆ける", &["YOASOBI"]));
        assert!(!credits_another("아이유", "밤편지", &["IU"]));
        for (credit, known) in [("Beatles, The", "Beatles"), ("Rammstein (Official)", "Rammstein")] {
            assert!(!credits_another(credit, "Yesterday", &[known]), "{credit}");
        }
    }
}
