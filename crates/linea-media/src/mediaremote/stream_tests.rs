use super::stream::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn alive(marker: &str) -> bool {
    std::process::Command::new("pgrep").args(["-f", marker]).output().map(|o| o.status.success()).unwrap_or(false)
}

fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// A fake adapter: prints its lines, then sleeps with a unique marker so the test can find it.
fn fake(lines: &str, marker: &str) -> impl FnMut() -> std::io::Result<(Guarded, std::process::ChildStdout)> + Send + 'static {
    let script = format!("printf '{lines}'; exec sleep {marker}");
    move || spawn_adapter("/bin/sh", &["-c".into(), script.clone()])
}

#[test]
fn stream_lines_reach_the_handler_and_stop_kills_the_adapter() {
    let marker = "31.4159";
    let control = Arc::new(StreamControl::default());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let (c, s) = (control.clone(), seen.clone());
    let thread = std::thread::spawn(move || run_stream(c, fake("a\\nb\\n", marker), move |line| s.lock().unwrap().push(line.to_string()), || {}));
    assert!(wait_until(|| seen.lock().unwrap().len() == 2, Duration::from_secs(5)));
    assert!(wait_until(|| alive(marker), Duration::from_secs(2)));
    control.stop();
    assert!(wait_until(|| !alive(marker), Duration::from_secs(2)), "no orphan adapter");
    assert!(wait_until(|| thread.is_finished(), Duration::from_secs(2)), "the reader thread ends");
}

#[test]
fn the_adapter_dies_when_its_owner_dies() {
    // Dropping the guard closes the watchdog's stdin, as the owner's death would.
    let marker = "27.1828";
    let (guard, _stdout) = fake("", marker)().unwrap();
    assert!(wait_until(|| alive(marker), Duration::from_secs(2)));
    drop(guard);
    assert!(wait_until(|| !alive(marker), Duration::from_secs(2)));
}

#[test]
fn an_exited_adapter_restarts_with_backoff() {
    let control = Arc::new(StreamControl::default());
    let exits = Arc::new(AtomicUsize::new(0));
    let (c, e) = (control.clone(), exits.clone());
    let spawn = || spawn_adapter("/bin/sh", &["-c".into(), "printf 'x\\n'".into()]);
    let thread = std::thread::spawn(move || run_stream(c, spawn, |_| {}, move || { e.fetch_add(1, Ordering::SeqCst); }));
    assert!(wait_until(|| exits.load(Ordering::SeqCst) >= 2, Duration::from_secs(4)), "restarted after 1 s");
    control.stop();
    assert!(wait_until(|| thread.is_finished(), Duration::from_secs(1)));
}

#[test]
fn stop_during_backoff_returns_at_once() {
    let control = Arc::new(StreamControl::default());
    let c = control.clone();
    let spawn = || Err(std::io::Error::other("no adapter"));
    let thread = std::thread::spawn(move || run_stream(c, spawn, |_| {}, || {}));
    std::thread::sleep(Duration::from_millis(200));
    let stopped = Instant::now();
    control.stop();
    assert!(wait_until(|| thread.is_finished(), Duration::from_millis(500)));
    assert!(stopped.elapsed() < Duration::from_millis(500), "no 1–30 s sleep after stop");
}

#[test]
fn stopped_before_the_spawn_lands_kills_the_new_adapter() {
    let marker = "16.1803";
    let control = Arc::new(StreamControl::default());
    let c = control.clone();
    let mut inner = fake("", marker);
    let spawn = move || {
        c.stop(); // the source is dropped while the adapter starts
        inner()
    };
    run_stream(control.clone(), spawn, |_| {}, || {});
    assert!(wait_until(|| !alive(marker), Duration::from_secs(2)), "no orphan from the race");
}

/// The Mac reader's wiring, with a fake adapter that reports a track and exits: each line reaches
/// the cache through `Feed::report`, and the exit through `Feed::stopped`, so the track is held
/// (still playing) while the adapter restarts, as `adapter_io` does.
#[test]
fn an_exiting_adapter_leaves_its_track_held_while_it_restarts() {
    use super::{now_playing_from_payload, payload_from_stream_line, Feed};
    use crate::latest::{now_ms, Latest};
    use crate::own::{Os, OwnIdentity};
    let line = r#"{"type":"data","payload":{"processIdentifier":7,"bundleIdentifier":"com.apple.Music","title":"Song","playing":true}}"#;
    let own = OwnIdentity::for_os(Os::Mac, std::path::Path::new("/x/linea"), linea_core::player::OwnCell::default());
    let feed = Arc::new(Feed::new(Latest::event_driven(own), Box::new(|_| true)));
    let control = Arc::new(StreamControl::default());
    let exits = Arc::new(AtomicUsize::new(0));
    let (c, f, g, e) = (control.clone(), feed.clone(), feed.clone(), exits.clone());
    let script = format!("printf '%s\\n' '{line}'");
    let spawn = move || spawn_adapter("/bin/sh", &["-c".into(), script.clone()]);
    let on_line = move |line: &str| {
        let Some(payload) = payload_from_stream_line(line) else { return };
        let read_at = now_ms();
        f.report(&payload, now_playing_from_payload(&payload, read_at), read_at);
    };
    let on_exit = move || {
        g.stopped(now_ms());
        e.fetch_add(1, Ordering::SeqCst);
    };
    let thread = std::thread::spawn(move || run_stream(c, spawn, on_line, on_exit));
    assert!(wait_until(|| exits.load(Ordering::SeqCst) >= 1, Duration::from_secs(5)));
    let held = feed.latest.current();
    control.stop();
    assert!(wait_until(|| thread.is_finished(), Duration::from_secs(2)));
    assert!(held.is_some_and(|np| np.title == "Song" && np.playing), "held, still playing, after the exit");
}
