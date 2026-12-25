//! Where a song's other recording is at the same point, by the lyrics: the times of the same lines as heard in both. For a
//! pair YouTube Music gives no map of (`Pair::segments`).

/// Longer than this from one line to the next, in either recording, and something other than the line is there: the clip's
/// own scene, or a solo.
const LONG_MS: u64 = 9_000;

/// The times of the same lines, by their place in the lyrics, in the two recordings of a song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HeardLines {
    pub video_id: String,
    pub times: Vec<Option<u64>>,
    pub pair_id: String,
    pub pair_times: Vec<Option<u64>>,
}

/// The times of the same lines in one recording and in the other.
pub(super) type InBoth<'a> = (&'a [Option<u64>], &'a [Option<u64>]);

impl HeardLines {
    /// The times of `own` and of `pair`, when they are these two.
    pub(super) fn of(&self, own: &str, pair: &str) -> Option<InBoth<'_>> {
        if (own, pair) == (&self.video_id, &self.pair_id) {
            Some((&self.times, &self.pair_times))
        } else if (own, pair) == (&self.pair_id, &self.video_id) {
            Some((&self.pair_times, &self.times))
        } else {
            None
        }
    }
}

/// `position_ms` of the recording that has its lines at `own`, in the one that has them at `pair`: as far through the same
/// line. Before the first line, after the last and through a long wait, as far from the nearest line, and never further
/// than half of what the other has there, so that later is always later. `None` when no line was heard in both.
pub(super) fn same_line(position_ms: u64, own: &[Option<u64>], pair: &[Option<u64>]) -> Option<u64> {
    let both = || own.iter().zip(pair).filter_map(|(own, pair)| own.zip(*pair));
    let line = both().filter(|(own, _)| *own <= position_ms).max_by_key(|(own, _)| *own);
    let next = both().filter(|(own, _)| *own > position_ms).min_by_key(|(own, _)| *own);
    match (line, next) {
        (None, None) => None,
        (None, Some((own, pair))) => Some(pair.saturating_sub(own - position_ms)),
        (Some((own, pair)), None) => Some(pair + (position_ms - own)),
        (Some((own, pair)), Some((next_own, next_pair))) => {
            let (into, long, pair_long) = (position_ms - own, next_own - own, next_pair.saturating_sub(pair));
            Some(if long.max(pair_long) <= LONG_MS {
                pair + into * pair_long / long
            } else if into <= long / 2 {
                pair + into.min(pair_long / 2)
            } else {
                next_pair.max(pair) - (long - into).min(pair_long / 2)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{same_line, HeardLines};

    fn at(times: &[u64]) -> Vec<Option<u64>> {
        times.iter().copied().map(Some).collect()
    }

    #[test]
    fn as_far_through_the_same_line() {
        let (song, clip) = (at(&[10_000, 14_000, 18_000]), at(&[28_000, 32_000, 38_000]));
        assert_eq!(same_line(10_000, &song, &clip), Some(28_000));
        assert_eq!(same_line(13_000, &song, &clip), Some(31_000));
        assert_eq!(same_line(15_000, &song, &clip), Some(33_500), "a slower line: a quarter of it is a quarter of it");
        assert_eq!(same_line(33_500, &clip, &song), Some(15_000));
    }

    #[test]
    fn an_opening_only_the_clip_has() {
        let (song, clip) = (at(&[10_000, 14_000]), at(&[28_000, 32_000]));
        assert_eq!(same_line(4_000, &song, &clip), Some(22_000), "as far before the first line");
        assert_eq!(same_line(5_000, &clip, &song), Some(0), "the song has nothing so far before it");
        assert_eq!(same_line(20_000, &song, &clip), Some(38_000), "and as far after the last");
    }

    #[test]
    fn a_pause_in_the_middle_of_the_clip() {
        let (song, clip) = (at(&[10_000, 14_000, 18_000]), at(&[10_000, 14_000, 48_000]));
        assert_eq!(same_line(15_000, &song, &clip), Some(15_000), "just after the line that began");
        assert_eq!(same_line(17_000, &song, &clip), Some(47_000), "about to begin the next");
        assert_eq!(same_line(30_000, &clip, &song), Some(16_000), "never past what the song has there");
        assert_eq!(same_line(47_000, &clip, &song), Some(17_000));
    }

    #[test]
    fn later_is_never_earlier() {
        let (song, clip) = (at(&[10_000, 14_000, 40_000, 44_000]), at(&[28_000, 32_000, 45_000, 80_000]));
        for (own, pair) in [(&song, &clip), (&clip, &song)] {
            let points: Vec<_> = (0..90_000).step_by(100).map(|ms| same_line(ms, own, pair).unwrap()).collect();
            assert!(points.is_sorted());
        }
    }

    #[test]
    fn only_the_lines_heard_in_both_count_each_by_its_place() {
        let (song, clip) = ([Some(10_000), None, Some(18_000), Some(22_000)], [Some(30_000), Some(34_000), None, Some(42_000)]);
        assert_eq!(same_line(21_000, &song, &clip), Some(41_000));
        assert_eq!(same_line(21_000, &[None, Some(1)], &[Some(1), None]), None);
        assert_eq!(same_line(21_000, &[], &[]), None);
    }

    #[test]
    fn two_lines_at_one_time_are_no_division_by_nothing() {
        assert_eq!(same_line(10_000, &at(&[10_000, 10_000, 12_000]), &at(&[20_000, 21_000, 23_000])), Some(21_000));
    }

    #[test]
    fn the_times_are_of_the_two_recordings_and_no_other() {
        let heard = HeardLines { video_id: "a".into(), times: at(&[1]), pair_id: "b".into(), pair_times: at(&[2]) };
        assert_eq!(heard.of("a", "b"), Some((&at(&[1])[..], &at(&[2])[..])));
        assert_eq!(heard.of("b", "a"), Some((&at(&[2])[..], &at(&[1])[..])));
        assert_eq!((heard.of("a", "c"), heard.of("c", "b")), (None, None));
    }
}
