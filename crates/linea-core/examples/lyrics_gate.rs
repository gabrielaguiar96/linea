//! What share of a sample of tracks gets its own lyrics with nobody touching anything: the app's own lookup, from what a
//! player says to the document shown. It writes names, ids, lengths and verdicts, never a word of the lyrics.
//!
//! `lyrics_gate <tracks.json> <sources url> <out.jsonl> [tracks at once]`: run by `scripts/lyrics-gate/run.ts`, which keeps the sources'
//! answers outside the repo.
use std::error::Error;
use std::io::Write;
use std::sync::Arc;

use linea_core::lyrics::{LrclibProvider, LyricDocument, LyricsCache, LyricsProvider, NetEaseProvider, Resolution, Resolver, YtmLyrics};
use linea_core::playback::NowPlaying;
use linea_core::text;
use linea_core::youtube::YouTubeMusic;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    id: String,
    kind: String,
    source: String,
    title: String,
    artist: String,
    duration_ms: u64,
    video_id: Option<String>,
    /// The song it is of; none, when nothing is sung in it.
    song: Option<String>,
    by: Option<String>,
    /// The LRCLIB record that a person checked to be that song's.
    reference: Option<i64>,
    #[serde(default)]
    holdout: bool,
}

impl Track {
    /// What the player says. Only Linea's own knows the video.
    fn playing(&self) -> NowPlaying {
        NowPlaying {
            source: self.source.clone(),
            title: self.title.clone(),
            artist: self.artist.clone(),
            album: None,
            duration_ms: Some(self.duration_ms),
            position_ms: 0,
            position_at_ms: 0,
            playing: true,
            video_id: self.video_id.clone().filter(|_| self.source == "linea"),
            rate_permille: None,
        }
    }
}

/// Two texts of one song share this much of their words, whoever wrote them down; two songs share far less. Between the two
/// a person looks.
const SAME: f64 = 0.5;
const ANOTHER: f64 = 0.3;
/// Two recordings this near in length are taken for one.
const SAME_LENGTH_MS: u64 = 2_500;

async fn reference(url: &str, id: i64) -> Result<String, Box<dyn Error + Send + Sync>> {
    let song: Value = reqwest::get(format!("{url}/api/get/{id}")).await?.error_for_status()?.json().await?;
    let text = song["syncedLyrics"].as_str().or(song["plainLyrics"].as_str()).ok_or("a reference with no lyrics")?;
    Ok(linea_core::lyrics::parse_plain_lines(text).into_iter().map(|line| line.text.rsplit(']').next().unwrap_or_default().to_string()).collect::<Vec<_>>().join("\n"))
}

fn verdict(found: Option<f64>, sung: bool) -> &'static str {
    match (found, sung) {
        (None, false) => "certo não ter",
        (None, true) => "nenhuma, havendo",
        (Some(_), false) => "de outra música",
        (Some(like), true) if like >= SAME => "certa",
        (Some(like), true) if like < ANOTHER => "de outra música",
        (Some(_), true) => "a conferir",
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error + Send + Sync>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (tracks, url, out, at_once) = match args.as_slice() {
        [tracks, url, out] => (tracks, url, out, AT_ONCE),
        [tracks, url, out, at_once] => (tracks, url, out, at_once.parse()?),
        _ => return Err("usage: lyrics_gate <tracks.json> <sources url> <out.jsonl> [tracks at once]".into()),
    };
    let tracks: Vec<Track> = serde_json::from_str(&std::fs::read_to_string(tracks)?)?;
    let sources = Arc::new(Sources {
        url: url.clone(),
        lrclib: Arc::new(LrclibProvider::with_base_url(url)),
        netease: Arc::new(NetEaseProvider::with_base_url(url)),
        ytm: Arc::new(YtmLyrics::new(YouTubeMusic::new(url.clone(), None))),
    });
    let mut records = std::fs::File::create(out)?;
    let mut tracks = tracks.into_iter();
    loop {
        let together: Vec<_> = tracks.by_ref().take(at_once).map(|track| tokio::spawn(measured(sources.clone(), track))).collect();
        if together.is_empty() {
            return Ok(());
        }
        for record in together {
            writeln!(records, "{}", record.await??)?;
        }
    }
}

/// How many tracks are looked up at once, unless it is told: one, to measure how long a lookup takes.
const AT_ONCE: usize = 6;

struct Sources {
    url: String,
    lrclib: Arc<LrclibProvider>,
    netease: Arc<NetEaseProvider>,
    ytm: Arc<YtmLyrics>,
}

async fn measured(sources: Arc<Sources>, track: Track) -> Result<Value, Box<dyn Error + Send + Sync>> {
    let playing = track.playing();
    let request = playing.to_request();
    // A cache of its own: nothing here comes from another track.
    let cache = tempfile::tempdir()?;
    let resolver = Resolver::with_ytm(sources.lrclib.clone(), sources.netease.clone(), LyricsCache::open(cache.path().into()), Some(sources.ytm.clone()));
    let Resolution { document, origin, elapsed_ms, provider_failed } = resolver.resolve(&request).await;
    let like = match (&document, track.reference) {
        (Some(document), Some(id)) => Some(text::overlap(&document.text(), &reference(&sources.url, id).await?)),
        (found, _) => found.as_ref().map(|_| 0.0),
    };
    // The length of the song whose lyrics these are, in its catalog.
    let catalog_ms = match &document {
        Some(document) => catalog_ms(document, &request, &[sources.lrclib.as_ref(), sources.netease.as_ref()]).await,
        None => None,
    };
    let same_length = catalog_ms.map(|ms| ms.abs_diff(track.duration_ms) <= SAME_LENGTH_MS);
    Ok(json!({
        "id": track.id, "kind": track.kind, "source": track.source, "holdout": track.holdout, "title": track.title, "artist": track.artist,
        "song": track.song, "by": track.by, "verdict": verdict(like, track.song.is_some()), "like": like.map(|like| (like * 100.0).round()),
        "origin": origin, "foundTitle": document.as_ref().map(|d| &d.track_title), "foundArtist": document.as_ref().map(|d| &d.artist),
        "synced": document.as_ref().map(|d| d.synced), "lines": document.as_ref().map(|d| d.lines.len()), "timing": document.as_ref().map(|d| d.timing_quality),
        "lengthMs": track.duration_ms, "catalogMs": catalog_ms, "sameLength": same_length,
        "identity": NowPlaying { video_id: None, ..playing }.track_key(), "failed": provider_failed, "elapsedMs": elapsed_ms,
    }))
}

async fn catalog_ms(document: &LyricDocument, request: &linea_core::lyrics::LyricsTrackRequest, sources: &[&dyn LyricsProvider]) -> Option<u64> {
    let source = sources.iter().find(|source| source.name() == document.source)?;
    source.fetch(request).await.ok()??.duration_ms
}
