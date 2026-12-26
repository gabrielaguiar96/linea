//! Whether two names are of the same artist: the one owner of that. Titles have another rule ([`crate::text::names_overlap`]): two of a
//! song share most of their words, and two artists may ("The Weeknd" and "The Killers", "Lil Baby" and "Lil Durk").
use crate::text::{has_name, same_name, words};

/// What parts one name from the next in a credit. A name may have one of them itself ("Tyler, The Creator"): the whole is
/// compared too.
const BETWEEN: [&str; 24] = [
    ",", ";", "/", "&", "+", "|", "×", "•", "·", "、", "，", "[", "]", "(", ")", "（", "）", " x ", " vs. ", " feat. ", " ft. ", " feat ", " ft ", " featuring ",
];
/// "and" and "with", in the languages YouTube Music joins two names in.
const AND: [&str; 14] = [" and ", " with ", " e ", " y ", " et ", " und ", " en ", " i ", " и ", " ve ", " och ", " og ", " com ", " con "];
/// What a channel, or a video's title, adds to its artist's name.
const OF_A_CHANNEL: [&str; 14] = ["live", "official", "oficial", "music", "musica", "tv", "channel", "canal", "vevo", "topic", "band", "banda", "videos", "records"];
const ARTICLES: [&str; 5] = ["the", "a", "o", "os", "as"];

/// Whether `left` and `right`, each an artist or several as a player, a channel or a catalog writes them, have an artist in
/// common. Names in two scripts say nothing of each other, and are not the same here.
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

/// Whether `credit` has a name that is none of `known`: a guest nobody spoke of, and so another version of the song (a remix, a
/// cover with its singer). A name in a script none of `known` is in says nothing.
pub(crate) fn credits_another(credit: &str, known: &[&str]) -> bool {
    if known.iter().any(|known| same_name(credit, known)) {
        return false;
    }
    let is_known = |name: &str| known.iter().any(|known| same_artist(name, known) || has_name(known, name) || !crate::text::comparable(name, known));
    parted(credit).split('\n').map(str::trim).filter(|name| !plain(words(name)).is_empty()).any(|name| !is_known(name))
}

/// `credit` with a line for each name.
fn parted(credit: &str) -> String {
    BETWEEN.iter().chain(&AND).fold(credit.to_string(), |credit, between| replace_any_case(&credit, between))
}

/// The one of a name's two writings ("GEM鄧紫棋", "IVE 아이브", "BTS (방탄소년단)") a catalog is asked for: what is out of brackets,
/// in the script of the song when one of them is.
pub(crate) fn one_writing(artist: &str, song: &str) -> String {
    let outside = crate::track_normalization::strip_all_parenthetical(artist);
    let outside = if outside.trim().is_empty() { artist } else { outside.trim() };
    let runs = crate::text::script_runs(outside);
    match runs.iter().find(|run| crate::text::main_script(run) == crate::text::main_script(song)).or(runs.first()) {
        // Of three, it is one name with letters of both: "Official髭男dism".
        Some(run) if runs.len() == 2 => run.clone(),
        _ => outside.to_string(),
    }
}

/// The words of each name in a credit, without its article nor what only a channel's has; and of the whole.
fn credited(credit: &str) -> Vec<Vec<String>> {
    let parted = parted(credit);
    let mut names: Vec<Vec<String>> = Vec::new();
    for part in parted.split('\n').chain([credit]) {
        let words = plain(words(part));
        // "Kenshi Yonezu 米津玄師", "GEM鄧紫棋": the same artist, twice.
        let scripts = words.chunk_by(|a, b| crate::text::comparable(a, b)).map(<[String]>::to_vec).collect::<Vec<_>>();
        if scripts.len() > 1 {
            names.extend(scripts.into_iter().filter(|name| name.concat().chars().count() > 1));
        }
        names.push(words);
    }
    // Of "Beatles, The", an article alone is nobody.
    names.retain(|name| !name.is_empty() && !(name.len() == 1 && ARTICLES.contains(&name[0].as_str())));
    names.sort();
    names.dedup();
    names
}

fn plain(mut words: Vec<String>) -> Vec<String> {
    let article = |word: &String| ARTICLES.contains(&word.as_str());
    let of_a_channel = |word: &String| OF_A_CHANNEL.contains(&word.as_str());
    while words.len() > 1 && words.last().is_some_and(of_a_channel) && !(words.len() == 2 && article(&words[0])) {
        words.pop();
    }
    if words.len() > 1 && article(&words[0]) {
        words.remove(0);
    } else if words.len() > 1 && words.last().is_some_and(|last| last == "the") {
        words.pop(); // "Beatles, The"
    }
    words
}

/// `text` with a new line in the place of each `what`, in small letters or not.
fn replace_any_case(text: &str, what: &str) -> String {
    let small = text.to_lowercase();
    // A letter whose small one has another length would move the places: then as it is written.
    if small.len() != text.len() {
        return text.replace(what, "\n");
    }
    let mut parted = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in small.match_indices(what) {
        parted.push_str(&text[from..at]);
        parted.push('\n');
        from = at + what.len();
    }
    parted.push_str(&text[from..]);
    parted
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
        assert!(credits_another("Kanye West, Stromae", &["Stromae", "Alors on danse"]));
        assert!(credits_another("Ludovico Einaudi feat. Alessia Tondo", &["Ludovico Einaudi"]));
        for (credit, known) in [
            ("Stromae", "Stromae"), ("Major Lazer, DJ Snake, MØ", "Major Lazer & DJ Snake feat. MØ"), ("Tyler, The Creator", "Tyler, The Creator"),
            ("Florence + The Machine", "Florence and the Machine"), ("IU, 아이유", "IU"), ("Queen", "Queen & David Bowie"),
        ] {
            assert!(!credits_another(credit, &[known]), "{credit} / {known}");
        }
    }

    #[test]
    fn a_name_in_two_scripts_is_asked_for_in_one() {
        for (artist, song, one) in [
            ("GEM鄧紫棋", "光年之外", "鄧紫棋"), ("IVE 아이브", "I AM", "IVE"), ("BTS (방탄소년단)", "봄날", "BTS"), ("陳奕迅 Eason Chan", "十年", "陳奕迅"),
            ("Mara Vale", "Glass", "Mara Vale"), ("(G)I-DLE", "Queencard", "I-DLE"), ("Official髭男dism", "Pretender", "Official髭男dism"),
        ] {
            assert_eq!(one_writing(artist, song), one);
        }
    }
}
