use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::accelerator::Accelerator;
use crate::backend::{choose_backend, load_or_choose, Backend};
use crate::download::{download_verified, install_archive, install_archive_with, lock_target, whole_size, ArchiveLayout, READ_TIMEOUT};
use crate::server::{with_causes, Backoff};
use crate::system::{check_windows_dlls, missing_dlls, vulkan_loader_present};
use crate::RuntimeError;

/// What a server of ours needs of Windows (CrispASR's list).
const DLLS: [&str; 6] = ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "VCOMP140.dll", "MFPlat.dll", "MFReadWrite.dll"];
const MODEL_FILE: &str = "model.gguf";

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

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

// --- backend choice ---

#[test]
fn backend_rule_ignores_software_rasterizers() {
    assert_eq!(choose_backend(RX_6750_LOG), Backend::Vulkan);
    assert_eq!(choose_backend(LLVMPIPE_LOG), Backend::Cpu);
    assert_eq!(choose_backend("crispasr 0.8.57\nggml_vulkan: Found 0 Vulkan devices:\n"), Backend::Cpu);
    assert_eq!(choose_backend(""), Backend::Cpu);
    assert_eq!(choose_backend("ggml_vulkan: 0 = SwiftShader Device (Subzero) (SwiftShader driver) | uma: 1\n"), Backend::Cpu);
    assert_eq!(choose_backend("ggml_vulkan: 0 = LAVAPIPE\r\n"), Backend::Cpu);
    // One real GPU is enough, also behind a software device and with Windows line endings.
    let mixed = format!("{}\r\nggml_vulkan: 1 = AMD Radeon RX 6750 XT (RADV NAVI22) | uma: 0\r\n", LLVMPIPE_LOG.trim_end());
    assert_eq!(choose_backend(&mixed), Backend::Vulkan);
}

/// A probe that counts its calls and gives `log`.
fn probe<'a>(calls: &'a AtomicUsize, log: &'static str) -> impl FnOnce() -> std::future::Ready<Result<String, RuntimeError>> + 'a {
    move || {
        calls.fetch_add(1, SeqCst);
        std::future::ready(Ok(log.to_string()))
    }
}

fn saved_choice(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join("backend.json")).unwrap()).unwrap()
}

#[test]
fn a_size_that_there_could_not_be_is_no_size() {
    assert_eq!((whole_size(Some(30), 0), whole_size(Some(20), 10)), (Some(30), Some(30)));
    assert_eq!((whole_size(None, 10), whole_size(Some(0), 10), whole_size(Some(u64::MAX), 10)), (None, None, None));
}

#[tokio::test]
async fn backend_choice_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), true, probe(&calls, RX_6750_LOG)).await.unwrap(), Backend::Vulkan);
    assert_eq!(saved_choice(dir.path()), serde_json::json!({ "backend": "vulkan" }));
    // The second start does not run the Vulkan build to read its log.
    assert_eq!(load_or_choose(dir.path(), true, probe(&calls, LLVMPIPE_LOG)).await.unwrap(), Backend::Vulkan);
    assert_eq!(calls.load(SeqCst), 1);
}

#[tokio::test]
async fn backend_json_can_force_the_cpu_build() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("backend.json"), r#"{"backend":"cpu"}"#).unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), true, probe(&calls, RX_6750_LOG)).await.unwrap(), Backend::Cpu);
    assert_eq!(calls.load(SeqCst), 0);
}

#[tokio::test]
async fn an_unreadable_choice_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("backend.json"), "{not json").unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), true, probe(&calls, LLVMPIPE_LOG)).await.unwrap(), Backend::Cpu);
    assert_eq!(calls.load(SeqCst), 1);
    assert_eq!(saved_choice(dir.path()), serde_json::json!({ "backend": "cpu" }));
}

#[tokio::test]
async fn a_failed_probe_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let failed = || std::future::ready(Err::<String, _>(RuntimeError::Download("offline".into())));
    assert!(load_or_choose(dir.path(), true, failed).await.is_err());
    assert!(!dir.path().join("backend.json").exists());
}

#[tokio::test]
async fn without_a_vulkan_loader_the_cpu_build_is_chosen_without_probing() {
    let dir = tempfile::tempdir().unwrap();
    let calls = AtomicUsize::new(0);
    assert_eq!(load_or_choose(dir.path(), false, probe(&calls, RX_6750_LOG)).await.unwrap(), Backend::Cpu);
    assert_eq!(calls.load(SeqCst), 0, "the Vulkan build is not started");
    assert_eq!(saved_choice(dir.path()), serde_json::json!({ "backend": "cpu" }));
}

#[test]
fn the_device_list_of_llama_cpp_chooses_too() {
    let list = |device: &str| format!("Available devices:\n{device}\n");
    assert_eq!(choose_backend(&list("  Vulkan0: AMD Radeon RX 6750 XT (RADV NAVI22) (12272 MiB, 11900 MiB free)")), Backend::Vulkan);
    assert_eq!(choose_backend(&list("  Vulkan0: llvmpipe (LLVM 20.1.2, 256 bits) (15990 MiB, 15990 MiB free)")), Backend::Cpu);
    assert_eq!(choose_backend(&list("  (none)")), Backend::Cpu);
}

#[tokio::test]
async fn two_first_starts_decide_once() {
    let dir = tempfile::tempdir().unwrap();
    let calls = AtomicUsize::new(0);
    let slow = || async {
        calls.fetch_add(1, SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        Ok::<_, RuntimeError>(RX_6750_LOG.to_string())
    };
    let (speech, translator) = tokio::join!(load_or_choose(dir.path(), true, slow), load_or_choose(dir.path(), true, slow));
    assert_eq!((speech.unwrap(), translator.unwrap()), (Backend::Vulkan, Backend::Vulkan));
    assert_eq!(calls.load(SeqCst), 1);
}

// --- whose turn it is ---

/// Asks for a turn on a task of its own, and writes `name` in `order` once it has it. Returns when it was asked for.
async fn asks(name: &'static str, order: &Arc<Mutex<Vec<&'static str>>>, turn: impl std::future::Future<Output = impl Send + 'static> + Send + 'static) {
    let order = order.clone();
    tokio::spawn(async move {
        let turn = turn.await;
        order.lock().unwrap().push(name);
        tokio::task::yield_now().await;
        drop(turn);
    });
    settle().await;
}

/// Lets every task run until it waits (one thread, nothing timed).
async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_chunk_waits_for_no_batch_and_the_next_batch_waits_for_every_chunk() {
    let accelerator = Accelerator::default();
    let order = Arc::new(Mutex::new(Vec::new()));
    let running = accelerator.batch().await;
    let (first, second) = (accelerator.asr(), accelerator.asr()); // at once, beside the batch
    let batch = accelerator.clone();
    asks("batch", &order, async move { batch.batch().await }).await;
    drop(running);
    settle().await;
    drop(first);
    settle().await;
    assert!(order.lock().unwrap().is_empty(), "one chunk is left");
    drop(second);
    settle().await;
    assert_eq!(*order.lock().unwrap(), ["batch"]);
}

#[tokio::test]
async fn batches_run_freely_without_asr() {
    let accelerator = Accelerator::default();
    for _ in 0..3 {
        drop(accelerator.batch().await);
    }
    let first = accelerator.batch().await;
    let order = Arc::new(Mutex::new(Vec::new()));
    let next = accelerator.clone();
    asks("next", &order, async move { next.batch().await }).await;
    assert!(order.lock().unwrap().is_empty(), "one batch at a time");
    drop(first);
    settle().await;
    assert_eq!(*order.lock().unwrap(), ["next"]);
}

/// Whether the system has the process stopped. It is told so by its watchdog, a moment later.
#[cfg(unix)]
fn is_stopped(pid: &str, expected: bool) -> bool {
    let stopped = || {
        let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim_start().starts_with('T')
    };
    (0..250).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        stopped() == expected
    })
}

/// A chunk stops the translator's servers only while the first times are waited for, those that start meanwhile too.
#[cfg(unix)]
#[tokio::test]
async fn a_chunk_that_may_give_the_first_times_has_the_machine_to_itself() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    let server = || {
        let mut process = linea_proc::spawn_guarded(Command::new("/bin/sh").args(["-c", "echo $$; exec sleep 60"]), Stdio::piped(), Stdio::null()).unwrap();
        let mut pid = String::new();
        BufReader::new(process.take_stdout().unwrap()).read_line(&mut pid).unwrap();
        (process, pid.trim().to_string())
    };
    let accelerator = Accelerator::default();
    let (first, pid) = server();
    accelerator.serves_batches(first.pause());
    let chunk = accelerator.asr();
    std::thread::sleep(Duration::from_millis(300));
    assert!(is_stopped(&pid, false), "beside a chunk of a song that has its times");
    let waiting = accelerator.first_times();
    assert!(is_stopped(&pid, true));
    let (second, other) = server();
    accelerator.serves_batches(second.pause());
    assert!(is_stopped(&other, true), "one that starts meanwhile");
    drop(chunk);
    assert!(is_stopped(&pid, false) && is_stopped(&other, false), "between two chunks");
    let chunk = accelerator.asr();
    assert!(is_stopped(&pid, true));
    drop(waiting);
    assert!(is_stopped(&pid, false), "once the times are there");
    drop((chunk, first, second));
}

// --- what Windows must have ---

#[test]
fn windows_runtime_rule_names_each_missing_dll() {
    let all: Vec<String> = DLLS.iter().map(|dll| dll.to_lowercase()).collect();
    assert!(missing_dlls(&DLLS, &all).is_empty(), "names compare without case");
    let without_media_foundation: Vec<String> =
        ["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll", "vcomp140.dll"].iter().map(|s| s.to_string()).collect();
    assert_eq!(missing_dlls(&DLLS, &without_media_foundation), vec!["MFPlat.dll", "MFReadWrite.dll"]);
    assert_eq!(missing_dlls(&DLLS, &[]), DLLS.to_vec());
    assert_eq!(missing_dlls(&["vulkan-1.dll"], &["VULKAN-1.DLL".to_string()]), Vec::<String>::new());
}

#[test]
fn the_windows_runtime_is_not_checked_elsewhere() {
    if !cfg!(windows) {
        assert_eq!(check_windows_dlls(&["no-such.dll"]), Ok(()));
        assert!(vulkan_loader_present());
    }
}

// --- restarts ---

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

// --- the resident server (Unix: the server is a shell script) ---

/// The server is down: its first request found nobody there. While the next chunk waits out the backoff, a batch still runs.
#[cfg(unix)]
#[tokio::test]
async fn the_asr_lock_is_not_held_during_the_restart_backoff() {
    use crate::server::{Program, Resident, Turn};
    use std::process::Command;
    let accelerator: &'static Accelerator = Box::leak(Box::default());
    // Answers `/health` from a thread of this test; the process only has to be there.
    let program = Program {
        name: "linea-test",
        command: Box::new(|port| {
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                let listener = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
                for mut stream in listener.incoming().flatten() {
                    let _ = stream.read(&mut [0; 1024]);
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            });
            let mut command = Command::new("/bin/sleep");
            command.arg("600");
            command
        }),
        ready_within: Duration::from_secs(60),
        failed: |_, _| {},
        accelerator,
        turn: Turn::Asr,
    };
    let server = Arc::new(Resident::start(program).await.unwrap());
    let nobody = |client: reqwest::Client, _| async move { client.get("http://127.0.0.1:9/").send().await.map(drop) };
    assert!(server.request(nobody).await.is_err());
    let next = {
        let server = server.clone();
        tokio::spawn(async move { server.request(|_, _| async { Ok(std::time::Instant::now()) }).await })
    };
    // The chunk waits 1 s for its restart; the batch asked for now does not.
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(accelerator.batch().await);
    let batch_done = std::time::Instant::now();
    assert!(!next.is_finished());
    assert!(next.await.unwrap().unwrap() > batch_done);
    // Its turn is given back.
    drop(accelerator.batch().await);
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
    assert!(matches!(error, RuntimeError::Checksum { .. }), "{error}");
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
    let hang = READ_TIMEOUT + std::time::Duration::from_secs(30);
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
    assert!(matches!(error, RuntimeError::Checksum { .. }), "{error}");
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
        assert!(matches!(error, RuntimeError::Download(_)), "{head}: {error}");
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
    assert!(matches!(error, RuntimeError::Checksum { .. }), "{error}");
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
        install_archive_with(&dir, &url, &task_asset, &task_sha, ArchiveLayout::Named, |_| {}, move || {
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
    assert!(matches!(error, RuntimeError::Checksum { .. }), "{error}");
    assert!(entries(bin.path()).is_empty());
}

/// An archive with these files, each at its path.
fn tar_gz(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (path, data) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append_data(&mut header, path, *data).unwrap();
    }
    builder.into_inner().unwrap().finish().unwrap()
}

/// llama.cpp's archives: the `.tar.gz` hold one folder with another name, the `.zip` the files themselves.
#[tokio::test]
async fn an_archive_with_another_folder_or_none_unpacks_into_its_own_folder() {
    let cases = [
        (ArchiveLayout::Folder("llama-b1"), tar_gz(&[("llama-b1/llama-server", b"x"), ("llama-b1/lib.so", b"y")])),
        (ArchiveLayout::Flat, tar_gz(&[("llama-server", b"x"), ("lib.so", b"y")])),
    ];
    for (layout, bytes) in cases {
        let bin = tempfile::tempdir().unwrap();
        let url = serve_bytes(bytes.clone()).await;
        let folder = install_archive_with(bin.path(), &url, "llama-linux.tar.gz", &sha256_hex(&bytes), layout, |_| {}, || {}).await.unwrap();
        assert_eq!(folder, bin.path().join("llama-linux"));
        assert_eq!(entries(&folder), ["lib.so", "llama-server"], "{layout:?}");
        assert_eq!(entries(bin.path()), ["llama-linux"], "no archive or staging left");
    }
}

#[tokio::test]
async fn an_archive_without_the_folder_it_should_hold_is_not_installed() {
    let bin = tempfile::tempdir().unwrap();
    let bytes = tar_gz(&[("other/llama-server", b"x")]);
    let url = serve_bytes(bytes.clone()).await;
    let error = install_archive(bin.path(), &url, "llama-linux.tar.gz", &sha256_hex(&bytes)).await.unwrap_err();
    assert!(matches!(error, RuntimeError::Archive(_)), "{error}");
    assert!(entries(bin.path()).is_empty());
}

#[tokio::test]
async fn install_archive_reports_progress() {
    let bin = tempfile::tempdir().unwrap();
    let bytes = release_tar_gz("model");
    let url = serve_bytes(bytes.clone()).await;
    let seen = Mutex::new(Vec::new());
    let progress = |percent| seen.lock().unwrap().push(percent);
    install_archive_with(bin.path(), &url, "model.tar.gz", &sha256_hex(&bytes), ArchiveLayout::Named, progress, || {}).await.unwrap();
    assert_eq!(seen.into_inner().unwrap().last(), Some(&100));
}
