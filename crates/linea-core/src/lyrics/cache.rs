// Origem: lyric-overlay-plus f31057fe:src-tauri/src/lyrics/cache.rs (chave e schema v4; o sentinela de calibração virou a trava por `timing_quality`)
use sha2::{Digest, Sha256};
use std::{fs, io, path::PathBuf};

use crate::disk;
use crate::types::{looks_like_ttml_url, LyricDocument, LyricTimingQuality, LyricsTrackRequest};

/// Normalize one cache-key part with the shared title/artist normalization.
pub fn normalize_cache_part(value: &str) -> String {
    crate::track_normalization::normalize_for_match(value)
}

/// Bump when the cached content contract or the key scheme changes, so stale entries miss.
/// v4 persists trusted timing provenance (`timingQuality`); v5 has the lines in the order they are sung;
/// v6 drops the lyrics of the version for one voice kept for a duet (`crate::guests`); v7 drops
/// what was chosen before names were compared in every script (`crate::text`), and v8 before two artists with a word in common
/// were told apart (`crate::artist`): a song may have another's; v10 drops the sung words kept for an instrumental, and the times
/// kept as of the recording that plays when nobody had said so; v11 has the lyrics' number in their catalog (`catalog_id`).
pub(crate) const CACHE_SCHEMA_VERSION: u32 = 11;

pub fn cache_key_for_track(track: &LyricsTrackRequest) -> String {
    let featured_artists = track
        .featured_artists
        .iter()
        .map(|artist| normalize_cache_part(artist))
        .filter(|artist| !artist.is_empty())
        .collect::<Vec<_>>()
        .join(",");

    if let Some(video_id) = track
        .video_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        // YouTube video_id uniquely identifies the content. Do NOT include
        // title/artist OR duration in the key: the extension sends stale
        // metadata (and duration=0 then the real duration) for a few seconds
        // after a video transition, so including the duration split the SAME
        // video into two keys — the baked calibration landed under one
        // (no-duration) while playback read the raw doc under the other
        // (duration-known), so calibrated lyrics never reached replay
        // ("Click Clack Symphony" stayed ~11s off). One key per video.
        return format!("v{CACHE_SCHEMA_VERSION}::youtube-video::{video_id}");
    }

    let mut parts = vec![
        normalize_cache_part(&track.artist),
        normalize_cache_part(&track.title),
    ];
    if !featured_artists.is_empty() {
        parts.push(featured_artists);
    }
    parts.push(
        track
            .album
            .as_deref()
            .map(normalize_cache_part)
            .unwrap_or_default(),
    );
    parts.push(
        track
            .duration_ms
            .map(|value| value / 1000)
            .unwrap_or(0)
            .to_string(),
    );

    if let Some(source_url) = track
        .source_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && looks_like_ttml_url(value))
    {
        parts.push(normalize_cache_part(source_url));
    }

    format!("v{CACHE_SCHEMA_VERSION}::{}", parts.join("::"))
}

/// On-disk lyric cache: one JSON document per track key, at most [`disk::MAX_LYRICS_BYTES`] of them. Blocking.
#[derive(Debug, Clone)]
pub struct LyricsCache {
    dir: PathBuf,
}

impl LyricsCache {
    pub fn open(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// `lyrics/` in [`crate::cache_root`].
    pub fn default_dir() -> PathBuf {
        crate::cache_root().join("lyrics")
    }

    pub fn path_for_key(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{:x}.json", Sha256::digest(key.as_bytes())))
    }

    pub fn get(&self, track: &LyricsTrackRequest) -> Option<LyricDocument> {
        let contents = disk::read_kept(&self.path_for_key(&cache_key_for_track(track))).ok()?;
        serde_json::from_slice(&contents).ok()
    }

    /// Store a document. A calibrated document is never replaced by provider timing: a raw
    /// re-fetch landing after calibration must not undo it (the old sentinel's job).
    pub fn put(&self, track: &LyricsTrackRequest, document: &LyricDocument) -> io::Result<()> {
        if document.timing_quality != LyricTimingQuality::Calibrated
            && self.get(track).is_some_and(|old| old.timing_quality == LyricTimingQuality::Calibrated)
        {
            tracing::debug!(key = %cache_key_for_track(track), "cache write refused: calibrated entry wins");
            return Ok(());
        }
        let path = self.path_for_key(&cache_key_for_track(track));
        disk::write_whole(&path, &serde_json::to_vec_pretty(document)?)?;
        disk::keep_under(&self.dir, disk::MAX_LYRICS_BYTES);
        Ok(())
    }

    pub fn remove(&self, track: &LyricsTrackRequest) -> io::Result<()> {
        match fs::remove_file(self.path_for_key(&cache_key_for_track(track))) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{cache_key_for_track, normalize_cache_part, LyricsCache, CACHE_SCHEMA_VERSION};
    use crate::types::{LyricDocument, LyricLine, LyricTimingQuality, LyricsTrackRequest};

    #[test]
    fn normalizes_cache_parts() {
        assert_eq!(
            normalize_cache_part("  The   Artist\tName "),
            "the artist name"
        );
    }

    #[test]
    fn track_cache_key_disambiguates_album_and_duration() {
        let base_track = LyricsTrackRequest {
            title: "Track".to_string(),
            artist: "Artist".to_string(),
            featured_artists: Vec::new(),
            album: Some("First Album".to_string()),
            duration_ms: Some(120_999),
            video_id: None,
            source_url: None,
        };
        let mut alternate_album = base_track.clone();
        alternate_album.album = Some("Second Album".to_string());
        let mut alternate_duration = base_track.clone();
        alternate_duration.duration_ms = Some(121_000);

        assert_eq!(
            cache_key_for_track(&base_track),
            format!("v{CACHE_SCHEMA_VERSION}::artist::track::first album::120")
        );

        let mut with_non_ttml_url = base_track.clone();
        with_non_ttml_url.source_url = Some("https://www.youtube.com/watch?v=abc".to_string());
        assert_eq!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&with_non_ttml_url)
        );

        let mut with_ttml_url = base_track.clone();
        with_ttml_url.source_url = Some("https://music.example.com/lyrics.ttml".to_string());
        assert_ne!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&with_ttml_url)
        );
        assert_ne!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&alternate_album)
        );
        assert_ne!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&alternate_duration)
        );
    }

    #[test]
    fn track_cache_key_prefers_youtube_video_id() {
        let track = LyricsTrackRequest {
            title: "Track".to_string(),
            artist: "Artist".to_string(),
            featured_artists: Vec::new(),
            album: Some("Album".to_string()),
            duration_ms: Some(120_000),
            video_id: Some("KMjSuj_LRh0".to_string()),
            source_url: Some("https://www.youtube.com/watch?v=KMjSuj_LRh0".to_string()),
        };

        assert_eq!(
            cache_key_for_track(&track),
            format!("v{CACHE_SCHEMA_VERSION}::youtube-video::KMjSuj_LRh0")
        );
    }

    #[test]
    fn youtube_cache_key_ignores_duration() {
        // The SAME video must map to ONE cache key whether or not the duration is
        // known, so the early (no-duration) resolution, the later (duration-known)
        // resolution, and the baked calibration all share one entry. Including the
        // duration split them: the calibrated doc landed under the no-duration key
        // while playback read the raw doc under the duration key, so calibrated lyrics
        // never reached replay ("Click Clack Symphony" stayed ~11s ahead).
        let with_duration = LyricsTrackRequest {
            title: "Click Clack Symphony".to_string(),
            artist: "RAYE".to_string(),
            featured_artists: Vec::new(),
            album: None,
            duration_ms: Some(311_000),
            video_id: Some("HtVcltkn3HI".to_string()),
            source_url: None,
        };
        let mut without_duration = with_duration.clone();
        without_duration.duration_ms = None;
        let mut other_duration = with_duration.clone();
        other_duration.duration_ms = Some(0); // transient duration=0 from the extension

        assert_eq!(
            cache_key_for_track(&with_duration),
            cache_key_for_track(&without_duration),
            "duration-known and duration-unknown must share one key"
        );
        assert_eq!(
            cache_key_for_track(&with_duration),
            cache_key_for_track(&other_duration),
            "a transient duration=0 must not split the cache key"
        );
    }

    #[test]
    fn cache_key_carries_schema_version_so_old_entries_invalidate() {
        // The version prefix makes pre-robust-fit baked-calibration cache entries
        // (hashed under the old key) miss, forcing re-resolve under the new gate.
        let track = LyricsTrackRequest {
            title: "t".to_string(),
            artist: "a".to_string(),
            featured_artists: Vec::new(),
            album: None,
            duration_ms: Some(120_000),
            video_id: Some("vid123".to_string()),
            source_url: None,
        };
        assert!(cache_key_for_track(&track).starts_with(&format!("v{CACHE_SCHEMA_VERSION}::")));
    }

    #[test]
    fn youtube_track_cache_key_ignores_title_and_artist() {
        let base_track = LyricsTrackRequest {
            title: "Headphones On".to_string(),
            artist: "Addison Rae".to_string(),
            featured_artists: Vec::new(),
            album: None,
            duration_ms: Some(217_281),
            video_id: Some("Vn4mni6GJD0".to_string()),
            source_url: None,
        };
        let mut corrected_track = base_track.clone();
        corrected_track.title = "Plastic Box".to_string();
        corrected_track.artist = "JADE".to_string();

        // YouTube video_id is the content identifier. Stale metadata from the
        // browser extension must not create separate cache entries.
        assert_eq!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&corrected_track)
        );
    }

    #[test]
    fn youtube_cache_key_collapses_duration_variants_to_one_key() {
        // Reverses bb1f145c ("Fix LRCLIB duration variant caching"), which appended the
        // rounded duration so a video reporting 188s early and 251s later cached under two
        // keys. That split caused the calibration/playback divergence (a baked calibration
        // under one duration key, the raw doc under the other). Duration is still used to
        // *match* the right LRCLIB variant in lrclib::scoring — it just no longer forks the
        // cache *key*, so a single video resolves to one entry regardless of which duration
        // (or a transient 0/None) the extension happened to report.
        let base_track = LyricsTrackRequest {
            title: "LA FAMA".to_string(),
            artist: "ROSALÍA".to_string(),
            featured_artists: Vec::new(),
            album: None,
            duration_ms: Some(188_000),
            video_id: Some("e-CEd6xrRQc".to_string()),
            source_url: None,
        };
        let mut official_video_track = base_track.clone();
        official_video_track.duration_ms = Some(251_401);

        assert_eq!(
            cache_key_for_track(&base_track),
            cache_key_for_track(&official_video_track)
        );
        assert_eq!(
            cache_key_for_track(&official_video_track),
            format!("v{CACHE_SCHEMA_VERSION}::youtube-video::e-CEd6xrRQc")
        );
    }


    fn track() -> LyricsTrackRequest {
        LyricsTrackRequest {
            title: "the cure".into(),
            artist: "Olivia Rodrigo".into(),
            featured_artists: vec![],
            album: None,
            duration_ms: Some(214_000),
            video_id: None,
            source_url: None,
        }
    }

    fn doc(source: &str, quality: LyricTimingQuality) -> LyricDocument {
        LyricDocument {
            source: source.into(),
            track_title: "the cure".into(),
            artist: "Olivia Rodrigo".into(),
            synced: true,
            timing_quality: quality,
            lines: vec![LyricLine { id: "l0".into(), text: "my head is full of poison".into(), timestamp_ms: Some(52_000), is_instrumental: false, words: vec![] }],
            ..Default::default()
        }
    }

    #[test]
    fn cache_path_uses_json_extension() {
        let cache = LyricsCache::open(std::env::temp_dir());
        assert_eq!(cache.path_for_key("artist::track").extension().and_then(|v| v.to_str()), Some("json"));
    }

    #[test]
    fn writes_and_reads_cached_documents() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        assert_eq!(cache.get(&track()), None);
        let d = doc("lrclib", LyricTimingQuality::Provider);
        cache.put(&track(), &d).unwrap();
        assert_eq!(cache.get(&track()), Some(d));
    }

    #[test]
    fn the_number_in_the_catalog_is_kept_through_a_calibration_too() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        for quality in [LyricTimingQuality::Provider, LyricTimingQuality::Calibrated] {
            cache.put(&track(), &LyricDocument { catalog_id: Some(3_396_226), ..doc("lrclib", quality) }).unwrap();
            assert_eq!(cache.get(&track()).unwrap().catalog_id, Some(3_396_226), "{quality:?}");
        }
    }

    /// One of before is asked for anew, never read as if its lyrics had no number; and one with no number is no error.
    #[test]
    fn a_cache_of_before_the_number_is_no_error() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        let key = cache_key_for_track(&track());
        let of_before = key.replacen(&format!("v{CACHE_SCHEMA_VERSION}::"), "v10::", 1);
        assert_ne!(of_before, key);
        let mut wire = serde_json::to_value(doc("lrclib", LyricTimingQuality::Provider)).unwrap();
        assert!(wire.as_object_mut().unwrap().remove("catalogId").is_none(), "as a cache of before has it");
        let bytes = serde_json::to_vec(&wire).unwrap();
        std::fs::write(cache.path_for_key(&of_before), &bytes).unwrap();
        assert_eq!(cache.get(&track()), None);
        std::fs::write(cache.path_for_key(&key), &bytes).unwrap();
        assert_eq!(cache.get(&track()), Some(doc("lrclib", LyricTimingQuality::Provider)));
    }

    #[test]
    fn the_lyrics_unread_for_longest_leave_when_there_are_too_many() {
        use crate::disk::{tests::{names, old_file}, MAX_LYRICS_BYTES};
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        let days = |n: u64| std::time::Duration::from_secs(n * 86_400);
        old_file(&dir.path().join("oldest.json"), MAX_LYRICS_BYTES / 2, days(9));
        old_file(&dir.path().join("recent.json"), MAX_LYRICS_BYTES / 2, days(1));
        cache.put(&track(), &doc("lrclib", LyricTimingQuality::Provider)).unwrap();
        let kept = cache.path_for_key(&cache_key_for_track(&track())).file_name().unwrap().to_str().unwrap().to_string();
        let mut expected = [kept, "recent.json".into()];
        expected.sort();
        assert_eq!(names(dir.path()), expected);
    }

    #[test]
    fn removing_missing_cached_documents_is_ok() {
        let dir = tempfile::tempdir().unwrap();
        assert!(LyricsCache::open(dir.path().to_path_buf()).remove(&track()).is_ok());
    }

    /// Another Linea may be reading it: what it opened stays whole.
    #[cfg(unix)]
    #[test]
    fn an_entry_never_changes_under_who_reads_it() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        let old = doc("lrclib", LyricTimingQuality::Provider);
        cache.put(&track(), &old).unwrap();
        let reader = std::fs::File::open(cache.path_for_key(&cache_key_for_track(&track()))).unwrap();
        cache.put(&track(), &doc("netease", LyricTimingQuality::Calibrated)).unwrap();
        assert_eq!(serde_json::from_reader::<_, LyricDocument>(reader).unwrap(), old);
    }

    #[test]
    fn provider_write_does_not_clobber_calibrated_entry() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        let calibrated = doc("lrclib", LyricTimingQuality::Calibrated);
        cache.put(&track(), &calibrated).unwrap();
        cache.put(&track(), &doc("lrclib", LyricTimingQuality::Provider)).unwrap();
        assert_eq!(cache.get(&track()), Some(calibrated));
    }

    #[test]
    fn calibrated_write_replaces_provider_entry() {
        let dir = tempfile::tempdir().unwrap();
        let cache = LyricsCache::open(dir.path().to_path_buf());
        cache.put(&track(), &doc("lrclib", LyricTimingQuality::Provider)).unwrap();
        let calibrated = doc("lrclib", LyricTimingQuality::Calibrated);
        cache.put(&track(), &calibrated).unwrap();
        assert_eq!(cache.get(&track()), Some(calibrated));
    }
}
