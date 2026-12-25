use super::ytdlp::{check_video_id, download_args, robot_pause, subtitles_args, update_due, ytdlp_asset};
use super::*;

fn cand(id: &str, title: &str, channel: &str, seconds: u64) -> Candidate {
    Candidate { id: id.into(), title: title.into(), channel: channel.into(), duration_ms: seconds * 1000 }
}

/// The owner's track: the official video runs 4:17 (Chrome reports 256 440 ms) and opens with an
/// intro the studio audio does not have, which runs 4:09. The studio audio, a "- Topic" upload, is
/// never the equivalent of the video: its lyrics would land 8 s early. Both rules take the video;
/// with the studio audio alone, nothing.
#[test]
fn the_studio_audio_of_another_length_is_never_the_videos_equivalent() {
    let video = cand("official", "Harry Styles - Coming Up Roses (Official Video)", "Harry Styles", 257);
    let topic = cand("topic", "Coming Up Roses", "Harry Styles - Topic", 249);
    let results = [topic.clone(), video];
    for kind in [SourceKind::App, SourceKind::Browser] {
        assert_eq!(pick_equivalent(kind, "Harry Styles - Coming Up Roses (Official Video)", 256_440, &results).as_deref(), Some("official"), "{kind:?}");
        assert_eq!(pick_equivalent(kind, "Harry Styles - Coming Up Roses (Official Video)", 256_440, std::slice::from_ref(&topic)), None, "{kind:?}");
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
fn a_robot_refusal_pauses_the_downloads_for_half_an_hour() {
    assert!(!robot_pause(None, 1_000_000));
    assert!(robot_pause(Some(1_000_000), 1_000_000));
    assert!(robot_pause(Some(1_000_000), 1_000_000 + 30 * 60 - 1));
    assert!(!robot_pause(Some(1_000_000), 1_000_000 + 30 * 60));
    assert!(!robot_pause(Some(2_000_000), 1_000_000), "a mark from the future must not hold the downloads");
}

#[test]
fn only_captions_somebody_wrote_in_the_lyrics_language_are_asked_for() {
    let dir = Path::new("/tmp/x");
    let args = subtitles_args("OA2YUsJyQI0", "en", dir).join(" ");
    let out = dir.join("OA2YUsJyQI0");
    assert_eq!(args, format!("--skip-download --write-subs --no-write-auto-subs --sub-format json3 --sub-langs en,en-.* --no-js-runtimes --no-warnings -o {} https://www.youtube.com/watch?v=OA2YUsJyQI0", out.display()));
}

#[test]
fn a_video_id_cannot_leave_the_directory() {
    for bad in ["", "../x", "a/b", "a b", "a?b"] {
        assert!(matches!(check_video_id(bad), Err(FetchError::BadVideoId(_))), "{bad}");
    }
}

#[cfg(unix)]
mod fake {
    use super::super::ytdlp::unix_now;
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    /// A `yt-dlp` stand-in in `dir`: `body` is a shell script; every run appends its arguments to
    /// `dir/calls`, but for `--version`, which works.
    fn fake_ytdlp(dir: &Path, body: &str) -> YtDlp {
        let script = format!("#!/bin/sh\ncase \"$1\" in --fake-probe|--version) exit 0;; esac\necho \"$*\" >> '{}'\n{body}\n", dir.join("calls").display());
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
    /// wait on a call give it this limit too (`with_limit`), so it never ends on its own first.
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

    /// A download that writes its `.webm` where `-o` says.
    fn writes_audio() -> String {
        format!("{OUT}; echo audio > \"$(echo \"$out\" | sed 's/%(ext)s/webm/')\"")
    }

    #[tokio::test]
    async fn the_on_demand_ytdlp_provisions_on_the_first_download() {
        let cache = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = OnDemandYtDlp::new(cache.path().to_path_buf());
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0, "nothing provisioned before the first use");
        // A binary already in `<cache>/bin` is used as is (no download of it).
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        fake_ytdlp(&bin, &writes_audio());
        let file = ytdlp.download("OA2YUsJyQI0", out.path()).await.unwrap();
        assert_eq!(file, out.path().join("OA2YUsJyQI0.webm"));
        assert_eq!(calls(&bin).len(), 1);
    }

    #[tokio::test]
    async fn a_failed_ytdlp_provisioning_is_the_error_of_that_call_and_the_next_one_tries_again() {
        let cache = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = OnDemandYtDlp::new(cache.path().to_path_buf());
        // `<cache>/bin` is a file: nothing can be provisioned, without any network.
        std::fs::write(cache.path().join("bin"), b"not a directory").unwrap();
        assert!(matches!(ytdlp.download("OA2YUsJyQI0", out.path()).await, Err(FetchError::Io(_))));
        // Fixed: the next call provisions it.
        std::fs::remove_file(cache.path().join("bin")).unwrap();
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        fake_ytdlp(&bin, &writes_audio());
        assert!(ytdlp.download("OA2YUsJyQI0", out.path()).await.is_ok());
    }

    /// A known id is checked, never fetched: the fake yt-dlp would leave a call, and the on-demand
    /// one would provision `<cache>/bin`.
    #[test]
    fn ytdlp_known_checks_the_id_without_running_it() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "true");
        let cache = tempfile::tempdir().unwrap();
        let on_demand = OnDemandYtDlp::new(cache.path().to_path_buf());
        let fetchers: [&dyn AudioDownload; 2] = [&ytdlp, &on_demand];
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
    async fn a_refusal_and_an_extraction_error_make_two_runs_and_one_update() {
        // Refused, then an extraction error: no 3rd run, whatever the order would have been.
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
        assert!(matches!(&error, FetchError::Failed(text) if text.contains("outdated")), "{error}");
        until("yt-dlp never updated itself", || calls(dir.path()).len() == 3).await;
        update_ended(dir.path()).await;
        let runs = calls(dir.path());
        assert_eq!((&runs[0], runs[2].as_str()), (&runs[1], "-U"), "{runs:?}");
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
        let out = tempfile::tempdir().unwrap();
        let ytdlp = std::sync::Arc::new(fake_ytdlp(dir.path(), &format!("echo $$ > '{}'; exec sleep 600", pid_file.display())).with_limit(HANG));
        let task = tokio::spawn({
            let (ytdlp, out) = (ytdlp.clone(), out.path().to_path_buf());
            async move { ytdlp.download("abc", &out).await }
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
    async fn an_extraction_error_ends_the_download_and_updates_behind_it_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        // The update ends only when told to: a download that waited for it would hang.
        let ytdlp = fake_ytdlp(dir.path(), &waits_to_update(dir.path(), "exit 0"));
        let first = tokio::time::timeout(HANG, ytdlp.download("abc", out.path())).await.expect("it waited for the update").unwrap_err();
        assert!(matches!(&first, FetchError::Failed(text) if text.contains("[youtube]")), "{first}");
        until("yt-dlp never updated itself", || calls(dir.path()).iter().any(|c| c == "-U")).await;
        assert_eq!(calls(dir.path()).len(), 2, "one download, one update");
        // Neither this handle nor another Linea's updates while that one does.
        let other = YtDlp::with_binary(dir.path().join("yt-dlp"));
        other.update().await;
        assert_eq!(calls(dir.path()).len(), 2);
        std::fs::write(dir.path().join("go"), "").unwrap();
        update_ended(dir.path()).await;
        // Then the time is on disk: nobody updates again.
        for ytdlp in [ytdlp, other] {
            assert!(ytdlp.download("abc", out.path()).await.is_err());
            ytdlp.update().await;
        }
        let all = calls(dir.path());
        assert_eq!((all.len(), all.iter().filter(|c| *c == "-U").count()), (4, 1), "{all:?}");
    }

    /// The body of a fake that never downloads and whose `-U`, once `dir/go` is there, does `then`.
    fn waits_to_update(dir: &Path, then: &str) -> String {
        format!(
            r#"[ "$1" = "-U" ] && {{ while [ ! -f '{}' ]; do sleep 0.02; done; {then}; }}
echo "ERROR: [youtube] abc: extractor is outdated" >&2; exit 1"#,
            dir.join("go").display()
        )
    }

    /// Nobody is updating.
    fn no_update(dir: &Path) -> bool {
        std::fs::File::open(dir.join("yt-dlp.updating.lock")).is_ok_and(|lock| lock.try_lock().is_ok())
    }

    /// The update running behind a download wrote its time, the last thing of it but the swap.
    async fn update_ended(dir: &Path) {
        until("the update never ended", || dir.join("yt-dlp.last-update").exists() && no_update(dir)).await;
    }

    /// A `-U` that writes over its own file, as it goes, the script `new`, and ends as `end` says.
    fn rewrites_itself(new: &str, end: &str) -> String {
        // In braces: the shell reads it all before the file it is reading changes.
        format!("{{ cat > \"$0\" <<'NEW'\n#!/bin/sh\n{new}\nNEW\n{end}; }}")
    }

    /// What is next to the binary, but for the test's own files and the locks.
    fn left_in(dir: &Path) -> Vec<String> {
        let names = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<String> = names.filter(|n| !["calls", "go", "runs"].contains(&n.as_str()) && !n.ends_with(".lock")).collect();
        names.sort();
        names
    }

    #[tokio::test]
    async fn an_update_that_fails_or_does_not_run_leaves_the_binary_as_it_was() {
        for (new, end) in [("exit 0", "exit 1"), ("cut in the mid", "exit 0"), ("exit 3", "exit 0")] {
            let dir = tempfile::tempdir().unwrap();
            let ytdlp = fake_ytdlp(dir.path(), &rewrites_itself(new, end));
            let before = std::fs::read(ytdlp.binary()).unwrap();
            ytdlp.update().await;
            assert_eq!(calls(dir.path()), ["-U"]);
            assert_eq!(std::fs::read(ytdlp.binary()).unwrap(), before, "{new:?}, {end}");
            assert_eq!(left_in(dir.path()), ["yt-dlp", "yt-dlp.last-update"]);
        }
    }

    #[tokio::test]
    async fn an_update_waits_for_the_download_in_progress_and_goes_in_before_the_next() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let (started, go) = (dir.path().join("started"), dir.path().join("go"));
        let new = format!("[ \"$1\" = --version ] && exit 0\n{}", writes_audio().replace("echo audio", "echo new"));
        let body = format!(
            "if [ \"$1\" = -U ]; then {}; fi\ntouch '{}'; while [ ! -f '{}' ]; do sleep 0.02; done; {}",
            rewrites_itself(&new, "exit 0"),
            started.display(),
            go.display(),
            writes_audio()
        );
        let ytdlp = fake_ytdlp(dir.path(), &body).with_limit(HANG);
        let before = std::fs::read(ytdlp.binary()).unwrap();
        let first = tokio::spawn({
            let (ytdlp, out) = (ytdlp.clone(), out.path().to_path_buf());
            async move { ytdlp.download("abc", &out).await }
        });
        until("the fake never started", || started.exists()).await;
        ytdlp.update().await;
        assert_eq!(std::fs::read(ytdlp.binary()).unwrap(), before, "replaced while a download runs it");
        std::fs::write(&go, "").unwrap();
        assert_eq!(std::fs::read_to_string(first.await.unwrap().unwrap()).unwrap(), "audio\n");
        // An app restarted in between finds it too.
        let restarted = YtDlp::with_binary(dir.path().join("yt-dlp"));
        assert_eq!(std::fs::read_to_string(restarted.download("def", out.path()).await.unwrap()).unwrap(), "new\n");
        assert_eq!(left_in(dir.path()), ["started", "yt-dlp", "yt-dlp.last-update"]);
    }

    #[tokio::test]
    async fn an_update_cut_short_is_cleaned_and_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &waits_to_update(dir.path(), "exit 0"));
        let cut = tokio::spawn({
            let ytdlp = ytdlp.clone();
            async move { ytdlp.update().await }
        });
        until("yt-dlp never updated itself", || calls(dir.path()) == ["-U"]).await;
        cut.abort();
        let _ = cut.await;
        until("the cut update was still held", || no_update(dir.path())).await;
        assert_eq!(left_in(dir.path()), ["yt-dlp", "yt-dlp.update"], "no time written: tomorrow is not waited for");
        std::fs::write(dir.path().join("go"), "").unwrap();
        assert!(ytdlp.download("abc", out.path()).await.is_err());
        until("the copy was left behind", || calls(dir.path()).iter().filter(|c| *c == "-U").count() == 2).await;
        update_ended(dir.path()).await;
        assert_eq!(left_in(dir.path()), ["yt-dlp", "yt-dlp.last-update"]);
    }

    #[tokio::test]
    async fn an_update_that_loses_its_permission_to_run_gets_it_back() {
        let dir = tempfile::tempdir().unwrap();
        // The new file replaces the old one, as `yt-dlp -U` does, with no permission to run.
        let ytdlp = fake_ytdlp(dir.path(), "printf '#!/bin/sh\\n# new\\nexit 0\\n' > \"$0.new\"; chmod 644 \"$0.new\"; mv \"$0.new\" \"$0\"; exit 0");
        ytdlp.update().await;
        assert_eq!(std::fs::read_to_string(ytdlp.binary()).unwrap(), "#!/bin/sh\n# new\nexit 0\n", "the update was thrown away");
    }

    #[tokio::test]
    async fn an_update_cut_short_is_held_until_its_process_ends() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        // It takes a while to die: it ignores the polite signal.
        let ytdlp = fake_ytdlp(dir.path(), &format!("trap '' TERM; echo $$ > '{}'; while :; do sleep 0.02; done", pid_file.display()));
        let cut = tokio::spawn({
            let ytdlp = ytdlp.clone();
            async move { ytdlp.update().await }
        });
        let written = || std::fs::read_to_string(&pid_file).ok().filter(|p| p.ends_with('\n'));
        until("yt-dlp never updated itself", || written().is_some()).await;
        let pid = written().unwrap().trim().to_string();
        cut.abort();
        let _ = cut.await;
        until("the cut update was still held", || no_update(dir.path())).await;
        assert!(!pid_alive(&pid), "another update could begin over the copy it still writes");
    }

    #[tokio::test]
    async fn a_download_that_never_gets_the_binary_runs_out_of_time() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &writes_audio()).with_limit(Duration::from_millis(100));
        // Another Linea is replacing it.
        let replacing = std::fs::File::create(dir.path().join("yt-dlp.in-use.lock")).unwrap();
        replacing.lock().unwrap();
        let error = ytdlp.download("abc", out.path()).await.unwrap_err();
        assert!(matches!(error, FetchError::Timeout(_)), "{error}");
        assert!(calls(dir.path()).is_empty(), "it ran the binary being replaced");
    }

    /// What yt-dlp prints when YouTube takes the network for a robot, with either apostrophe.
    const ROBOT: [&str; 2] = [
        "ERROR: [youtube] abc: Sign in to confirm you\u{2019}re not a bot. Use --cookies-from-browser or --cookies for the authentication.",
        "ERROR: [youtube] abc: Sign in to confirm you're not a bot. This helps protect our community.",
    ];

    fn robot_mark(dir: &Path) -> PathBuf {
        dir.join("yt-dlp.robot")
    }

    #[tokio::test]
    async fn a_robot_refusal_ends_the_download_with_no_retry_and_no_update() {
        for refusal in ROBOT {
            let dir = tempfile::tempdir().unwrap();
            let out = tempfile::tempdir().unwrap();
            let ytdlp = fake_ytdlp(dir.path(), &format!("echo \"{refusal}\" >&2; exit 1"));
            assert!(!ytdlp.paused().await);
            assert!(matches!(ytdlp.download("abc", out.path()).await, Err(FetchError::Robot)), "{refusal}");
            assert_eq!(calls(dir.path()).len(), 1);
            // Nor will it be: the update is a task, and there is none.
            assert_eq!(tokio::runtime::Handle::current().metrics().num_alive_tasks(), 0, "an update was asked for");
            // From then on nothing runs, in this run of the app or, the mark being on disk, the next.
            let restarted = YtDlp::with_binary(dir.path().join("yt-dlp"));
            for ytdlp in [&ytdlp, &restarted] {
                assert!(ytdlp.paused().await);
                assert!(matches!(ytdlp.download("abc", out.path()).await, Err(FetchError::Robot)));
            }
            assert_eq!(calls(dir.path()).len(), 1);
        }
    }

    /// A fake that writes `files`, each with its own name in it, where `-o` says.
    fn writes_subtitles(files: &[&str]) -> String {
        let each: String = files.iter().map(|file| format!("echo '{file}' > \"$out.{file}\"; ")).collect();
        format!("while [ $# -gt 0 ]; do [ \"$1\" = -o ] && out=$2; shift; done; {each}true")
    }

    #[tokio::test]
    async fn the_captions_are_every_file_yt_dlp_wrote_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &writes_subtitles(&["en-US.json3", "en.json3", "en.vtt"]));
        assert_eq!(ytdlp.subtitles("abc", "en").await.unwrap(), ["en-US.json3\n", "en.json3\n"]);
        // Nobody wrote any: yt-dlp ends well, with no file.
        let ytdlp = fake_ytdlp(dir.path(), "true");
        assert_eq!(ytdlp.subtitles("abc", "en").await.unwrap(), [""; 0]);
        assert!(matches!(ytdlp.subtitles("../x", "en").await, Err(FetchError::BadVideoId(_))));
    }

    #[tokio::test]
    async fn a_robot_refusal_of_the_captions_pauses_everything_and_another_failure_only_ends_them() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "echo 'ERROR: Unable to download video subtitles for en: HTTP Error 429' >&2; exit 1");
        assert!(matches!(ytdlp.subtitles("abc", "en").await, Err(FetchError::Failed(_))));
        assert_eq!((calls(dir.path()).len(), ytdlp.paused().await), (1, false), "no second try");
        let ytdlp = fake_ytdlp(dir.path(), &format!("echo \"{}\" >&2; exit 1", ROBOT[0]));
        assert!(matches!(ytdlp.subtitles("abc", "en").await, Err(FetchError::Robot)));
        let asked = calls(dir.path()).len();
        assert!(matches!(ytdlp.subtitles("abc", "en").await, Err(FetchError::Robot)));
        assert!(matches!(ytdlp.download("abc", out.path()).await, Err(FetchError::Robot)));
        assert_eq!(calls(dir.path()).len(), asked, "paused, nothing is asked");
    }

    #[tokio::test]
    async fn the_on_demand_ytdlp_knows_of_the_pause_without_provisioning() {
        let cache = tempfile::tempdir().unwrap();
        let ytdlp = OnDemandYtDlp::new(cache.path().to_path_buf());
        assert!(!ytdlp.paused().await);
        let bin = cache.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        std::fs::write(robot_mark(&bin), unix_now().to_string()).unwrap();
        assert!(ytdlp.paused().await);
        let out = tempfile::tempdir().unwrap();
        // Outside the test's limit it would be downloading the binary.
        let refused = tokio::time::timeout(HANG, ytdlp.download("OA2YUsJyQI0", out.path())).await.expect("it did not end at once");
        assert!(matches!(refused, Err(FetchError::Robot)), "{refused:?}");
        let refused = tokio::time::timeout(HANG, ytdlp.subtitles("OA2YUsJyQI0", "en")).await.expect("it did not end at once");
        assert!(matches!(refused, Err(FetchError::Robot)), "{refused:?}");
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1, "nothing provisioned");
    }

    #[tokio::test]
    async fn a_download_that_works_after_the_pause_removes_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &writes_audio());
        std::fs::write(robot_mark(dir.path()), (unix_now() - 31 * 60).to_string()).unwrap();
        assert!(ytdlp.download("abc", out.path()).await.is_ok());
        assert!(!robot_mark(dir.path()).exists());
    }

    #[tokio::test]
    async fn a_download_that_began_before_the_refusal_keeps_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        // Another download is refused while this one runs.
        let ytdlp = fake_ytdlp(dir.path(), &format!("date +%s > '{}'; {}", robot_mark(dir.path()).display(), writes_audio()));
        assert!(ytdlp.download("abc", out.path()).await.is_ok());
        assert!(ytdlp.paused().await, "the pause was lost");
    }

    #[tokio::test]
    async fn a_mark_from_the_future_is_gone_once_seen() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "true");
        std::fs::write(robot_mark(dir.path()), (unix_now() + 60 * 60).to_string()).unwrap();
        assert!(!ytdlp.paused().await);
        assert!(!robot_mark(dir.path()).exists(), "it would pause the downloads when the clock gets there");
    }

    /// The mark seen is from the future, but by the time it would be deleted a refusal wrote a new one.
    #[tokio::test]
    async fn a_mark_written_while_an_old_one_is_discarded_stays() {
        let dir = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), "true");
        let mark = robot_mark(dir.path());
        std::fs::write(&mark, (unix_now() + 60 * 60).to_string()).unwrap();
        let writing = linea_runtime::download::lock_target(&mark).await;
        let paused = tokio::spawn({
            let ytdlp = ytdlp.clone();
            async move { ytdlp.paused().await }
        });
        // It has read the old one, and the clock is past the second it did.
        tokio::time::sleep(Duration::from_millis(2_100)).await;
        std::fs::write(&mark, unix_now().to_string()).unwrap();
        drop(writing);
        assert!(paused.await.unwrap(), "the pause was not seen");
        assert!(mark.exists(), "the new mark was deleted");
    }

    /// Whoever reads a mark while it is written finds the old one or the new one, never an empty file.
    #[tokio::test]
    async fn the_robot_mark_is_never_read_half_written() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), &format!("echo \"{}\" >&2; exit 1", ROBOT[0]));
        // A reader that opened the mark before it is written again.
        std::fs::write(robot_mark(dir.path()), "1").unwrap();
        let mut reader = std::fs::File::open(robot_mark(dir.path())).unwrap();
        assert!(matches!(ytdlp.download("abc", out.path()).await, Err(FetchError::Robot)));
        let mut read = String::new();
        std::io::Read::read_to_string(&mut reader, &mut read).unwrap();
        assert_eq!(read, "1", "the mark was rewritten in place");
        assert!(ytdlp.paused().await);
    }

    #[tokio::test]
    async fn an_age_check_is_no_robot_refusal() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), r#"echo "ERROR: [youtube] abc: Sign in to confirm your age. This video may be inappropriate" >&2; exit 1"#);
        assert!(matches!(ytdlp.download("abc", out.path()).await, Err(FetchError::Failed(_))));
        assert!(!robot_mark(dir.path()).exists());
    }

    #[tokio::test]
    async fn the_next_download_uses_the_updated_ytdlp() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let updated = dir.path().join("updated");
        let body = format!(
            r#"[ "$1" = "-U" ] && {{ touch '{u}'; exit 0; }}
[ -f '{u}' ] && {{ {audio}; exit 0; }}
echo "ERROR: [youtube] abc: extractor is outdated" >&2; exit 1"#,
            u = updated.display(),
            audio = writes_audio()
        );
        let ytdlp = fake_ytdlp(dir.path(), &body);
        assert!(ytdlp.download("abc", out.path()).await.is_err());
        until("yt-dlp never updated itself", || updated.exists()).await;
        update_ended(dir.path()).await;
        assert_eq!(ytdlp.download("abc", out.path()).await.unwrap(), out.path().join("abc.webm"));
    }

    #[tokio::test]
    async fn a_cancelled_download_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = std::sync::Arc::new(fake_ytdlp(
            dir.path(),
            &format!("{OUT}; f=\"$(echo \"$out\" | sed 's/%(ext)s/webm/')\"; echo x > \"$f.part\"; echo x > \"$f.ytdl\"; exec sleep 600"),
        )
        .with_limit(HANG));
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
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), r#"echo "ERROR: Unable to download webpage (see ERROR: [youtube] docs)" >&2"#);
        assert!(ytdlp.download("abc", out.path()).await.is_err());
        assert_eq!(calls(dir.path()).len(), 1);
    }

    #[tokio::test]
    async fn a_network_error_does_not_update() {
        let dir = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let ytdlp = fake_ytdlp(dir.path(), r#"echo "ERROR: Unable to download webpage: timed out" >&2"#);
        assert!(ytdlp.download("abc", out.path()).await.is_err());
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
