//! Times for the lyrics from the captions a person wrote for the very video that plays. The text shown is always the
//! lyrics': of the captions only the times are used, and only when they say what the lyrics say ([`times`]). They are
//! known in seconds and are off by up to a second; the audio corrects them.
use serde::Deserialize;

use crate::align::{align_unsynced, line_times, lines_said, tokenize, word_anchors, HeardAudio, LyricLine, Word};

/// The captions are the lyrics' when at least this many in a hundred of the lines, of two words or more, open one of them.
const OPENED_PERCENT: usize = 40;
/// How far from the start of a caption a line that opens it may be put: its first word may be written another way.
const OPENS_MS: u64 = 300;
/// How far the times of a caption are from the voice's, at the most that is common. Lyrics with times of their own keep
/// them where the two differ by less: the caption would only move them away and the audio back.
const OFF_BY_MS: i64 = 1_000;
/// Lines beside each other whose times differ from the caption's by the same amount, but for this much, move together.
const TOGETHER_MS: i64 = 500;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Caption {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

#[derive(Deserialize)]
struct Json3 {
    #[serde(default)]
    events: Vec<Event>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    #[serde(default)]
    t_start_ms: u64,
    #[serde(default)]
    d_duration_ms: u64,
    #[serde(default)]
    segs: Vec<Seg>,
}

#[derive(Deserialize)]
struct Seg {
    #[serde(default)]
    utf8: String,
}

/// The captions of YouTube's `json3`, in time order, with only what is sung. One ends where the next begins.
fn captions(json3: &str) -> serde_json::Result<Vec<Caption>> {
    let mut captions: Vec<Caption> = serde_json::from_str::<Json3>(json3)?
        .events
        .into_iter()
        .map(|event| {
            let text: String = event.segs.into_iter().map(|seg| seg.utf8).collect();
            Caption { start_ms: event.t_start_ms, end_ms: event.t_start_ms.saturating_add(event.d_duration_ms), text: sung(&text) }
        })
        .filter(|caption| !caption.text.is_empty())
        .collect();
    captions.sort_by_key(|caption| caption.start_ms);
    for i in 1..captions.len() {
        captions[i - 1].end_ms = captions[i - 1].end_ms.min(captions[i].start_ms);
    }
    Ok(captions)
}

/// `text` without what is in brackets, a sound or who sings, and without the marks that stand alone (♪, a dash).
fn sung(text: &str) -> String {
    const BRACKETS: [(char, char); 6] = [('[', ']'), ('(', ')'), ('［', '］'), ('（', '）'), ('【', '】'), ('{', '}')];
    let mut kept = String::new();
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        rest = &rest[next.len_utf8()..];
        match BRACKETS.iter().find(|(open, _)| *open == next).and_then(|(_, close)| rest.split_once(*close)) {
            Some((_, after)) => rest = after,
            None => kept.push(next),
        }
    }
    kept.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).collect::<Vec<_>>().join(" ")
}

/// The time of each of `lines` in the video, by the one of its captions (`json3`, each a file somebody wrote in the lyrics'
/// language) that says best what the lyrics say; `None` when none says it well enough. Lyrics with times keep the ones a
/// caption is not good enough to put right ([`OFF_BY_MS`]); of lyrics with none, a line nobody wrote has none.
pub fn times(lines: &[LyricLine], json3: &[String]) -> Option<Vec<Option<u64>>> {
    let read = json3.iter().filter_map(|file| captions(file).inspect_err(|error| tracing::warn!(%error, "captions of no known shape")).ok());
    let (opened, best) = read.map(|captions| (opened(lines, &captions), captions)).reduce(|best, next| if next.0 > best.0 { next } else { best })?;
    // One word alone is never told from the same word elsewhere.
    let sung = lines.iter().filter(|line| tokenize(&line.text).len() > 1).count();
    tracing::info!(opened, sung, "captions of the video");
    if opened == 0 || opened * 100 < sung * OPENED_PERCENT {
        return None;
    }
    let words = words(&best);
    if lines.iter().all(|line| line.timestamp_ms.is_none()) {
        return Some(align_unsynced(lines, &words));
    }
    let end = best.iter().map(|caption| caption.end_ms).chain(lines.iter().filter_map(|line| line.timestamp_ms)).max()? + 1;
    let audio = HeardAudio { duration_ms: end, covered: &[(0, end)], words: &words, quiet: &[] };
    Some(where_far(lines, line_times(lines, &word_anchors(lines, &words), &audio, None)?))
}

fn words(captions: &[Caption]) -> Vec<Word> {
    captions.iter().map(|caption| Word { text: caption.text.clone(), start_ms: caption.start_ms, end_ms: caption.end_ms }).collect()
}

/// How many of `lines` a caption begins with. A line inside one has no time of its own.
fn opened(lines: &[LyricLine], captions: &[Caption]) -> usize {
    let opens = |at: u64| captions.iter().any(|caption| caption.start_ms.abs_diff(at) <= OPENS_MS);
    lines_said(lines, &words(captions)).into_iter().filter(|&(_, at)| opens(at)).count()
}

/// The captions' `times`, but for the runs of lines that are as near to their own as a caption is to the voice.
fn where_far(lines: &[LyricLine], times: Vec<Option<u64>>) -> Vec<Option<u64>> {
    let moved: Vec<(usize, i64)> = lines.iter().zip(&times).enumerate().filter_map(|(i, (line, at))| Some((i, (*at)? as i64 - line.timestamp_ms? as i64))).collect();
    let mut kept = times;
    for run in moved.chunk_by(|a, b| (a.1 - b.1).abs() <= TOGETHER_MS) {
        let mut by: Vec<i64> = run.iter().map(|(_, by)| *by).collect();
        by.sort_unstable();
        if by[by.len() / 2].abs() <= OFF_BY_MS {
            run.iter().for_each(|&(i, _)| kept[i] = lines[i].timestamp_ms);
        }
    }
    let mut last = 0;
    for time in kept.iter_mut().flatten() {
        last = last.max(*time);
        *time = last;
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTS: [&str; 6] =
        ["the morning came over the water", "and nobody said a word", "we carried the boats to the shore", "until the evening", "the lights went out one by one", "and I went home with the tide"];

    /// The lyrics, at `stamps`.
    fn lyrics(stamps: [Option<u64>; 6]) -> Vec<LyricLine> {
        TEXTS.iter().zip(stamps).enumerate().map(|(i, (text, timestamp_ms))| LyricLine { id: format!("l{i}"), text: text.to_string(), timestamp_ms }).collect()
    }

    fn every_4_s(from: u64) -> [Option<u64>; 6] {
        std::array::from_fn(|i| Some(from + i as u64 * 4_000))
    }

    /// A file with a caption at each of these times, 3 s long.
    fn file<'a>(captions: impl IntoIterator<Item = (u64, &'a str)>) -> String {
        let events: Vec<_> = captions.into_iter().map(|(at, text)| serde_json::json!({ "tStartMs": at, "dDurationMs": 3_000, "segs": [{ "utf8": text }] })).collect();
        serde_json::json!({ "wireMagic": "pb3", "events": events }).to_string()
    }

    /// The lyrics' own words, a caption a line, every 4 s from `from`.
    fn captioned(from: u64) -> String {
        file(TEXTS.iter().enumerate().map(|(i, text)| (from + i as u64 * 4_000, *text)))
    }

    #[test]
    fn a_caption_is_its_pieces_together_until_the_next_one() {
        let read = captions(r#"{"events":[{"tStartMs":0,"dDurationMs":100,"id":1},{"tStartMs":5000,"dDurationMs":9000,"segs":[{"utf8":"the morning"},{"utf8":"\ncame"}]},{"tStartMs":8000,"dDurationMs":1000,"segs":[{"utf8":"\n"}]},{"tStartMs":9000,"dDurationMs":1000,"segs":[{"utf8":"over"}]}]}"#).unwrap();
        let read: Vec<_> = read.iter().map(|c| (c.start_ms, c.end_ms, c.text.as_str())).collect();
        assert_eq!(read, [(5_000, 9_000, "the morning came"), (9_000, 10_000, "over")]);
        assert!(captions("WEBVTT").is_err());
        assert_eq!(captions("{}").unwrap(), []);
    }

    #[test]
    fn only_what_is_sung_is_left_of_a_caption() {
        for (text, left) in [
            ("♪ the morning came ♪", "the morning came"),
            ("[Music]", ""),
            ("[crowd\ncheering] the morning (applause) came", "the morning came"),
            ("（拍手）朝が来た【歓声】", "朝が来た"),
            ("- the morning -", "the morning"),
            ("it's 5) the morning [came", "it's 5) the morning [came"),
            ("♪ ♫", ""),
        ] {
            assert_eq!(sung(text), left, "{text}");
        }
    }

    #[test]
    fn lyrics_with_no_times_take_the_captions() {
        let marked = file(std::iter::once((0, "[Music]")).chain(TEXTS.iter().enumerate().map(|(i, text)| (20_000 + i as u64 * 4_000, *text))));
        assert_eq!(times(&lyrics([None; 6]), &[marked]), Some(every_4_s(20_000).to_vec()));
        // A line nobody wrote is between the two beside it, and has none past the last.
        let short = file([(20_000, TEXTS[0]), (28_000, TEXTS[2]), (32_000, TEXTS[3])]);
        assert_eq!(times(&lyrics([None; 6]), &[short]).unwrap(), [Some(20_000), Some(24_000), Some(28_000), Some(32_000), None, None]);
    }

    #[test]
    fn lyrics_with_times_move_only_where_they_are_farther_than_a_caption_is_off() {
        let own = lyrics(every_4_s(20_000));
        assert_eq!(times(&own, &[captioned(20_900)]), Some(every_4_s(20_000).to_vec()), "the audio says which of the two is right");
        // The studio version's, over a clip with a scene before the song.
        assert_eq!(times(&own, &[captioned(55_000)]), Some(every_4_s(55_000).to_vec()));
    }

    #[test]
    fn captions_that_say_something_else_do_not_exist() {
        for lines in [lyrics([None; 6]), lyrics(every_4_s(20_000))] {
            assert_eq!(times(&lines, &[]), None);
            assert_eq!(times(&lines, &["not captions".into(), file([])]), None);
            let other = file([(1_000, "welcome back to the channel"), (5_000, "today the boats are on the shore"), (9_000, "and we went out")]);
            assert_eq!(times(&lines, &[other]), None);
            // Two lines of the six (33 %), under the 40 %.
            assert_eq!(times(&lines, &[file([(1_000, TEXTS[0]), (5_000, TEXTS[1])])]), None);
            // All of it in two paragraphs: when each line is sung is anybody's guess.
            assert_eq!(times(&lines, &[file([(1_000, &*TEXTS[..3].join("\n")), (20_000, &*TEXTS[3..].join("\n"))])]), None);
        }
        assert!(times(&lyrics([None; 6]), &[file([(1_000, TEXTS[0]), (5_000, TEXTS[1]), (9_000, TEXTS[2])])]).is_some(), "half of them");
    }

    #[test]
    fn of_two_files_the_one_that_says_more_of_the_lyrics_is_read() {
        let partial = file((0..3).map(|i| (90_000 + i * 4_000, TEXTS[i as usize])));
        for files in [[partial.clone(), captioned(20_000)], [captioned(20_000), partial]] {
            assert_eq!(times(&lyrics([None; 6]), &files), Some(every_4_s(20_000).to_vec()));
        }
    }
}

#[cfg(test)]
mod live {
    use crate::fetch::{OnDemandYtDlp, Subtitles};

    /// The captions somebody wrote for a video that has had them for years, and none in a language it has not. Asks YouTube.
    #[tokio::test]
    #[ignore = "asks YouTube"]
    async fn the_captions_of_a_known_video_are_read() {
        let cache = std::env::var_os("LINEA_CACHE_DIR").expect("set LINEA_CACHE_DIR, where yt-dlp is kept");
        let ytdlp = OnDemandYtDlp::new(cache.into());
        for (lang, some) in [("en", true), ("ko", false)] {
            let asked = std::time::Instant::now();
            let files = ytdlp.subtitles("dQw4w9WgXcQ", lang).await.unwrap();
            let read: Vec<usize> = files.iter().map(|file| super::captions(file).unwrap().len()).collect();
            println!("{lang}: {read:?} captions in {} ms", asked.elapsed().as_millis());
            assert_eq!(read.iter().any(|&captions| captions > 20), some);
        }
    }
}
