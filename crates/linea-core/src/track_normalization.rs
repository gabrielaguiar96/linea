// Origem: lyric-overlay-plus 360b4df9:src-tauri/src/track_normalization.rs
//! Canonical track and artist normalization for YouTube-derived track
//! metadata. Used by both the LRCLIB lyrics lookup pipeline
//! (`crate::lyrics::lrclib`) and the MusicBrainz/Cover Art Archive artwork
//! lookup pipeline (`crate::artwork`).
//!
//! The two pipelines were originally implemented with separate copies of
//! these helpers; the artwork copy had drifted into a subset (fewer noise
//! labels, no event-suffix handling, no Mc-splitting in artist names).
//! This module is the single source of truth so that the same track
//! metadata normalizes identically regardless of which pipeline looks
//! it up — preventing the artwork and lyrics caches from missing
//! the same track under different keys.

pub(crate) fn clean_youtube_title(title: &str) -> String {
    let without_noise = BRACKETS.iter().fold(title.to_string(), |title, (open, close)| remove_video_noise_segments(&title, *open, *close));
    let without_youtube_suffix = strip_youtube_suffix(&without_noise);
    let without_event_suffix = strip_video_event_suffix(&without_youtube_suffix);
    let without_live_session = strip_live_session_suffix(&without_event_suffix);
    let without_bare_labels = strip_bare_event_labels(&without_live_session);
    let without_hashtags = strip_hashtags(&without_bare_labels);

    without_hashtags
        .trim()
        .trim_matches(['-', '–', '—'])
        .trim()
        .to_string()
}

/// A title without the hashtags at its end ("Artist - Song - #AWord #Another"); a song may have one for a name ("Artist - #aWord").
fn strip_hashtags(title: &str) -> &str {
    let mut kept = title.trim();
    while let Some((before, last)) = kept.rsplit_once(' ').filter(|(_, last)| last.len() > 1 && last.starts_with('#')) {
        let song = before.trim().trim_end_matches(['-', '–', '—', '|']).trim_end();
        let is_the_name = song.len() < before.trim().len() && at_dash(song).is_none();
        if is_the_name || song.is_empty() || last[1..].starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        kept = song;
    }
    kept
}

/// Strip live-session / live-TV suffixes that pollute the canonical song title
/// for lyrics & artwork lookup (e.g. BBC "<song> in the Live Lounge",
/// "<song> Live on <show>", "<song> Live at <venue>"). A live rendition shares
/// the studio lyrics, and timing comes from ASR/captions, so reducing to the
/// canonical song title maximizes lyric coverage. Conservative: only explicit
/// session phrasings, and never reduces the title to empty.
fn strip_live_session_suffix(title: &str) -> String {
    // to_ascii_lowercase is byte-length preserving, so byte offsets map 1:1 onto `title`.
    let lower = title.to_ascii_lowercase();
    for marker in [
        " in the live lounge",
        " live on ",
        " live at ",
        " live from ",
    ] {
        if let Some(pos) = lower.rfind(marker) {
            let cut = title[..pos].trim();
            if !cut.is_empty() {
                return cut.to_string();
            }
        }
    }
    title.to_string()
}

/// Remove known event/noise labels that appear at the end of a title
/// without being wrapped in parentheses or brackets (e.g., "WORLD PREMIERE",
/// "Official Audio", "Live Performance"). Uses the same label set as
/// `is_video_noise_label`.
fn strip_bare_event_labels(title: &str) -> String {
    let trimmed = title.trim();
    let lower = trimmed.to_ascii_lowercase();

    for label in [
        "world premiere",
        "premiere",
        "official audio",
        "official lyric video",
        "official music video",
        "official video",
        "lyrics video",
        "lyric video",
        "lyric visualiser",
        "lyric visualizer",
        "music video",
        "visualiser",
        "visualizer",
        "official mv",
        "audio",
        "lyrics",
        "youtube",
        "mv",
        "m/v",
    ] {
        if let Some(rest) = lower.strip_suffix(label) {
            // A title that is only the label is the song's name.
            if rest.ends_with(|c: char| !c.is_alphanumeric()) && rest.contains(char::is_alphanumeric) {
                return trimmed[..trimmed.len() - label.len()].trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

/// The brackets a title may have a part of it in, half-width and full-width.
pub(crate) const BRACKETS: [(char, char); 5] = [('(', ')'), ('[', ']'), ('（', '）'), ('［', '］'), ('【', '】')];

/// A title without its parts in brackets, and those parts. A bracket that never closes stays where it is.
pub(crate) fn split_brackets(title: &str) -> (String, Vec<String>) {
    let (mut outside, mut inside) = (String::new(), Vec::new());
    let mut rest = title;
    while let Some((at, (open, close))) = rest.char_indices().find_map(|(at, ch)| Some((at, *BRACKETS.iter().find(|(open, _)| *open == ch)?))) {
        let content = &rest[at + open.len_utf8()..];
        let Some(end) = content.find(close) else { break };
        outside.push_str(&rest[..at]);
        inside.push(content[..end].trim().to_string());
        rest = &content[end + close.len_utf8()..];
    }
    outside.push_str(rest);
    (outside.trim().trim_matches(['-', '–', '—']).trim().to_string(), inside)
}

pub(crate) fn strip_all_parenthetical(title: &str) -> String {
    split_brackets(title).0
}

/// Whether two titles name the same song, whatever else each says of it: as they are, without one of its `artists` before or
/// after them, without which recording it is, or without what is in brackets; and what one has in brackets may be the other's
/// whole name ("밤편지 (Through the Night)"). Two songs of an artist with the same words after a dash ("- Remastered 2011",
/// "- movie ver.") are two songs.
pub(crate) fn same_title(left: &str, right: &str, artists: &[&str]) -> bool {
    // The names a title may go by, and what it has in brackets.
    let forms = |title: &str| {
        let cleaned = crate::types::strip_parenthetical_feature(&clean_youtube_title(title));
        let song = song_of(&cleaned, artists).to_string();
        let studio = unquoted(&song).or_else(|| without_recording(&song)).map(String::from);
        let (outside, mut inside) = split_brackets(studio.as_deref().unwrap_or(&song));
        // Another name is in another script. In the same one it is a word on the recording, a year, or anything else.
        inside.retain(|name| !crate::text::comparable(name, &outside) && crate::text::main_script(name).is_some() && !says_a_recording(name));
        // The same name in two scripts, with no brackets: "光年之外 LIGHT YEARS AWAY".
        inside.extend(Some(crate::text::script_runs(&outside)).filter(|runs| runs.len() > 1).into_iter().flatten());
        let names: Vec<String> = [Some(cleaned), Some(song), studio, Some(outside)].into_iter().flatten().filter(|name| !name.is_empty()).collect();
        (names, inside)
    };
    let ((left, left_inside), (right, right_inside)) = (forms(left), forms(right));
    let any = |names: &[String], others: &[String]| names.iter().any(|name| others.iter().any(|other| crate::text::same_name(name, other)));
    any(&left, &right) || any(&left, &right_inside) || any(&left_inside, &right)
}

/// A title that also has one of `artists` beside its song, parted: the artist as the title writes it, and the song. The song is
/// after it ("Artist - Song", "Artist 'Song' MV", "Artist《Song》"), or before it ("Song - Artist", "Song / Artist"), and then
/// `last` is true.
struct Beside<'a> {
    artist: &'a str,
    song: &'a str,
    last: bool,
}

fn beside<'a>(title: &'a str, artists: &[&str]) -> Option<Beside<'a>> {
    let is_artist = |name: &str| artists.iter().any(|artist| crate::artist::same_artist(&strip_vevo_suffix(name), &strip_vevo_suffix(artist)));
    let before = quoted(title).into_iter().chain(at_dash(title)).find(|(first, _)| is_artist(first));
    let found = match before {
        Some((artist, song)) => Beside { artist, song, last: false },
        None => {
            // The last of them all: "Artist - Song / Channel". In brackets it is no artist beside the song ("Maneater (Live Aid 1985)"),
            // but for who sings a cover.
            let is_last = |last: &str| is_artist(&strip_all_parenthetical(last)) || is_artist(last) && crate::text::words(last).iter().any(|word| word == "cover");
            let (song, artist) = LAST.iter().filter_map(|dash| title.rsplit_once(dash)).max_by_key(|(song, _)| song.len()).filter(|(_, last)| is_last(last))?;
            Beside { artist, song, last: true }
        }
    };
    Some(Beside { artist: found.artist.trim(), song: found.song.trim(), ..found }).filter(|found| !found.song.is_empty())
}

/// The song a cleaned title names, for who has one of `artists`: without any of them beside it, and as it came when none is. The
/// one owner of what a title's dash means once the artist is known.
pub(crate) fn song_of<'a>(title: &'a str, artists: &[&str]) -> &'a str {
    let mut song = title;
    while let Some(found) = beside(song, artists) {
        song = found.song;
    }
    song
}

/// What a cleaned title is, by the artist it came with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading<'a> {
    /// The song's name, and the artist as the title writes it when it does.
    Song { song: &'a str, artist: Option<&'a str> },
    /// Two parts, and none is the artist's: the title of somebody's channel ("Artist - Song"), or a name that has both ("Song -
    /// from the film", "Re: Song"). `likely` says it is the first.
    Either { artist: &'a str, song: &'a str, likely: bool },
}

pub(crate) fn read_title<'a>(title: &'a str, artist: &str) -> Reading<'a> {
    let (mut song, mut named, mut ends) = (title, None, false);
    while let Some(found) = beside(song, &[artist]) {
        (song, named, ends) = (found.song, Some(found.artist), found.last);
    }
    match two_parts(song, artist.trim().is_empty()) {
        // "Artist - Song - subtitle" is all told; "Artist - Song / Channel" is not yet.
        Some((first, rest, likely)) if named.is_none() || ends => match read_title_after(rest, artist) {
            // "Channel - Artist - Song"
            Some(found) => found,
            None => Reading::Either { artist: first.trim(), song: rest.trim(), likely },
        },
        _ => Reading::Song { song, artist: named },
    }
}

/// The two parts of a title that may be an artist and a song, and whether they likely are. With an artist who is none of the two, a
/// colon and 【】 are in more names than between an artist and a song, "Song - Somebody's Remix" is one's too, and a hyphen with no
/// spaces around it is a name's ("The Star-Spangled Banner").
fn two_parts(song: &str, nobody: bool) -> Option<(&str, &str, bool)> {
    let whole = |(first, rest, likely): (&str, &str, bool)| (!first.trim().is_empty() && !rest.trim().is_empty()).then_some(()).map(|()| likely);
    let quoted = quoted(song).map(|(first, rest)| (first, rest, nobody || !song.contains('【')));
    let parts = quoted.or_else(|| {
        let (first, rest) = split_artist_title_parts(song)?;
        let after = song.strip_prefix(first)?;
        let hyphen = after.starts_with('-');
        (nobody || !hyphen).then(|| (first, rest, nobody || !after.starts_with(':') && !says_a_recording(rest)))
    });
    parts.filter(|parts| whole(*parts).is_some())
}

fn read_title_after<'a>(rest: &'a str, artist: &str) -> Option<Reading<'a>> {
    let named = beside(rest, &[artist])?.artist;
    Some(Reading::Song { song: song_of(rest, &[artist]), artist: Some(named) })
}

/// The marks a song's name comes between after its artist, as Korean, Japanese and Chinese channels write it.
const QUOTES: [(char, char); 9] = [('\'', '\''), ('"', '"'), ('‘', '’'), ('“', '”'), ('「', '」'), ('『', '』'), ('《', '》'), ('〈', '〉'), ('【', '】')];

/// What is before a name in [`QUOTES`], and the name: "NewJeans 'Super Shy' Official MV". `None` when nothing is before it, or a
/// dash is out of it: that parts the title ("Nat 'King' Cole - Smile").
fn quoted(title: &str) -> Option<(&str, &str)> {
    let has_dash = |text: &str| DASHES.iter().any(|dash| text.contains(dash));
    title.char_indices().find_map(|(at, ch)| {
        let (open, close) = QUOTES.iter().find(|(open, _)| *open == ch)?;
        let (before, inside) = (&title[..at], &title[at + open.len_utf8()..]);
        // An apostrophe is one of these too: alone, a mark is between a space and a letter, and between a letter and a space.
        let alone = !matches!(ch, '\'' | '"' | '‘' | '“');
        let opens = alone || before.ends_with(|c: char| !c.is_alphanumeric()) && !inside.starts_with(' ');
        let end = inside.match_indices(*close).map(|(end, _)| end).find(|end| alone || !inside[end + close.len_utf8()..].starts_with(char::is_alphanumeric))?;
        let after = &inside[end + close.len_utf8()..];
        (opens && !before.trim().is_empty() && !inside[..end].trim().is_empty() && !has_dash(before) && !has_dash(after)).then(|| (before.trim(), inside[..end].trim()))
    })
}

/// A title without the recording it says it is, after a dash as Spotify writes it ("Song - Remastered 2011", "Song - Live at the
/// Hall") or with none ("Song 1999 Live Video"): `None` when it says none.
pub(crate) fn without_recording(title: &str) -> Option<&str> {
    let after_a_dash = DASHES.iter().filter_map(|dash| title.rsplit_once(dash)).max_by_key(|(song, _)| song.len());
    let song = match after_a_dash.filter(|(_, recording)| says_a_recording(recording)) {
        Some((song, _)) => song,
        None => title.match_indices(' ').map(|(at, _)| title.split_at(at)).find(|(_, rest)| is_a_live_label(rest))?.0,
    };
    Some(song.trim()).filter(|song| !song.is_empty())
}

/// Whether the end of a title, with nothing to part it from the song, says only that it is live, or remastered, and the year: two
/// words or more ("1999 Live Video", "Remastered 2011"). "Long Live" is a song, and so may be anything with a place ("We Live in Time").
fn is_a_live_label(end: &str) -> bool {
    let words = crate::text::words(end);
    let is_a_year = |word: &str| word.len() == 4 && (word.starts_with("19") || word.starts_with("20")) && word.bytes().all(|b| b.is_ascii_digit());
    !end.contains(|c| BRACKETS.iter().any(|(open, _)| *open == c))
        && words.len() > 1
        && words.iter().all(|word| RECORDINGS.contains(&word.as_str()) || ["ao", "en", "video"].contains(&word.as_str()) || is_a_year(word))
        && words.iter().any(|word| ["live", "vivo", "remaster", "remastered"].contains(&word.as_str()))
}

/// Whether what comes after a title's dash says which recording of the song it is, and maybe whose ("Skrillex Remix"), or where
/// it is from (`From "Frozen"`).
fn says_a_recording(label: &str) -> bool {
    let words = crate::text::words(&strip_all_parenthetical(label));
    let from_a_film = label.trim().to_lowercase().strip_prefix("from ").is_some_and(|film| QUOTES.iter().any(|(open, _)| film.starts_with(*open)));
    is_only_a_recording(label) || is_tempo(label) || from_a_film || words.last().is_some_and(|last| RECORDINGS.contains(&last.as_str())) || in_portuguese(&words)
}

/// Whether it says nothing else: "Remastered 2011", "2004 Remaster", "Live at the Hall". "Levels Remix" may be a song's name.
fn is_only_a_recording(label: &str) -> bool {
    const WITH: [&str; 12] = ["up", "radio", "single", "album", "original", "extended", "the", "studio", "video", "digital", "bonus", "track"];
    let words = crate::text::words(&strip_all_parenthetical(label));
    let is_one = |word: &String| RECORDINGS.contains(&word.as_str());
    let is_with = |word: &String| WITH.contains(&word.as_str()) || word.bytes().all(|b| b.is_ascii_digit());
    match words.first().map(String::as_str) {
        None => false,
        Some("live" | "recorded") if words.get(1).is_some_and(|word| ["at", "from", "in", "on"].contains(&word.as_str())) => true,
        _ if in_portuguese(&words) => true,
        _ => words.iter().any(is_one) && words.iter().all(|word| is_one(word) || is_with(word)),
    }
}

const RECORDINGS: [&str; 27] = [
    "remaster", "remastered", "remasterizado", "remasterizada", "mono", "stereo", "live", "acoustic", "acustico", "demo", "unplugged", "instrumental",
    "sped", "slowed", "nightcore", "remix", "edit", "mix", "version", "versao", "ver", "vivo", "edition", "session", "sessions", "take", "mv",
];

/// "Ao Vivo", "En Vivo", wherever and whenever it says it was.
fn in_portuguese(words: &[String]) -> bool {
    words.windows(2).any(|pair| ["ao", "en"].contains(&pair[0].as_str()) && pair[1] == "vivo")
}

/// Whether a label says only how fast the song is played.
fn is_tempo(label: &str) -> bool {
    const TEMPO: [&str; 8] = ["sped", "speed", "slowed", "reverb", "nightcore", "daycore", "8d", "tiktok"];
    const WITH: [&str; 8] = ["up", "down", "and", "version", "ver", "audio", "lyrics", "lyric"];
    let words = crate::text::words(label);
    words.iter().any(|word| TEMPO.contains(&word.as_str())) && words.iter().all(|word| TEMPO.contains(&word.as_str()) || WITH.contains(&word.as_str()))
}

/// Whether the title says that nothing is sung in this recording: "Song - Instrumental", "Song (Official Inst. Ver.)", "Song
/// instrumental". A song may be called "Instrumental", or "Instrumental Love": the word ends the title or its label, or has only what
/// describes a recording after it, or who plays it.
pub(crate) fn says_instrumental(title: &str, artist: &str) -> bool {
    const WITH_IT: [&str; 6] = ["track", "karaoke", "beat", "cover", "piano", "guitar"];
    const WHO_PLAYS: [&str; 5] = ["by", "with", "feat", "ft", "from"];
    let title = strip_youtube_suffix(title);
    let song = song_of(&title, &[artist]);
    let (outside, mut labels) = split_brackets(song);
    labels.retain(|_| !outside.is_empty());
    let parted = LAST.iter().fold(song.to_string(), |song, dash| song.replace(dash, "\n"));
    labels.extend(parted.split('\n').skip(1).map(str::to_string));
    let describes = |word: &String| RECORDINGS.contains(&word.as_str()) || WITH_IT.contains(&word.as_str()) || is_upload_word(word) || word.bytes().all(|b| b.is_ascii_digit());
    // Where the word is, with nothing but that after it.
    let says = |words: &[String], short: bool| {
        words.iter().enumerate().any(|(at, word)| {
            let after = &words[at + 1..];
            (["instrumental", "instrumentals"].contains(&word.as_str()) || short && word == "inst") && (after.iter().all(describes) || after.first().is_some_and(|next| WHO_PLAYS.contains(&next.as_str())))
        })
    };
    let words = crate::text::words(&strip_all_parenthetical(parted.split('\n').next().unwrap_or_default()));
    words.len() > 1 && says(&words[1..], false) || labels.iter().any(|label| says(&crate::text::words(label), true))
}

/// A title without what only says how fast it is played ("(Sped Up)", "[slowed + reverb]", "| slowed down + lyrics"): its words are
/// the song's own.
pub(crate) fn without_tempo(title: &str) -> Option<String> {
    let mut without = title.rsplit_once(" | ").filter(|(_, label)| is_tempo(label)).map_or(title, |(song, _)| song).to_string();
    for label in split_brackets(&without).1.into_iter().filter(|label| is_tempo(label)) {
        without = BRACKETS.iter().fold(without, |title, (open, close)| title.replace(&format!("{open}{label}{close}"), " "));
    }
    let without = without.split_whitespace().collect::<Vec<_>>().join(" ");
    (without != title && !without.is_empty()).then_some(without)
}

/// The name a title puts in quotes, whatever comes after it (`"Song" - 1974`): `None` when it does not begin with one.
pub(crate) fn unquoted(title: &str) -> Option<&str> {
    let (open, close) = QUOTES.iter().find(|(open, _)| title.starts_with(*open))?;
    let inside = &title[open.len_utf8()..];
    let end = inside.match_indices(*close).map(|(end, _)| end).find(|end| !inside[end + close.len_utf8()..].starts_with(char::is_alphanumeric))?;
    Some(inside[..end].trim()).filter(|name| !name.is_empty())
}

pub(crate) fn remove_video_noise_segments(title: &str, opener: char, closer: char) -> String {
    remove_segments(title, opener, closer, is_video_noise_label)
}

/// A title without the parts between `opener` and `closer` that are `noise`.
pub(crate) fn remove_segments(title: &str, opener: char, closer: char, noise: fn(&str) -> bool) -> String {
    let mut output = String::new();
    let mut rest = title;

    while let Some(open_index) = rest.find(opener) {
        let content_start = open_index + opener.len_utf8();
        let Some(close_relative) = rest[content_start..].find(closer) else {
            break;
        };
        let close_index = content_start + close_relative;
        let label = &rest[content_start..close_index];

        if noise(label) {
            output.push_str(&rest[..open_index]);
            rest = &rest[close_index + closer.len_utf8()..];
        } else {
            output.push_str(&rest[..content_start]);
            rest = &rest[content_start..];
        }
    }

    output.push_str(rest);
    output
}

pub(crate) fn strip_youtube_suffix(title: &str) -> String {
    let trimmed = title.trim();
    let lower = trimmed.to_ascii_lowercase();

    lower
        .strip_suffix(" - youtube")
        .map(|suffix_stripped| trimmed[..suffix_stripped.len()].to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

pub(crate) fn normalize_noise_label(label: &str) -> String {
    let normalized = crate::text::words(label).join(" ");
    normalized
        .strip_prefix("official ")
        .unwrap_or(&normalized)
        .to_string()
}

/// Whether a title's part in brackets says only what the upload is ("Official Music Video", "Lyric-Video", "Áudio Oficial"),
/// for the lyrics and the covers alike: every word of it is one an upload is described with, and one of them is enough alone.
pub(crate) fn is_upload_label(label: &str) -> bool {
    let words = crate::text::words(label);
    words.iter().any(|word| ENOUGH.contains(&word.as_str())) && words.iter().all(|word| is_upload_word(word))
}

/// Whether a title's part in brackets says only that it is the song's official clip ("Official Music Video", "Clipe Oficial",
/// "Official M/V"): not that it is a lyric video, a visualizer, live, nor anything else of the recording.
pub(crate) fn is_clip_label(label: &str) -> bool {
    const CLIP: [&str; 19] = [
        "official", "oficial", "music", "musical", "video", "videoclip", "videoclipe", "clip", "clipe", "mv", "m", "v", "hd", "hq", "4k", "uhd", "官方", "뮤직비디오", "клип",
    ];
    const ENOUGH: [&str; 11] = ["official", "oficial", "video", "videoclip", "videoclipe", "clip", "clipe", "mv", "官方", "뮤직비디오", "клип"];
    let words = crate::text::words(label);
    let says = words.iter().any(|word| ENOUGH.contains(&word.as_str())) || words == ["m", "v"];
    says && words.iter().all(|word| CLIP.contains(&word.as_str()))
}

const ENOUGH: [&str; 20] = [
    "official", "oficial", "video", "audio", "visualizer", "visualiser", "visualizador", "videoclip", "videoclipe", "lyrics", "lyricvideo",
    "lyricsvideo", "mv", "youtube", "歌詞", "歌词", "歌詞付き", "歌詞版", "歌词版", "가사",
];

/// A word an upload is described with.
fn is_upload_word(word: &str) -> bool {
    const WITH_THEM: [&str; 15] = ["music", "musical", "lyric", "letra", "clip", "clipe", "com", "con", "with", "hd", "hq", "4k", "uhd", "full", "original"];
    ENOUGH.contains(&word) || WITH_THEM.contains(&word)
}

pub(crate) fn is_video_noise_label(label: &str) -> bool {
    let normalized = normalize_noise_label(label);

    is_upload_label(label) || matches!(
        normalized.as_str(),
        "m v"
            | "官方 mv"
            | "뮤직비디오"
            | "клип"
            // Folded: "официальный клип".
            | "официальныи клип"
            | "официальное видео"
    ) || normalized.contains("amazon music")
        || normalized.contains("songline")
        || normalized.contains("live from")
        || normalized.contains("live performance")
        || normalized.contains("performance")
        || normalized.contains("remaster")
        || normalized.contains("legendado")
        || normalized.contains("legendada")
        || normalized.contains("tradu")
        || normalized.contains("premiere")
        || normalized.contains("visualizer")
        || normalized.contains("visualiser")
        || normalized.contains("visualizador")
        || is_video_credit_noise_label(&normalized)
}

pub(crate) fn is_video_credit_noise_label(normalized: &str) -> bool {
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();

    tokens.len() >= 3
        && tokens.len() <= 6
        && (tokens.contains(&"by")
            || normalized.starts_with("prod by ")
            || normalized.starts_with("produced by ")
            || normalized.starts_with("directed by "))
}

pub(crate) fn is_video_event_suffix(label: &str) -> bool {
    let normalized = normalize_noise_label(label);
    let tokens = normalized.split_whitespace().collect::<Vec<_>>();

    matches!(
        tokens.as_slice(),
        ["fifa", "world", "cup", year] | ["world", "cup", year] if year.len() == 4 && year.chars().all(|character| character.is_ascii_digit())
    )
}

pub(crate) fn strip_video_event_suffix(title: &str) -> String {
    for separator in [" - ", " – ", " — "] {
        let Some((prefix, suffix)) = title.rsplit_once(separator) else {
            continue;
        };

        if is_video_event_suffix(suffix.trim_matches(['-', '–', '—']).trim()) {
            return prefix.trim().to_string();
        }
    }

    title.to_string()
}

/// The underscore is how a big Korean channel writes it ("[MV] IU(아이유) _ Blueming(블루밍)").
const DASHES: [&str; 4] = [" - ", " – ", " — ", " _ "];
/// What parts a song from an artist, or a channel, that comes after it.
const LAST: [&str; 8] = [" - ", " – ", " — ", " _ ", " / ", "／", " | ", "｜"];

/// The artist and the song of a title that has both, by its dash or colon alone: for a track that came with no artist.
/// [`read_title`] is for the others. What says only the recording is no song ("Song - Remastered 2011").
pub(crate) fn split_artist_title_parts(title: &str) -> Option<(&str, &str)> {
    at_dash(title).filter(|(_, rest)| !is_only_a_recording(rest))
}

/// A title at its first dash, or colon, or else at a bar.
fn at_dash(title: &str) -> Option<(&str, &str)> {
    for separator in DASHES.into_iter().chain([": ", " | ", " / "]) {
        if let Some(parts) = title.split_once(separator) {
            return Some(parts);
        }
    }

    // With no spaces around it, a hyphen is mostly part of a name ("Anti-Hero", "(feat. JAY-Z)"): it parts an artist of more
    // than one word from the title, outside of brackets.
    if let Some((artist, track_title)) = title.split_once('-') {
        if artist.trim().contains(' ')
            && !BRACKETS.iter().any(|(open, _)| artist.contains(*open))
            && !track_title.trim().is_empty()
            && !track_title.contains('-')
        {
            return Some((artist, track_title));
        }
    }

    None
}

pub(crate) fn strip_feature_suffix(title: &str) -> String {
    let feature_markers = [" ft. ", " feat. ", " featuring ", " Ft. ", " Feat. "];
    let mut shortest = title.trim();

    for marker in feature_markers {
        if let Some((prefix, _)) = shortest.split_once(marker) {
            // Never half of a bracket: "Song (Artist feat. Guest cover)".
            let open = prefix.rfind(|c| BRACKETS.iter().any(|(open, _)| *open == c)).filter(|at| !prefix[*at..].contains(|c| BRACKETS.iter().any(|(_, close)| *close == c)));
            shortest = prefix[..open.filter(|at| *at > 0).unwrap_or(prefix.len())].trim();
        }
    }

    shortest.to_string()
}

pub(crate) fn strip_terminal_punctuation(title: &str) -> String {
    title
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .trim()
        .to_string()
}

/// The suffix YouTube gives an artist's auto-generated channel, lowercased, with each dash it is
/// written with: " - Topic".
const TOPIC_SUFFIXES: [&str; 3] = [" - topic", " – topic", " — topic"];

/// Whether `artist` is a channel name and not the artist as written: an auto-generated
/// " - Topic" channel (any dash) or a VEVO channel ("HarryStylesVEVO"). [`strip_vevo_suffix`] gives
/// the artist back from one; anything else is the artist already.
pub(crate) fn is_channel_artist(artist: &str) -> bool {
    strip_channel_suffix(artist).len() != artist.trim().len()
}

/// The artist without its channel suffix ([`is_channel_artist`]'s rule, the one copy of it): a
/// " - Topic" (any dash), then a "MusicVEVO" or "VEVO", case aside. Empty when the name is only the
/// suffix ("VEVO").
pub(crate) fn strip_channel_suffix(artist: &str) -> &str {
    let without_topic = strip_topic_suffix(artist);
    // `to_ascii_lowercase` keeps every byte where it was, so the lowercased suffix's length cuts the
    // original at the same place.
    let lower = without_topic.to_ascii_lowercase();
    match ["musicvevo", "vevo"].into_iter().find(|suffix| lower.ends_with(suffix)) {
        Some(suffix) => without_topic[..without_topic.len() - suffix.len()].trim(),
        None => without_topic,
    }
}

pub(crate) fn strip_vevo_suffix(artist: &str) -> String {
    // A name that is only the suffix stays as it is (without a " - Topic").
    match strip_channel_suffix(artist) {
        "" => split_camel_case_artist(strip_topic_suffix(artist)),
        stripped => split_camel_case_artist(stripped),
    }
}

pub(crate) fn strip_topic_suffix(artist: &str) -> &str {
    let trimmed = artist.trim();
    let lower = trimmed.to_ascii_lowercase();
    match TOPIC_SUFFIXES.iter().find(|suffix| lower.ends_with(*suffix)) {
        Some(suffix) => trimmed[..trimmed.len() - suffix.len()].trim(),
        None => trimmed,
    }
}

pub(crate) fn split_camel_case_artist(artist: &str) -> String {
    let mut output = String::new();
    let mut previous_was_lowercase = false;

    for character in artist.chars() {
        if previous_was_lowercase && character.is_uppercase() {
            output.push(' ');
        }
        output.push(character);
        previous_was_lowercase = character.is_lowercase();
    }

    let result = output;
    let mut final_output = String::new();
    let mut rest = result.as_str();

    while let Some(mc_pos) = rest.find("Mc ") {
        final_output.push_str(&rest[..mc_pos + 2]);
        rest = &rest[mc_pos + 3..];
    }
    final_output.push_str(rest);

    final_output
}

/// Lowercase a string and collapse any internal whitespace to single
/// spaces. This is the single cache-part normalizer for BOTH the lyrics cache
/// key (`lyrics::cache::cache_key_for_track`, via `normalize_cache_part`) and
/// the artwork cache key (`artwork::cache::cache_key_for_track`), so the two
/// caches normalize track metadata identically — do not reintroduce a second
/// copy of the trim/lowercase/whitespace logic. Also used for album/artist
/// match equality. Not the comparison of names, which is [`crate::text::same_name`]'s: this one keeps the accents.
pub(crate) fn normalize_for_match(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// A name with its surname's prefix joined ("Tate Mc Rae" is "Tate McRae", "Sinéad O Connor" is "Sinéad O'Connor"): `None`
/// when no whole word of it is such a prefix before a capital.
pub(crate) fn join_compound_surname(name: &str) -> Option<String> {
    const PREFIXES: [&str; 17] = ["Mc", "Mac", "O'", "D'", "De", "Da", "Del", "Della", "Van", "Von", "St.", "San", "Santa", "La", "Las", "Los", "Le"];

    let mut joined = String::with_capacity(name.len());
    let mut changed = false;
    let mut words = name.split_whitespace().peekable();
    while let Some(word) = words.next() {
        joined.push_str(word);
        let Some(next) = words.peek() else { break };
        let capital = next.chars().next().is_some_and(char::is_uppercase);
        match word {
            "O" | "D" if capital => joined.push('\''),
            _ if capital && PREFIXES.contains(&word) => {}
            _ => {
                joined.push(' ');
                continue;
            }
        }
        changed = true;
    }
    changed.then_some(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_reads_as_the_song_and_who_sings_it() {
        let song = |song, artist| Reading::Song { song, artist };
        let either = |artist, song, likely| Reading::Either { artist, song, likely };
        for (title, artist, reading) in [
            ("Song", "Artist", song("Song", None)),
            ("Artist - Song", "Artist", song("Song", Some("Artist"))),
            ("Song - Artist", "Artist", song("Song", Some("Artist"))),
            ("Song / Artist", "Artist", song("Song", Some("Artist"))),
            ("Artist 'Song' Teaser", "Artist", song("Song", Some("Artist"))),
            ("Artist《Song》", "Artist", song("Song", Some("Artist"))),
            ("Label - Artist - Song", "Artist", song("Song", Some("Artist"))),
            ("Artist - Song - Part Two", "Artist", song("Song - Part Two", Some("Artist"))),
            // On somebody else's channel.
            ("Artist - Song", "Label", either("Artist", "Song", true)),
            ("Artist - Song / Label", "Label", either("Artist", "Song", true)),
            ("Artist (예술가) 'Song' MV", "Label", either("Artist (예술가)", "Song", true)),
            ("Artist: Song", "Label", either("Artist", "Song", false)),
            ("Song | Artist", "Label", either("Song", "Artist", true)),
            ("IU(아이유) _ Song(노래)", "Label", either("IU(아이유)", "Song(노래)", true)),
            ("Song - Somebody (Artist feat. Guest acoustic cover)", "Artist", song("Song", Some("Somebody (Artist feat. Guest acoustic cover)"))),
            ("Artist - Song (Big Label 1985)", "Big Label", either("Artist", "Song (Big Label 1985)", true)),
            ("Artist LIVE \"Song\" | one man live tour", "Artist", song("Song", Some("Artist LIVE"))),
            // Names with a dash, a colon or a quote.
            ("Song - Remastered 2011", "Artist", song("Song - Remastered 2011", None)),
            ("Song - Live at the Hall", "Artist", song("Song - Live at the Hall", None)),
            ("Song - Somebody Remix", "Artist", either("Song", "Somebody Remix", false)),
            ("Re: Song", "Artist", either("Re", "Song", false)),
            ("Don't Stop 'Til You Get It", "Artist", song("Don't Stop 'Til You Get It", None)),
            ("Anti-Hero", "Artist", song("Anti-Hero", None)),
            ("Nat 'King' Cole - Song", "Nat King Cole", song("Song", Some("Nat 'King' Cole"))),
        ] {
            assert_eq!(read_title(title, artist), reading, "{title} / {artist}");
        }
    }

    #[test]
    fn a_title_that_begins_with_a_wide_space_is_read() {
        for title in ["\u{3000}a 'Song'", "\u{3000}Artist - Song", "\u{3000}Artist「Song」", "\u{a0}İ: Song"] {
            let _ = read_title(title, "somebody");
            let _ = clean_youtube_title(title);
        }
    }

    #[test]
    fn only_a_name_in_brackets_is_another_name_of_the_song() {
        for (left, right) in [
            ("Acoustic", "Creep (Acoustic)"), ("Live", "Glass Bee (Live)"), ("Intro", "Glass Bee (Intro)"), ("Demo", "Glass Bee [Demo]"), ("1999", "Purple Rain (1999)"),
            ("2009", "Glass Bee (2009)"), ("Acoustic", "夜の道 (Acoustic)"),
        ] {
            assert!(!same_title(left, right, &["Mara Vale"]) && !same_title(right, left, &["Mara Vale"]), "{left} / {right}");
        }
        for (left, right) in [("밤편지 (Through the Night)", "Through the Night"), ("光年之外 LIGHT YEARS AWAY", "光年之外"), ("(I Can't Get No) Satisfaction", "Satisfaction")] {
            assert!(same_title(left, right, &["Mara Vale"]) && same_title(right, left, &["Mara Vale"]), "{left} / {right}");
        }
    }

    #[test]
    fn hashtags_at_the_end_are_no_part_of_the_title() {
        assert_eq!(clean_youtube_title("Artist - Song - #AWord #Another"), "Artist - Song");
        assert_eq!(clean_youtube_title("Song #AWord"), "Song");
        for title in ["Artist - #aWord", "Mambo #5", "#aWord"] {
            assert_eq!(clean_youtube_title(title), title);
        }
    }

    #[test]
    fn a_recording_is_told_from_a_name() {
        for title in ["Song - 2004 Remaster", "Song - Live", "Song - Mono Version", "Song - Somebody Remix", "Song - DVD Ao Vivo No Lugar", "Song - Radio Edit"] {
            assert_eq!(without_recording(title), Some("Song"), "{title}");
        }
        for title in ["Song - Live to Tell", "Song - Part Two", "Song (Live)", "Remastered"] {
            assert_eq!(without_recording(title), None, "{title}");
        }
        for title in ["Song 1999 Live Video", "Song Live 2019", "Song Remastered 2011", "Song Ao Vivo"] {
            assert_eq!(without_recording(title), Some("Song"), "{title}");
        }
        for title in ["Long Live", "Live 2019", "We Live in Time", "Live and Let Die", "Summer Mix 2020", "Song 1999", "Summer of 69 Live", "Stand Up Live"] {
            assert_eq!(without_recording(title), None, "{title}");
        }
        assert_eq!(without_recording("Two Words Ao Vivo"), Some("Two Words"));
        assert_eq!(without_tempo("Song (Sped Up) (Twin Version)").as_deref(), Some("Song (Twin Version)"));
        assert_eq!(without_tempo("Song (slowed + reverb)").as_deref(), Some("Song"));
        assert_eq!(without_tempo("Song | slowed down + reverb + lyrics").as_deref(), Some("Song"));
        assert_eq!((unquoted("\"Song\" - 1974"), unquoted("'Til I Go"), unquoted("Song \"Two\"")), (Some("Song"), None, None));
        assert_eq!(without_tempo("Song (Slowed Down in the Night)"), None);
    }

    #[test]
    fn channel_artists_are_the_topic_and_vevo_channels_only() {
        for channel in ["Harry Styles - Topic", "Harry Styles – Topic", "Harry Styles — topic", "HarryStylesVEVO", "  OliviaRodrigoVEVO  "] {
            assert!(is_channel_artist(channel), "{channel}");
        }
        for artist in ["Harry Styles", "Topic", "Rebecca Black", "The Topic Band", "Vevo Lover"] {
            assert!(!is_channel_artist(artist), "{artist}");
        }
        // The strippers agree: a channel gives its artist back.
        assert_eq!(strip_vevo_suffix("Harry Styles — Topic"), "Harry Styles");
        assert_eq!(strip_topic_suffix("Harry Styles – Topic"), "Harry Styles");
    }

    /// One rule for a channel name: what `is_channel_artist` calls a channel is what the strippers
    /// (and `types::normalize_youtube_artist`) take a suffix off, and nothing else.
    #[test]
    fn the_channel_suffix_rule_is_one() {
        use crate::types::normalize_youtube_artist;
        for (name, artist) in [
            ("Harry Styles - Topic", "Harry Styles"),
            ("ROSALÍA — Topic", "ROSALÍA"),
            ("OliviaRodrigoMusicVEVO", "Olivia Rodrigo"),
            ("HarryStylesVEVO", "Harry Styles"),
            ("ROSALÍAVEVO", "ROSALÍA"),
            ("HarryStylesVEVO - Topic", "Harry Styles"),
        ] {
            assert!(is_channel_artist(name), "{name}");
            assert_eq!(strip_vevo_suffix(name), artist, "{name}");
            assert_eq!(normalize_youtube_artist(name).as_deref(), Some(artist), "{name}");
        }
        for name in ["Harry Styles", "Topic", "The Topic Band", "Vevo Lover"] {
            assert!(!is_channel_artist(name), "{name}");
            assert_eq!(strip_channel_suffix(name), name, "{name}");
        }
        // Only the suffix: a channel, with no artist left (`normalize_youtube_artist` says none).
        assert!(is_channel_artist("VEVO"));
        assert_eq!(normalize_youtube_artist("VEVO"), None);
    }

    #[test]
    fn normalize_for_match_lowercases() {
        assert_eq!(normalize_for_match("P!NK"), "p!nk");
    }

    #[test]
    fn normalize_for_match_collapses_internal_whitespace() {
        assert_eq!(normalize_for_match("  Artist   Name  "), "artist name");
    }

    #[test]
    fn normalize_for_match_trims_and_lowercases() {
        assert_eq!(normalize_for_match("  The Title  "), "the title");
    }

    #[test]
    fn normalize_for_match_empty_string() {
        assert_eq!(normalize_for_match(""), "");
    }

    #[test]
    fn normalize_for_match_used_as_cache_part_matches_legacy_ascii() {
        // Mirrors the old lyrics `normalizes_cache_parts` assertion, proving the
        // shared normalizer reproduces the legacy ASCII cache-part behavior so
        // existing ASCII cache entries survive the lyrics-cache delegation.
        assert_eq!(
            normalize_for_match("  The   Artist\tName "),
            "the artist name"
        );
    }

    #[test]
    fn normalize_for_match_lowercases_non_ascii() {
        // Documents the intentional full-Unicode lowercasing the lyrics cache now
        // inherits via this shared normalizer (legacy lyrics used ASCII-only
        // lowercasing, which left uppercase non-ASCII letters unchanged).
        assert_eq!(normalize_for_match("ROSALÍA"), "rosalía");
    }

    #[test]
    fn join_compound_surname_merges_mc_space_pattern() {
        assert_eq!(
            join_compound_surname("Tate Mc Rae"),
            Some("Tate McRae".to_string())
        );
    }

    #[test]
    fn join_compound_surname_returns_none_for_normal_names() {
        assert_eq!(join_compound_surname("Tate McRae"), None);
    }

    #[test]
    fn join_compound_surname_handles_mac_prefix() {
        assert_eq!(
            join_compound_surname("Mac Donald"),
            Some("MacDonald".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_o_apostrophe() {
        assert_eq!(
            join_compound_surname("O Brian"),
            Some("O'Brian".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_van_prefix() {
        assert_eq!(
            join_compound_surname("Van Halen"),
            Some("VanHalen".to_string())
        );
    }

    #[test]
    fn join_compound_surname_handles_de_prefix() {
        assert_eq!(
            join_compound_surname("De La Cruz"),
            Some("DeLaCruz".to_string())
        );
    }

    #[test]
    fn join_compound_surname_skips_non_compound() {
        assert_eq!(join_compound_surname("Regular Name"), None);
    }

    #[test]
    fn join_compound_surname_handles_empty_or_short() {
        assert_eq!(join_compound_surname(""), None);
        assert_eq!(join_compound_surname("A"), None);
        assert_eq!(join_compound_surname("Mc"), None);
    }

    #[test]
    fn clean_youtube_title_strips_bare_world_premiere() {
        assert_eq!(
            clean_youtube_title("Olivia Rodrigo - stupid song WORLD PREMIERE"),
            "Olivia Rodrigo - stupid song"
        );
    }

    #[test]
    fn clean_youtube_title_strips_bare_premiere() {
        assert_eq!(clean_youtube_title("Song Name PREMIERE"), "Song Name");
    }

    #[test]
    fn clean_youtube_title_keeps_all_caps_song_titles() {
        assert_eq!(clean_youtube_title("SHE DID IT AGAIN"), "SHE DID IT AGAIN");
    }

    #[test]
    fn clean_youtube_title_strips_in_the_live_lounge() {
        assert_eq!(
            clean_youtube_title("Reneé Rapp - Poison Poison (Official Lyric Video)"),
            "Reneé Rapp - Poison Poison"
        );
        assert_eq!(
            clean_youtube_title("Olivia Rodrigo - the cure in the Live Lounge"),
            "Olivia Rodrigo - the cure"
        );
    }

    #[test]
    fn clean_youtube_title_strips_live_on_show() {
        assert_eq!(
            clean_youtube_title("RAYE - Genesis LIVE on The Late Show"),
            "RAYE - Genesis"
        );
    }

    #[test]
    fn clean_youtube_title_strips_portuguese_visualizador_oficial() {
        assert_eq!(
            clean_youtube_title("Artista - Música (visualizador oficial)"),
            "Artista - Música"
        );
    }

    #[test]
    fn clean_youtube_title_strips_visualizer_audio() {
        assert_eq!(
            clean_youtube_title("Artist - Song (Visualizer Audio)"),
            "Artist - Song"
        );
    }

    #[test]
    fn clean_youtube_title_does_not_overstrip_live_in_song_name() {
        // "Live to Tell" must survive — only explicit session phrasings
        // (" live on/at/from ", " in the live lounge") are stripped.
        assert_eq!(
            clean_youtube_title("Madonna - Live to Tell"),
            "Madonna - Live to Tell"
        );
    }

    #[test]
    fn a_title_that_says_nothing_is_sung() {
        for title in [
            "Song - Instrumental", "Song (Inst.)", "Song instrumental", "Song - Instrumental - YouTube", "Song (Official Instrumental Version)", "Song (Official Inst. Ver.)", "Song [Original Instrumental Audio]",
            "Song - Instrumental - Remastered 2011", "Song | Official Instrumental", "Song Instrumental Version", "Song (Instrumental by Somebody)", "Song (Piano Instrumental)", "Artist - Song (Official Instrumental Video) [HD]",
        ] {
            assert!(says_instrumental(title, "Artist"), "{title}");
        }
        for title in [
            "Instrumental", "Artist - Instrumental", "Song", "Song (My Instrumental Heart)", "Song (Instrumental Love)", "Label - Instrumental Love", "Instrumental Love - Remastered 2011", "The Inst", "Song (Institute Live)",
            "Instrumental Love (Official Video)", "Song | Instrumental Heroes Channel", "Instrumental - YouTube", "An Instrumental Love Song",
        ] {
            assert!(!says_instrumental(title, "Artist"), "{title}");
        }
    }
}
