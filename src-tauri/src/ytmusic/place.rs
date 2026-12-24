//! When the page may be seen, and where. It is a webview over all of Linea's screen, so it is out of sight
//! wherever it has nothing to show, and never seen as YouTube Music draws it.
use serde::Deserialize;

use super::reading::Snapshot;

/// The place Linea's screen keeps for the video, in its own (CSS) pixels.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What Linea's screen keeps for the page.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Kept {
    pub rect: Rect,
    /// The song's clip goes there. `false`: only an ad does, where the screen has the cover or the lyrics.
    pub clip: bool,
}

/// The same in the monitor's pixels, from the window's top left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What Linea's window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    /// The screen of the song that plays, not the Home nor any other.
    pub playing: bool,
    /// Google's sheet is open over it.
    pub sheet: bool,
}

/// Where the page goes now; `None` is out of the window, where it plays on: moved, never hidden, or it would not bring
/// the Home's next shelves (`more()`). `load_id` is the last `load` sent.
pub fn place(kept: Option<Kept>, scale: f64, screen: Screen, load_id: u64, page: &Snapshot) -> Option<Bounds> {
    let Kept { rect, clip } = kept?;
    if seen(screen, clip, load_id, page) {
        bounds(rect, scale)
    } else {
        None
    }
}

/// Only on the song's own screen, and only when nothing but the video shows. An ad, always: nothing of Linea ever
/// hides one. The song, where its clip goes, when it has one and the clip drew a frame of this very load.
fn seen(screen: Screen, clip: bool, load_id: u64, page: &Snapshot) -> bool {
    let Some(song) = page.song.as_ref().filter(|song| song.load_id == load_id) else { return false };
    screen.playing && !screen.sheet && page.only && (song.ad || (clip && song.frame && song.clip != Some(false)))
}

/// `rect` on a monitor of this scale. Its edges are rounded, not its size, so that it ends where what Linea's
/// screen draws at the same place does. `None` for what is no place: the numbers are the screen's own words.
pub fn bounds(rect: Rect, scale: f64) -> Option<Bounds> {
    if ![rect.x, rect.y, rect.width, rect.height, scale].iter().all(|number| number.is_finite()) || scale <= 0.0 {
        return None;
    }
    let edge = |at: f64| (at * scale).round() as i32;
    let size = |from: i32, to: i32| u32::try_from(i64::from(to) - i64::from(from)).ok().filter(|&size| size > 0);
    let (x, y) = (edge(rect.x), edge(rect.y));
    Some(Bounds { x, y, width: size(x, edge(rect.x + rect.width))?, height: size(y, edge(rect.y + rect.height))? })
}

#[cfg(test)]
mod tests {
    use super::super::reading::tests::snapshot;
    use super::super::reading::Song;
    use super::*;

    const PLAYING: Screen = Screen { playing: true, sheet: false };
    const RECT: Rect = Rect { x: 20.0, y: 50.0, width: 432.0, height: 243.0 };
    const CLIP: Kept = Kept { rect: RECT, clip: true };
    const COVER: Kept = Kept { rect: RECT, clip: false };

    /// The page with load 7 drawn, its video isolated, and `change` made to it.
    fn page(change: impl FnOnce(&mut Snapshot, &mut Song)) -> Snapshot {
        let mut page = snapshot();
        let mut song = page.song.take().unwrap();
        change(&mut page, &mut song);
        page.song = Some(song);
        page
    }

    fn is_seen(screen: Screen, page: &Snapshot) -> bool {
        place(Some(CLIP), 1.0, screen, 7, page).is_some()
    }

    #[test]
    fn a_clip_isolated_and_with_a_frame_of_this_load_is_seen() {
        assert_eq!(place(Some(CLIP), 1.0, PLAYING, 7, &snapshot()), Some(Bounds { x: 20, y: 50, width: 432, height: 243 }));
        assert!(!is_seen(PLAYING, &page(|page, _| page.only = false)), "YouTube Music as it draws itself");
        assert!(!is_seen(PLAYING, &page(|_, song| song.frame = false)), "no frame yet: the cover shows");
        assert_eq!(place(Some(CLIP), 1.0, PLAYING, 8, &snapshot()), None, "the frame is of the load before");
        assert!(is_seen(PLAYING, &page(|_, song| song.state = 2)), "paused it stays");
        assert!(is_seen(PLAYING, &page(|_, song| song.clip = None)), "it draws, so it has a clip");
    }

    #[test]
    fn a_song_with_no_clip_is_not_seen() {
        assert!(!is_seen(PLAYING, &page(|_, song| song.clip = Some(false))));
        assert!(!is_seen(PLAYING, &page(|_, song| (song.clip, song.frame) = (Some(false), false))));
    }

    #[test]
    fn an_ad_is_always_seen_where_the_song_would_be() {
        for clip in [Some(true), Some(false), None] {
            for frame in [true, false] {
                assert!(is_seen(PLAYING, &page(|_, song| (song.ad, song.clip, song.frame) = (true, clip, frame))), "clip: {clip:?}, frame: {frame}");
            }
        }
        let ad = page(|_, song| song.ad = true);
        assert_eq!(place(Some(COVER), 1.0, PLAYING, 7, &ad), place(Some(CLIP), 1.0, PLAYING, 7, &ad), "over the cover and the lyrics too");
        assert_eq!(place(Some(COVER), 1.0, PLAYING, 7, &snapshot()), None, "where the song's own clip never is");
        assert!(!is_seen(PLAYING, &page(|page, song| (song.ad, page.only) = (true, false))), "but never the page around it");
    }

    #[test]
    fn at_home_and_under_the_sheet_nothing_is_seen() {
        for screen in [Screen { playing: false, sheet: false }, Screen { playing: true, sheet: true }, Screen { playing: false, sheet: true }] {
            assert!(!is_seen(screen, &snapshot()), "{screen:?}");
            assert!(!is_seen(screen, &page(|_, song| song.ad = true)), "{screen:?}, an ad");
        }
    }

    #[test]
    fn with_no_song_or_no_place_for_it_nothing_is_seen() {
        assert!(!is_seen(PLAYING, &Snapshot { song: None, ..snapshot() }));
        assert_eq!(place(None, 1.0, PLAYING, 7, &snapshot()), None);
        for (width, height) in [(0.0, 243.0), (432.0, 0.0), (-5.0, 243.0), (f64::NAN, 243.0)] {
            assert_eq!(place(Some(Kept { rect: Rect { width, height, ..RECT }, ..CLIP }), 1.0, PLAYING, 7, &snapshot()), None, "{width} × {height}");
        }
    }

    #[test]
    fn what_is_no_place_is_none() {
        let odd = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        for number in odd {
            // Left of the window's edge too: a width that is no number is not one of 10.
            for rect in [Rect { x: number, ..RECT }, Rect { y: number, ..RECT }, Rect { x: -10.0, width: number, ..RECT }, Rect { y: -10.0, height: number, ..RECT }] {
                assert_eq!(bounds(rect, 1.0), None, "{rect:?}");
            }
        }
        for scale in odd.into_iter().chain([0.0, -1.0]) {
            assert_eq!(bounds(RECT, scale), None, "{scale}");
            assert_eq!(bounds(Rect { width: -432.0, height: -243.0, ..RECT }, scale), None, "{scale}");
            assert_eq!(bounds(Rect { x: -10.0, y: -10.0, ..RECT }, scale), None, "{scale}");
        }
        // As far as a monitor's pixels go, and no overflow.
        let far = Rect { x: -1e300, y: 0.0, width: f64::MAX, height: 1.0 };
        assert_eq!(bounds(far, 1.0), Some(Bounds { x: i32::MIN, y: 0, width: u32::MAX, height: 1 }));
        assert_eq!(bounds(Rect { x: f64::MAX, ..far }, 1.0), None);
    }

    #[test]
    fn the_rect_is_on_the_monitors_scale_and_leaves_no_gap() {
        assert_eq!(bounds(RECT, 2.0), Some(Bounds { x: 40, y: 100, width: 864, height: 486 }));
        assert_eq!(bounds(RECT, 1.25), Some(Bounds { x: 25, y: 63, width: 540, height: 303 }));
        // Two rects that share an edge still do, at any scale.
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
            let left = bounds(Rect { x: 10.4, y: 0.0, width: 101.3, height: 10.0 }, scale).unwrap();
            let right = bounds(Rect { x: 111.7, y: 0.0, width: 50.0, height: 10.0 }, scale).unwrap();
            assert_eq!(left.x + left.width as i32, right.x, "{scale}");
        }
    }
}
