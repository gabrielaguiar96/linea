// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/parse.rs
// LRC and plain-text lyrics parsing.

use crate::text::main_script;
use crate::types::{LyricLine, PlainLyricLine, TimedLyricLine};

/// The timed lines in the order they are sung, whatever the file's: a line sung more than once may
/// carry all its times (`[00:10.00][01:20.00]…`). Lines of the same time keep the file's order.
pub fn parse_lrc_lines(input: &str) -> Vec<LyricLine> {
    let mut lines: Vec<TimedLyricLine> = input.lines().flat_map(parse_lrc_line).collect();
    lines.sort_by_key(|line| line.timestamp_ms);
    without_translation(lines)
        .into_iter()
        .enumerate()
        .map(|(index, mut line)| {
            line.id = format!("{}-{}-{}", line.timestamp_ms, index, line.text);
            timed_to_wire_line(line)
        })
        .collect()
}

/// Some files have each line followed by its translation, or by how it is read, at the same time. When most of the times have
/// a second line, and those are in another script, only the first lines are what is sung.
fn without_translation(lines: Vec<TimedLyricLine>) -> Vec<TimedLyricLine> {
    let same_time = |a: &TimedLyricLine, b: &TimedLyricLine| a.timestamp_ms == b.timestamp_ms;
    let text = |lines: &mut dyn Iterator<Item = &TimedLyricLine>| lines.map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
    let times = lines.chunk_by(same_time);
    let doubled = times.clone().filter(|at| at.len() > 1).count();
    let first = text(&mut times.clone().map(|at| &at[0]));
    let second = text(&mut times.clone().flat_map(|at| &at[1..]));
    if doubled * 2 <= times.count() || main_script(&first) == main_script(&second) {
        return lines;
    }
    let mut lines = lines;
    lines.dedup_by_key(|line| line.timestamp_ms);
    lines
}

fn parse_lrc_line(line: &str) -> Vec<TimedLyricLine> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut timestamps = Vec::new();
    let mut cursor = 0;

    while let Some(start) = trimmed[cursor..].find('[') {
        let start = cursor + start;
        let Some(end_offset) = trimmed[start..].find(']') else {
            break;
        };
        let end = start + end_offset;
        let tag = &trimmed[start + 1..end];

        let Some(timestamp_ms) = parse_timestamp_ms(tag) else {
            break;
        };

        timestamps.push(timestamp_ms);
        cursor = end + 1;
    }

    if timestamps.is_empty() {
        return Vec::new();
    }

    let text = trimmed[cursor..].trim();
    if text.is_empty() {
        return Vec::new();
    }

    timestamps
        .into_iter()
        .map(|timestamp_ms| TimedLyricLine {
            id: String::new(),
            timestamp_ms,
            text: text.to_string(),
        })
        .collect()
}

/// No song is longer than this: a time past it is no time.
const MAX_TIME_MS: u64 = 24 * 60 * 60 * 1_000;

fn parse_timestamp_ms(tag: &str) -> Option<u64> {
    let (minutes, rest) = tag.split_once(':')?;
    let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, "0"));
    let minutes = minutes.parse::<u64>().ok()?;
    let seconds = seconds.parse::<u64>().ok()?;
    let milliseconds = match fraction.len() {
        0 => 0,
        1 => fraction.parse::<u64>().ok()? * 100,
        2 => fraction.parse::<u64>().ok()? * 10,
        _ => fraction.get(0..3)?.parse::<u64>().ok()?,
    };

    let whole = minutes.checked_mul(60_000)?.checked_add(seconds.checked_mul(1_000)?)?;
    whole.checked_add(milliseconds).filter(|time| *time <= MAX_TIME_MS)
}

pub fn parse_plain_lines(input: &str) -> Vec<PlainLyricLine> {
    input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .enumerate()
        .map(|(index, text)| PlainLyricLine {
            id: format!("plain-{}-{}", index, text),
            text: text.to_string(),
        })
        .collect()
}

fn timed_to_wire_line(line: TimedLyricLine) -> LyricLine {
    LyricLine {
        id: line.id,
        text: line.text,
        timestamp_ms: Some(line.timestamp_ms),
        is_instrumental: false,
        words: vec![],
    }
}

pub fn plain_to_wire_line(line: PlainLyricLine) -> LyricLine {
    LyricLine {
        id: line.id,
        text: line.text,
        timestamp_ms: None,
        is_instrumental: false,
        words: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lrc_timestamp() {
        let result = parse_lrc_lines("[01:30.500]Hello world");
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].timestamp_ms, Some(90_500));
        assert_eq!(result[0].text, "Hello world");
    }

    #[test]
    fn parses_multiple_timestamps_on_one_line() {
        let result = parse_lrc_lines("[01:30.50][02:15.00]Repeated");
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].text, "Repeated");
        assert_eq!(result[1].text, "Repeated");
    }

    #[test]
    fn lines_come_in_the_order_they_are_sung() {
        let result = parse_lrc_lines("[00:10.00][01:20.00]chorus\n[00:14.00][01:24.00]answer\n[00:14.00]echo\n[00:02.00]intro");
        let sung: Vec<(u64, &str)> = result.iter().map(|l| (l.timestamp_ms.unwrap(), l.text.as_str())).collect();
        // Two lines at 14 s: the file's order.
        assert_eq!(sung, [(2_000, "intro"), (10_000, "chorus"), (14_000, "answer"), (14_000, "echo"), (80_000, "chorus"), (84_000, "answer")]);
        assert_eq!(result[4].id, "80000-4-chorus", "the id counts the lines as they are sung");
    }

    #[test]
    fn a_translation_between_the_lines_is_not_sung() {
        let texts = |lrc: &str| parse_lrc_lines(lrc).into_iter().map(|line| line.text).collect::<Vec<_>>();
        let translated = "[00:01.00]青い海\n[00:01.00] The blue sea\n[00:05.00]遠い空\n[00:05.00] The far sky\n[00:09.00]la la";
        assert_eq!(texts(translated), ["青い海", "遠い空", "la la"]);
        // Two voices at once, and one line with an answer in another language, are both sung.
        assert_eq!(texts("[00:01.00]one voice\n[00:01.00]another voice\n[00:05.00]together").len(), 3);
        assert_eq!(texts("[00:01.00]青い海\n[00:01.00]blue sea\n[00:05.00]遠い空\n[00:09.00]白い雲").len(), 4);
    }

    #[test]
    fn a_time_no_song_has_is_no_time() {
        let absurd = format!("[{0}:00.00]minutes\n[00:{0}.00]seconds\n[1441:00.00]a day and a minute\n[02:00.00]sung", u64::MAX);
        let lines: Vec<_> = parse_lrc_lines(&absurd).into_iter().map(|line| (line.timestamp_ms, line.text)).collect();
        assert_eq!(lines, [(Some(120_000), "sung".to_string())]);
    }

    #[test]
    fn handles_plain_lines() {
        let result = parse_plain_lines("Line one\nLine two\n\nLine three");
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].text, "Line one");
    }

    #[test]
    fn parses_timestamp_ms_various_formats() {
        assert_eq!(parse_timestamp_ms("01:30.500"), Some(90_500));
        assert_eq!(parse_timestamp_ms("01:30.50"), Some(90_500));
        assert_eq!(parse_timestamp_ms("01:30.5"), Some(90_500));
        assert_eq!(parse_timestamp_ms("00:00.000"), Some(0));
        assert_eq!(parse_timestamp_ms("invalid"), None);
    }
}
