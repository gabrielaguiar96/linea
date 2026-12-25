use super::provision::{crispasr_asset, MODEL_FILE};
use super::*;
#[cfg(unix)]
use linea_runtime::backend::choose_backend;

/// The real startup log of the Vulkan build on a Radeon RX 6750 XT (stderr).
#[cfg(unix)]
const RX_6750_LOG: &str = "crispasr 0.8.57 (git 328e046a, Release) [backends: cpu,vulkan]
ggml_vulkan: Found 1 Vulkan devices:
ggml_vulkan: 0 = AMD Radeon RX 6750 XT (RADV NAVI22) (radv) | uma: 0 | rebar: 0 | fp16: 1 | bf16: 0 | fp4: 0 | warp size: 32 | shared memory: 65536 | int dot: 1 | matrix cores: none
cohere_v2: encoder 24 x d=768, decoder 4 x d=1024 (8/4 heads), vocab 16384, 14 languages, backend Vulkan0
";

#[cfg(unix)]
fn word(text: &str, start_ms: u64, end_ms: u64) -> Word {
    Word { text: text.into(), start_ms, end_ms }
}

#[cfg(unix)]
fn saved_choice(dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(dir.join("backend.json")).unwrap()).unwrap()
}

#[tokio::test]
async fn a_probe_that_cannot_start_the_build_is_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("no-such-dir").join("crispasr");
    let model = dir.path().join(MODEL_FILE);
    // `Start` (cannot spawn); on a Windows without the runtime DLLs, `WindowsRuntimeMissing` first.
    let error = load_or_choose(dir.path(), true, || crisp::startup_log(&missing, &model, crisp::HEALTH_WAIT)).await.unwrap_err();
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
    assert!(load_or_choose(dir.path(), true, || crisp::startup_log(&bin, &model, crisp::HEALTH_WAIT)).await.is_err());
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
    assert_eq!(load_or_choose(dir.path(), true, || crisp::startup_log(&bin, &model, crisp::HEALTH_WAIT)).await.unwrap(), Backend::Cpu);
    assert_eq!(saved_choice(dir.path()), serde_json::json!({ "backend": "cpu" }));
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
/// A line the fake writes to stderr right after its "listening on" line.
#[cfg(unix)]
const FAKE_TAIL_ENV: &str = "LINEA_FAKE_CRISPASR_TAIL";

/// A `crispasr` stand-in in `dir`: a script that records each launch in `dir/launches`, then runs
/// this test binary's `fake_crispasr_server` with the server arguments.
#[cfg(unix)]
fn fake_crispasr(dir: &Path, env: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    // `exec` below keeps this pid for the server: `dir/pids` lists every server started.
    let mut script = format!("#!/bin/sh\necho launch >> '{}'\necho $$ >> '{}'\n", dir.join("launches").display(), dir.join("pids").display());
    for (key, value) in env {
        script += &format!("export {key}='{value}'\n");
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
    if let Ok(tail) = std::env::var(FAKE_TAIL_ENV) {
        eprintln!("{tail}");
    }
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

#[cfg(unix)]
#[tokio::test]
async fn the_probe_reads_the_startup_log_and_stops_the_build() {
    let dir = tempfile::tempdir().unwrap();
    let tail = "crispasr-server: a line after listening";
    let bin = fake_crispasr(dir.path(), &[(FAKE_LOG_ENV, RX_6750_LOG), (FAKE_TAIL_ENV, tail)]);
    // The probe stops at "listening on", not at the 90 s deadline nor at an exit (the fake never
    // exits): the line the fake writes right after it is never read. No clock in the assertion,
    // so a loaded machine cannot fail it; the timeout, past the 90 s, only stops a hang.
    let model = dir.path().join(MODEL_FILE);
    let probe = crisp::startup_log(&bin, &model, crisp::HEALTH_WAIT);
    let log = tokio::time::timeout(crisp::HEALTH_WAIT + Duration::from_secs(30), probe).await.expect("the probe returns").unwrap();
    assert!(log.contains("crispasr-server: listening on"), "{log}");
    assert!(!log.contains(tail), "read past listening: {log}");
    assert!(log.contains("ggml_vulkan: 0 = AMD Radeon RX 6750 XT"), "{log}");
    assert_eq!(choose_backend(&log), Backend::Vulkan);
    // Already stopped: the server started next would load the model beside it.
    assert!(reaped(server_pids(dir.path())[0]));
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

#[cfg(unix)]
#[tokio::test]
async fn a_probe_that_runs_out_of_time_is_stopped_and_not_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let (bin, model) = (stuck_crispasr(dir.path()), dir.path().join(MODEL_FILE));
    let probe = || async {
        let log = crisp::startup_log(&bin, &model, Duration::from_millis(500)).await;
        assert!(eventually(|| !server_pids(dir.path()).is_empty()).await, "it was started");
        log
    };
    let error = load_or_choose(dir.path(), true, probe).await.unwrap_err();
    assert!(matches!(&error, AsrError::Start(text) if text.contains("not ready")), "{error}");
    assert!(!dir.path().join("backend.json").exists());
    assert!(reaped(server_pids(dir.path())[0]), "the probe is left behind");
}

#[cfg(unix)]
#[tokio::test]
async fn a_probe_no_one_waits_for_any_more_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (bin, model) = (stuck_crispasr(dir.path()), dir.path().join(MODEL_FILE));
    let probe = tokio::spawn(async move { crisp::startup_log(&bin, &model, crisp::HEALTH_WAIT).await });
    assert!(eventually(|| !server_pids(dir.path()).is_empty()).await, "it was started");
    probe.abort();
    let pid = server_pids(dir.path())[0];
    assert!(eventually(|| reaped(pid)).await, "probe {pid} left behind");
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

