//! Which of the texts a song has in the sources is written right: the one owner of that. People send what they hear, and the same
//! mishearing is sent again under other lengths ("Bush's salon" for "Waschesalon", five times in LRCLIB, 2026-12-27), so how many
//! times a text is there says nothing. What does is who had no part in it:
//! 1. the text YouTube Music shows for the very video, which comes from the song's publishers: where it takes a side, that is it;
//! 2. where it does not, NetEase's, which people write too and which may have the same mishearing, and the song's own title, when
//!    the two do not say the opposite of each other.
//!
//! Only the words two texts dispute are looked at, those one has and the other does not: two texts of a song share most of the
//! rest, right or wrong. Without a clear word from outside, the text the other rules chose stays.
use std::collections::{HashMap, HashSet};

use crate::text::{main_script, overlap, scripts, spelled};
use crate::types::{sings_the_title, title_sung, LyricDocument, LyricsTrackRequest};

/// The number of this rule, kept with each text it chose ([`LyricDocument::chosen_by`]): what an older one chose is looked for
/// again, once.
pub(crate) const RULE: u32 = 2;

/// Two texts that share this much of their words are of one song, whoever wrote them down.
pub(crate) const SAME_TEXT: f64 = 0.5;

/// Two texts dispute what is sung when each has this much that the other does not, by [`spelled`]'s weights: five words. Less is an
/// "ah", or how a word is spelled, which any two people write in their own way.
const DISPUTED: usize = 10;

/// How many times more of one side's words than of the other's a source has, when it is on that side.
const CLEARLY: usize = 3;

/// Who may say which text is written right.
#[derive(Clone, Copy, Default)]
pub(crate) struct Sources<'a> {
    pub ytm: Option<&'a LyricDocument>,
    pub netease: Option<&'a LyricDocument>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Told {
    /// The one of the others that is written right, where the one shown is not.
    pub better: Option<usize>,
    /// The texts dispute what is sung: one more source may change what is told here.
    pub disputed: bool,
}

/// Which of `others`, texts of the same recording as `shown`, is to be shown in its place.
pub(crate) fn best(track: &LyricsTrackRequest, shown: &LyricDocument, others: &[&LyricDocument], sources: Sources) -> Told {
    let (mut best, mut told) = (shown, Told::default());
    for (i, other) in others.iter().enumerate() {
        told.disputed |= disputed(shown, other).is_some();
        if side(track, best, other, sources) == Some(Side::Other) {
            (best, told.better) = (other, Some(i));
        }
    }
    told
}

/// Whether a title in the scripts `of_title` would be seen in `text`, were it sung there.
fn is_seen_in(of_title: &HashSet<u32>, text: &LyricDocument) -> bool {
    main_script(&text.text()).is_some_and(|script| of_title.iter().all(|own| *own == script))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Shown,
    Other,
}

/// Whether the two say the same is sung.
pub(crate) fn agree(one: &LyricDocument, other: &LyricDocument) -> bool {
    overlap(&one.text(), &other.text()) >= SAME_TEXT && disputed(one, other).is_none()
}

/// Whether `text` does not sing the track's title, though its script would show it: another text that does may be the one.
pub(crate) fn title_is_against(track: &LyricsTrackRequest, text: &LyricDocument) -> bool {
    let artists = [track.artist.as_str(), &text.artist];
    let of_title = scripts(&title_sung(&track.title, &artists));
    !of_title.is_empty() && is_seen_in(&of_title, text) && !sings_the_title(&track.title, &artists, text)
}

/// The words one text has and the other does not, and what each weighs.
type Only = HashMap<String, usize>;

/// The words only `shown` has, and only `other`: `None` when they are not two texts of one song that dispute what is sung. One
/// that has all of the other's words and more is only longer.
fn disputed(shown: &LyricDocument, other: &LyricDocument) -> Option<(Only, Only)> {
    let (shown, other) = (shown.text(), other.text());
    if overlap(&shown, &other) < SAME_TEXT {
        return None;
    }
    let (shown, other) = (spelled(&shown), spelled(&other));
    let only = |one: &Only, than: &Only| one.iter().filter(|(word, _)| !than.contains_key(*word)).map(|(word, weight)| (word.clone(), *weight)).collect::<Only>();
    let (shown, other) = (only(&shown, &other), only(&other, &shown));
    let enough = |only: &Only| only.values().sum::<usize>() >= DISPUTED;
    (enough(&shown) && enough(&other)).then_some((shown, other))
}

fn side(track: &LyricsTrackRequest, shown: &LyricDocument, other: &LyricDocument, sources: Sources) -> Option<Side> {
    let (only_shown, only_other) = disputed(shown, other)?;
    let of = |source: &LyricDocument| {
        // A text is no witness to itself.
        if [shown, other].iter().any(|text| text.source == source.source) {
            return None;
        }
        let said = spelled(&source.text());
        let has = |only: &Only| only.iter().filter(|(word, _)| said.contains_key(*word)).map(|(_, weight)| weight).sum::<usize>();
        let (shown, other) = (has(&only_shown), has(&only_other));
        let clearly = |one: usize, than: usize| one >= DISPUTED && one >= than * CLEARLY;
        if clearly(other, shown) { Some(Side::Other) } else { clearly(shown, other).then_some(Side::Shown) }
    };
    // One title for the two, without the artist either says it has.
    let artists = [track.artist.as_str(), &shown.artist, &other.artist];
    let sings = |document| sings_the_title(&track.title, &artists, document);
    // Any of it that is in another script may be sung and not be seen: "IRIS OUT" is "アイリスアウト" in the one written right.
    let of_title = scripts(&title_sung(&track.title, &artists));
    let is_seen = [shown, other].iter().all(|text| is_seen_in(&of_title, text));
    let of_the_title = match (sings(shown), sings(other)) {
        (false, true) if is_seen => Some(Side::Other),
        (true, false) if is_seen => Some(Side::Shown),
        _ => None,
    };
    sources.ytm.and_then(of).or_else(|| match (sources.netease.and_then(of), of_the_title) {
        (Some(one), Some(other)) if one != other => None,
        (netease, title) => netease.or(title),
    })
}

#[cfg(test)]
mod tests {
    use std::slice::from_ref;

    use super::*;
    use crate::types::LyricLine;

    const SHARED: &str = "walking down the long road at night with nobody near to hear me call your name again";
    const HEARD: &str = "bush salon chocolate pound soap contort";
    const SUNG: &str = "laundromat roulette melt pushbutton called crunch";

    fn text(source: &str, words: &[&str]) -> LyricDocument {
        let lines = words.iter().map(|text| LyricLine { id: String::new(), text: (*text).into(), timestamp_ms: Some(1_000), is_instrumental: false, words: vec![] }).collect();
        LyricDocument { source: source.into(), track_title: "Glass Bee".into(), artist: "Mara Vale".into(), synced: true, lines, ..Default::default() }
    }

    fn track(title: &str) -> LyricsTrackRequest {
        LyricsTrackRequest { title: title.into(), artist: "Mara Vale".into(), featured_artists: vec![], album: None, duration_ms: Some(200_000), video_id: None, source_url: None }
    }

    fn told(title: &str, shown: &LyricDocument, others: &[LyricDocument], sources: &[LyricDocument]) -> Told {
        let of = |name: &str| sources.iter().find(|source| source.source == name);
        best(&track(title), shown, &others.iter().collect::<Vec<_>>(), Sources { ytm: of("ytm"), netease: of("netease") })
    }

    const BETTER: Told = Told { better: Some(0), disputed: true };
    /// The text shown stays, and they do dispute it.
    const STAYS: Told = Told { better: None, disputed: true };
    const ALIKE: Told = Told { better: None, disputed: false };

    #[test]
    fn the_text_another_source_agrees_with_is_the_one() {
        let (heard, sung) = (text("lrclib", &[SHARED, HEARD]), text("lrclib", &[SHARED, SUNG]));
        for source in ["netease", "ytm"] {
            assert_eq!(told("Glass Bee", &heard, from_ref(&sung), &[text(source, &[SHARED, SUNG])]), BETTER);
            assert_eq!(told("Glass Bee", &sung, from_ref(&heard), &[text(source, &[SHARED, SUNG])]), STAYS);
        }
        // Half of each: it takes no side. And nobody but the two.
        let half = text("netease", &[SHARED, "bush salon chocolate pound soap", "laundromat roulette melt pushbutton called"]);
        assert_eq!(told("Glass Bee", &heard, from_ref(&sung), &[half]), STAYS);
        assert_eq!(told("Glass Bee", &heard, &[sung], &[]), STAYS);
    }

    /// "Vuelve" (2026-12-27): NetEase had the very mishearing of LRCLIB's.
    #[test]
    fn the_text_of_the_very_video_is_above_what_people_wrote() {
        let (heard, sung) = (text("lrclib", &[SHARED, HEARD]), text("lrclib", &[SHARED, SUNG]));
        let same_mistake = text("netease", &[SHARED, HEARD]);
        assert_eq!(told("Bush", &heard, from_ref(&sung), &[same_mistake.clone(), text("ytm", &[SHARED, SUNG])]), BETTER);
        // It takes no side where it has neither's words: then the others do.
        assert_eq!(told("Glass Bee", &sung, &[heard], &[same_mistake, text("ytm", &[SHARED])]), BETTER);
    }

    #[test]
    fn the_text_that_sings_the_title_is_the_one_unless_a_source_says_otherwise() {
        let (heard, sung) = (text("lrclib", &[SHARED, HEARD]), text("lrclib", &[SHARED, SUNG]));
        assert_eq!(told("Laundromat", &heard, from_ref(&sung), &[]), BETTER);
        assert_eq!(told("Laundromat", &sung, from_ref(&heard), &[]), STAYS);
        assert_eq!(told("Laundromat", &heard, from_ref(&sung), &[text("netease", &[SHARED, HEARD])]), STAYS, "one on each side");
        assert_eq!(told("10:35", &heard, &[sung], &[]), STAYS, "a title with no letters proves nothing");
        // Most of the song is in another script than its title's.
        let japanese = "夜の海をひとりで歩いた長い道のりを君は知らないまま遠くの街で新しい歌を口ずさんでいる";
        let (kana, latin) = (text("lrclib", &[japanese, "アイリスアウト ダーリンダーリンと呼ぶ"]), text("lrclib", &[japanese, "iris out darling darling to yobu koe ga"]));
        assert_eq!(told("Iris Out", &kana, &[latin], &[]), STAYS);
    }

    #[test]
    fn a_text_is_no_witness_to_itself() {
        let (heard, netease) = (text("lrclib", &[SHARED, HEARD]), text("netease", &[SHARED, SUNG]));
        assert_eq!(told("Glass Bee", &heard, from_ref(&netease), from_ref(&netease)), STAYS);
        assert_eq!(told("Glass Bee", &heard, from_ref(&netease), &[netease.clone(), text("ytm", &[SHARED, SUNG])]), BETTER);
    }

    #[test]
    fn a_few_words_a_longer_text_and_another_song_are_no_dispute() {
        let shown = text("lrclib", &[SHARED, "goin' to be alright"]);
        let witness = [text("ytm", &[SHARED, "going to be all right", SUNG])];
        for other in [vec![SHARED, "going to be all right"], vec![SHARED, "goin' to be alright", SUNG], vec![SUNG, "nothing of the other"]] {
            assert_eq!(told("Glass Bee", &shown, &[text("lrclib", &other)], &witness), ALIKE, "{other:?}");
        }
    }

    /// "Jingle Bell Rock" (2026-12-27).
    #[test]
    fn how_an_ending_is_spelled_is_no_dispute() {
        let (one, other) = ("dancin' prancin' snowin' blowin’ jinglin' glidin'", "dancing prancing snowing blowing jingling gliding");
        for one in [one.to_string(), one.to_uppercase()] {
            assert_eq!(told("Glass Bee", &text("lrclib", &[SHARED, &one]), &[text("lrclib", &[SHARED, other])], &[text("netease", &[SHARED, other])]), ALIKE, "{one}");
        }
    }

    #[test]
    fn what_has_no_spaces_is_disputed_by_its_pairs() {
        let shared = "夜の海をひとりで歩いた長い道のりを君は知らないまま遠くの街で新しい歌を口ずさんでいる";
        let sung = text("lrclib", &[shared, "選択肢ばかり並ぶ朝の光の中"]);
        let of_netease = [text("netease", &[shared, "選択肢ばかり並ぶ朝の光の中"])];
        assert_eq!(told("Glass Bee", &text("lrclib", &[shared, "洗濯の猫が"]), from_ref(&sung), &of_netease), ALIKE, "four pairs are few");
        assert_eq!(told("Glass Bee", &text("lrclib", &[shared, "洗濯の猫が笑ってる駅のホーム"]), &[sung], &of_netease), BETTER);
    }

    /// The title's own words are what is looked for, whatever the artist beside them is written in.
    #[test]
    fn the_artist_in_the_title_says_nothing_of_the_script_it_is_sung_in() {
        let japanese = "夜の海をひとりで歩いた長い道のりを君は知らないまま遠くの街で新しい歌を口ずさんでいる";
        let named = |title: &str, artist: &str| LyricsTrackRequest { artist: artist.into(), ..track(title) };
        let told = |track: &LyricsTrackRequest, shown: &str, other: &str| best(track, &text("lrclib", &[japanese, shown]), &[&text("lrclib", &[japanese, other])], Sources::default());
        let (kana, latin) = ("アイリスアウト ダーリンダーリンと呼ぶ", "iris out darling darling to yobu koe ga");
        assert_eq!(told(&named("米津玄師 - IRIS OUT", "米津玄師"), kana, latin), STAYS);
        assert_eq!(told(&named("Kenshi Yonezu - 感電 (Official Video)", "Kenshi Yonezu"), "関係ないと笑った朝の光の中", "感電したまま走り出す稲妻の夜"), BETTER);
        // Half in each: the half in the other script may be sung and not be seen.
        assert_eq!(told(&named("感電 My Blue Lightning", "米津玄師"), "感電したまま走り出すマイブルーライトニング", "感電 my blue lightning wo dakishimete hashiru"), STAYS);
    }

    /// "Love Options" (2026-12-27): two texts of it, the same words with other spaces.
    #[test]
    fn how_a_text_is_spaced_is_no_dispute() {
        let (one, other) = ("푸른 바다 위를 걸어가는 너의 노래 소리가 들려 오늘 밤에도 너를 기다려", "푸른바다 위를걸어가는 너의노래 소리가들려 오늘밤에도 너를기다려");
        assert_eq!(told("Glass Bee", &text("lrclib", &[one]), &[text("lrclib", &[other])], &[text("ytm", &[other])]), ALIKE);
        // Nor does it hide one.
        let (heard, sung) = ("비누 가게 앞에 초콜릿을 파는 사람", "세탁소의 불빛 아래서 춤추는 우리");
        assert_eq!(told("Glass Bee", &text("lrclib", &[one, heard]), &[text("lrclib", &[other, sung])], &[text("ytm", &[one, sung])]), BETTER);
    }
}
