//! The lookup end to end, against a local LRCLIB that answers as the real one does (`/api/get` by the names without case,
//! within 2 s of a length when it is given one; `/api/search` by words or by title). Invented songs only.
use std::sync::{Arc, Mutex};

use super::cache::LyricsCache;
use super::provider::{LrclibProvider, LyricsProvider, NetEaseProvider, ProviderError, ProviderHit};
use super::resolve::{Resolution, ResolutionOrigin, Resolver};
use super::LyricsTrackRequest;
use crate::playback::NowPlaying;
use async_trait::async_trait;

#[derive(Clone, Copy)]
struct Song {
    title: &'static str,
    artist: &'static str,
    seconds: u64,
    /// The first of its lines; the others say nothing of the title.
    line: &'static str,
}

const fn song(title: &'static str, artist: &'static str, seconds: u64, line: &'static str) -> Song {
    Song { title, artist, seconds, line }
}

/// What [`serve`] says to a path: the status and the body. With [`SILENCE`], it never says anything.
type Answer = Box<dyn Fn(&str) -> (u16, String) + Send>;

const SILENCE: u16 = 0;

/// A local server, and the paths it was asked, decoded.
async fn serve(answer: Answer) -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let log = asked.clone();
    tokio::spawn(async move {
        let mut silent = Vec::new();
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut buf = [0u8; 8192];
            let n = socket.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = head.split_whitespace().nth(1).unwrap_or("/");
            let (status, body) = answer(target);
            log.lock().unwrap().push(urlencoding::decode(&target.replace('+', " ")).unwrap().into_owned());
            if status == SILENCE {
                silent.push(socket);
                continue;
            }
            let reply = format!("HTTP/1.1 {status} .\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = socket.write_all(reply.as_bytes()).await;
        }
    });
    (url, asked)
}

fn param(target: &str, name: &str) -> Option<String> {
    let value = target.split(['?', '&']).find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))?;
    Some(urlencoding::decode(value).unwrap().to_lowercase())
}

fn lrclib_of(songs: Vec<Song>) -> Answer {
    Box::new(move |target| {
        let json = |(id, song): (usize, &Song)| {
            let rest: String = (1..6).map(|i| format!("\n[00:{i}5.00] ...{i}")).collect();
            serde_json::json!({ "id": id, "trackName": song.title, "artistName": song.artist, "duration": song.seconds as f64, "instrumental": false,
                "plainLyrics": song.line, "syncedLyrics": format!("[00:10.00] {}{rest}", song.line) })
        };
        let is = |own: &str, name: &str| param(target, name).is_some_and(|asked| asked == own.to_lowercase());
        if target.starts_with("/api/get?") {
            let length = param(target, "duration").map(|seconds| seconds.parse::<u64>().unwrap());
            let found = songs.iter().enumerate().find(|(_, song)| {
                is(song.title, "track_name") && is(song.artist, "artist_name") && length.is_none_or(|length| length.abs_diff(song.seconds) <= 2)
            });
            return found.map_or((404, String::new()), |found| (200, json(found).to_string()));
        }
        let has = |text: &str, field: &str| param(target, field).is_some_and(|asked| asked.split_whitespace().all(|word| text.to_lowercase().contains(word)));
        let found = songs.iter().enumerate().filter(|(_, song)| has(&format!("{} {}", song.title, song.artist), "q") || has(song.title, "track_name"));
        (200, serde_json::Value::Array(found.map(json).collect()).to_string())
    })
}

/// A source with nothing in it.
struct Empty;
#[async_trait]
impl LyricsProvider for Empty {
    fn name(&self) -> &'static str {
        "empty"
    }
    async fn fetch(&self, _: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        Ok(None)
    }
}

/// A source that answers so much later than it would.
struct Late(NetEaseProvider, std::time::Duration);
#[async_trait]
impl LyricsProvider for Late {
    fn name(&self) -> &'static str {
        self.0.name()
    }
    async fn fetch(&self, track: &LyricsTrackRequest) -> Result<Option<ProviderHit>, ProviderError> {
        tokio::time::sleep(self.1).await;
        self.0.fetch(track).await
    }
}

fn playing(title: &str, artist: &str, seconds: u64) -> LyricsTrackRequest {
    NowPlaying { title: title.into(), artist: artist.into(), duration_ms: Some(seconds * 1000), ..now_playing() }.to_request()
}

fn now_playing() -> NowPlaying {
    NowPlaying {
        source: "youtube".into(),
        title: String::new(),
        artist: String::new(),
        album: None,
        duration_ms: None,
        position_ms: 0,
        position_at_ms: 0,
        playing: true,
        video_id: None,
        rate_permille: None,
    }
}

fn first_line(out: &Resolution) -> Option<&str> {
    out.document.as_ref().map(|document| document.lines[0].text.as_str())
}

/// The first line of what is found for `track` among `songs`, asked twice: the second time it comes from the cache.
async fn found(track: LyricsTrackRequest, songs: &[Song]) -> Option<String> {
    let (url, _) = serve(lrclib_of(songs.to_vec())).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let first = resolver.resolve(&track).await;
    let again = resolver.resolve(&track).await;
    if first.document.is_some() {
        assert_eq!((first.origin, again.origin), (ResolutionOrigin::Lrclib, ResolutionOrigin::Cache), "{} / {}", track.title, track.artist);
        assert_eq!(first.document, again.document);
    }
    first_line(&first).map(String::from)
}

/// A title and an artist in each script, and a text of the song that does not say its title.
const SCRIPTS: [(&str, &str, &str); 10] = [
    ("푸른 바다", "하늘소년", "오늘도 걸어가"),
    ("青いガラスの海", "青井健二", "君と歩いた道"),
    ("ブルースカイ", "あおぞら", "君と歩いた道"),
    ("藍色的海", "林小川", "我走在路上"),
    ("Стеклянный дом", "Вера Лес", "я иду домой"),
    ("أغنية البحر", "سامي النور", "امشي في الطريق"),
    ("Γυάλινο Σπίτι", "Νίκος Ήλιος", "περπατώ στο δρόμο"),
    ("שיר הים", "דני אור", "אני הולך בדרך"),
    ("ทะเลแก้ว", "ฟ้าใส", "ฉันเดินไปตามทาง"),
    ("नीला सागर", "रवि आकाश", "मैं चलता हूँ"),
];

#[tokio::test]
async fn a_song_is_found_in_any_script() {
    for (title, artist, line) in SCRIPTS {
        let songs = [song(title, artist, 200, line)];
        // By its names, by the search alone (the catalog adds something to the title), and with the video's labels.
        assert_eq!(found(playing(title, artist, 200), &songs).await.as_deref(), Some(line), "{title}");
        let more: &'static str = Box::leak(format!("{title} (Blue)").into_boxed_str());
        assert_eq!(found(playing(title, artist, 200), &[song(more, artist, 200, line)]).await.as_deref(), Some(line), "{more}");
        assert_eq!(found(playing(&format!("{artist} - {title} (Official MV)"), artist, 200), &songs).await.as_deref(), Some(line), "{title} MV");
    }
}

/// LRCLIB takes "أنتِ" and "انت" for two words (2026-12-25), and the songs there are written either way.
#[tokio::test]
async fn a_title_is_found_without_the_marks_its_script_may_leave_out() {
    for (title, kept, artist) in [("لو أنتِ هنا", "لو انت هنا", "سامي النور"), ("שִׁיר הַיָּם", "שיר הים", "דני אור")] {
        assert_eq!(found(playing(title, artist, 200), &[song(kept, artist, 200, "la")]).await.as_deref(), Some("la"), "{title}");
    }
}

#[tokio::test]
async fn another_song_or_another_artist_of_the_same_script_is_refused() {
    for (i, (title, artist, line)) in SCRIPTS.into_iter().enumerate() {
        if [1, 2].contains(&i) {
            continue; // Two in Japanese: below.
        }
        let other_artist = ["붉은달", "", "", "王大海", "Иван Ночь", "ليلى القمر", "Μαρία Νύχτα", "רון לילה", "ดาวเหนือ", "मीरा चाँद"][i];
        assert_eq!(found(playing(title, artist, 200), &[song(title, other_artist, 200, line)]).await, None, "{title} by {other_artist}");
    }
    // Most of the letters of any two Japanese songs are the same.
    let other = song("青い空のうえ", "青井健二", 200, "海の声を聞いていた");
    assert_eq!(found(playing("海の声", "青井健二", 200), &[other]).await.as_deref(), None);
}

#[tokio::test]
async fn an_artist_named_in_another_script_is_told_by_the_title_and_the_length() {
    let kept = song("푸른 바다", "하늘소년", 200, "오늘도 걸어가");
    assert_eq!(found(playing("푸른 바다", "Sky Boy", 201), &[kept]).await.as_deref(), Some("오늘도 걸어가"));
    // The title too, when the catalog says both.
    let both = song("푸른 바다 (Blue Sea)", "하늘소년", 200, "오늘도 걸어가");
    assert_eq!(found(playing("Blue Sea", "Sky Boy", 201), &[both]).await.as_deref(), Some("오늘도 걸어가"));
    // Anyone's song of that name, with its title sung, of another length or of none known.
    let anyones = song("푸른 바다", "붉은달", 240, "푸른 바다 푸른 바다");
    assert_eq!(found(playing("푸른 바다", "Sky Boy", 200), &[anyones]).await, None);
    assert_eq!(found(LyricsTrackRequest { duration_ms: None, ..playing("푸른 바다", "Sky Boy", 200) }, &[kept]).await, None);
    // The length alone is no proof.
    assert_eq!(found(playing("Blue Sea", "Sky Boy", 200), &[song("Blue Sea of Glass", "하늘소년", 200, "blue sea")]).await, None);
    // The artist's own is preferred to one that may be theirs.
    let own = song("푸른 바다", "Sky Boy (하늘소년)", 260, "그 사람의 노래");
    assert_eq!(found(playing("푸른 바다", "Sky Boy", 200), &[kept, own]).await.as_deref(), Some("그 사람의 노래"));
}

#[tokio::test]
async fn a_video_longer_than_its_song_finds_the_lyrics() {
    let kept = song("Glass Bee", "Mara Vale", 200, "walking down the road");
    assert_eq!(found(playing("Glass Bee", "Mara Vale", 245), &[kept]).await.as_deref(), Some("walking down the road"));
    // Where there is one of the same length, it is the one.
    let live = song("Glass Bee", "Mara Vale", 245, "good evening everyone");
    assert_eq!(found(playing("Glass Bee", "Mara Vale", 245), &[kept, live]).await.as_deref(), Some("good evening everyone"));
    // It is found by its names, and needs no search: one that gives nothing takes nothing from it, and it is asked for again.
    let of_the_names = lrclib_of(vec![kept]);
    let (url, _) = serve(Box::new(move |target| if target.starts_with("/api/search") { (429, String::new()) } else { of_the_names(target) })).await;
    let hit = LrclibProvider::with_base_url(url).fetch(&playing("Glass Bee", "Mara Vale", 245)).await.unwrap().unwrap();
    assert_eq!((hit.document.lines[0].text.as_str(), hit.unanswered), ("walking down the road", true));
}

#[tokio::test]
async fn a_duet_gets_its_own_lyrics_and_not_those_of_its_version_for_one_voice() {
    let duet = || playing("Paper Moon (part. Ana Luz)", "Mara Vale", 223);
    let solo = song("Paper Moon", "Mara Vale", 223, "for one voice");
    let credited = song("Paper Moon (feat. Ana Luz)", "Mara Vale", 223, "for two voices");
    let shared = song("Paper Moon (feat. Ana Luz)", "Mara Vale, Ana Luz", 223, "kept under both");
    // No credit in the title, only in the artist, and of another length than the video.
    let uncredited = song("Paper Moon", "Mara Vale, Ana Luz", 210, "under both, uncredited");
    assert_eq!(found(duet(), &[solo, shared, credited]).await.as_deref(), Some("for two voices"));
    assert_eq!(found(duet(), &[solo, uncredited, shared]).await.as_deref(), Some("kept under both"));
    assert_eq!(found(duet(), &[solo, uncredited]).await.as_deref(), Some("under both, uncredited"));
    // Nothing better: the song's own words, for one voice.
    assert_eq!(found(duet(), &[solo]).await.as_deref(), Some("for one voice"));
}

#[tokio::test]
async fn two_artists_joined_in_the_persons_language_are_found_as_the_catalog_joins_them() {
    let kept = song("Paper Moon", "Mara Vale & Ana Luz", 223, "for two voices");
    assert_eq!(found(playing("Paper Moon", "Mara Vale e Ana Luz", 223), &[kept]).await.as_deref(), Some("for two voices"));
    // A duo whose own name has that word is asked for by it, and wins.
    let (other, duo) = (song("Paper Moon", "Nando & Beto", 223, "another's"), song("Paper Moon", "Nando e Beto", 223, "the duo's"));
    assert_eq!(found(playing("Paper Moon", "Nando e Beto", 223), &[other, duo]).await.as_deref(), Some("the duo's"));
}

#[tokio::test]
async fn a_dash_in_a_name_does_not_cut_it() {
    // "(feat. MO-Z)" was cut into a title, "Z)", that another song of the artist had.
    let other = song("Mara Vale - Wild Heart ft. MO Z", "Mara Vale", 240, "wild wild z");
    assert_eq!(found(playing("Old Dream (part. MO-Z)", "Mara Vale", 240), &[other]).await, None);
    // "Anti-Gravity" was asked for as "Gravity".
    let songs = [song("Gravity", "Mara Vale", 200, "gravity"), song("Anti-Gravity", "Mara Vale", 200, "floating")];
    assert_eq!(found(playing("Anti-Gravity", "Mara Vale", 200), &songs).await.as_deref(), Some("floating"));
    // With spaces it may part an artist or be the song's: both are looked for.
    let kept = song("Nandemo - movie ver.", "Mara Vale", 200, "nandemo");
    assert_eq!(found(playing("Nandemo - movie ver.", "Mara Vale", 200), &[kept]).await.as_deref(), Some("nandemo"));
}

#[tokio::test]
async fn a_song_named_in_english_keeps_the_language_it_is_sung_in() {
    // Sung in Japanese, with one romanized version first in the catalog.
    let japanese = |id| song(["Citron (a)", "Citron (b)", "Citron (c)"][id], "Mara Vale", 200, "君と歩いた citron の道");
    let romanized = song("Citron (z)", "Mara Vale", 200, "kimi to aruita citron no michi");
    let out = found(playing("Citron", "Mara Vale", 200), &[romanized, japanese(0), japanese(1), japanese(2)]).await;
    assert_eq!(out.as_deref(), Some("君と歩いた citron の道"));
    // Alone in the catalog, it is not refused.
    assert_eq!(found(playing("Citron", "Mara Vale", 200), &[japanese(0)]).await.as_deref(), Some("君と歩いた citron の道"));
    // Sung in English, with a Chinese translation first ("Back to You", 2026-07-19).
    let english = |id| song(["Way Back (a)", "Way Back (b)"][id], "Mara Vale", 200, "on my way back");
    let translated = song("Way Back (z)", "Mara Vale", 200, "我走在回去的路上");
    let out = found(playing("Way Back", "Mara Vale", 200), &[translated, english(0), english(1)]).await;
    assert_eq!(out.as_deref(), Some("on my way back"));
}

#[tokio::test]
async fn a_player_with_no_artist_has_it_in_the_title() {
    let kept = song("Glass Bee", "Mara Vale", 200, "walking down the road");
    assert_eq!(found(playing("Mara Vale - Glass Bee (Official Video)", "", 200), &[kept]).await.as_deref(), Some("walking down the road"));
    assert_eq!(found(playing("Glass Bee", " ", 200), &[kept]).await, None);
}

#[tokio::test]
async fn lyrics_found_where_a_better_question_got_no_answer_are_shown_and_not_kept() {
    let duet = playing("Paper Moon (part. Ana Luz)", "Mara Vale", 223);
    let solo = song("Paper Moon", "Mara Vale", 223, "for one voice");
    let shared = song("Paper Moon", "Mara Vale, Ana Luz", 223, "for two voices");
    // While the service is busy it refuses the song's questions with both artists, or the ones with the first alone.
    for both_refused in [true, false] {
        let busy = Arc::new(Mutex::new(true));
        let (songs, still) = (lrclib_of(vec![solo, shared]), busy.clone());
        let refuses = move |target: &str| {
            param(target, "track_name").is_some_and(|title| title == "paper moon")
                && param(target, "artist_name").is_some_and(|artist| artist.contains("ana luz") == both_refused)
        };
        let (url, _) = serve(Box::new(move |target| if *still.lock().unwrap() && refuses(target) { (429, String::new()) } else { songs(target) })).await;
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
        let first = resolver.resolve(&duet).await;
        *busy.lock().unwrap() = false;
        let again = resolver.resolve(&duet).await;
        // A question of less worth than the one answered takes nothing from its lyrics, but could have said whose their times are.
        let shown = if both_refused { "for one voice" } else { "for two voices" };
        assert_eq!((first_line(&first), first.origin), (Some(shown), ResolutionOrigin::Lrclib));
        assert_eq!((first_line(&again), again.origin), (Some("for two voices"), ResolutionOrigin::Lrclib));
        assert_eq!(resolver.resolve(&duet).await.origin, ResolutionOrigin::Cache);
    }
}

#[tokio::test]
async fn a_question_with_no_answer_is_no_miss() {
    // LRCLIB refuses the exact questions (HTTP 429, too many at once), and its search gives another song.
    let search = lrclib_of(vec![song("Paper Boat", "Mara Vale", 200, "row row"), song("Bee", "Mara Vale", 200, "buzz")]);
    let (url, asked) = serve(Box::new(move |target| if target.starts_with("/api/get") { (429, String::new()) } else { search(&target.replace("Glass%20", "")) })).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let out = resolver.resolve(&playing("Glass Paper Bee Song", "Mara Vale", 200)).await;
    assert_eq!((out.document, out.provider_failed), (None, true));
    // At most two questions for each name of a song of one artist, and two searches.
    let asked = asked.lock().unwrap().clone();
    assert!(asked.len() <= 4, "{asked:?}");
}

/// NetEase with one song, which is found whatever is searched.
async fn netease_with(title: &'static str, artist: &'static str, duration: u64, line: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    serve(Box::new(move |target| {
        let lines: String = (1..8).map(|i| format!("[00:{i}0.00]{line} {i}\n")).collect();
        let body = if target.starts_with("/api/search") {
            serde_json::json!({ "code": 200, "result": { "songs": [{ "id": 1, "name": title, "artists": [{ "name": artist }], "duration": duration }] } })
        } else {
            serde_json::json!({ "code": 200, "lrc": { "lyric": lines } })
        };
        (200, body.to_string())
    }))
    .await
}

#[tokio::test]
async fn netease_is_asked_for_the_song_and_judged_as_lrclib_is() {
    let ask = |track: LyricsTrackRequest, url: String| async move {
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(Arc::new(Empty), Arc::new(NetEaseProvider::with_base_url(url)), LyricsCache::open(dir.path().to_path_buf()));
        resolver.resolve(&track).await.origin
    };
    // A VEVO channel, a video's labels and a guest's credit are no part of the song's names.
    let (url, asked) = netease_with("Glass Bee", "Mara Vale", 200_000, "walking").await;
    let video = playing("Glass Bee (part. Ana Luz) (Official Video)", "MaraValeVEVO", 200);
    assert_eq!(ask(video, url).await, ResolutionOrigin::NetEase);
    assert!(asked.lock().unwrap()[0].contains("s=Mara Vale Glass Bee&"), "{asked:?}");
    // In its own script, in Traditional or Simplified, and with the artist's name in another script.
    for (title, artist, length, origin) in [
        ("藍色的海", "林小川", 200, ResolutionOrigin::NetEase),
        ("蓝色的海", "Lin Xiaochuan", 201, ResolutionOrigin::NetEase),
        ("蓝色的海", "Lin Xiaochuan", 230, ResolutionOrigin::NotFound),
        ("藍色的海", "王大海", 200, ResolutionOrigin::NotFound),
    ] {
        let (url, _) = netease_with("蓝色的海", "林小川", 200_000, "我走在路上").await;
        assert_eq!(ask(playing(title, artist, length), url).await, origin, "{title} / {artist}");
    }
}

/// Each source says which of its lyrics these are, the very ones that were chosen, and the disk keeps it.
#[tokio::test]
async fn the_lyrics_bring_their_number_in_the_catalog_and_the_cache_keeps_it() {
    let twice = |track: LyricsTrackRequest, lrclib: Arc<dyn LyricsProvider>, netease: Arc<dyn LyricsProvider>| async move {
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(lrclib, netease, LyricsCache::open(dir.path().to_path_buf()));
        let first = resolver.resolve(&track).await;
        let again = resolver.resolve(&track).await;
        [first, again].map(|out| (out.origin, out.document.unwrap().catalog_id))
    };
    // By its very names (`/api/get`), and by a search, which finds another artist's too.
    let songs = [song("Glass Bee", "Ana Luz", 200, "another's"), song("Paper Boat", "Mara Vale", 200, "row"), song("Glass Bee", "Mara Vale", 200, "buzz")];
    for (title, number) in [("Paper Boat", 1), ("Glass Bee (Official Video)", 2)] {
        let (url, _) = serve(lrclib_of(songs.to_vec())).await;
        let asked = twice(playing(title, "Mara Vale", 200), Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty)).await;
        assert_eq!(asked, [(ResolutionOrigin::Lrclib, Some(number)), (ResolutionOrigin::Cache, Some(number))], "{title}");
    }
    let (url, asked) = serve(Box::new(|target| {
        let found = |id: u32, artist: &str| serde_json::json!({ "id": id, "name": "Glass Bee", "artists": [{ "name": artist }], "duration": 200_000 });
        let lines: String = (1..8).map(|i| format!("[00:{i}0.00]walking {i}\n")).collect();
        let body = if target.starts_with("/api/search") {
            serde_json::json!({ "code": 200, "result": { "songs": [found(11, "Ana Luz"), found(1_901_371_647, "Mara Vale")] } })
        } else {
            serde_json::json!({ "code": 200, "lrc": { "lyric": lines } })
        };
        (200, body.to_string())
    }))
    .await;
    let [first, _] = twice(playing("Glass Bee", "Mara Vale", 200), Arc::new(Empty), Arc::new(NetEaseProvider::with_base_url(url))).await;
    assert_eq!(first, (ResolutionOrigin::NetEase, Some(1_901_371_647)));
    assert!(asked.lock().unwrap()[1].contains("id=1901371647&"), "the lyrics are that song's");
}

#[tokio::test]
async fn another_artists_song_of_the_same_name_is_never_the_tracks() {
    // Artists that share a word, as many do: "The …", "Lil …", "MC …".
    for (own, other) in [("The Glass Bees", "The Paper Boats"), ("Lil Glass", "Lil Paper"), ("MC Vidro", "MC Papel"), ("Glass", "Glass Animals Club")] {
        assert_eq!(found(playing("Paper Boat", own, 200), &[song("Paper Boat", other, 200, "row my paper boat")]).await, None, "{own} / {other}");
    }
}

#[tokio::test]
async fn a_title_that_says_its_recording_gets_the_song_and_no_other() {
    let songs = [
        song("Paper Boat", "Mara Vale", 200, "row row"),
        song("Glass Bee - Remastered 2011", "Mara Vale", 180, "buzz"),
        song("Remastered 2011", "Paper Boat", 200, "somebody else's"),
    ];
    for title in ["Paper Boat - Remastered 2011", "Paper Boat - 2011 Remaster", "Paper Boat - Live at the Hall", "Paper Boat (feat. Ana Luz) - Remastered 2011"] {
        assert_eq!(found(playing(title, "Mara Vale", 200), &songs).await.as_deref(), Some("row row"), "{title}");
    }
}

#[tokio::test]
async fn a_dash_or_a_colon_in_a_songs_name_does_not_make_it_an_artist() {
    let songs = [song("Re: Paper Boat", "Mara Vale", 200, "mine"), song("Paper Boat", "Re", 200, "another's"), song("Glass Bee - From the Film", "Mara Vale", 180, "buzz")];
    assert_eq!(found(playing("Re: Paper Boat", "Mara Vale", 200), &songs).await.as_deref(), Some("mine"));
    assert_eq!(found(playing("Glass Bee - From the Film", "Mara Vale", 180), &songs).await.as_deref(), Some("buzz"));
    // On somebody else's channel the title says who sings, with a dash or a colon.
    let songs = [song("Paper Boat", "Mara Vale", 200, "mine")];
    for title in ["Mara Vale - Paper Boat", "Mara Vale: Paper Boat (Official Video)", "Paper Boat - Mara Vale"] {
        assert_eq!(found(playing(title, "Mara Vale", 200), &songs).await.as_deref(), Some("mine"), "{title}");
    }
    for title in ["Mara Vale - Paper Boat", "Mara Vale: Paper Boat (Official Video)"] {
        assert_eq!(found(playing(title, "Some Label", 200), &songs).await.as_deref(), Some("mine"), "{title}");
    }
}

#[tokio::test]
async fn a_translation_never_takes_the_place_of_what_is_sung() {
    // The one with the player's length is what the song says in English.
    let songs = [song("Glass", "青井Band", 326, "君と歩いた道"), song("Glass", "青井Band", 336, "the road we walked")];
    assert_eq!(found(playing("Glass", "青井Band", 336), &songs).await.as_deref(), Some("君と歩いた道"));
    // Most people sent how it reads, and with the player's length.
    let songs = [song("青い海", "Mara", 200, "aoi umi wo aruita"), song("青い海", "Mara", 170, "aoi umi wo aruita"), song("青い海", "Mara", 230, "青い海を歩いた")];
    assert_eq!(found(playing("青い海", "Mara", 200), &songs).await.as_deref(), Some("青い海を歩いた"));
    assert_eq!(found(playing("青い海", "Mara", 200), &songs[..2]).await.as_deref(), Some("aoi umi wo aruita"));
    // Sung in English: there is no other.
    let songs = [song("Glass", "青井Band", 336, "the road we walked")];
    assert_eq!(found(playing("Glass", "青井Band", 336), &songs).await.as_deref(), Some("the road we walked"));
}

#[tokio::test]
async fn a_title_of_a_labels_channel_names_the_artist_and_the_song() {
    let songs = [song("Paper Boat", "MaraVale", 200, "mine"), song("Paper Boat", "Some Label", 200, "another's")];
    for title in ["MaraVale (마라) 'Paper Boat' Official MV", "MaraVale「Paper Boat」Music Video", "MaraVale - Paper Boat / Big Label", "MaraVale - Paper Boat [Official Video] #Paper"] {
        assert_eq!(found(playing(title, "Big Label", 200), &songs).await.as_deref(), Some("mine"), "{title}");
    }
}

/// NetEase has words for it, and LRCLIB says that nothing is sung in it.
#[tokio::test]
async fn an_instrumental_never_gets_the_words_of_its_sung_version() {
    let instrumental = r#"{"id":1,"trackName":"Paper Boat","artistName":"Mara Vale","duration":200.0,"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
    let sung = r#"[{"id":2,"trackName":"Paper Boat","artistName":"Mara Vale feat. Ana Luz","duration":210.0,"instrumental":false,"plainLyrics":"row my paper boat","syncedLyrics":null}]"#;
    let answer = |target: &str| if target.starts_with("/api/get") { (200, instrumental.to_string()) } else { (200, sung.to_string()) };
    let (lrclib, _) = serve(Box::new(answer)).await;
    // The mark is a person's, and is wrong on some sung songs ("한 페이지가 될 수 있게" by DAY6): the very song, which sings its title,
    // says so.
    let (own, label) = (playing("Paper Boat", "Mara Vale", 200), playing("Mara Vale - Paper Boat", "Big Label", 200));
    for (track, artist, length, line, origin) in [
        (&own, "Mara Vale", 200_000, "somebody wrote this", ResolutionOrigin::NotFound),
        (&own, "Mara Vale", 230_000, "row my paper boat", ResolutionOrigin::NotFound),
        (&own, "Mara Vale, Ana Luz", 200_000, "row my paper boat", ResolutionOrigin::NotFound),
        (&own, "Mara Vale", 200_000, "row my paper boat", ResolutionOrigin::NetEase),
        (&label, "Mara Vale", 200_000, "row my paper boat", ResolutionOrigin::NetEase),
        (&label, "Mara Vale, Ana Luz", 200_000, "row my paper boat", ResolutionOrigin::NotFound),
    ] {
        let (netease, _) = netease_with("Paper Boat", artist, length, line).await;
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(lrclib.clone())), Arc::new(NetEaseProvider::with_base_url(netease)), LyricsCache::open(dir.path().to_path_buf()));
        let out = resolver.resolve(track).await;
        assert_eq!((out.document.is_some(), out.origin, out.provider_failed), (origin == ResolutionOrigin::NetEase, origin, false), "{} {artist} {length} {line}", track.title);
    }
}

/// A title with no letters is sung in no words: nothing says the mark is wrong.
#[tokio::test]
async fn an_instrumental_with_no_letters_in_its_title_stays_one() {
    let instrumental = r#"{"id":1,"trackName":"10:35","artistName":"Mara Vale","duration":200.0,"instrumental":true,"plainLyrics":null,"syncedLyrics":null}"#;
    let (lrclib, _) = serve(Box::new(move |target| if target.starts_with("/api/get") { (200, instrumental.to_string()) } else { (200, "[]".to_string()) })).await;
    let (netease, _) = netease_with("10:35", "Mara Vale", 200_000, "somebody wrote this").await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(lrclib)), Arc::new(NetEaseProvider::with_base_url(netease)), LyricsCache::open(dir.path().to_path_buf()));
    assert_eq!(resolver.resolve(&playing("10:35", "Mara Vale", 200)).await.origin, ResolutionOrigin::NotFound);
}

/// Under the same names, how it reads has the player's length, and what is sung another.
#[tokio::test]
async fn of_two_scripts_under_the_same_names_the_one_most_people_sent_is_sung() {
    let (sung, reads) = ("海まで歩いた glass の道", "umi made aruita glass no michi");
    let of = |line, seconds| song("Glass Bee", "Mara Vale", seconds, line);
    let more = [song("Glass Bee (a)", "Mara Vale", 230, sung), song("Glass Bee (b)", "Mara Vale", 230, sung)];
    assert_eq!(found(playing("Glass Bee", "Mara Vale", 200), &[of(sung, 230), of(reads, 200), more[0], more[1]]).await.as_deref(), Some(sung));
    // Sung in English, with a translation that is not what most people sent.
    let more = [song("Glass Bee (a)", "Mara Vale", 230, reads), song("Glass Bee (b)", "Mara Vale", 230, reads)];
    assert_eq!(found(playing("Glass Bee", "Mara Vale", 200), &[of(reads, 230), of(sung, 200), more[0], more[1]]).await.as_deref(), Some(reads));
}

#[tokio::test]
async fn a_track_longer_than_lrclib_takes_is_asked_for_without_its_length() {
    let (url, asked) = serve(lrclib_of(vec![song("Paper Boat", "Mara Vale", 4000, "row row")])).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    assert_eq!(first_line(&resolver.resolve(&playing("Paper Boat", "Mara Vale", 4000)).await), Some("row row"));
    assert!(asked.lock().unwrap().iter().all(|asked| !asked.contains("duration=")));
}

/// The length of the recording the times of what is found for `track` are of.
async fn length_of_the_times(track: LyricsTrackRequest, songs: &[Song]) -> Option<u64> {
    let (url, _) = serve(lrclib_of(songs.to_vec())).await;
    LrclibProvider::with_base_url(url).fetch(&track).await.unwrap().unwrap().document.length_ms
}

/// Of 7294 pairs of LRCLIB's with one name and two lengths, 4931 have the same times (2026-12-26): "TQG" is there as long as its
/// clip, with the times of the song.
#[tokio::test]
async fn lyrics_sent_again_with_the_length_of_a_clip_have_the_times_of_the_song() {
    let line = "walking down the road";
    let (own, clips) = (song("Glass Bee", "Mara Vale", 198, line), song("Glass Bee", "Mara Vale", 217, line));
    // Every song here has the same times, the last at 55 s.
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 217), &[own, clips]).await, Some(198_000));
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 198), &[own, clips]).await, Some(198_000));
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 217), &[clips]).await, Some(217_000), "nothing says otherwise");
    let cut = song("Glass Bee", "Mara Vale", 40, line);
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 217), &[cut, clips]).await, Some(217_000), "too short for its own times");
}

/// Lyrics kept are never asked for again: with whose times they have still to be told, they would light the wrong line for ever.
#[tokio::test]
async fn lyrics_whose_times_are_not_told_yet_are_shown_and_asked_for_again() {
    let songs = vec![song("Glass Bee", "Mara Vale", 198, "walking down the road"), song("Glass Bee", "Mara Vale", 217, "walking down the road")];
    let (failing, kept) = (Arc::new(std::sync::atomic::AtomicBool::new(true)), lrclib_of(songs));
    let fails = failing.clone();
    let any_length = move |target: &str| target.starts_with("/api/get?") && param(target, "duration").is_none();
    let (url, _) = serve(Box::new(move |target| if any_length(target) && fails.load(std::sync::atomic::Ordering::SeqCst) { (503, String::new()) } else { kept(target) })).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let mut told = vec![];
    for _ in 0..3 {
        let out = resolver.resolve(&playing("Glass Bee", "Mara Vale", 217)).await;
        told.push((out.origin, out.document.unwrap().length_ms.unwrap()));
        failing.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    assert_eq!(told, [(ResolutionOrigin::Lrclib, 217_000), (ResolutionOrigin::Lrclib, 198_000), (ResolutionOrigin::Cache, 198_000)]);
}

/// What a title says of the recording is no name, but this one says that nothing is sung.
#[tokio::test]
async fn a_title_that_says_instrumental_never_gets_the_words() {
    let songs = [song("Glass Bee", "Mara Vale", 200, "walking down the road"), song("Glass Bee", "Ana Luz", 200, "another's")];
    for title in ["Glass Bee - Instrumental", "Glass Bee (Instrumental)", "Glass Bee (Official Instrumental)", "Glass Bee (Inst.)", "Glass Bee - Instrumental - YouTube", "Glass Bee (Official Inst. Ver.)", "Mara Vale - Glass Bee [Instrumental Version]"] {
        assert_eq!(found(playing(title, "Mara Vale", 200), &songs).await, None, "{title}");
        let (netease, _) = netease_with("Glass Bee", "Mara Vale", 200_000, "walking down the road").await;
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(Arc::new(Empty), Arc::new(NetEaseProvider::with_base_url(netease)), LyricsCache::open(dir.path().to_path_buf()));
        let out = resolver.resolve(&playing(title, "Mara Vale", 200)).await;
        assert_eq!((out.document, out.provider_failed), (None, false), "{title}");
    }
    // A song may be called so.
    assert_eq!(found(playing("Instrumental", "Mara Vale", 200), &[song("Instrumental", "Mara Vale", 200, "la")]).await.as_deref(), Some("la"));
}

#[tokio::test]
async fn a_song_named_as_a_recording_or_a_year_is_not_any_song_of_that_recording() {
    for name in ["Acoustic", "Live", "Intro", "Demo", "1999"] {
        let other: &'static str = Box::leak(format!("Glass Bee ({name})").into_boxed_str());
        assert_eq!(found(playing(name, "Mara Vale", 200), &[song(other, "Mara Vale", 200, "walking down the road")]).await, None, "{name}");
        assert_eq!(found(playing(other, "Mara Vale", 200), &[song(name, "Mara Vale", 200, "somebody else")]).await, None, "{other}");
    }
}

#[tokio::test]
async fn one_translation_does_not_win_over_what_most_people_sent() {
    let english = |id: usize| song(["Blue Sea (a)", "Blue Sea (b)", "Blue Sea (c)", "Blue Sea (d)", "Blue Sea (e)"][id], "Mara Vale", 200, "the blue sea at night");
    for translated in ["Blue Sea (藍色的海)", "Blue Sea (中文翻译)"] {
        let songs = [song(translated, "Mara Vale", 200, "我走在藍色的海邊"), english(0), english(1), english(2), english(3), english(4)];
        assert_eq!(found(playing("Blue Sea", "Mara Vale", 200), &songs).await.as_deref(), Some("the blue sea at night"), "{translated}");
    }
}

/// The artist and the title as the player gave them are the song's before any part of the title is.
#[tokio::test]
async fn a_name_that_reads_as_an_artist_and_a_song_is_the_players_first() {
    for (title, artist, song_there) in [
        ("Meu Bem-Querer", "Meu Bem", "Querer"),
        ("The Star-Spangled Banner", "The Star", "Spangled Banner"),
        ("Your Ex-Lover Is Dead", "Your Ex", "Lover Is Dead"),
        ("Glass Bee - From \"Winter\"", "Glass Bee", "From \"Winter\""),
        ("Glass Bee - From the Film", "Glass Bee", "From the Film"),
        ("Glass Bee - Part 2", "Glass Bee", "Part 2"),
        ("911 / Mr. Glass", "911", "Mr. Glass"),
        ("She Said 'No'", "She Said", "No"),
        ("Re: Paper Boat", "Re", "Paper Boat"),
    ] {
        let (mine, decoys) = (song(title, "Mara Vale", 200, "mine"), [song(song_there, artist, 200, "another's"), song(artist, song_there, 200, "another's")]);
        assert_eq!(found(playing(title, "Mara Vale", 200), &[decoys[0], decoys[1], mine]).await.as_deref(), Some("mine"), "{title}");
    }
    // What says only the recording, or where the song is from, is left out of it.
    for title in ["Glass Bee - Slowed + Reverb", "Glass Bee - Slowed Down", "Glass Bee - From \"Winter\"", "Glass Bee【歌詞付き】"] {
        let songs = [song("Slowed Down", "Glass Bee", 200, "another's"), song("Slowed + Reverb", "Glass Bee", 200, "another's"), song("Glass Bee", "Mara Vale", 200, "mine")];
        assert_eq!(found(playing(title, "Mara Vale", 200), &songs).await.as_deref(), Some("mine"), "{title}");
    }
}

/// However a name reads, `/api/get` is asked for it as it came.
#[tokio::test]
async fn an_artist_is_always_asked_for_as_the_player_gives_it() {
    for artist in ["Miyagi & Эндшпиль", "RADWIMPS & 十明", "BTS / 방탄소년단", "青井Band", "三代目 J SOUL BROTHERS", "(G)I-DLE", "GEM鄧紫棋"] {
        let artist: &'static str = artist;
        let (url, asked) = serve(lrclib_of(vec![])).await;
        let _ = LrclibProvider::with_base_url(url).fetch(&playing("Glass Bee", artist, 200)).await;
        let asked = asked.lock().unwrap().clone();
        let as_it_came = |asked: &String| asked.starts_with("/api/get") && asked.contains(&format!("artist_name={artist}&")) || asked.ends_with(&format!("artist_name={artist}"));
        assert!(asked.iter().any(as_it_came), "{artist}: {asked:?}");
        assert_eq!(found(playing("Glass Bee", artist, 200), &[song("Glass Bee", artist, 200, "mine")]).await.as_deref(), Some("mine"), "{artist}");
    }
}

#[tokio::test]
async fn a_player_that_says_a_length_of_nothing_says_none() {
    let songs = [song("Glass Bee", "Mara Vale", 200, "walking down the road")];
    assert_eq!(playing("Glass Bee", "Mara Vale", 0).duration_ms, None);
    let (url, asked) = serve(lrclib_of(songs.to_vec())).await;
    let track = LyricsTrackRequest { duration_ms: Some(0), ..playing("Glass Bee", "Mara Vale", 200) };
    assert!(LrclibProvider::with_base_url(url).fetch(&track).await.unwrap().is_some());
    assert!(asked.lock().unwrap().iter().all(|asked| !asked.contains("duration=")), "LRCLIB refuses it");
    let (netease, _) = netease_with("Glass Bee", "Mara Vale", 0, "walking").await;
    let hit = NetEaseProvider::with_base_url(netease).fetch(&playing("Glass Bee", "Mara Vale", 200)).await.unwrap().unwrap();
    assert_eq!((hit.document.length_ms, hit.duration_ms), (None, None));
}

/// A search has other artists' songs too, and one with the same times by chance says nothing of this one's.
#[tokio::test]
async fn the_times_of_another_artists_song_say_nothing_of_this_ones() {
    let own = song("Glass Bee (Deluxe)", "Mara Vale", 217, "walking down the road");
    let other = song("Glass Bee (Deluxe)", "Ana Luz", 198, "a glass bee");
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 217), &[own, other]).await, Some(217_000));
    assert_eq!(length_of_the_times(playing("Glass Bee", "Mara Vale", 217), &[own, Song { seconds: 198, ..own }]).await, Some(198_000));
}

/// No name a player may send stops the lookup: each of these beside each, as a title and as an artist.
#[test]
fn no_name_breaks_the_rules_of_names() {
    let pieces = [
        "İ", "ẞ", "ŉ", "ǅ", "\u{3000}", "\u{a0}", "'", "\"", "“", "「", "」", "《", "【", "】", "(", ")", "（", "[", "]", " - ", "-", ": ", " | ", "／", " / ", "&", " and ", " E ", " x ", ",", "#", "The", "a",
        "VEVO", " - Topic", "feat. ", "(feat. ", "Live", "- Live at ", "Remastered 2011", "Instrumental", "(Inst.)", "from \"", "Mc ", "嵐", "비", "\u{301}", "\u{200f}", "🎵", "",
    ];
    for (i, one) in pieces.iter().enumerate() {
        for (j, other) in pieces.iter().enumerate() {
            let third = if (i + j) % 2 == 0 { "" } else { "嵐" };
            let (name, reverse) = (format!("{one}{other}{third}"), format!("{third}{other} {one}"));
            for (title, artist) in [(&name, &reverse), (&reverse, &name)] {
                let track = playing(title, artist, 200);
                let _ = super::lrclib::names_for_test(&track);
                let _ = super::guards::evidence(&track, title, true);
                let _ = super::guards::is_another_artists(&track, artist, title, Some(200_000));
                let _ = crate::track_normalization::same_title(title, artist, &[artist, title]);
                let _ = crate::track_normalization::says_instrumental(title, artist);
            }
        }
    }
}

/// The search is asked which of two scripts is sung. One that never answers takes nothing away: the lyrics found are shown in time,
/// and asked for again the next time.
#[tokio::test]
async fn lyrics_already_found_are_never_lost_to_a_slow_search() {
    for (title, songs) in [
        ("Glass Bee", vec![song("Glass Bee", "Mara Vale", 230, "海まで歩いた道"), song("Glass Bee", "Mara Vale", 200, "umi made aruita")]),
        ("青い海", vec![song("青い海", "Mara Vale", 200, "umi made aruita")]),
    ] {
        let catalog = lrclib_of(songs);
        let (url, _) = serve(Box::new(move |target| if target.starts_with("/api/search") { (SILENCE, String::new()) } else { catalog(target) })).await;
        let dir = tempfile::tempdir().unwrap();
        let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
        let track = playing(title, "Mara Vale", 200);
        let out = resolver.resolve(&track).await;
        assert_eq!((first_line(&out), out.origin), (Some("umi made aruita"), ResolutionOrigin::Lrclib), "{title}");
        assert_eq!(resolver.resolve(&track).await.origin, ResolutionOrigin::Lrclib, "{title}");
    }
}

/// Of several searches, one that never answers does not silence the others: what they say decides, for now.
#[tokio::test]
async fn a_search_that_never_answers_does_not_silence_the_others() {
    let sung = "海まで歩いた道";
    let catalog = lrclib_of(vec![song("Glass Bee", "Mara Vale", 230, sung), song("Glass Bee", "Mara Vale", 200, "umi made aruita"), song("Glass Bee (a)", "Mara Vale", 230, sung), song("Glass Bee (b)", "Mara Vale", 230, sung)]);
    let (url, asked) = serve(Box::new(move |target| if target.starts_with("/api/search?track_name") { (SILENCE, String::new()) } else { catalog(target) })).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(Empty), LyricsCache::open(dir.path().to_path_buf()));
    let track = playing("Glass Bee", "Mara Vale", 200);
    for _ in 0..2 {
        let out = resolver.resolve(&track).await;
        assert_eq!((first_line(&out), out.origin), (Some(sung), ResolutionOrigin::Lrclib));
    }
    assert!(asked.lock().unwrap().iter().any(|path| path.starts_with("/api/search?track_name")));
}

#[tokio::test]
async fn a_duet_is_the_seconds_song_too() {
    for (duet, second) in [("Ana Luz & Coldwater", "Coldwater"), ("Ana Luz & The Glasses", "The Glasses"), ("Ana Luz e ROSÁ", "ROSÁ")] {
        assert_eq!(found(playing("Glass Bee", second, 200), &[song("Glass Bee", duet, 200, "walking")]).await.as_deref(), Some("walking"), "{second}");
        assert_eq!(found(playing("Glass Bee", duet, 200), &[song("Glass Bee", second, 200, "walking")]).await.as_deref(), Some("walking"), "{duet}");
    }
}

#[tokio::test]
async fn two_channels_are_not_one_artist() {
    assert_eq!(found(playing("Glass Bee", "嵐 LIVE", 200), &[song("Glass Bee", "米津玄師 LIVE", 200, "walking")]).await, None);
}

/// The real answers for "Waschesalon" (2026-12-27): LRCLIB's six records, five of them with the text somebody misheard, and
/// NetEase's. Of each text only the four lines that tell them apart are here.
#[tokio::test]
async fn a_text_misheard_and_sent_five_times_loses_to_the_one_written_right() {
    let sources = |netease: bool, misheard_only: bool| -> Answer {
        let mut records: Vec<serde_json::Value> = serde_json::from_str(include_str!("fixtures/waschesalon-lrclib.json")).unwrap();
        records.retain(|record| !misheard_only || record["id"] != 38_557_095);
        let of_netease: serde_json::Value = serde_json::from_str(include_str!("fixtures/waschesalon-netease.json")).unwrap();
        Box::new(move |target| {
            if target.starts_with("/api/search/get") {
                return (200, if netease { of_netease["search"].to_string() } else { r#"{"code":200,"result":{}}"#.into() });
            }
            if target.starts_with("/api/song/lyric") {
                return (200, of_netease["lyric"].to_string());
            }
            if target.starts_with("/api/search") {
                return (200, serde_json::to_string(&records).unwrap());
            }
            let is = |record: &serde_json::Value, field: &str, name: &str| param(target, name) == record[field].as_str().map(str::to_lowercase);
            let near = |record: &serde_json::Value| {
                let length = param(target, "duration").map(|seconds| seconds.parse::<f64>().unwrap());
                length.is_none_or(|length| record["duration"].as_f64().is_some_and(|own| (own - length).abs() <= 2.0))
            };
            let found = records.iter().find(|record| is(record, "trackName", "track_name") && is(record, "artistName", "artist_name") && near(record));
            found.map_or((404, String::new()), |record| (200, record.to_string()))
        })
    };
    // As YouTube Music's page says it, by the hub's own door; and with NetEase silent, by the title alone.
    let track = NowPlaying { title: "Rebecca Black - Waschesalon (Official Visualizer)".into(), artist: "rebecca\u{2063}\u{2064}\u{2063}".into(), album: Some("Age of the Exhibitionist".into()), duration_ms: Some(192_700), ..now_playing() };
    let request = track.readable().to_request();
    // NetEase comes last, as it does: LRCLIB's text is not shown alone, not even where it is the only one LRCLIB has.
    let resolver = |url: String, dir: &tempfile::TempDir| {
        let netease = Late(NetEaseProvider::with_base_url(url.clone()), std::time::Duration::from_millis(300));
        Resolver::new(Arc::new(LrclibProvider::with_base_url(url)), Arc::new(netease), LyricsCache::open(dir.path().to_path_buf()))
    };
    let (url, _) = serve(sources(true, true)).await;
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(resolver(url, &dir).resolve(&request).await.origin, ResolutionOrigin::NetEase);
    for netease in [true, false] {
        let (url, _) = serve(sources(netease, false)).await;
        let dir = tempfile::tempdir().unwrap();
        let resolver = resolver(url, &dir);
        assert_eq!(request.artist, "rebecca");
        for origin in [ResolutionOrigin::Lrclib, ResolutionOrigin::Cache] {
            let out = resolver.resolve(&request).await;
            assert_eq!((out.origin, out.document.unwrap().catalog_id), (origin, Some(38_557_095)), "NetEase: {netease}");
        }
    }
}

/// "Resenha dos Amigos 2.0" (2026-12-27): the song's page credits four guests in its title, and the record written right credits
/// none, so a search by the whole title does not find it.
#[tokio::test]
async fn the_other_texts_of_a_song_are_looked_for_without_its_guests() {
    let record = |id: i64, title: &str, words: &str| {
        let shared = "[00:01.00]walking down the long road at night with nobody near\n[00:05.00]to hear me call your name again";
        serde_json::json!({ "id": id, "trackName": title, "artistName": "Mara Vale", "albumName": "", "duration": 200.0, "instrumental": false, "plainLyrics": null, "syncedLyrics": format!("{shared}\n[00:09.00]{words}") }).to_string()
    };
    let heard = record(1, "Laundromat (feat. Ana Reis)", "bush salon chocolate pound soap contort");
    let sung = record(2, "Laundromat", "laundromat roulette melt pushbutton called crunch");
    let answer: Answer = Box::new(move |target| match target {
        search if search.starts_with("/api/search?") => (200, if search.contains("feat") { format!("[{heard}]") } else { format!("[{heard},{sung}]") }),
        song if song.starts_with("/api/get") => (200, heard.clone()),
        _ => (200, r#"{"code":200,"result":{}}"#.into()),
    });
    let (url, _) = serve(answer).await;
    let dir = tempfile::tempdir().unwrap();
    let resolver = Resolver::new(Arc::new(LrclibProvider::with_base_url(url.clone())), Arc::new(NetEaseProvider::with_base_url(url)), LyricsCache::open(dir.path().to_path_buf()));
    let track = NowPlaying { title: "Laundromat (feat. Ana Reis)".into(), artist: "Mara Vale".into(), duration_ms: Some(200_000), ..now_playing() };
    assert_eq!(resolver.resolve(&track.to_request()).await.document.unwrap().catalog_id, Some(2));
}

/// The song is there in two scripts, so the search says which is sung: the other texts in that one come with it.
#[tokio::test]
async fn a_song_in_two_scripts_keeps_the_other_texts_of_what_is_sung() {
    let (heard, sung, reads) = ("海まで歩いた石鹸の道", "海まで歩いた硝子の道", "umi made aruita garasu no michi");
    let of = |line, seconds| song("Glass Bee", "Mara Vale", seconds, line);
    let (url, _) = serve(lrclib_of(vec![of(reads, 230), of(heard, 200), of(sung, 230)])).await;
    let hit = LrclibProvider::with_base_url(url).fetch(&playing("Glass Bee", "Mara Vale", 200)).await.unwrap().unwrap();
    let mut lines: Vec<_> = std::iter::once(&hit.document).chain(hit.others.iter().map(|other| &other.document)).map(|document| document.lines[0].text.as_str()).collect();
    assert_eq!(lines.remove(0), heard);
    lines.sort();
    assert_eq!(lines, [reads, sung]);
}
