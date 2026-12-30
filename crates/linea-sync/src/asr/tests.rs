use super::crisp::{with_causes, Backoff};
use super::provision::{crispasr_asset, download_leaving, download_verified, install_archive, install_archive_with, lock_target, unpack, MODEL_FILE};
use super::system::{missing_dlls, WINDOWS_RUNTIME_DLLS};
use super::*;
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

/// The real startup log of the Vulkan build on a Radeon RX 6750 XT (stderr).
const RX_6750_LOG: &str = "crispasr 0.8.57 (git 328e046a, Release) [backends: cpu,vulkan]
ggml_vulkan: Found 1 Vulkan devices:
ggml_vulkan: 0 = AMD Radeon RX 6750 XT (RADV NAVI22) (radv) | uma: 0 | rebar: 0 | fp16: 1 | bf16: 0 | fp4: 0 | warp size: 32 | shared memory: 65536 | int dot: 1 | matrix cores: none
cohere_v2: encoder 24 x d=768, decoder 4 x d=1024 (8/4 heads), vocab 16384, 14 languages, backend Vulkan0
";
/// A machine whose only Vulkan device is Mesa's CPU rasterizer.
const LLVMPIPE_LOG: &str = "crispasr 0.8.57 (git 328e046a, Release) [backends: cpu,vulkan]
ggml_vulkan: Found 1 Vulkan devices:
ggml_vulkan: 0 = llvmpipe (LLVM 20.1.2, 256 bits) (llvmpipe) | uma: 1 | fp16: 1 | bf16: 0 | warp size: 8 | shared memory: 32768 | int dot: 0 | matrix cores: none
";

#[cfg(unix)]
fn word(text: &str, start_ms: u64, end_ms: u64) -> Word {
    Word { text: text.into(), start_ms, end_ms }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// --- backend choice ---

fn proof(log: &str, works: bool) -> Proof {
    Proof { log: log.into(), works }
}

#[test]
fn vulkan_is_for_a_card_that_worked_and_is_no_software_rasterizer() {
    let choice = |log: &str| choose_backend(&proof(log, true));
    assert_eq!(choice(RX_6750_LOG), Backend::Vulkan);
    assert_eq!(choose_backend(&proof(RX_6750_LOG, false)), Backend::Cpu, "listed, and it does not work");
    assert_eq!(choice(LLVMPIPE_LOG), Backend::Cpu);
    assert_eq!(choice("crispasr 0.8.57\nggml_vulkan: Found 0 Vulkan devices:\n"), Backend::Cpu);
    assert_eq!(choice(""), Backend::Cpu);
    assert_eq!(choice("ggml_vulkan: 0 = SwiftShader Device (Subzero) (SwiftShader driver) | uma: 1\n"), Backend::Cpu);
    assert_eq!(choice("ggml_vulkan: 0 = LAVAPIPE\r\n"), Backend::Cpu);
    // One real GPU is enough, also behind a software device and with Windows line endings.
    let mixed = format!("{}\r\nggml_vulkan: 1 = AMD Radeon RX 6750 XT (RADV NAVI22) | uma: 0\r\n", LLVMPIPE_LOG.trim_end());
    assert_eq!(choice(&mixed), Backend::Vulkan);
}

type Ready<T> = std::future::Ready<Result<T, AsrError>>;

/// A build that is there, and what its proof gives.
fn ready<P>(proof: P) -> Ready<P> {
    std::future::ready(Ok(proof))
}

/// A probe that counts its calls and gives `log`, of a build that worked.
fn probe<'a>(calls: &'a AtomicUsize, log: &'static str) -> impl FnOnce() -> Ready<Ready<Proof>> + 'a {
    move || {
        calls.fetch_add(1, SeqCst);
        ready(ready(proof(log, true)))
    }
}

/// A machine as [`machine`] tells it, by its driver's version.
fn with_driver(version: &str) -> Vec<String> {
    vec!["engine 91b77cb2".into(), format!("card 0x1002 0x73df {version}")]
}

fn saved_choice(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join("backend.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn the_choice_stands_until_the_machine_changes() {
    let dir = tempfile::tempdir().unwrap();
    let calls = AtomicUsize::new(0);
    let choose = |machine, log| {
        let chosen = load_or_choose(dir.path(), machine, true, probe(&calls, log));
        async move { chosen.await.map(|choice| choice.backend) }
    };
    assert_eq!(choose(with_driver("1"), RX_6750_LOG).await.unwrap(), Backend::Vulkan);
    let saved = saved_choice(dir.path());
    assert_eq!((&saved["backend"], &saved["machine"], &saved["failed"]), (&"vulkan".into(), &with_driver("1").into(), &0.into()));
    // The second start does not run the Vulkan build.
    assert_eq!(choose(with_driver("1"), LLVMPIPE_LOG).await.unwrap(), Backend::Vulkan);
    assert_eq!(calls.load(SeqCst), 1);
    // Another driver, card or engine: proved again, whichever way it goes.
    assert_eq!(choose(with_driver("2"), LLVMPIPE_LOG).await.unwrap(), Backend::Cpu);
    assert_eq!(choose(with_driver("2"), RX_6750_LOG).await.unwrap(), Backend::Cpu);
    assert_eq!(choose(with_driver("3"), RX_6750_LOG).await.unwrap(), Backend::Vulkan);
    assert_eq!(calls.load(SeqCst), 3);
}

/// Who was left with a card that does not load the model has a choice that says nothing of the machine.
#[tokio::test]
async fn a_choice_that_cannot_be_read_or_says_no_machine_is_made_again() {
    for kept in ["{not json", r#"{"backend":"vulkan"}"#] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("backend.json"), kept).unwrap();
        let broken = || ready(ready(proof(RX_6750_LOG, false)));
        assert_eq!(load_or_choose(dir.path(), with_driver("1"), true, broken).await.unwrap().backend, Backend::Cpu, "{kept}");
        let saved = saved_choice(dir.path());
        assert_eq!((&saved["backend"], &saved["machine"], &saved["failed"]), (&"cpu".into(), &with_driver("1").into(), &1.into()));
    }
}

#[test]
fn the_machine_changes_with_its_card_its_drivers_and_the_engine() {
    let root = tempfile::tempdir().unwrap();
    let put = |path: &str, text: &str| {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let device = |slot: &str, class: &str, id: &str| {
        for (file, text) in [("class", class), ("vendor", "0x1002\n"), ("device", id), ("revision", "0xc1\n")] {
            put(&format!("sys/bus/pci/devices/{slot}/{file}"), text);
        }
    };
    let mut seen = vec![system::graphics_under(root.path())];
    let mut changed = |what: &str| {
        let now = system::graphics_under(root.path());
        assert!(!seen.contains(&now), "{what}: {now:?}");
        seen.push(now);
    };
    device("0a.00.0", "0x030000\n", "0x73df\n");
    changed("a card");
    device("0b.00.0", "0x038000\n", "0x1638\n");
    changed("another, with no screen of its own");
    put("proc/sys/kernel/osrelease", "7.0.1\n");
    changed("the kernel");
    put("sys/module/nvidia/version", "610.10\n");
    changed("NVIDIA's driver");
    put("usr/share/vulkan/icd.d/radeon_icd.json", "{}");
    changed("a Vulkan driver");
    put("usr/share/vulkan/icd.d/radeon_icd.json", "{ }");
    changed("another version of it");
    let before = system::graphics_under(root.path());
    assert!(before.contains(&"card 0x1002 0x73df 0xc1".to_string()), "{before:?}");
    device("0c.00.0", "0x020000\n", "0x1234\n");
    assert_eq!(system::graphics_under(root.path()).len(), before.len(), "a network card is none");
    // This machine, whatever it has: told twice the same, and a loader that comes changes it.
    assert_eq!(machine(true), machine(true));
    assert_ne!(machine(true), machine(false));
}

/// (A folder with its name is what no system replaces with a file.)
#[tokio::test]
async fn a_choice_the_disk_does_not_take_serves_all_the_same() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("backend.json")).unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), with_driver("1"), true, probe(&calls, RX_6750_LOG)).await.unwrap().backend, Backend::Vulkan);
}

#[tokio::test]
async fn a_failed_probe_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let failed = || std::future::ready(Err::<Ready<Proof>, _>(AsrError::Download("offline".into())));
    assert!(load_or_choose(dir.path(), with_driver("1"), true, failed).await.is_err());
    assert!(!dir.path().join("backend.json").exists());
}

#[tokio::test]
async fn without_a_vulkan_loader_the_cpu_build_is_chosen_without_probing() {
    let dir = tempfile::tempdir().unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), with_driver("1"), false, probe(&calls, RX_6750_LOG)).await.unwrap().backend, Backend::Cpu);
    assert_eq!(calls.load(SeqCst), 0, "the Vulkan build is not started");
    assert_eq!(saved_choice(dir.path())["backend"], "cpu");
}

#[tokio::test]
async fn a_probe_that_cannot_start_the_build_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-dir").join("crispasr");
    let model = dir.path().join(MODEL_FILE);
    // `Start` (cannot spawn); on a Windows without the runtime DLLs, `WindowsRuntimeMissing` first.
    let error = load_or_choose(dir.path(), with_driver("1"), true, || ready(crisp::prove(&missing, &model, crisp::HEALTH_WAIT))).await.unwrap_err();
    assert!(matches!(error, AsrError::Start(_) | AsrError::WindowsRuntimeMissing(_)), "{error}");
    assert!(!dir.path().join("backend.json").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_probe_of_a_build_that_is_not_executable_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("crispasr");
    std::fs::write(&bin, "#!/bin/sh\necho 'ggml_vulkan: 0 = AMD Radeon RX 6750 XT' >&2\n").unwrap(); // mode 644
    let model = dir.path().join(MODEL_FILE);
    assert!(load_or_choose(dir.path(), with_driver("1"), true, || ready(crisp::prove(&bin, &model, crisp::HEALTH_WAIT))).await.is_err());
    assert!(!dir.path().join("backend.json").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_vulkan_build_that_starts_and_exits_without_a_device_means_cpu() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("crispasr");
    std::fs::write(&bin, "#!/bin/sh\necho 'error while loading shared libraries: libvulkan.so.1' >&2\nexit 127\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let model = dir.path().join(MODEL_FILE);
    assert_eq!(load_or_choose(dir.path(), with_driver("1"), true, || ready(crisp::prove(&bin, &model, crisp::HEALTH_WAIT))).await.unwrap().backend, Backend::Cpu);
    assert_eq!(saved_choice(dir.path())["backend"], "cpu");
}

// --- a card that is out ---

const DAY: u64 = 24 * 60 * 60;

/// A card that failed `failed` proofs in a row, the last one `ago` seconds ago.
fn out(failed: u32, ago: u64) -> BackendChoice {
    BackendChoice { failed, at: unix_now() - ago, ..BackendChoice::cpu(with_driver("1")) }
}

#[test]
fn a_card_that_failed_is_due_after_a_day_and_twice_as_long_at_each_failure_after_it() {
    for (failed, days) in [(1, 1), (2, 2), (3, 4), (6, 32), (7, 32), (u32::MAX, 32)] {
        let choice = out(failed, 0);
        assert!(!choice.is_due(choice.at + days * DAY - 1), "{failed}: still out");
        assert!(choice.is_due(choice.at + days * DAY), "{failed}: due");
    }
    assert!(out(0, 0).is_due(unix_now()), "one of which no proof is written");
    let ahead = out(1, 0);
    assert!(ahead.is_due(ahead.at - 1), "a clock that was ahead, and was put right, keeps no card out");
    assert!(!BackendChoice { backend: Backend::Vulkan, ..out(0, 0) }.is_due(unix_now() + 1_000 * DAY), "one that passed stands");
}

/// The song has the processor at once: the proof is for later.
#[tokio::test]
async fn a_card_that_is_due_makes_no_song_wait() {
    let dir = tempfile::tempdir().unwrap();
    out(1, 2 * DAY).keep(&dir.path().join("backend.json"));
    let calls = AtomicUsize::new(0);
    let choice = load_or_choose(dir.path(), with_driver("1"), true, probe(&calls, RX_6750_LOG)).await.unwrap();
    assert!(choice.backend == Backend::Cpu && choice.is_due(unix_now()), "{choice:?}");
    assert_eq!(calls.load(SeqCst), 0);
}

#[tokio::test]
async fn a_card_proved_again_is_in_for_good_or_out_for_longer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backend.json");
    let choice = decide(&path, out(1, 2 * DAY), ready(proof(RX_6750_LOG, false))).await.unwrap();
    assert_eq!((choice.backend, choice.failed), (Backend::Cpu, 2));
    assert_eq!(saved_choice(dir.path())["failed"], 2);
    assert!(!choice.is_due(unix_now() + DAY) && choice.is_due(unix_now() + 2 * DAY));
    let choice = decide(&path, choice, ready(proof(RX_6750_LOG, true))).await.unwrap();
    assert_eq!((choice.backend, choice.failed), (Backend::Vulkan, 0));
    assert_eq!((&saved_choice(dir.path())["backend"], &saved_choice(dir.path())["failed"]), (&"vulkan".into(), &0.into()));
}

/// A proof under way, as far as it goes by itself.
async fn under_way(path: &Path, before: BackendChoice) -> std::pin::Pin<Box<impl std::future::Future<Output = Result<BackendChoice, AsrError>> + '_>> {
    let mut proving = Box::pin(decide(path, before, std::future::pending()));
    tokio::select! {
        biased;
        _ = &mut proving => panic!("it never ends"),
        () = std::future::ready(()) => {}
    }
    proving
}

/// Nothing of the app runs any more: what the next run finds is what was written before the proof began.
#[tokio::test]
async fn a_card_that_takes_the_machine_down_with_its_proof_is_left_alone_from_the_next_run_on() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backend.json");
    for (before, days) in [(out(0, 0), 1), (out(1, 2 * DAY), 2)] {
        std::mem::forget(under_way(&path, before).await);
        let calls = AtomicUsize::new(0);
        let next = load_or_choose(dir.path(), with_driver("1"), true, probe(&calls, RX_6750_LOG)).await.unwrap();
        assert_eq!((next.backend, calls.load(SeqCst)), (Backend::Cpu, 0));
        assert!(!next.is_due(unix_now() + days * DAY - 60) && next.is_due(unix_now() + days * DAY), "{next:?}");
    }
}

#[tokio::test]
async fn a_proof_given_up_counts_as_no_failure_and_is_not_begun_again_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("backend.json");
    drop(under_way(&path, out(2, 9 * DAY)).await);
    let kept: BackendChoice = serde_json::from_value(saved_choice(dir.path())).unwrap();
    assert_eq!((kept.backend, kept.failed), (Backend::Cpu, 2));
    assert!(!kept.is_due(unix_now() + DAY) && kept.is_due(unix_now() + 2 * DAY), "{kept:?}");
    // One never proved has no choice yet: the next song's start makes it.
    drop(under_way(&path, out(0, 0)).await);
    assert!(!path.exists());
}

#[test]
fn a_failed_request_names_its_cause() {
    #[derive(Debug)]
    struct Sending(std::io::Error);
    impl std::fmt::Display for Sending {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("error sending request")
        }
    }
    impl std::error::Error for Sending {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }
    let sending = Sending(std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "connection refused"));
    assert_eq!(with_causes(&sending), "error sending request: connection refused");
}

#[test]
fn windows_runtime_rule_names_each_missing_dll() {
    let all: Vec<String> = WINDOWS_RUNTIME_DLLS.iter().map(|dll| dll.to_lowercase()).collect();
    assert!(missing_dlls(&WINDOWS_RUNTIME_DLLS, &all).is_empty(), "names compare without case");
    let without_media_foundation: Vec<String> =
        ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "vcomp140.dll"].iter().map(|s| s.to_string()).collect();
    assert_eq!(missing_dlls(&WINDOWS_RUNTIME_DLLS, &without_media_foundation), vec!["MFPlat.dll", "MFReadWrite.dll"]);
    assert_eq!(missing_dlls(&WINDOWS_RUNTIME_DLLS, &[]), WINDOWS_RUNTIME_DLLS.to_vec());
    assert_eq!(missing_dlls(&["vulkan-1.dll"], &["VULKAN-1.DLL".to_string()]), Vec::<String>::new());
}

#[test]
fn the_windows_runtime_is_not_checked_elsewhere() {
    if !cfg!(windows) {
        assert!(system::check_windows_runtime().is_ok());
        assert!(system::vulkan_loader_present());
    }
}

#[test]
fn restart_backoff_grows_with_failures_in_a_row_and_resets_after_an_answer() {
    let t0 = tokio::time::Instant::now();
    let mut backoff = Backoff::default();
    assert_eq!(backoff.restart_at(), None);
    let waits: Vec<u64> = (0..6)
        .map(|_| {
            backoff.failed(t0);
            (backoff.restart_at().unwrap() - t0).as_secs()
        })
        .collect();
    assert_eq!(waits, vec![1, 2, 4, 8, 30, 30]);
    backoff.succeeded();
    assert_eq!(backoff.restart_at(), None);
    backoff.failed(t0);
    assert_eq!((backoff.restart_at().unwrap() - t0).as_secs(), 1, "an answered request starts the count over");
}

// --- provisioning ---

/// A local HTTP server that answers every request with `body`.
async fn serve_bytes(body: Vec<u8>) -> String {
    serve_bytes_counted(body).await.0
}

/// `serve_bytes`, also counting the requests it answers.
async fn serve_bytes_counted(body: Vec<u8>) -> (String, Arc<AtomicUsize>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/asset", listener.local_addr().unwrap());
    let body = Arc::new(body);
    let served = Arc::new(AtomicUsize::new(0));
    let counter = served.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            counter.fetch_add(1, SeqCst);
            let body = body.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.write_all(&body).await;
            });
        }
    });
    (url, served)
}

#[tokio::test]
async fn model_download_is_atomic_and_verified() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let part = dir.path().join(format!("{MODEL_FILE}.part"));
    let right = b"the real model bytes ".repeat(10_000);
    let sha = sha256_hex(&right);

    let wrong = serve_bytes(b"something else entirely".to_vec()).await;
    let error = download_verified(&wrong, &sha, &dest, |_| {}).await.unwrap_err();
    assert!(matches!(error, AsrError::Checksum { .. }), "{error}");
    assert!(!dest.exists(), "no final file from wrong bytes");
    assert!(!part.exists(), "the .part with the wrong bytes is discarded");

    let progress = Mutex::new(Vec::new());
    let url = serve_bytes(right.clone()).await;
    let path = download_verified(&url, &sha, &dest, |p| progress.lock().unwrap().push(p)).await.unwrap();
    assert_eq!(path, dest);
    assert_eq!(std::fs::read(&dest).unwrap(), right);
    assert!(!part.exists(), "renamed, not copied");
    let progress = progress.into_inner().unwrap();
    assert_eq!(progress.last(), Some(&100));
    assert!(progress.windows(2).all(|w| w[0] < w[1]), "each percentage once, rising: {progress:?}");
}

/// A local HTTP server that honors `Range: bytes=N-` (206 with the rest, 416 past the end) and
/// records the `N` of each request (`None` without a range). With `stall_after`, every answer sends
/// only that many body bytes and then hangs, like a connection that stopped.
async fn serve_ranged(body: Vec<u8>, stall_after: Option<usize>) -> (String, Arc<Mutex<Vec<Option<usize>>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/asset", listener.local_addr().unwrap());
    let body = Arc::new(body);
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let seen = ranges.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (body, seen) = (body.clone(), seen.clone());
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).to_lowercase();
                let from = head
                    .lines()
                    .find_map(|l| l.strip_prefix("range: bytes="))
                    .and_then(|r| r.trim().strip_suffix('-'))
                    .and_then(|n| n.parse::<usize>().ok());
                seen.lock().unwrap().push(from);
                let len = body.len();
                let (reply, rest) = match from {
                    Some(n) if n >= len => (format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"), &body[len..]),
                    Some(n) => (
                        format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {n}-{}/{len}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", len - 1, len - n),
                        &body[n..],
                    ),
                    None => (format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n"), &body[..]),
                };
                let _ = socket.write_all(reply.as_bytes()).await;
                let sent = stall_after.map_or(rest.len(), |n| n.min(rest.len()));
                let _ = socket.write_all(&rest[..sent]).await;
                if stall_after.is_some() {
                    std::future::pending::<()>().await;
                }
            });
        }
    });
    (url, ranges)
}

fn model_bytes() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

#[tokio::test]
async fn a_cancelled_download_is_resumed_by_the_next_call() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let part = dir.path().join(format!("{MODEL_FILE}.part"));
    let right = model_bytes();
    let sha = sha256_hex(&right);
    // A session downloads the first 100 000 bytes, then the track changes: its future is dropped.
    let (stalling, _) = serve_ranged(right.clone(), Some(100_000)).await;
    let have = |part: &Path| std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    // No time budget: the file work here waits on the disk, which a loaded machine slows down. The
    // stalled download itself ends with an error after `READ_TIMEOUT` without data (the first arm
    // then fails the test); the timeout, past that, only stops a hang.
    let hang = super::provision::READ_TIMEOUT + std::time::Duration::from_secs(30);
    let cancelled = tokio::time::timeout(hang, async {
        tokio::select! {
            result = download_verified(&stalling, &sha, &dest, |_| {}) => panic!("a stalled download cannot finish: {result:?}"),
            () = async { while have(&part) < 100_000 { tokio::time::sleep(std::time::Duration::from_millis(10)).await } } => {}
        }
    })
    .await;
    assert!(cancelled.is_ok(), "the first 100 000 bytes arrived");
    assert_eq!(have(&part), 100_000, "the cancelled download leaves its part");
    // The next session continues it from there.
    let (url, ranges) = serve_ranged(right.clone(), None).await;
    let progress = Mutex::new(Vec::new());
    let path = tokio::time::timeout(hang, download_verified(&url, &sha, &dest, |p| progress.lock().unwrap().push(p)))
        .await
        .expect("the download returns")
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), right);
    assert!(!part.exists());
    assert_eq!(*ranges.lock().unwrap(), vec![Some(100_000)], "only the rest was asked for");
    let progress = progress.into_inner().unwrap();
    assert!(progress.first().is_some_and(|p| *p >= 33), "the progress counts what was there: {progress:?}");
    assert_eq!(progress.last(), Some(&100));
}

/// A disk with 1 000 000 bytes left.
fn a_megabyte(_: &Path) -> std::io::Result<u64> {
    Ok(1_000_000)
}

#[tokio::test]
async fn with_no_room_for_all_of_it_nothing_is_written_and_the_part_goes() {
    let right = model_bytes(); // 300 000
    let sha = sha256_hex(&right);
    let (url, _) = serve_ranged(right.clone(), None).await;
    for (part, leave, fits) in [
        (0, 700_000, true),
        (0, 700_001, false),
        // What is there of it is not asked of the disk again.
        (100_000, 800_000, true),
        (100_000, 800_001, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(MODEL_FILE);
        if part > 0 {
            std::fs::write(dir.path().join(format!("{MODEL_FILE}.part")), &right[..part]).unwrap();
        }
        let done = download_leaving(leave, a_megabyte, &url, &sha, &dest, |_| {}).await;
        match done {
            Ok(_) => assert!(fits && std::fs::read(&dest).unwrap() == right, "{part} {leave}"),
            Err(error) => {
                assert!(!fits && error.is_disk_full(), "{part} {leave}: {error}");
                assert!(entries(dir.path()).is_empty(), "{part} {leave}");
                // Room again: the next call has it all.
                download_leaving(0, a_megabyte, &url, &sha, &dest, |_| {}).await.unwrap();
            }
        }
    }
    // The server sends all of it again: the part it writes over is room too.
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    std::fs::write(dir.path().join(format!("{MODEL_FILE}.part")), &right[..100_000]).unwrap();
    let url = serve_bytes(right.clone()).await;
    download_leaving(800_000, a_megabyte, &url, &sha, &dest, |_| {}).await.unwrap();
}

#[tokio::test]
async fn a_disk_that_does_not_say_what_it_has_is_written_to() {
    fn silent(_: &Path) -> std::io::Result<u64> {
        Err(std::io::Error::other("no answer"))
    }
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let right = model_bytes();
    let url = serve_bytes(right.clone()).await;
    download_leaving(u64::MAX / 2, silent, &url, &sha256_hex(&right), &dest, |_| {}).await.unwrap();
}

// --- a real small disk (Linux: ci.yml mounts one of 100 MB) ---

/// An empty folder of the disk in `LINEA_SMALL_DISK`, and that disk's room.
fn small_disk() -> (tempfile::TempDir, u64) {
    let disk = PathBuf::from(std::env::var_os("LINEA_SMALL_DISK").expect("set LINEA_SMALL_DISK to a disk of 100 MB"));
    let free = linea_proc::free_space(&disk).unwrap();
    assert!((50_000_000..200_000_000).contains(&free), "{free}");
    (tempfile::tempdir_in(&disk).unwrap(), free)
}

/// The room is back, but for what the file system keeps of its own.
fn room_is_back(dir: &Path, before: u64) {
    let free = linea_proc::free_space(dir).unwrap();
    assert!(free + 1_000_000 > before, "{before} bytes before, {free} after");
}

#[tokio::test]
#[ignore = "needs LINEA_SMALL_DISK, and asks for the real model"]
async fn small_disk_the_real_model_is_not_downloaded() {
    let (dir, free) = small_disk();
    let error = ensure_model(dir.path(), |_| {}).await.unwrap_err();
    println!("{error}");
    assert!(matches!(error, AsrError::NoSpace { .. }), "{error}");
    assert!(entries(&dir.path().join("models")).is_empty());
    room_is_back(dir.path(), free);
}

#[tokio::test]
#[ignore = "needs LINEA_SMALL_DISK"]
async fn small_disk_that_fills_up_half_way_gets_its_room_back_and_the_next_call_works() {
    use tokio::io::AsyncWriteExt;
    let (dir, free) = small_disk();
    let dest = dir.path().join(MODEL_FILE);
    // A server that does not say how much it sends: only the disk can tell. It sends more than the disk holds.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/asset", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n").await;
        let zeros = vec![0u8; 1 << 20];
        while socket.write_all(&zeros).await.is_ok() {}
    });
    let error = download_verified(&url, "never reached", &dest, |_| {}).await.unwrap_err();
    assert!(matches!(&error, AsrError::Io(_)) && error.is_disk_full(), "{error}");
    assert!(entries(dir.path()).is_empty());
    room_is_back(dir.path(), free);
    let right = model_bytes();
    let url = serve_bytes(right.clone()).await;
    download_leaving(0, linea_proc::free_space, &url, &sha256_hex(&right), &dest, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), right);
}

#[test]
#[ignore = "needs LINEA_SMALL_DISK"]
fn small_disk_an_engine_that_does_not_fit_unpacked_is_a_full_disk_and_no_bad_archive() {
    let (dir, _) = small_disk();
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(200 << 20);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append_data(&mut header, "crispasr/lib", std::io::Read::take(std::io::repeat(0), 200 << 20)).unwrap();
    let archive = dir.path().join("crispasr.tar.gz");
    std::fs::write(&archive, builder.into_inner().unwrap().finish().unwrap()).unwrap();
    let error = unpack(&archive, &dir.path().join("unpacked")).unwrap_err();
    assert!(error.is_disk_full(), "{error}");
}

#[tokio::test]
async fn a_part_with_wrong_bytes_is_discarded_and_the_next_call_starts_over() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let part = dir.path().join(format!("{MODEL_FILE}.part"));
    let right = model_bytes();
    let sha = sha256_hex(&right);
    std::fs::write(&part, vec![7u8; 1_000]).unwrap();
    let (url, ranges) = serve_ranged(right.clone(), None).await;
    let error = download_verified(&url, &sha, &dest, |_| {}).await.unwrap_err();
    assert!(matches!(error, AsrError::Checksum { .. }), "{error}");
    assert!(!part.exists(), "the wrong part is gone");
    download_verified(&url, &sha, &dest, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), right);
    assert_eq!(*ranges.lock().unwrap(), vec![Some(1_000), None]);
}

#[tokio::test]
async fn a_whole_part_is_verified_without_downloading_again() {
    // Cancelled after its last byte, before the rename: the server has nothing left to send (416).
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let right = model_bytes();
    std::fs::write(dir.path().join(format!("{MODEL_FILE}.part")), &right).unwrap();
    let (url, ranges) = serve_ranged(right.clone(), None).await;
    download_verified(&url, &sha256_hex(&right), &dest, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), right);
    assert_eq!(*ranges.lock().unwrap(), vec![Some(right.len())]);
}

#[tokio::test]
async fn a_server_that_ignores_the_range_sends_the_whole_file_again() {
    // `serve_bytes` answers 200 with the whole body whatever was asked: the part is replaced.
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let right = model_bytes();
    std::fs::write(dir.path().join(format!("{MODEL_FILE}.part")), &right[..50_000]).unwrap();
    let url = serve_bytes(right.clone()).await;
    download_verified(&url, &sha256_hex(&right), &dest, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), right);
}

/// A local HTTP server that answers every request with `head` (status line and headers, without
/// the blank line) and `body`.
async fn serve_raw(head: String, body: Vec<u8>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/asset", listener.local_addr().unwrap());
    let reply = Arc::new([format!("{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes(), body].concat());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let reply = reply.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buf = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = socket.write_all(&reply).await;
            });
        }
    });
    url
}

#[tokio::test]
async fn a_206_that_does_not_continue_the_part_discards_it() {
    let right = model_bytes();
    let sha = sha256_hex(&right);
    let len = right.len();
    // From the wrong byte, and without a Content-Range at all: either way the part cannot be continued.
    for head in [format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-{}/{len}", len - 1), "HTTP/1.1 206 Partial Content".to_string()] {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(MODEL_FILE);
        let part = dir.path().join(format!("{MODEL_FILE}.part"));
        std::fs::write(&part, &right[..1_000]).unwrap();
        let url = serve_raw(head.clone(), right.clone()).await;
        let error = download_verified(&url, &sha, &dest, |_| {}).await.unwrap_err();
        assert!(matches!(error, AsrError::Download(_)), "{head}: {error}");
        assert!(!part.exists(), "{head}: the next call starts clean instead of asking the same range forever");
        assert!(!dest.exists());
    }
}

#[tokio::test]
async fn a_part_longer_than_the_file_is_discarded_and_the_next_call_starts_over() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let part = dir.path().join(format!("{MODEL_FILE}.part"));
    let right = model_bytes();
    let sha = sha256_hex(&right);
    std::fs::write(&part, [right.as_slice(), b"stray bytes"].concat()).unwrap();
    let (url, ranges) = serve_ranged(right.clone(), None).await;
    let error = download_verified(&url, &sha, &dest, |_| {}).await.unwrap_err();
    assert!(matches!(error, AsrError::Checksum { .. }), "{error}");
    assert!(!part.exists(), "the part past the end is gone");
    download_verified(&url, &sha, &dest, |_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), right);
    assert_eq!(*ranges.lock().unwrap(), vec![Some(right.len() + 11), None], "416, then the whole file");
}

fn length(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// A runtime whose blocking pool has one thread: work handed to the pool runs in the order it was
/// queued, one task at a time, and `spawn_blocking(|| ())` runs only after everything queued before it.
fn one_blocking_thread() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().max_blocking_threads(1).build().unwrap()
}

/// Queues a task that keeps the blocking pool's one thread until the returned sender is dropped.
/// It does not wait for that task to start: whatever is queued after it runs only once it was
/// released. (In `download_verified` the writer already has the thread, so this task starts when
/// the writer is done; a download that left a write on the pool instead would have it queued here.)
fn block_pool() -> (std::sync::mpsc::Sender<()>, tokio::task::JoinHandle<()>) {
    let (release, held) = std::sync::mpsc::channel::<()>();
    let task = tokio::task::spawn_blocking(move || {
        let _ = held.recv();
    });
    (release, task)
}

/// Waits (real time, at most 2 min) until `condition` holds.
async fn until(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while !condition() {
        assert!(std::time::Instant::now() < deadline, "{what}");
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
}

#[test]
fn a_dropped_download_writes_nothing_once_the_next_call_holds_the_part() {
    one_blocking_thread().block_on(async {
        use std::sync::atomic::AtomicU8;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(MODEL_FILE);
        let part = dir.path().join(format!("{MODEL_FILE}.part"));
        // 10 000 bytes: 1 % of progress is 100 bytes, so any chunk past the first 4 000 shows.
        let right: Vec<u8> = (0..10_000u32).map(|i| (i % 251) as u8).collect();
        let sha = sha256_hex(&right);
        // One answer: 4 000 bytes, then 3 000 more when `more` fires, then the connection stalls.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/asset", listener.local_addr().unwrap());
        let (more_tx, more) = tokio::sync::oneshot::channel::<()>();
        let body = right.clone();
        tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut head = Vec::new();
            let mut buf = [0u8; 1024];
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf).await.unwrap();
                head.extend_from_slice(&buf[..n]);
            }
            let reply = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            socket.write_all(reply.as_bytes()).await.unwrap();
            socket.write_all(&body[..4_000]).await.unwrap();
            let _ = more.await;
            socket.write_all(&body[4_000..7_000]).await.unwrap();
            std::future::pending::<()>().await;
        });
        // The progress is reported once the call has handed a chunk on to be written.
        let handed = Arc::new(AtomicU8::new(0));
        let (task_url, task_sha, task_dest, seen) = (url.clone(), sha.clone(), dest.clone(), handed.clone());
        let call = tokio::spawn(async move {
            download_verified(&task_url, &task_sha, &task_dest, move |percent| {
                seen.fetch_max(percent, SeqCst);
            })
            .await
        });
        until("the first 4 000 bytes land", || length(&part) >= 4_000).await;
        // From here, a write handed to the pool waits behind `block_pool`'s task.
        let (release, pool) = block_pool();
        more_tx.send(()).unwrap();
        // The event: the call handed bytes past the first 4 000 on to be written.
        until("more bytes are handed on", || handed.load(SeqCst) > 40).await;
        call.abort();
        assert!(call.await.unwrap_err().is_cancelled());
        // The next call takes the part: from then on, nothing of the dropped call may land.
        let next = lock_target(&part).await;
        let taken = length(&part);
        drop(release);
        pool.await.unwrap();
        tokio::task::spawn_blocking(|| ()).await.unwrap();
        assert_eq!(length(&part), taken, "a write of the dropped call landed after the next call took the part");
        drop(next);
        let (url, _) = serve_ranged(right.clone(), None).await;
        download_verified(&url, &sha, &dest, |_| {}).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), right);
    });
}

#[tokio::test]
async fn a_download_renamed_into_place_while_waiting_for_the_part_is_not_downloaded_again() {
    // A call dropped at the end of its download: its writer still holds the part while it checks
    // the hash, and the next call (whose own look for the file came before the rename) waits.
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let part = dir.path().join(format!("{MODEL_FILE}.part"));
    let right = model_bytes();
    let sha = sha256_hex(&right);
    let (url, served) = serve_bytes_counted(right.clone()).await;
    let writer = lock_target(&part).await;
    let (task_url, task_sha, task_dest) = (url.clone(), sha.clone(), dest.clone());
    let next = tokio::spawn(async move { download_verified(&task_url, &task_sha, &task_dest, |_| {}).await });
    tokio::task::yield_now().await;
    // The writer renames the verified part into place and lets go.
    std::fs::write(&dest, &right).unwrap();
    drop(writer);
    assert_eq!(next.await.unwrap().unwrap(), dest);
    assert_eq!(served.load(SeqCst), 0, "the file in place was downloaded again");
    assert_eq!(std::fs::read(&dest).unwrap(), right);
}

#[tokio::test]
async fn a_file_in_place_with_other_bytes_is_downloaded_over() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(MODEL_FILE);
    let right = model_bytes();
    std::fs::write(&dest, b"not the model").unwrap();
    let (url, served) = serve_bytes_counted(right.clone()).await;
    download_verified(&url, &sha256_hex(&right), &dest, |_| {}).await.unwrap();
    assert_eq!(served.load(SeqCst), 1);
    assert_eq!(std::fs::read(&dest).unwrap(), right);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_install_dropped_while_unpacking_finishes_before_the_next_one_starts() {
    let bin = tempfile::tempdir().unwrap();
    let stem = "crispasr-linux-x86_64";
    let bytes = release_tar_gz(stem);
    let url = serve_bytes(bytes.clone()).await;
    let (asset, sha) = (format!("{stem}.tar.gz"), sha256_hex(&bytes));
    let folder = bin.path().join(stem);
    // The unpack waits at its start until `release` is dropped; `started` says it got there.
    let (started_tx, started) = tokio::sync::oneshot::channel::<()>();
    let (release, held) = std::sync::mpsc::channel::<()>();
    let (dir, task_asset, task_sha) = (bin.path().to_path_buf(), asset.clone(), sha.clone());
    let call = tokio::spawn(async move {
        install_archive_with(&dir, &url, &task_asset, &task_sha, move || {
            let _ = started_tx.send(());
            let _ = held.recv();
        })
        .await
    });
    started.await.unwrap();
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    // The dropped install still has its unpack to do: the next one cannot take the folder yet.
    let free = tokio::time::timeout(std::time::Duration::ZERO, lock_target(&folder)).await;
    assert!(free.is_err(), "the next install took the folder while the dropped one had still to unpack");
    drop(release);
    let next = lock_target(&folder).await;
    assert_eq!(entries(bin.path()), vec![stem], "the dropped install finished: no archive or staging left");
    assert_eq!(entries(&folder), vec!["crispasr", "libopenblas.so.0"]);
    drop(next);
    // Installed: no second download (this URL refuses connections).
    assert_eq!(install_archive(bin.path(), "http://127.0.0.1:9/gone", &asset, &sha).await.unwrap(), folder);
}

#[tokio::test]
async fn a_verified_model_in_the_cache_is_used_as_is() {
    let cache = tempfile::tempdir().unwrap();
    let models = cache.path().join("models");
    std::fs::create_dir_all(&models).unwrap();
    std::fs::write(models.join(MODEL_FILE), b"already here").unwrap();
    assert_eq!(ensure_model(cache.path(), |_| {}).await.unwrap(), models.join(MODEL_FILE));
}

#[test]
fn release_assets_are_pinned_per_platform() {
    assert_eq!(
        crispasr_asset("linux", "x86_64", Backend::Vulkan),
        Some(("crispasr-linux-x86_64-vulkan.tar.gz", "91b77cb22ad0f9a5a6ec292655525c7a0181dbc8c192957a5655279217ef0f60"))
    );
    assert_eq!(
        crispasr_asset("linux", "x86_64", Backend::Cpu),
        Some(("crispasr-linux-x86_64.tar.gz", "fbe7f34ce647eb0c76e020bc2295c37d17ae8f166a3a9f009c16877aaec838d4"))
    );
    assert_eq!(
        crispasr_asset("windows", "x86_64", Backend::Vulkan),
        Some(("crispasr-windows-x86_64-vulkan.zip", "71170db79c9d0e42f1d652a98eabca19198e5eaceb517201437c9d28a38db568"))
    );
    assert_eq!(
        crispasr_asset("windows", "x86_64", Backend::Cpu),
        Some(("crispasr-windows-x86_64-cpu.zip", "08beddf6eb2fed9e4c099211945e0ddb591c16b8825edee46b664a2b2d04807e"))
    );
    assert_eq!(crispasr_asset("macos", "aarch64", Backend::Cpu), None, "the Mac builds its own");
    assert_eq!(crispasr_asset("linux", "aarch64", Backend::Cpu), None);
}

/// A release tarball: one folder with the binary (executable) and a library next to it.
fn release_tar_gz(stem: &str) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, mode, data) in [("crispasr", 0o755, &b"#!/bin/sh\n"[..]), ("libopenblas.so.0", 0o644, &b"lib"[..])] {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(mode);
        header.set_cksum();
        builder.append_data(&mut header, format!("{stem}/{name}"), data).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

/// A release zip: one folder with the binary and a DLL next to it.
fn release_zip(stem: &str) -> Vec<u8> {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [("crispasr.exe", &b"MZ"[..]), ("openblas.dll", &b"dll"[..])] {
        writer.start_file(format!("{stem}/{name}"), options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn release_tarball_is_kept_as_a_whole_folder() {
    let bin = tempfile::tempdir().unwrap();
    let stem = "crispasr-linux-x86_64-vulkan";
    let bytes = release_tar_gz(stem);
    let url = serve_bytes(bytes.clone()).await;
    let asset = format!("{stem}.tar.gz");
    let folder = install_archive(bin.path(), &url, &asset, &sha256_hex(&bytes)).await.unwrap();
    assert_eq!(folder, bin.path().join(stem));
    assert_eq!(entries(&folder), vec!["crispasr", "libopenblas.so.0"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(folder.join("crispasr")).unwrap().permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "the binary stays executable: {mode:o}");
    }
    assert_eq!(entries(bin.path()), vec![stem], "no archive or staging folder left behind");
    // Installed: no second download (this URL refuses connections).
    let again = install_archive(bin.path(), "http://127.0.0.1:9/gone", &asset, &sha256_hex(&bytes)).await.unwrap();
    assert_eq!(again, folder);
}

#[tokio::test]
async fn release_zip_is_kept_as_a_whole_folder() {
    let bin = tempfile::tempdir().unwrap();
    let stem = "crispasr-windows-x86_64-cpu";
    let bytes = release_zip(stem);
    let url = serve_bytes(bytes.clone()).await;
    let folder = install_archive(bin.path(), &url, &format!("{stem}.zip"), &sha256_hex(&bytes)).await.unwrap();
    assert_eq!(entries(&folder), vec!["crispasr.exe", "openblas.dll"]);
    assert_eq!(std::fs::read(folder.join("crispasr.exe")).unwrap(), b"MZ");
    assert_eq!(entries(bin.path()), vec![stem]);
}

#[tokio::test]
async fn concurrent_installs_of_one_release_download_it_once() {
    let bin = tempfile::tempdir().unwrap();
    let stem = "crispasr-linux-x86_64";
    let bytes = release_tar_gz(stem);
    let (url, served) = serve_bytes_counted(bytes.clone()).await;
    let (asset, sha) = (format!("{stem}.tar.gz"), sha256_hex(&bytes));
    let (a, b) = tokio::join!(install_archive(bin.path(), &url, &asset, &sha), install_archive(bin.path(), &url, &asset, &sha));
    assert_eq!(a.unwrap(), b.unwrap());
    assert_eq!(served.load(SeqCst), 1);
    assert_eq!(entries(bin.path()), vec![stem]);
}

#[tokio::test]
async fn a_release_with_the_wrong_hash_is_not_installed() {
    let bin = tempfile::tempdir().unwrap();
    let stem = "crispasr-linux-x86_64";
    let url = serve_bytes(release_tar_gz(stem)).await;
    let error = install_archive(bin.path(), &url, &format!("{stem}.tar.gz"), &sha256_hex(b"other")).await.unwrap_err();
    assert!(matches!(error, AsrError::Checksum { .. }), "{error}");
    assert!(entries(bin.path()).is_empty());
}

// --- the server, with a fake CrispASR (Unix: the fake is a shell script around this test binary) ---

#[cfg(unix)]
use std::time::{Duration, Instant};

/// The server arguments, for the fake.
#[cfg(unix)]
const FAKE_ARGS_ENV: &str = "LINEA_FAKE_CRISPASR_ARGS";
/// The fake closes the connection without an answer on this transcription request (1-based).
#[cfg(unix)]
const FAKE_DROP_ENV: &str = "LINEA_FAKE_CRISPASR_DROP_ON";
/// The fake exits right after answering this transcription request (1-based).
#[cfg(unix)]
const FAKE_EXIT_ENV: &str = "LINEA_FAKE_CRISPASR_EXIT_AFTER";
/// What the fake writes to stderr before it listens.
#[cfg(unix)]
const FAKE_LOG_ENV: &str = "LINEA_FAKE_CRISPASR_LOG";

/// The fake does not go when it is asked to: only killed, 2 s later.
#[cfg(unix)]
const FAKE_STAYS_ENV: &str = "LINEA_FAKE_CRISPASR_STAYS";

/// A `crispasr` stand-in in `dir`: a script that records each launch in `dir/launches`, then runs
/// this test binary's `fake_crispasr_server` with the server arguments.
#[cfg(unix)]
fn fake_crispasr(dir: &Path, env: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    // `exec` below keeps this pid for the server: `dir/pids` lists every server started.
    let mut script = format!("#!/bin/sh\necho launch >> '{}'\necho $$ >> '{}'\n", dir.join("launches").display(), dir.join("pids").display());
    for (key, value) in env {
        script += &format!("export {key}='{value}'\n");
        if *key == FAKE_STAYS_ENV {
            script += "trap '' TERM\n"; // what is ignored stays so across `exec`
        }
    }
    script += &format!(
        "{FAKE_ARGS_ENV}=\"$*\" exec '{}' asr::tests::fake_crispasr_server --exact --ignored --nocapture\n",
        std::env::current_exe().unwrap().display()
    );
    let path = dir.join("crispasr");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn server_pids(dir: &Path) -> Vec<u32> {
    std::fs::read_to_string(dir.join("pids")).unwrap_or_default().lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// No process with this pid at all, not even a zombie: it was reaped.
#[cfg(unix)]
fn reaped(pid: u32) -> bool {
    std::process::Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().is_ok_and(|out| !out.status.success())
}

#[cfg(unix)]
async fn eventually(mut condition: impl FnMut() -> bool) -> bool {
    for _ in 0..100 {
        if condition() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    condition()
}

#[cfg(unix)]
fn launches(dir: &Path) -> usize {
    std::fs::read_to_string(dir.join("launches")).map_or(0, |text| text.lines().count())
}

#[cfg(unix)]
fn read_request(stream: &mut std::net::TcpStream) -> Option<(String, Vec<u8>)> {
    use std::io::Read;
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let n = stream.read(&mut buf).ok().filter(|n| *n > 0)?;
        data.extend_from_slice(&buf[..n]);
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let length = head
        .lines()
        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
        .unwrap_or(0);
    while data.len() < head_end + length {
        let n = stream.read(&mut buf).ok().filter(|n| *n > 0)?;
        data.extend_from_slice(&buf[..n]);
    }
    Some((head, data[head_end..head_end + length].to_vec()))
}

#[cfg(unix)]
fn respond(stream: &mut std::net::TcpStream, status: &str, body: &str) {
    use std::io::Write;
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(reply.as_bytes());
}

/// A text field of a multipart/form-data body.
#[cfg(unix)]
fn multipart_field(body: &[u8], name: &str) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let marker = format!("name=\"{name}\"\r\n\r\n");
    let start = text.find(&marker)? + marker.len();
    text[start..].split("\r\n").next().map(str::to_string)
}

/// CrispASR's `verbose_json`, with the request's `language` as the first word.
#[cfg(unix)]
fn verbose_json(language: &str) -> String {
    serde_json::json!({
        "task": "transcribe", "language": language, "duration": 2.0, "text": "x so, fellow",
        "segments": [
            { "id": 0, "start": 0.32, "end": 0.96, "text": "x so,", "avg_logprob": -0.01,
              "words": [ { "word": language, "start": 0.32, "end": 0.58 }, { "word": "so,", "start": 0.58, "end": 0.96 } ] },
            { "id": 1, "start": 1.25, "end": 1.62, "text": " fellow",
              "words": [ { "word": " fellow ", "start": 1.2504, "end": 1.6249 } ] }
        ]
    })
    .to_string()
}

/// Not a test on its own: the fake CrispASR server that `fake_crispasr` scripts run.
#[cfg(unix)]
#[test]
#[ignore = "the fake CrispASR server, started through fake_crispasr()"]
fn fake_crispasr_server() {
    let Ok(args) = std::env::var(FAKE_ARGS_ENV) else { return };
    let number = |key: &str| std::env::var(key).ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let (drop_on, exit_after) = (number(FAKE_DROP_ENV), number(FAKE_EXIT_ENV));
    let port: u16 = args.split_whitespace().skip_while(|a| *a != "--port").nth(1).unwrap().parse().unwrap();
    eprint!("{}", std::env::var(FAKE_LOG_ENV).unwrap_or_default());
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    eprintln!("crispasr-server: listening on 127.0.0.1:{port}");
    let (mut health, mut transcriptions) = (0, 0);
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let Some((head, body)) = read_request(&mut stream) else { continue };
        if head.starts_with("GET /health") {
            health += 1;
            // The first answer says the model is still loading, as the real server does.
            if health == 1 {
                respond(&mut stream, "503 Service Unavailable", r#"{"status":"loading"}"#);
            } else {
                respond(&mut stream, "200 OK", r#"{"status":"ok"}"#);
            }
            continue;
        }
        transcriptions += 1;
        eprintln!("crispasr-server: /v1/audio/transcriptions received 'chunk.wav'");
        if transcriptions == drop_on {
            continue; // dropped: the connection closes with no answer
        }
        let language = multipart_field(&body, "language").unwrap_or_default();
        respond(&mut stream, "200 OK", &verbose_json(&language));
        if transcriptions == exit_after {
            drop(stream);
            std::process::exit(0);
        }
    }
}

#[cfg(unix)]
async fn start_fake(env: &[(&str, &str)]) -> (tempfile::TempDir, CrispServer) {
    let dir = tempfile::tempdir().unwrap();
    let bin = fake_crispasr(dir.path(), env);
    let server = CrispServer::start(bin, dir.path().join(MODEL_FILE)).await.unwrap();
    (dir, server)
}

#[cfg(unix)]
const WAV: &[u8] = b"RIFF\0\0\0\0WAVE";

#[cfg(unix)]
#[tokio::test]
async fn words_come_from_segment_words_in_ms() {
    let (_dir, server) = start_fake(&[]).await;
    let words = server.transcribe(WAV.to_vec(), "en").await.unwrap();
    assert_eq!(words, vec![word("en", 320, 580), word("so,", 580, 960), word("fellow", 1250, 1625)]);
    assert_eq!(server.crashes(), 0);
}

#[cfg(unix)]
#[tokio::test]
async fn language_is_sent_with_every_request() {
    let (_dir, server) = start_fake(&[]).await;
    for language in ["pt", "ja", "en"] {
        assert_eq!(server.transcribe(WAV.to_vec(), language).await.unwrap()[0].text, language);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn crispasr_restarts_after_a_crash() {
    let (dir, server) = start_fake(&[(FAKE_DROP_ENV, "2")]).await;
    assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3);
    let lost = server.transcribe(WAV.to_vec(), "en").await;
    assert!(matches!(lost, Err(AsrError::ChunkFailed(_))), "a failed request loses only its chunk: {lost:?}");
    assert_eq!(server.crashes(), 1);
    let restarted = Instant::now();
    assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3, "a new server answers");
    assert!(restarted.elapsed() >= Duration::from_secs(1), "the first restart waits 1 s");
    assert_eq!(server.crashes(), 1);
    assert_eq!(launches(dir.path()), 2);
    // The crashed server was stopped and reaped, and so is the new one once the server is dropped.
    let pids = server_pids(dir.path());
    assert!(eventually(|| reaped(pids[0])).await, "crashed server {} left behind", pids[0]);
    drop(server);
    assert!(eventually(|| reaped(pids[1])).await, "server {} left behind", pids[1]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_that_rests_is_gone_and_comes_back_for_the_next_session_or_chunk() {
    let (dir, server) = start_fake(&[]).await;
    assert!(!server.rest(|| false), "not due");
    server.warm().await.unwrap();
    assert_eq!(launches(dir.path()), 1, "there already");
    for launched in [1, 2] {
        assert!(server.rest(|| true));
        assert!(!server.rest(|| panic!("nothing is there to stop")));
        let pid = server_pids(dir.path())[launched - 1];
        assert!(eventually(|| reaped(pid)).await, "server {pid} left behind");
        // A session warms it; a chunk with no session before it does as well.
        if launched == 1 {
            server.warm().await.unwrap();
            assert_eq!(launches(dir.path()), 2);
        }
        assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3);
        assert_eq!((launches(dir.path()), server.crashes()), (launched + 1, 0), "no failure, and no wait for one");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_comes_back_only_once_the_one_that_rests_is_gone() {
    let (dir, server) = start_fake(&[(FAKE_STAYS_ENV, "1")]).await;
    let pids = || server_pids(dir.path());
    assert!(server.rest(|| true));
    assert!(!reaped(pids()[0]), "the app's clock does not wait for it to go");
    // A session that ends as it waits leaves nothing behind, and the next one waits all the same.
    assert!(tokio::time::timeout(Duration::from_millis(200), server.warm()).await.is_err());
    assert_eq!((launches(dir.path()), reaped(pids()[0])), (1, false));
    server.warm().await.unwrap();
    assert_eq!((launches(dir.path()), reaped(pids()[0])), (2, true));
    // So does the one after a start that was given up half way.
    assert!(server.rest(|| true));
    let started = async {
        while pids().len() < 3 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::select! {
        biased;
        () = started => {}
        ready = server.warm() => panic!("ready before it was seen to start: {ready:?}"),
    }
    server.warm().await.unwrap();
    assert_eq!((launches(dir.path()), reaped(pids()[2]), server.crashes()), (4, true, 0));
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_at_work_does_not_rest() {
    let (_dir, server) = start_fake(&[]).await;
    let chunk = server.transcribe(WAV.to_vec(), "en");
    tokio::pin!(chunk);
    // Once: far enough to be on its way.
    tokio::select! {
        biased;
        _ = &mut chunk => panic!("answered before it was asked"),
        () = std::future::ready(()) => {}
    }
    assert!(!server.rest(|| true));
    assert_eq!(chunk.await.unwrap().len(), 3);
    assert!(server.rest(|| true));
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_that_died_is_restarted_before_the_next_chunk() {
    let (dir, server) = start_fake(&[(FAKE_EXIT_ENV, "1")]).await;
    assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3);
    tokio::time::sleep(Duration::from_millis(300)).await; // the fake exits after its answer
    assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3, "the chunk is not lost");
    assert_eq!(server.crashes(), 1);
    assert_eq!(launches(dir.path()), 2);
    // The server that exited on its own is reaped, not left as a zombie.
    let pids = server_pids(dir.path());
    assert!(eventually(|| reaped(pids[0])).await, "exited server {} left behind", pids[0]);
    drop(server);
    assert!(eventually(|| reaped(pids[1])).await, "server {} left behind", pids[1]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_server_that_exits_at_startup_is_an_error_with_its_log() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("crispasr");
    std::fs::write(&bin, "#!/bin/sh\necho 'cannot open model' >&2\nexit 3\n").unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    // The exit is noticed, not waited out: waiting out the 90 s for `/health` ends with "not ready",
    // a noticed exit with "it exited". No clock in the assertion, so a slow machine cannot fail it;
    // the timeout, past the 90 s, only stops a hang.
    let start = CrispServer::start(bin, dir.path().join(MODEL_FILE));
    let error = tokio::time::timeout(crisp::HEALTH_WAIT + Duration::from_secs(30), start).await.expect("start returns").err().expect("no server");
    assert!(matches!(&error, AsrError::Start(text) if text.starts_with("it exited") && text.contains("cannot open model")), "{error}");
}

/// The fake with the log of a real card, started as the choice starts it.
#[cfg(unix)]
async fn proved(dir: &Path, env: &[(&str, &str)]) -> Proof {
    let bin = fake_crispasr(dir, &[&[(FAKE_LOG_ENV, RX_6750_LOG)][..], env].concat());
    crisp::prove(&bin, &dir.join(MODEL_FILE), crisp::HEALTH_WAIT).await.unwrap()
}

#[cfg(unix)]
#[tokio::test]
async fn the_proof_transcribes_with_the_build_and_stops_it() {
    let dir = tempfile::tempdir().unwrap();
    let proof = proved(dir.path(), &[]).await;
    assert!(proof.works);
    assert!(proof.log.contains("ggml_vulkan: 0 = AMD Radeon RX 6750 XT"), "{}", proof.log);
    assert!(proof.log.contains("/v1/audio/transcriptions received"), "{}", proof.log);
    assert_eq!(choose_backend(&proof), Backend::Vulkan);
    // Already stopped: the server started next would load the model beside it.
    assert!(reaped(server_pids(dir.path())[0]));
}

/// The card is listed, and its driver fails: as it loads the model, or at the first audio. It is the processor from then on.
#[cfg(unix)]
#[tokio::test]
async fn a_listed_card_that_does_not_work_means_the_cpu() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let at_audio = proved(dir.path(), &[(FAKE_DROP_ENV, "1")]).await;
    assert!(at_audio.log.contains("listening on"), "{}", at_audio.log);
    let bin = dir.path().join("crispasr");
    std::fs::write(&bin, format!("#!/bin/sh\ncat >&2 <<'END'\n{RX_6750_LOG}ggml_vulkan: Device memory allocation of size 536870912 failed.\nEND\nexit 1\n")).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let at_load = crisp::prove(&bin, &dir.path().join(MODEL_FILE), crisp::HEALTH_WAIT).await.unwrap();
    for proof in [at_audio, at_load] {
        assert!(!proof.works && proof.log.contains("ggml_vulkan: 0 = AMD Radeon RX 6750 XT"), "{}", proof.log);
        assert_eq!(choose_backend(&proof), Backend::Cpu);
    }
}

/// The real builds and model, in `LINEA_E2E_RUNTIME_DIR`, on a machine with no card: Mesa's Vulkan runs on the processor. A build
/// that works must pass the proof, or every card would be left out.
#[tokio::test]
#[ignore = "downloads the engine, and the model: ci.yml (sync-linux) runs it"]
async fn the_real_engine_passes_the_proof() {
    let cache = PathBuf::from(std::env::var_os("LINEA_E2E_RUNTIME_DIR").expect("set LINEA_E2E_RUNTIME_DIR"));
    let model = ensure_model(&cache, |_| {}).await.unwrap();
    for backend in [Backend::Cpu, Backend::Vulkan] {
        let bin = ensure_crispasr(&cache, backend, None).await.unwrap();
        let started = std::time::Instant::now();
        let proof = crisp::prove(&bin, &model, crisp::HEALTH_WAIT).await.unwrap();
        println!("{backend:?}: works {}, {} ms\n{}", proof.works, started.elapsed().as_millis(), proof.log);
        assert!(proof.works, "{backend:?}");
        assert_eq!(choose_backend(&proof), Backend::Cpu, "no card here");
    }
}

/// A build that says one line and never listens; its pid goes to `dir/pids`.
#[cfg(unix)]
fn stuck_crispasr(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("crispasr");
    std::fs::write(&bin, format!("#!/bin/sh\necho $$ >> '{}'\necho loading >&2\nexec sleep 600\n", dir.join("pids").display())).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    bin
}

/// A start may take no longer than the probe: the server would not be ready either, in any song.
#[cfg(unix)]
#[tokio::test]
async fn a_probe_that_runs_out_of_time_is_stopped_and_means_the_cpu() {
    let dir = tempfile::tempdir().unwrap();
    let (bin, model) = (stuck_crispasr(dir.path()), dir.path().join(MODEL_FILE));
    let probe = || ready(crisp::prove(&bin, &model, Duration::from_secs(2)));
    assert_eq!(load_or_choose(dir.path(), with_driver("1"), true, probe).await.unwrap().backend, Backend::Cpu);
    assert_eq!(saved_choice(dir.path())["backend"], "cpu");
    assert!(reaped(server_pids(dir.path())[0]), "the probe is left behind");
}

#[cfg(unix)]
#[tokio::test]
async fn a_probe_no_one_waits_for_any_more_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (bin, model) = (stuck_crispasr(dir.path()), dir.path().join(MODEL_FILE));
    let probe = tokio::spawn(async move { crisp::prove(&bin, &model, crisp::HEALTH_WAIT).await });
    assert!(eventually(|| !server_pids(dir.path()).is_empty()).await, "it was started");
    probe.abort();
    let pid = server_pids(dir.path())[0];
    assert!(eventually(|| reaped(pid)).await, "probe {pid} left behind");
}

/// What the app finds as it opens on a machine whose card is out: the model, both builds (`card`, given its folder, makes the
/// Vulkan one) and the choice. Then the first song's server, on the processor.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
async fn opened_with_a_card_out(card: impl FnOnce(&Path) -> PathBuf) -> (tempfile::TempDir, [PathBuf; 2], OnDemandServer) {
    let cache = tempfile::tempdir().unwrap();
    let builds = ["crispasr-linux-x86_64", "crispasr-linux-x86_64-vulkan"].map(|stem| cache.path().join("bin").join(stem));
    for dir in [&builds[0], &builds[1], &cache.path().join("models")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(cache.path().join("models").join(MODEL_FILE), "").unwrap();
    fake_crispasr(&builds[0], &[]);
    card(&builds[1]);
    BackendChoice { machine: machine(true), ..out(1, 2 * DAY) }.keep(&cache.path().join("models/backend.json"));
    let server = OnDemandServer::new(cache.path().to_path_buf(), None);
    server.warm().await.unwrap();
    assert_eq!(builds.each_ref().map(|dir| server_pids(dir).len()), [1, 0], "the song has the processor");
    (cache, builds, server)
}

/// The app's clock, `later` seconds from now.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn in_seconds(later: u64) -> Instant {
    Instant::now() + Duration::from_secs(later)
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[tokio::test]
async fn a_card_that_works_again_is_found_out_in_the_background_and_is_the_servers_from_its_next_start() {
    let (cache, builds, server) = opened_with_a_card_out(|dir| fake_crispasr(dir, &[(FAKE_LOG_ENV, RX_6750_LOG)])).await;
    let started = || builds.each_ref().map(|dir| server_pids(dir).len());
    let song = server.in_use();
    server.rest(in_seconds(60), None);
    drop(song);
    server.rest(in_seconds(60), Some(Duration::from_secs(20)));
    server.rest(in_seconds(5), None);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(started(), [1, 0], "a song needs the machine, or is about to");
    server.rest(in_seconds(60), Some(Duration::from_secs(120)));
    assert!(eventually(|| saved_choice(&cache.path().join("models"))["backend"] == "vulkan").await, "proved again");
    // The one that was there served meanwhile. After its rest, the card's.
    assert_eq!(started(), [1, 1]);
    for _ in 0..50 {
        server.rest(in_seconds(600), None);
        server.warm().await.unwrap();
        if started()[1] == 2 {
            return;
        }
    }
    panic!("the server never took the card: {:?}", started());
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[tokio::test]
async fn a_card_that_hangs_is_stopped_by_the_next_song_and_not_tried_again_in_the_same_run() {
    let (cache, builds, server) = opened_with_a_card_out(stuck_crispasr).await;
    server.rest(in_seconds(60), None);
    assert!(eventually(|| !server_pids(&builds[1]).is_empty()).await, "it began");
    let song = server.in_use();
    // Its server is there, and serves.
    assert_eq!(server.transcribe(WAV.to_vec(), "en").await.unwrap().len(), 3);
    let pid = server_pids(&builds[1])[0];
    assert!(eventually(|| reaped(pid)).await, "proof {pid} left behind");
    drop(song);
    server.rest(in_seconds(60), None);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(builds.each_ref().map(|dir| server_pids(dir).len()), [1, 1], "once a run");
    let kept: BackendChoice = serde_json::from_value(saved_choice(&cache.path().join("models"))).unwrap();
    assert!(kept.backend == Backend::Cpu && !kept.is_due(unix_now()), "nor in the next one: {kept:?}");
}

// --- the Mac's binary ---

/// The app says where its binary is; an error names that place and no variable of the environment.
#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_missing_mac_binary_names_its_path() {
    let cache = tempfile::tempdir().unwrap();
    let absent = cache.path().join("crispasr");
    let error = ensure_crispasr(cache.path(), Backend::Cpu, Some(&absent)).await.unwrap_err();
    assert!(matches!(&error, AsrError::NoMacBinary(Some(path)) if *path == absent), "{error:?}");
    assert_eq!(error.to_string(), format!("the CrispASR binary is missing: {}", absent.display()));
    let error = ensure_crispasr(cache.path(), Backend::Cpu, None).await.unwrap_err();
    assert!(matches!(error, AsrError::NoMacBinary(None)), "{error:?}");
    assert_eq!(error.to_string(), "no CrispASR binary for this Mac");
}

// --- on-demand server ---

#[tokio::test]
async fn the_on_demand_server_starts_nothing_until_asked() {
    let cache = tempfile::tempdir().unwrap();
    let _server = OnDemandServer::new(cache.path().to_path_buf(), None);
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0, "no model, no binary, no server");
}

#[tokio::test]
async fn a_failed_server_start_is_the_error_of_that_chunk_and_the_next_one_tries_again() {
    let cache = tempfile::tempdir().unwrap();
    // `<cache>/models` is a file: the model cannot be provisioned, without any network.
    std::fs::write(cache.path().join("models"), b"not a directory").unwrap();
    let server = OnDemandServer::new(cache.path().to_path_buf(), None);
    assert!(matches!(server.transcribe(vec![], "en").await, Err(AsrError::Io(_))));
    assert!(matches!(server.transcribe(vec![], "en").await, Err(AsrError::Io(_))), "still unstarted, tried again");
}
