use super::ytdlp::{check_video_id, download_args, parse_results, search_args, update_due, ytdlp_asset};
use super::*;

fn cand(id: &str, title: &str, channel: &str, seconds: u64) -> Candidate {
    Candidate { id: id.into(), title: title.into(), channel: channel.into(), duration_ms: seconds * 1000, art_track: false }
}

fn song(id: &str, title: &str, artist: &str, seconds: u64) -> Candidate {
    Candidate { art_track: true, ..cand(id, title, artist, seconds) }
}

/// YouTube Music names the art track's channel as the artist alone, and says it is a song: it is
/// the studio audio as a "- Topic" upload is.
#[test]
fn app_pick_prefers_the_art_track_as_a_topic_upload() {
    let results = [cand("official", "the cure", "Olivia Rodrigo", 214), song("song", "the cure", "Olivia Rodrigo", 215)];
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results).as_deref(), Some("song"));
    // Out of range, or an alternate version, it is still no equivalent.
    let results = [cand("official", "the cure", "Olivia Rodrigo", 214), song("far", "the cure", "Olivia Rodrigo", 220), song("live", "the cure (Live)", "Olivia Rodrigo", 214)];
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results).as_deref(), Some("official"));
    // The browser rule is unchanged: the same title, then the closest duration.
    let results = [song("song", "the cure", "Olivia Rodrigo", 215), cand("video", "Olivia Rodrigo - the cure", "Olivia Rodrigo", 214)];
    assert_eq!(pick_equivalent(SourceKind::Browser, "Olivia Rodrigo - the cure", 214_000, &results).as_deref(), Some("video"));
}

/// The owner's track: the official video runs 4:17 (Chrome reports 256 440 ms) and opens with an
/// intro the studio audio does not have, which runs 4:09. The studio audio, as an art track or a
/// "- Topic" upload, is never the equivalent of the video: its lyrics would land 8 s early. Both rules
/// take the video; with the studio audio alone, nothing.
#[test]
fn the_studio_audio_of_another_length_is_never_the_videos_equivalent() {
    let video = cand("official", "Harry Styles - Coming Up Roses (Official Video)", "Harry Styles", 257);
    let art_track = song("song", "Coming Up Roses", "Harry Styles", 249);
    let topic = cand("topic", "Coming Up Roses", "Harry Styles - Topic", 249);
    let results = [art_track.clone(), topic.clone(), video];
    for kind in [SourceKind::App, SourceKind::Browser] {
        assert_eq!(pick_equivalent(kind, "Harry Styles - Coming Up Roses (Official Video)", 256_440, &results).as_deref(), Some("official"), "{kind:?}");
        assert_eq!(pick_equivalent(kind, "Harry Styles - Coming Up Roses (Official Video)", 256_440, &[art_track.clone(), topic.clone()]), None, "{kind:?}");
    }
}

#[test]
fn app_pick_prefers_topic_within_two_seconds() {
    let results = [
        cand("official", "the cure", "Olivia Rodrigo", 214),
        cand("topic", "the cure", "Olivia Rodrigo - Topic", 215),
        cand("far-topic", "the cure", "Olivia Rodrigo - Topic", 220),
    ];
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results).as_deref(), Some("topic"));
    // Without a Topic upload in range, the closest duration wins.
    let results = [cand("a", "the cure", "Olivia Rodrigo", 216), cand("b", "the cure", "Olivia Rodrigo", 214)];
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results).as_deref(), Some("b"));
}

#[test]
fn app_pick_rejects_live_and_remix() {
    let results = [
        cand("live", "the cure (Live)", "Olivia Rodrigo - Topic", 214),
        cand("remix", "the cure - Remix", "Olivia Rodrigo - Topic", 214),
        cand("slow", "the cure slowed", "x", 214),
        cand("ok", "the cure", "Olivia Rodrigo", 214),
    ];
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results).as_deref(), Some("ok"));
    assert_eq!(pick_equivalent(SourceKind::App, "the cure", 214_000, &results[..3]), None);
    // A word that merely contains an alternate keyword is not one.
    let results = [cand("deliver", "Deliverance", "x", 214)];
    assert_eq!(pick_equivalent(SourceKind::App, "Deliverance", 214_000, &results).as_deref(), Some("deliver"));
}

#[test]
fn browser_pick_prefers_the_same_title_even_when_live() {
    let results = [cand("topic", "Song (Studio)", "Artist - Topic", 200), cand("live", "Song (Live at X)", "Artist", 200)];
    assert_eq!(pick_equivalent(SourceKind::Browser, " song (live at x) ", 200_000, &results).as_deref(), Some("live"));
    // Same title: the closest duration decides, Topic or not.
    let results = [cand("a", "Song", "Artist - Topic", 201), cand("b", "song", "Artist", 200)];
    assert_eq!(pick_equivalent(SourceKind::Browser, "Song", 200_000, &results).as_deref(), Some("b"));
    // No identical title: the alternate filter applies, with no Topic preference.
    let results = [cand("l", "Other (Live)", "Artist", 200), cand("t", "Other 2", "Artist - Topic", 201), cand("p", "Other 3", "Artist", 200)];
    assert_eq!(pick_equivalent(SourceKind::Browser, "Song", 200_000, &results).as_deref(), Some("p"));
}

#[test]
fn source_kind_recognizes_browsers() {
    for browser in [
        "mediaremote:com.google.Chrome",
        "gsmtc:msedge.exe",
        "gsmtc:Chrome.exe",
        "mpris:firefox",
        "mpris:chromium.instance4242",
        "mediaremote:com.apple.Safari",
        "mediaremote:company.thebrowser.Browser",
        "mediaremote:org.mozilla.firefox",
        "mediaremote:com.operasoftware.Opera",
        "mediaremote:com.vivaldi.Vivaldi",
        "mediaremote:com.brave.Browser",
    ] {
        assert_eq!(source_kind(browser), SourceKind::Browser, "{browser}");
    }
    for app in ["mediaremote:com.spotify.client", "gsmtc:Spotify.exe", "mpris:spotify", "mediaremote:com.apple.Music"] {
        assert_eq!(source_kind(app), SourceKind::App, "{app}");
    }
}

#[test]
fn pick_none_when_no_duration_matches() {
    let results = [cand("a", "Song", "Artist - Topic", 203), cand("b", "Song", "Artist", 197)];
    for kind in [SourceKind::App, SourceKind::Browser] {
        assert_eq!(pick_equivalent(kind, "Song", 200_000, &results), None);
        assert_eq!(pick_equivalent(kind, "Song", 200_000, &[]), None);
    }
    // Exactly 2 s away still qualifies.
    let results = [cand("edge", "Song", "Artist", 202)];
    assert_eq!(pick_equivalent(SourceKind::App, "Song", 200_000, &results).as_deref(), Some("edge"));
}

#[test]
fn ytdlp_args_are_fixed() {
    assert_eq!(
        search_args("Olivia Rodrigo", "the cure"),
        ["--flat-playlist", "--dump-json", "--no-js-runtimes", "--no-warnings", "ytsearch5:Olivia Rodrigo the cure"]
    );
    let args = download_args("OA2YUsJyQI0", Path::new("/tmp/d"));
    assert_eq!(
        args[..5],
        ["-f", "251/140", "--no-js-runtimes", "--no-warnings", "-o"]
    );
    assert_eq!(args[5], Path::new("/tmp/d").join("OA2YUsJyQI0.%(ext)s").display().to_string());
    assert_eq!(args[6], "https://www.youtube.com/watch?v=OA2YUsJyQI0");
    assert_eq!(args.len(), 7);
}

#[test]
fn a_hostile_title_stays_one_search_argument() {
    let args = search_args("Artist $(touch pwned)", "-x; rm -rf ~ `id` \"q\"");
    assert_eq!(args.len(), 5);
    assert_eq!(args[4], "ytsearch5:Artist $(touch pwned) -x; rm -rf ~ `id` \"q\"");
    assert!(args[..4].iter().all(|a| a.starts_with("--")));
}

#[test]
fn search_output_becomes_candidates() {
    let out = concat!(
        r#"{"id":"a","title":"T","channel":"C","uploader":"U","duration":214.4}"#,
        "\n",
        r#"{"id":"b","title":"T2","channel":null,"uploader":"U2","duration":200}"#,
        "\n",
        r#"{"id":"live","title":"stream","channel":"C","duration":null}"#,
        "\nnot json\n",
    );
    assert_eq!(parse_results(out), [
        Candidate { id: "a".into(), title: "T".into(), channel: "C".into(), duration_ms: 214_400, art_track: false },
        Candidate { id: "b".into(), title: "T2".into(), channel: "U2".into(), duration_ms: 200_000, art_track: false },
    ]);
}

#[test]
fn ytdlp_is_pinned_per_platform() {
    let (asset, sha) = ytdlp_asset("linux", "x86_64").unwrap();
    assert_eq!((asset, sha.len()), ("yt-dlp_linux", 64));
    assert_eq!(ytdlp_asset("windows", "x86_64").unwrap().0, "yt-dlp.exe");
    assert_eq!(ytdlp_asset("macos", "aarch64").unwrap().0, "yt-dlp_macos");
    assert_eq!(ytdlp_asset("macos", "x86_64").unwrap().0, "yt-dlp_macos");
    assert!(ytdlp_asset("linux", "aarch64").is_none());
}

#[test]
fn the_update_is_due_after_a_day() {
    let day = 24 * 60 * 60;
    assert!(update_due(None, 1_000_000));
    assert!(!update_due(Some(1_000_000), 1_000_000 + day - 1));
    assert!(update_due(Some(1_000_000), 1_000_000 + day));
    assert!(update_due(Some(2_000_000), 1_000_000), "a stamp from the future must not block updates");
}

#[test]
fn a_youtube_video_id_is_11_url_safe_characters() {
    for id in ["OA2YUsJyQI0", "JleoAppaxi0", "a-_9ZbcdEF0"] {
        assert!(youtube_video_id(id), "{id}");
    }
    for not in ["", "abc", "OA2YUsJyQI", "OA2YUsJyQI0x", "../xxxxxxxx", "OA2YUsJyQ 0", "OA2YUsJyQé"] {
        assert!(!youtube_video_id(not), "{not}");
    }
}

#[test]
fn a_video_id_cannot_leave_the_directory() {
    for bad in ["", "../x", "a/b", "a b", "a?b"] {
        assert!(matches!(check_video_id(bad), Err(FetchError::BadVideoId(_))), "{bad}");
    }
}

#[cfg(unix)]
mod fake {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    /// A `yt-dlp` stand-in in `dir`: `body` is a shell script; every run appends its arguments to
    /// `dir/calls`.
    fn fake_ytdlp(dir: &Path, body: &str) -> YtDlp {
        let script = format!("#!/bin/sh\n[ \"$1\" = --fake-probe ] && exit 0\necho \"$*\" >> '{}'\n{body}\n", dir.join("calls").display());
        let path = dir.join("yt-dlp");
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        // Another test thread may fork while the script is still open for writing, and the kernel
        // refuses to run it ("Text file busy") until that child has exec'd: wait for the first run.
        // The wall-time limit only stops a hang; a loaded machine can delay that exec for long.
        let started = Instant::now();
        loop {
            match std::process::Command::new(&path).arg("--fake-probe").status() {
                Err(error) if error.raw_os_error() == Some(26) && started.elapsed() < HANG => std::thread::sleep(Duration::from_millis(5)),
                result => {
                    result.unwrap_or_else(|error| panic!("the fake yt-dlp script did not run: {error}: {}", path.display()));
                    break;
                }
            }
        }
        YtDlp::with_binary(path)
    }

    /// Only stops a hang, never a budget for work a loaded machine can slow down. The tests that
    /// wait on a call give it this limit too (`with_limits`), so it never ends on its own first.
    const HANG: Duration = Duration::from_secs(120);

    /// Waits until `done` holds, checking every 10 ms; fails with `what` after [`HANG`].
    async fn until(what: &str, mut done: impl FnMut() -> bool) {
        let wait = async {
            while !done() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(HANG, wait).await.unwrap_or_else(|_| panic!("{what}"));
    }

    fn calls(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("calls")).map(|t| t.lines().map(String::from).collect()).unwrap_or_default()
    }

    fn pid_alive(pid: &str) -> bool {
        std::process::Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success())
    }

    /// Reads the `-o` template into `$out` (it still holds `%(ext)s`, which the fakes expand).
    const OUT: &str = r#"while [ $# -gt 0 ]; do [ "$1" = -o ] && out="$2"; shift; done"#;

    const SEARCH_OUTPUT: &str = r#"
echo '{"id":"live1","title":"the cure (Live)","channel":"Olivia","duration":214}'
echo '{"id":"topic1","title":"the cure","channel":"Olivia Rodrigo - Topic","duration":214.2}'
echo '{"id":"nodur","title":"the cure","channel":"Olivia","duration":null}'
"#;

    #[tokio::test]
    async fn the_on_demand_ytdlp_provisions_on_the_first_find() {
        let cache = tempfile::tempdir().unwrap();
        let ytdlp = OnDemandYtDlp::new(cache.path().to_path_buf());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0, "nothing provisioned before the first use");
        // A binary already in `<cache>/bin` is used as is (no download).
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        fake_ytdlp(&bin, SEARCH_OUTPUT);
        let found = ytdlp.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap();
        assert_eq!(found.as_deref(), Some("topic1"));
        assert_eq!(calls(&bin).len(), 1);
    }

    #[tokio::test]
    async fn a_failed_ytdlp_provisioning_is_the_error_of_that_call_and_the_next_one_tries_again() {
        let cache = tempfile::tempdir().unwrap();
        let ytdlp = OnDemandYtDlp::new(cache.path().to_path_buf());
        // `<cache>/bin` is a file: nothing can be provisioned, without any network.
        std::fs::write(cache.path().join("bin"), b"not a directory").unwrap();
        assert!(matches!(ytdlp.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await, Err(FetchError::Io(_))));
        // Fixed: the next call provisions it.
        std::fs::remove_file(cache.path().join("bin")).unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        fake_ytdlp(&bin, SEARCH_OUTPUT);
        let found = ytdlp.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap();
        assert_eq!(found.as_deref(), Some("topic1"));
    }

    /// A known id is checked, never searched or fetched: the fake yt-dlp would leave a call, and the
    /// on-demand one would provision `<cache>/bin`.
    #[test]
    fn ytdlp_known_checks_the_id_without_running_it() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "true");
        let cache = tempfile::tempdir().unwrap();
        let on_demand = OnDemandYtDlp::new(cache.path().to_path_buf());
        let fetchers: [&dyn AudioFetcher; 2] = [&ytdlp, &on_demand];
        for fetcher in fetchers {
            assert_eq!(fetcher.known("OA2YUsJyQI0").unwrap().as_deref(), Some("OA2YUsJyQI0"));
            assert_eq!(fetcher.known("a-_9ZbcdEF0").unwrap().as_deref(), Some("a-_9ZbcdEF0"));
            for bad in ["../x", "abc", "OA2YUsJyQI0x", "OA2YUsJyQI", "OA2YUsJyQ/0", ""] {
                assert!(matches!(fetcher.known(bad), Err(FetchError::BadVideoId(id)) if id == bad), "{bad}");
            }
        }
        assert!(calls(dir.path()).is_empty(), "yt-dlp never ran");
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0, "nothing provisioned");
    }

    #[tokio::test]
    async fn find_runs_the_search_and_applies_the_rule() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), SEARCH_OUTPUT);
        let app = ytdlp.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap();
        assert_eq!(app.as_deref(), Some("topic1"));
        let browser = ytdlp.find(SourceKind::Browser, "the cure (Live)", "Olivia Rodrigo", 214_000).await.unwrap();
        assert_eq!(browser.as_deref(), Some("live1"));
        assert_eq!(calls(dir.path())[0], search_args("Olivia Rodrigo", "the cure").join(" "));
    }

    #[tokio::test]
    async fn download_writes_the_file_where_it_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &format!("{OUT}; echo audio > \"$(echo \"$out\" | sed 's/%(ext)s/webm/')\""));
        let file = ytdlp.download("OA2YUsJyQI0", out.path()).await.unwrap();
        assert_eq!(file, out.path().join("OA2YUsJyQI0.webm"));
        assert!(file.is_file());
        // A video without format 251: yt-dlp falls to 140 and writes the M4A.
        let ytdlp = fake_ytdlp(dir.path(), &format!("{OUT}; echo audio > \"$(echo \"$out\" | sed 's/%(ext)s/m4a/')\""));
        let file = ytdlp.download("abc", out.path()).await.unwrap();
        assert_eq!(file, out.path().join("abc.m4a"));
    }

    /// What yt-dlp prints when YouTube refuses the audio URL (measured on the real one).
    const REFUSED: &str = "ERROR: unable to download video data: HTTP Error 403: Forbidden";

    /// The number of this run of the fake (1, 2, ...), kept in `dir/runs`.
    fn counted(dir: &Path) -> String {
        format!("n=$(( $(cat '{0}' 2>/dev/null || echo 0) + 1 )); echo $n > '{0}'", dir.join("runs").display())
    }

    #[tokio::test]
    async fn two_refused_downloads_give_up_and_leave_no_partial_file_nor_update() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &format!("{OUT}; echo x > \"$(echo \"$out\" | sed 's/%(ext)s/webm/').part\"; echo \"{REFUSED}\" >&2; exit 1"));
        let error = ytdlp.download("abc", out.path()).await.unwrap_err();
        assert!(matches!(&error, FetchError::Failed(text) if text.contains("HTTP Error 403")), "{error}");
        assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
        // The refusal is retried once, never more, and is not an extraction error: no `-U`.
        let runs = calls(dir.path());
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert_eq!(runs[0], runs[1]);
    }

    #[tokio::test]
    async fn a_refused_download_is_retried_once_and_can_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let first_part = out.path().join("abc.webm.part");
        // The 1st run leaves a partial file and a whole `abc.webm` (which yt-dlp would take as already
        // downloaded) and is refused; the 2nd finds neither and writes the audio. `run` deletes only the
        // partial files: the whole file is the retry's own cleanup.
        let body = format!(
            "{count}; {OUT}; f=\"$(echo \"$out\" | sed 's/%(ext)s/webm/')\"
if [ $n = 1 ]; then echo x > \"$f.part\"; echo refused > \"$f\"; echo \"{REFUSED}\" >&2; exit 1; fi
[ -e \"$f.part\" ] && {{ echo 'ERROR: the partial file of the refused run is still there' >&2; exit 1; }}
[ -e \"$f\" ] && {{ echo 'ERROR: the file of the refused run is still there' >&2; exit 1; }}
echo audio > \"$f\"",
            count = counted(dir.path())
        );
        let ytdlp = fake_ytdlp(dir.path(), &body);
        let file = ytdlp.download("abc", out.path()).await.unwrap();
        assert_eq!(file, out.path().join("abc.webm"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "audio\n");
        assert!(!first_part.exists());
        assert_eq!(calls(dir.path()).len(), 2);
    }

    #[tokio::test]
    async fn a_failed_download_that_is_not_a_refusal_is_not_retried() {
        for error in ["ERROR: unable to download video data: HTTP Error 404: Not Found", "ERROR: Unable to download webpage: timed out"] {
            let dir = tempfile::tempdir().unwrap();
            let out = tempfile::tempdir().unwrap();
            let ytdlp = fake_ytdlp(dir.path(), &format!("echo \"{error}\" >&2; exit 1"));
            assert!(ytdlp.download("abc", out.path()).await.is_err());
            assert_eq!(calls(dir.path()).len(), 1, "{error}");
        }
        // A search is never retried on a refusal: only the download is (the owner's rule).
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &format!("echo \"{REFUSED}\" >&2; exit 1"));
        assert!(ytdlp.find(SourceKind::App, "t", "a", 1000).await.is_err());
        assert_eq!(calls(dir.path()).len(), 1);
    }

    #[tokio::test]
    async fn a_refusal_never_triggers_the_update() {
        // Even when yt-dlp tags it with the extractor's name.
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(
            dir.path(),
            r#"[ "$1" = "-U" ] && exit 0
echo "ERROR: [youtube] abc: Unable to download API page: HTTP Error 403: Forbidden" >&2; exit 1"#,
        );
        assert!(ytdlp.download("abc", out.path()).await.is_err());
        let runs = calls(dir.path());
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert!(!runs.iter().any(|c| c == "-U"), "{runs:?}");
        assert!(!dir.path().join("yt-dlp.last-update").exists());
    }

    #[tokio::test]
    async fn a_download_retries_at_most_once_for_each_reason() {
        // Refused, then an extraction error (`-U` and its retry), then refused again: no 3rd retry.
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let body = format!(
            r#"[ "$1" = "-U" ] && exit 0
{count}
[ $n = 2 ] && {{ echo "ERROR: [youtube] abc: extractor is outdated" >&2; exit 1; }}
echo "{REFUSED}" >&2; exit 1"#,
            count = counted(dir.path())
        );
        let ytdlp = fake_ytdlp(dir.path(), &body);
        let error = ytdlp.download("abc", out.path()).await.unwrap_err();
        assert!(matches!(&error, FetchError::Failed(text) if text.contains("HTTP Error 403")), "{error}");
        let runs = calls(dir.path());
        assert_eq!(runs.len(), 4, "{runs:?}");
        assert_eq!(runs.iter().filter(|c| *c == "-U").count(), 1, "{runs:?}");
        assert_eq!(runs[2], "-U");
        // The other order: an extraction error first, then two refusals.
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            r#"[ "$1" = "-U" ] && exit 0
{count}
[ $n = 1 ] && {{ echo "ERROR: [youtube] abc: extractor is outdated" >&2; exit 1; }}
echo "{REFUSED}" >&2; exit 1"#,
            count = counted(dir.path())
        );
        let ytdlp = fake_ytdlp(dir.path(), &body);
        assert!(ytdlp.download("abc", out.path()).await.is_err());
        let runs = calls(dir.path());
        assert_eq!(runs.len(), 4, "{runs:?}");
        assert_eq!(runs[1], "-U");
    }

    #[tokio::test]
    async fn a_download_that_writes_nothing_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "true");
        assert!(matches!(ytdlp.download("abc", dir.path()).await, Err(FetchError::Failed(_))));
    }

    #[tokio::test]
    async fn dropping_the_session_kills_ytdlp() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        // It would outlive the test's guard on its own: only the dropped call can end it in time.
        let ytdlp = std::sync::Arc::new(fake_ytdlp(dir.path(), &format!("echo $$ > '{}'; exec sleep 600", pid_file.display())).with_limits(HANG));
        let task = tokio::spawn({
            let ytdlp = ytdlp.clone();
            async move { ytdlp.find(SourceKind::App, "t", "a", 1000).await }
        });
        let written = || std::fs::read_to_string(&pid_file).ok().filter(|p| p.ends_with('\n'));
        until("the fake never started", || written().is_some() || task.is_finished()).await;
        if task.is_finished() {
            panic!("the call ended before the fake started: {:?}", task.await);
        }
        let pid = written().unwrap().trim().to_string();
        assert!(pid_alive(&pid));
        task.abort();
        let _ = task.await;
        until("yt-dlp survived the dropped call", || !pid_alive(&pid)).await;
    }

    #[tokio::test]
    async fn extraction_error_triggers_one_update_per_day() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(
            dir.path(),
            r#"[ "$1" = "-U" ] && { echo "Updated yt-dlp"; exit 0; }
echo "ERROR: [youtube] abc: Sign in to confirm you are not a bot" >&2; exit 1"#,
        );
        let first = ytdlp.find(SourceKind::App, "t", "a", 1000).await.unwrap_err();
        assert!(matches!(&first, FetchError::Failed(text) if text.contains("[youtube]")), "{first}");
        // Failed, `-U`, retried once.
        let after_first = calls(dir.path());
        assert_eq!(after_first.len(), 3, "{after_first:?}");
        assert_eq!(after_first[1], "-U");
        assert_eq!(after_first[0], after_first[2]);
        assert!(ytdlp.find(SourceKind::App, "t", "a", 1000).await.is_err());
        let all = calls(dir.path());
        assert_eq!(all.len(), 4, "{all:?}");
        assert_eq!(all.iter().filter(|c| *c == "-U").count(), 1);
        // The time is on disk: a new handle (an app restart) does not update either.
        let again = YtDlp::with_binary(dir.path().join("yt-dlp"));
        assert!(again.find(SourceKind::App, "t", "a", 1000).await.is_err());
        assert_eq!(calls(dir.path()).iter().filter(|c| *c == "-U").count(), 1);
    }

    #[tokio::test]
    async fn the_retry_after_an_update_can_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let body = format!(
            r#"[ "$1" = "-U" ] && {{ touch '{u}'; exit 0; }}
[ -f '{u}' ] && {{ {SEARCH_OUTPUT}
exit 0; }}
echo "ERROR: [youtube] abc: extractor is outdated" >&2"#,
            u = dir.path().join("updated").display()
        );
        let ytdlp = fake_ytdlp(dir.path(), &body);
        let found = ytdlp.find(SourceKind::App, "the cure", "Olivia Rodrigo", 214_000).await.unwrap();
        assert_eq!(found.as_deref(), Some("topic1"));
    }

    #[tokio::test]
    async fn a_hostile_title_reaches_yt_dlp_as_one_argument_and_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &format!("printf '%s\\n' \"$#\" \"$5\" > '{}'", dir.path().join("argv").display()));
        let pwned = dir.path().join("pwned");
        let artist = format!("A $(touch '{0}') `touch '{0}'`", pwned.display());
        ytdlp.find(SourceKind::App, "-x; rm -rf ~", &artist, 1000).await.unwrap();
        let argv = std::fs::read_to_string(dir.path().join("argv")).unwrap();
        assert_eq!(argv, format!("5\nytsearch5:{artist} -x; rm -rf ~\n"));
        assert!(!pwned.exists());
    }

    #[tokio::test]
    async fn a_cancelled_download_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = std::sync::Arc::new(fake_ytdlp(
            dir.path(),
            &format!("{OUT}; f=\"$(echo \"$out\" | sed 's/%(ext)s/webm/')\"; echo x > \"$f.part\"; echo x > \"$f.ytdl\"; exec sleep 600"),
        )
        .with_limits(HANG));
        let task = tokio::spawn({
            let (ytdlp, out) = (ytdlp.clone(), out.path().to_path_buf());
            async move { ytdlp.download("abc", &out).await }
        });
        let entries = || std::fs::read_dir(out.path()).unwrap().count();
        until("the fake never wrote its partial files", || entries() >= 2 || task.is_finished()).await;
        if task.is_finished() {
            panic!("the call ended before the fake wrote its partial files: {:?}", task.await);
        }
        task.abort();
        let _ = task.await;
        // Only the dropped call removes them: the fake never would.
        until("the partial files were left behind", || entries() == 0).await;
    }

    #[tokio::test]
    async fn text_that_only_mentions_an_extraction_error_does_not_update() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), r#"echo "ERROR: Unable to download webpage (see ERROR: [youtube] docs)" >&2"#);
        assert!(ytdlp.find(SourceKind::App, "t", "a", 1000).await.is_err());
        assert_eq!(calls(dir.path()).len(), 1);
    }

    #[tokio::test]
    async fn a_network_error_does_not_update() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), r#"echo "ERROR: Unable to download webpage: timed out" >&2"#);
        assert!(ytdlp.find(SourceKind::App, "t", "a", 1000).await.is_err());
        assert_eq!(calls(dir.path()).len(), 1);
    }

    #[tokio::test]
    async fn an_existing_binary_is_used_without_downloading() {
        let cache = tempfile::tempdir().unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let name = if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" };
        std::fs::write(bin.join(name), "updated itself, no longer the pinned bytes").unwrap();
        let found = ensure_ytdlp(cache.path()).await.unwrap();
        assert_eq!(found, bin.join(name));
        let mode = std::fs::metadata(&found).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "the binary is made executable");
    }
}
