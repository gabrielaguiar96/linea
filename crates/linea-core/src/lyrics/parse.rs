// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/parse.rs
// LRC and plain-text lyrics parsing.

use crate::types::{LyricLine, PlainLyricLine, TimedLyricLine};

pub fn parse_lrc_lines(input: &str) -> Vec<LyricLine> {
    input
        .lines()
        .flat_map(parse_lrc_line)
        .collect::<Vec<_>>()
        .into_iter()
        .enumerate()
        .map(|(index, mut line)| {
            line.id = format!("{}-{}-{}", line.timestamp_ms, index, line.text);
            timed_to_wire_line(line)
        })
        .collect()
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

    Some(minutes * 60_000 + seconds * 1_000 + milliseconds)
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
