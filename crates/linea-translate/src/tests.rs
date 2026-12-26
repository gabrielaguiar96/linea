use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use linea_runtime::Backend;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::sync::{mpsc, watch};

use crate::cache::TranslationCache;
use crate::prompt::{parse_answer, qwen_request, runs_on, CONTEXT};
use crate::provision::{ensure_llama, ensure_model, llama_asset, model_asset, Asset, Pins};
use crate::route::{batch_size, LANGUAGES};
use crate::session::{self, ending_as, TranslationEvent, TranslationRequest, TranslationStatus};
use crate::writing::{grammar_class, in_writing_of};
use crate::{route, Done, Engine, Local, Progress, Target, TranslateError, Translator};

fn texts(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

// --- the table ---

#[test]
fn route_covers_every_language() {
    for source in LANGUAGES {
        let pt = match source {
            "pt" => None,
            "en" => Some(Engine::OpusEnPt),
            "es" => Some(Engine::OpusItcPt),
            _ => Some(Engine::Qwen),
        };
        assert_eq!(route(source, Target::Pt), pt, "{source} to pt");
        assert_eq!(route(source, Target::En), (source != "en").then_some(Engine::Qwen), "{source} to en");
    }
    assert_eq!(route("tr", Target::Pt), None, "no language of ours");
}

#[test]
fn each_opus_engine_gets_its_own_token() {
    assert_eq!(Engine::OpusEnPt.target_token(), Some(">>pob<<"));
    assert_eq!(Engine::OpusItcPt.target_token(), Some(">>pob<<"));
    assert_eq!(Engine::Qwen.target_token(), None);
}

#[test]
fn batch_size_follows_engine_and_backend() {
    for on_gpu in [true, false] {
        assert_eq!(batch_size(Engine::OpusEnPt, on_gpu), 16);
        assert_eq!(batch_size(Engine::OpusItcPt, on_gpu), 16);
    }
    assert_eq!((batch_size(Engine::Qwen, true), batch_size(Engine::Qwen, false)), (8, 1));
}

// --- what Qwen is asked ---

#[test]
fn the_grammar_asks_for_exactly_n_lines() {
    for n in [1, 8, 16] {
        let lines: Vec<String> = (0..n).map(|i| format!("line {i}")).collect();
        let request = qwen_request("ko", Target::Pt, &lines, &[]);
        let grammar: Vec<&str> = request["grammar"].as_str().unwrap().lines().collect();
        assert_eq!(grammar[0], format!(r#"root ::= "[" {} "]""#, vec!["line"; n].join(r#" ", " "#)));
        assert_eq!(grammar[1], r#"line ::= "\"" char* "\"""#);
        assert_eq!(grammar[2], format!(r#"char ::= {} | "\\" ["\\/n]"#, grammar_class(Target::Pt, &['"', '\\'])));
        assert_eq!(grammar.len(), 3);
        assert_eq!((&request["temperature"], &request["seed"]), (&json!(0), &json!(1)));
        let messages = request["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(serde_json::from_str::<Vec<String>>(messages[1]["content"].as_str().unwrap()).unwrap(), lines);
        let instructions = messages[0]["content"].as_str().unwrap();
        let named = if n == 1 { ["do coreano", "português do Brasil"] } else { ["from Korean", "Brazilian Portuguese"] };
        assert!(named.iter().all(|name| instructions.contains(name)), "{instructions}");
    }
}

/// Into English there is one instruction, whatever the batch.
#[test]
fn into_english_it_is_asked_in_english() {
    for n in [1, 8] {
        let request = qwen_request("ko", Target::En, &vec!["line".into(); n], &[]);
        let instructions = request["messages"][0]["content"].as_str().unwrap();
        assert!(instructions.contains("from Korean into natural English"), "{instructions}");
    }
}

fn done(from: usize, lines: usize) -> Done {
    let lines: Vec<String> = (from..from + lines).map(|i| format!("line {i}")).collect();
    Done { said: lines.iter().map(|line| Some(format!("said {line}"))).collect(), lines }
}

/// The first line of the conversation, and how many batches it has before the one asked.
fn conversation(before: &[Done]) -> (String, usize) {
    let request = qwen_request("ko", Target::Pt, &texts(&["now"]), before);
    let messages = request["messages"].as_array().unwrap();
    let first: Vec<String> = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    (first[0].clone(), (messages.len() - 2) / 2)
}

#[test]
fn the_batches_before_are_the_conversation_so_far() {
    let before = [done(0, 2), Done { lines: texts(&["a", "b"]), said: vec![Some("x \"y\"".into()), None] }];
    let request = qwen_request("ko", Target::Pt, &texts(&["c"]), &before);
    let messages: Vec<(&str, &str)> =
        request["messages"].as_array().unwrap()[1..].iter().map(|m| (m["role"].as_str().unwrap(), m["content"].as_str().unwrap())).collect();
    let expected = [
        ("user", r#"["line 0", "line 1"]"#),
        ("assistant", r#"["said line 0", "said line 1"]"#),
        ("user", r#"["a", "b"]"#),
        ("assistant", r#"["x \"y\"", ""]"#),
        ("user", r#"["c"]"#),
    ];
    assert_eq!(messages, expected);
}

/// The server keeps what it read for as long as the conversation starts the same: the old lines go many at once.
#[test]
fn the_conversation_starts_the_same_for_many_batches_and_never_outgrows_the_context() {
    let song: Vec<Done> = (0..15).map(|i| done(i * 8, 8)).collect();
    let starts: Vec<(String, usize)> = (1..=15).map(|n| conversation(&song[..n])).collect();
    for (at, (first, kept)) in starts.iter().enumerate() {
        let dropped = at + 1 - kept;
        assert_eq!(*first, format!("line {}", dropped * 8));
        assert!(*kept <= 6 && (*kept >= 3 || at < 3), "{kept} batches of 8 kept after {}", at + 1);
    }
    let changes = starts.windows(2).filter(|pair| pair[0].0 != pair[1].0).count();
    assert!(changes <= 4, "{changes} new starts in 120 lines");
    // One line at a time, as on a CPU.
    let song: Vec<Done> = (0..120).map(|i| done(i, 1)).collect();
    let starts: Vec<String> = (1..=120).map(|n| conversation(&song[..n]).0).collect();
    let changes = starts.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert!(changes <= 4, "{changes} new starts in 120 lines");
    // Long lines are bounded by their size.
    let long = Done { lines: vec!["가".repeat(400); 8], said: vec![Some("a".repeat(400)); 8] };
    assert_eq!(conversation(&[done(0, 1), long]).0, "now", "none of it fits");
}

/// An answer that has no place left in the context is cut in the middle, with a 200.
#[test]
fn the_answer_has_its_place_in_the_context_whatever_was_said_before() {
    for (line, said) in [("비가 내리는 밤이면", "Nas noites em que a chuva cai"), ("Το φως της πόλης", "A luz da cidade"), ("ضوء المدينة البعيد", "A luz da cidade distante"), ("ok", "ok")] {
        // Long lines, as those of a rap.
        let (line, said) = (format!("{line} ").repeat(3), format!("{said} ").repeat(3));
        for size in [1, 8, 16] {
            let song: Vec<Done> = (0..200 / size).map(|_| Done { lines: vec![line.clone(); size], said: vec![Some(said.clone()); size] }).collect();
            let request = qwen_request("ko", Target::Pt, &song[0].lines, &song);
            let messages = request["messages"].as_array().unwrap();
            let bytes: usize = messages.iter().map(|message| message["content"].as_str().unwrap().len()).sum();
            // Two bytes to a token at the least, in any script; and five tokens around each message.
            let most = bytes / 2 + 5 * messages.len() + request["max_tokens"].as_u64().unwrap() as usize;
            assert!(most <= CONTEXT, "{line}, {size} at a time: up to {most} tokens");
            assert!(messages.len() > 3 || size == 16, "{line}, {size} at a time: nothing of what was said goes along");
        }
    }
}

fn answer(content: &str) -> String {
    json!({ "choices": [{ "finish_reason": "stop", "message": { "content": content } }] }).to_string()
}

#[test]
fn an_empty_answer_leaves_the_line_untranslated() {
    assert_eq!(parse_answer(3, &answer(r#"["um", " ", "três"]"#)).unwrap(), [Some("um".into()), None, Some("três".into())]);
    assert_eq!(parse_answer(1, &answer(r#"["um\n dois "]"#)).unwrap(), [Some("um dois".into())], "one line on the screen");
}

/// Which line each string is for is not known.
#[test]
fn an_answer_cut_short_or_of_another_length_is_none() {
    let cut = json!({ "choices": [{ "finish_reason": "length", "message": { "content": r#"["um", "dois"]"# } }] }).to_string();
    for broken in [answer(r#"["um"]"#), answer(r#"["um", "dois", "três"]"#), cut, answer(r#"["um", "do"#), answer("um"), answer(r#"["um", 2]"#), "not json".into(), "{}".into()] {
        assert!(parse_answer(2, &broken).is_err(), "{broken}");
    }
}

#[test]
fn a_line_that_goes_on_and_on_is_told_from_a_long_one() {
    for (line, said) in [("Oh", "Ah, meu amor, meu amor, meu amor"), ("人生如夢", "A vida é como um sonho do qual a gente só acorda quando já é tarde demais"), ("Und dann und wann ein weißer Elefant", "E de quando em quando um elefante branco")] {
        assert!(!runs_on(line, said), "{line}");
        assert!(runs_on(line, &format!("{said} ").repeat(12)), "{line}");
    }
}

// --- the writing of the person's language ---

#[test]
fn a_word_in_another_writing_is_told_from_names_numbers_and_signs() {
    for said in ["At坐 na parada, o último ônibus partiu", "The rain伞 you left at my house", "Eu te amo, 사랑해", "ラララ", "um ー longo", "Привет", "أهلا"] {
        assert!(!in_writing_of(Target::Pt, said) && !in_writing_of(Target::En, said), "{said}");
    }
    for said in ["Não é você? “Sim” – às 7h30, por R$ 5…", "Dvořák, Nguyễn e Łódź", "ação com acento solto: a\u{303}", "♪ la la ♥ 🎵 ❤️", "2ª vez, 100%", "「Tóquio」、2026。", ""] {
        assert!(in_writing_of(Target::Pt, said) && in_writing_of(Target::En, said), "{said}");
    }
}

/// The grammar writes nothing that is then thrown away.
#[test]
fn what_the_grammar_can_write_is_in_the_writing() {
    let class = grammar_class(Target::Pt, &['"', '\\']);
    let codes: Vec<u32> = class.split("\\U").skip(1).map(|code| u32::from_str_radix(&code[..8], 16).unwrap()).collect();
    let can = |c: char| codes.chunks(2).any(|range| (range[0]..=range[1]).contains(&(c as u32)));
    let written: String = ('\0'..=char::MAX).filter(|c| can(*c)).collect();
    assert!(in_writing_of(Target::Pt, &written));
    assert!("Ação, à toa! Señor Łódź – “7” 🎵".chars().all(can), "{class}");
    assert!(!"\"\\\n坐伞사ラーП".chars().any(can), "{class}");
}

// --- what is downloaded ---

#[test]
fn every_pinned_asset_has_a_sha256() {
    let models = [Engine::OpusEnPt, Engine::OpusItcPt, Engine::Qwen].map(model_asset);
    let builds = [("linux", "x86_64"), ("windows", "x86_64"), ("macos", "aarch64")];
    let builds = builds.iter().flat_map(|(os, arch)| [Backend::Vulkan, Backend::Cpu].map(|backend| llama_asset(os, arch, backend).unwrap()));
    for Asset { url, file, sha256 } in models.into_iter().chain(builds) {
        assert!(sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()), "{file}: {sha256}");
        assert_ne!(sha256, "0".repeat(64), "{file}");
        assert!(url.starts_with("https://") && url.ends_with(file), "{url}");
    }
}

#[test]
fn llama_asset_by_platform() {
    let file = |os, arch, backend| llama_asset(os, arch, backend).map(|asset| asset.file);
    assert_eq!(file("linux", "x86_64", Backend::Vulkan), Some("llama-b13368-bin-ubuntu-vulkan-x64.tar.gz"));
    assert_eq!(file("linux", "x86_64", Backend::Cpu), Some("llama-b13368-bin-ubuntu-x64.tar.gz"));
    assert_eq!(file("windows", "x86_64", Backend::Vulkan), Some("llama-b13368-bin-win-vulkan-x64.zip"));
    assert_eq!(file("windows", "x86_64", Backend::Cpu), Some("llama-b13368-bin-win-cpu-x64.zip"));
    assert_eq!(file("macos", "aarch64", Backend::Cpu), Some("llama-b13368-bin-macos-arm64.tar.gz"));
    assert_eq!(file("macos", "x86_64", Backend::Cpu), None);
    assert_eq!(file("linux", "aarch64", Backend::Cpu), None);
}

/// A local server that answers `/<n>` with the n-th of `bodies`.
fn serve(bodies: Vec<Vec<u8>>) -> String {
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}", server.server_addr().to_ip().unwrap());
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let body = request.url()[1..].parse::<usize>().ok().and_then(|n| bodies.get(n)).cloned().unwrap_or_default();
            let _ = request.respond(tiny_http::Response::from_data(body));
        }
    });
    url
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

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

const OPUS: &str = "opus-mt-tc-big-en-pt-ct2-int8";

/// Pins with these bytes for an Opus-MT model, Qwen and the server.
fn pins_of(opus: Vec<u8>, qwen: Vec<u8>, llama: Vec<u8>) -> Pins {
    let hashes = [&opus, &qwen, &llama].map(|bytes| sha256(bytes));
    let url = serve(vec![opus, qwen, llama]);
    let asset = move |n: usize, file| Asset { url: format!("{url}/{n}"), file, sha256: hashes[n].clone() };
    let of_llama = asset.clone();
    Pins {
        model: Arc::new(move |engine| match engine {
            Engine::Qwen => asset(1, "qwen.gguf"),
            _ => asset(0, "opus-mt-tc-big-en-pt-ct2-int8.tar.gz"),
        }),
        llama: Arc::new(move |_| Some(of_llama(2, "llama-test.tar.gz"))),
    }
}

/// The last percent a download told.
fn told() -> (Arc<AtomicUsize>, impl Fn(u8) + Send + Sync + Clone) {
    let last = Arc::new(AtomicUsize::new(0));
    let told = last.clone();
    (last, move |percent| told.store(percent.into(), SeqCst))
}

#[tokio::test]
async fn an_opus_model_unpacks_into_its_folder_and_qwen_is_a_file() {
    let cache = tempfile::tempdir().unwrap();
    let in_model = |file: &str| format!("{OPUS}/{file}");
    let opus = tar_gz(&[(&in_model("model.bin"), b"weights"), (&in_model("source.spm"), b"s"), (&in_model("target.spm"), b"t")]);
    let pins = pins_of(opus, b"gguf".to_vec(), vec![]);
    let (last, progress) = told();
    let folder = ensure_model(cache.path(), &pins, Engine::OpusEnPt, progress.clone()).await.unwrap();
    assert_eq!((folder.clone(), last.load(SeqCst)), (cache.path().join("models").join(OPUS), 100));
    for file in ["model.bin", "source.spm", "target.spm"] {
        assert!(folder.join(file).is_file(), "{file}");
    }
    last.store(0, SeqCst);
    let model = ensure_model(cache.path(), &pins, Engine::Qwen, progress).await.unwrap();
    assert_eq!((std::fs::read(&model).unwrap(), last.load(SeqCst)), (b"gguf".to_vec(), 100));
    assert_eq!(model, cache.path().join("models/qwen.gguf"));
}

#[tokio::test]
async fn the_server_keeps_its_folder() {
    let cache = tempfile::tempdir().unwrap();
    let name = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    let pins = pins_of(vec![], vec![], tar_gz(&[(&format!("llama-b13368/{name}"), b"x"), ("llama-b13368/lib.so", b"y")]));
    let bin = ensure_llama(cache.path(), &pins, Backend::Cpu).await.unwrap();
    assert_eq!(bin, cache.path().join("bin/llama-test").join(name));
    assert!(bin.is_file() && bin.with_file_name("lib.so").is_file());
}

#[tokio::test]
async fn prepare_errors_carry_their_reason() {
    let cache = tempfile::tempdir().unwrap();
    let right = pins_of(vec![], b"gguf".to_vec(), vec![]);
    let of = right.model.clone();
    let wrong = Pins { model: Arc::new(move |engine| Asset { sha256: sha256(b"other"), ..of(engine) }), llama: right.llama.clone() };
    let error = ensure_model(cache.path(), &wrong, Engine::Qwen, |_| {}).await.unwrap_err();
    assert!(matches!(error, TranslateError::Model(_)), "{error}");
    assert_eq!(error.reason(), "model");
    let of = right.llama.clone();
    let wrong = Pins { model: right.model.clone(), llama: Arc::new(move |backend| of(backend).map(|asset| Asset { sha256: sha256(b"other"), ..asset })) };
    let error = ensure_llama(cache.path(), &wrong, Backend::Cpu).await.unwrap_err();
    assert!(matches!(error, TranslateError::Runtime(_)), "{error}");
    assert_eq!(error.reason(), "runtime");
    let none = Pins { model: right.model.clone(), llama: Arc::new(|_| None) };
    assert_eq!(ensure_llama(cache.path(), &none, Backend::Cpu).await.unwrap_err().reason(), "unsupported");
    assert_eq!(TranslateError::WindowsRuntimeMissing(vec![]).reason(), "windows-runtime");
}

// --- the server, a fake one (Unix: a shell script around this test binary) ---

#[cfg(unix)]
mod server {
    use super::*;
    use crate::llama::LlamaServer;
    use linea_runtime::Accelerator;
    use std::path::{Path, PathBuf};

    const FAKE_PORT: &str = "LINEA_FAKE_LLAMA_PORT";

    /// The script says one GPU for `--list-devices`, and serves otherwise.
    fn script() -> String {
        let this = std::env::current_exe().unwrap();
        format!(
            "#!/bin/sh\nif [ \"$1\" = --list-devices ]; then echo 'Available devices:'; echo '  Vulkan0: AMD Radeon RX 6750 XT (12272 MiB, 11900 MiB free)'; exit 0; fi\n\
             echo $$ >> \"$0.pids\"\nwhile [ \"$1\" != --port ]; do shift; done\n{FAKE_PORT}=\"$2\" exec '{}' tests::server::fake_llama_server --exact --ignored --nocapture\n",
            this.display()
        )
    }

    /// Not a test: the server that the script runs. It says "said" before each line, and refuses a line "refuse".
    #[test]
    #[ignore = "the fake llama-server, started through the script"]
    fn fake_llama_server() {
        let Ok(port) = std::env::var(FAKE_PORT) else { return };
        let server = tiny_http::Server::http(format!("127.0.0.1:{port}")).unwrap();
        for mut request in server.incoming_requests() {
            if request.url() == "/health" {
                let _ = request.respond(tiny_http::Response::from_string("{}"));
                continue;
            }
            assert_eq!(request.url(), "/v1/chat/completions");
            let asked: serde_json::Value = serde_json::from_reader(request.as_reader()).unwrap();
            let lines = asked["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string();
            let lines: Vec<String> = serde_json::from_str(&lines).unwrap();
            let cut = json!({ "choices": [{ "finish_reason": "length", "message": { "content": "[\"cu" } }] }).to_string();
            let (code, body) = if lines[0] == "cut" {
                (200, cut)
            } else if lines[0] == "refuse" {
                (400, "too long".to_string())
            } else {
                (200, answer(&json!(lines.iter().map(|line| format!("said {line}")).collect::<Vec<_>>()).to_string()))
            };
            let _ = request.respond(tiny_http::Response::from_string(body).with_status_code(code));
        }
    }

    async fn start(dir: &Path, accelerator: &'static Accelerator) -> LlamaServer {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("llama-server");
        std::fs::write(&bin, script()).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        LlamaServer::start(bin, PathBuf::from("model.gguf"), true, accelerator).await.unwrap()
    }

    #[tokio::test]
    async fn a_batch_waits_for_the_asr() {
        let dir = tempfile::tempdir().unwrap();
        let accelerator: &'static Accelerator = Box::leak(Box::default());
        let server = start(dir.path(), accelerator).await;
        let chunk = accelerator.asr();
        let lines = texts(&["a"]);
        let batch = server.translate("ko", Target::Pt, &lines, &[]);
        tokio::pin!(batch);
        assert!(tokio::time::timeout(Duration::from_millis(500), &mut batch).await.is_err(), "it went before the chunk");
        drop(chunk);
        assert_eq!(batch.await.unwrap(), [Some("said a".to_string())]);
    }

    #[tokio::test]
    async fn a_refused_batch_loses_its_lines_and_not_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let server = start(dir.path(), Box::leak(Box::default())).await;
        let error = server.translate("ko", Target::Pt, &texts(&["refuse"]), &[]).await.unwrap_err();
        assert!(matches!(&error, TranslateError::Batch(why) if why.contains("too long")), "{error}");
        // No restart: it would wait 1 s.
        let lines = texts(&["b"]);
        let next = tokio::time::timeout(Duration::from_millis(900), server.translate("ko", Target::Pt, &lines, &[]));
        assert_eq!(next.await.expect("at once").unwrap(), [Some("said b".to_string())]);
    }

    /// From nothing to a translation: the model, the build that the devices ask for, and the size of its batches.
    #[tokio::test]
    async fn prepare_reports_the_download_and_the_batch() {
        let cache = tempfile::tempdir().unwrap();
        let translator = Local::new(cache.path(), pins_of(vec![], b"gguf".to_vec(), tar_gz(&[("llama-b13368/llama-server", script().as_bytes())])));
        let (last, progress) = told();
        assert!(cache.path().read_dir().unwrap().next().is_none(), "nothing before it is asked for");
        assert_eq!(translator.prepare(Engine::Qwen, Box::new(progress)).await.unwrap(), 8, "a GPU's");
        assert_eq!(last.load(SeqCst), 100);
        if !cfg!(target_os = "macos") {
            assert_eq!(std::fs::read_to_string(cache.path().join("models/backend.json")).unwrap(), r#"{"backend":"vulkan"}"#);
        }
        let said = translator.translate(Engine::Qwen, "ko", Target::Pt, &texts(&["a", "b"]), &[]).await.unwrap();
        assert_eq!(said, [Some("said a".to_string()), Some("said b".to_string())]);
    }

    /// A 200 with half an answer: the song goes on without those lines, and is translated again the next time.
    #[tokio::test]
    async fn an_answer_cut_short_is_neither_shown_nor_kept() {
        let cache = tempfile::tempdir().unwrap();
        let kept = TranslationCache::new(cache.path().join("translations"));
        let pins = pins_of(vec![], b"gguf".to_vec(), tar_gz(&[("llama-b13368/llama-server", script().as_bytes())]));
        let translator = Arc::new(Local::new(cache.path(), pins));
        let mut request = request(Some("ko"), 24, None);
        request.0.lines[8].1 = "cut".into();
        let texts: Vec<String> = request.0.lines.iter().map(|(_, text)| text.clone()).collect();
        let events = all(run(request, translator, kept.clone())).await;
        assert_eq!(statuses(&events).last(), Some(&TranslationStatus::Done));
        let shown = last_lines(&events);
        // (A GPU's batches of 8, or the CPU's of 1.)
        assert!(shown.contains_key("id0") && !shown.contains_key("id8") && shown.contains_key("id23"), "{shown:?}");
        assert_eq!(kept.get(&TranslationCache::key(Engine::Qwen, "ko", Target::Pt, &texts)).await, None);
    }

    /// The servers started so far that still run, and how many were.
    fn servers(cache: &Path) -> (usize, usize) {
        let pids = std::fs::read_to_string(cache.join("bin/llama-test/llama-server.pids")).unwrap();
        let runs = |pid: &&str| {
            let out = std::process::Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
            out.status.success() && !String::from_utf8_lossy(&out.stdout).trim_start().starts_with('Z')
        };
        (pids.lines().filter(runs).count(), pids.lines().count())
    }

    async fn until_none_runs(cache: &Path) {
        let gone = async {
            while servers(cache).0 > 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(30), gone).await.expect("the server ends");
    }

    /// GB of memory, given back: at once for who turns the translation off, and after a while for who only needs it no more.
    #[tokio::test]
    async fn the_server_ends_as_the_translation_is_turned_off_or_after_a_while_with_nothing_to_say() {
        let cache = tempfile::tempdir().unwrap();
        let pins = pins_of(vec![], b"gguf".to_vec(), tar_gz(&[("llama-b13368/llama-server", script().as_bytes())]));
        let asks = |translator: Arc<Local>| async move { translator.translate(Engine::Qwen, "ko", Target::Pt, &texts(&["a"]), &[]).await.unwrap() };
        let translator = Arc::new(Local::new(cache.path(), pins.clone()));
        asks(translator.clone()).await;
        asks(translator.clone()).await;
        assert_eq!(servers(cache.path()), (1, 1), "one for both");
        translator.release();
        until_none_runs(cache.path()).await;
        assert_eq!(asks(translator.clone()).await, [Some("said a".to_string())], "turned on again");
        assert_eq!(servers(cache.path()), (1, 2));
        drop(translator);
        until_none_runs(cache.path()).await;

        let translator = Arc::new(Local::with(Duration::from_millis(300), |_| Ok(()), cache.path(), pins));
        asks(translator.clone()).await;
        assert_eq!(servers(cache.path()).1, 3);
        until_none_runs(cache.path()).await;
        assert_eq!(asks(translator).await, [Some("said a".to_string())]);
    }

    /// The speech server chose the CPU before: the translator keeps to it.
    #[cfg(not(target_os = "macos"))]
    #[tokio::test]
    async fn the_backend_already_chosen_is_the_translators_too() {
        let cache = tempfile::tempdir().unwrap();
        std::fs::create_dir(cache.path().join("models")).unwrap();
        std::fs::write(cache.path().join("models/backend.json"), r#"{"backend":"cpu"}"#).unwrap();
        let translator = Local::new(cache.path(), pins_of(vec![], b"gguf".to_vec(), tar_gz(&[("llama-b13368/llama-server", script().as_bytes())])));
        assert_eq!(translator.prepare(Engine::Qwen, Box::new(|_| {})).await.unwrap(), 1);
    }
}

// --- the session ---

/// Says each line back in capitals. `prepare` downloads from `pins` when there are any.
#[derive(Default)]
struct Fake {
    size: usize,
    pins: Option<(std::path::PathBuf, Pins)>,
    prepare_error: Mutex<Option<TranslateError>>,
    /// The batch (from 0) that is lost.
    lost: Option<usize>,
    /// The line whose translation never ends.
    endless: Option<&'static str>,
    /// The line whose translation has a word in the lyrics' own writing.
    astray: Option<&'static str>,
    /// The batch (from 0) as which the person takes the song to a line.
    skips: Option<(usize, usize, watch::Sender<Option<usize>>)>,
    prepared: AtomicUsize,
    /// The lines of each batch, and how many batches came before it.
    asked: Mutex<Vec<(Vec<String>, usize)>>,
}

#[async_trait::async_trait]
impl Translator for Fake {
    async fn prepare(&self, engine: Engine, progress: Progress) -> Result<usize, TranslateError> {
        self.prepared.fetch_add(1, SeqCst);
        if let Some(error) = self.prepare_error.lock().unwrap().take() {
            return Err(error);
        }
        match &self.pins {
            Some((cache, pins)) => drop(ensure_model(cache, pins, engine, progress).await?),
            None => [0, 50, 100].into_iter().for_each(progress),
        }
        Ok(self.size)
    }

    async fn translate(&self, _: Engine, _: &str, _: Target, lines: &[String], before: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        let mut asked = self.asked.lock().unwrap();
        asked.push((lines.to_vec(), before.len()));
        if let Some((_, line, playhead)) = self.skips.as_ref().filter(|(batch, ..)| *batch == asked.len() - 1) {
            playhead.send_replace(Some(*line));
        }
        if self.lost == Some(asked.len() - 1) {
            return Err(TranslateError::Batch("gone".into()));
        }
        if let Some(endless) = self.endless.filter(|endless| lines[0] == *endless) {
            return Ok(lines.iter().map(|line| Some(if line == endless { "la ".repeat(200) } else { format!("[{line}]x") })).collect());
        }
        if let Some(astray) = self.astray.filter(|astray| lines.contains(&astray.to_string())) {
            return Ok(lines.iter().map(|line| Some(if line == astray { "At坐 na parada".into() } else { format!("[{line}]x") })).collect());
        }
        Ok(lines.iter().map(|line| Some(if line.starts_with("same") { format!(" {}! ", line.to_uppercase()) } else { format!("[{line}]x") })).collect())
    }

    fn release(&self) {}
}

type Request = (TranslationRequest, watch::Receiver<Option<usize>>);

fn request(language: Option<&'static str>, lines: usize, playhead: Option<usize>) -> Request {
    let lines = (0..lines).map(|i| (format!("id{i}"), format!("l{i}"))).collect();
    (TranslationRequest { language, target: Target::Pt, lines }, watch::channel(playhead).1)
}

fn run((request, playhead): Request, translator: Arc<dyn Translator>, cache: TranslationCache) -> mpsc::Receiver<TranslationEvent> {
    session::run(request, playhead, translator, cache)
}

async fn all(mut events: mpsc::Receiver<TranslationEvent>) -> Vec<TranslationEvent> {
    let mut seen = Vec::new();
    while let Some(event) = events.recv().await {
        seen.push(event);
    }
    seen
}

fn statuses(events: &[TranslationEvent]) -> Vec<TranslationStatus> {
    events.iter().filter_map(|event| match event { TranslationEvent::Status(status) => Some(status.clone()), _ => None }).collect()
}

fn last_lines(events: &[TranslationEvent]) -> HashMap<String, String> {
    events.iter().rev().find_map(|event| match event { TranslationEvent::Lines(lines) => Some(lines.clone()), _ => None }).unwrap_or_default()
}

fn unavailable(reason: &str) -> TranslationEvent {
    TranslationEvent::Status(TranslationStatus::Unavailable { reason: reason.into() })
}

/// A translator of batches of 4, and a cache of its own.
fn four() -> (Arc<Fake>, TranslationCache, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (Arc::new(Fake { size: 4, ..Fake::default() }), TranslationCache::new(dir.path().join("translations")), dir)
}

#[tokio::test]
async fn batches_start_at_the_current_line() {
    let (translator, cache, _dir) = four();
    let events = all(run(request(Some("ko"), 12, Some(5)), translator.clone(), cache)).await;
    let asked = translator.asked.lock().unwrap().clone();
    let lines = |range: std::ops::Range<usize>| range.map(|i| format!("l{i}")).collect::<Vec<_>>();
    assert_eq!(asked, [(lines(5..9), 0), (lines(9..12), 1), (lines(0..4), 2), (lines(4..5), 3)], "each knows the ones before it");
    let translating = |done| TranslationStatus::Translating { done, total: 12 };
    let expected = [
        TranslationStatus::Preparing { percent: 0 },
        TranslationStatus::Preparing { percent: 50 },
        TranslationStatus::Preparing { percent: 100 },
        translating(0),
        translating(4),
        translating(7),
        translating(11),
        translating(12),
        TranslationStatus::Done,
    ];
    assert_eq!(statuses(&events), expected);
    let first = events.iter().find_map(|event| match event { TranslationEvent::Lines(lines) => Some(lines.clone()), _ => None }).unwrap();
    assert_eq!(first.get("id5").map(String::as_str), Some("[l5]x"), "the line being sung comes first");
    assert_eq!((first.len(), last_lines(&events).len()), (4, 12), "each event has all so far");
}

/// To the end of the song and back: the very next lines are the ones there, and none is left out or asked twice.
#[tokio::test]
async fn after_a_skip_the_lines_there_come_next() {
    let (_, cache, _dir) = four();
    let (playhead, sung) = watch::channel(Some(0));
    let translator = Arc::new(Fake { size: 4, skips: Some((1, 17, playhead)), ..Fake::default() });
    let (request, _) = request(Some("ko"), 20, None);
    let events = all(run((request, sung), translator.clone(), cache)).await;
    let firsts: Vec<String> = translator.asked.lock().unwrap().iter().map(|(lines, _)| lines[0].clone()).collect();
    assert_eq!(firsts, ["l0", "l4", "l17", "l8", "l12", "l16"]);
    assert_eq!(translator.asked.lock().unwrap().iter().map(|(lines, _)| lines.len()).sum::<usize>(), 20);
    assert_eq!(last_lines(&events).len(), 20);
}

/// A song that goes on for `lines_a_batch` lines as each line is translated.
struct Sung {
    playhead: watch::Sender<Option<usize>>,
    lines_a_batch: usize,
    /// Each line, with the one being sung as its translation came.
    came: Mutex<Vec<(usize, usize)>>,
}

#[async_trait::async_trait]
impl Translator for Sung {
    async fn prepare(&self, _: Engine, _: Progress) -> Result<usize, TranslateError> {
        Ok(1)
    }

    async fn translate(&self, _: Engine, _: &str, _: Target, lines: &[String], _: &[Done]) -> Result<Vec<Option<String>>, TranslateError> {
        self.playhead.send_modify(|line| *line = line.map(|line| line + self.lines_a_batch));
        self.came.lock().unwrap().push((lines[0][1..].parse().unwrap(), self.playhead.borrow().unwrap()));
        Ok(vec![Some("x".into())])
    }

    fn release(&self) {}
}

/// On a machine that takes as long as two lines for each, half of them can have their translation in time, and those do.
#[tokio::test]
async fn a_slow_machine_translates_the_lines_it_has_time_for() {
    for lines_a_batch in [1, 2, 3] {
        let (_, cache, _dir) = four();
        let (playhead, sung) = watch::channel(Some(0));
        let translator = Arc::new(Sung { playhead, lines_a_batch, came: Mutex::default() });
        let (request, _) = request(Some("ko"), 40, None);
        all(run((request, sung), translator.clone(), cache)).await;
        let came = translator.came.lock().unwrap().clone();
        assert_eq!(came.len(), 40);
        // The first one says how long a batch takes; what the song has no time for comes at the end.
        let in_song = &came[1..36 / lines_a_batch];
        assert!(in_song.iter().all(|(line, sung)| *line == sung + 1), "{lines_a_batch}: {came:?}");
    }
}

/// With the line being sung first, each one would come as the next is sung already, for as long as the machine is behind.
#[tokio::test]
async fn one_line_at_a_time_the_next_one_goes_before_the_one_being_sung() {
    let (_, cache, _dir) = four();
    let (playhead, sung) = watch::channel(Some(2));
    let translator = Arc::new(Fake { size: 1, skips: Some((3, 6, playhead)), ..Fake::default() });
    let (request, _) = request(Some("ko"), 8, None);
    let events = all(run((request, sung), translator.clone(), cache)).await;
    let asked: Vec<String> = translator.asked.lock().unwrap().iter().map(|(lines, _)| lines[0].clone()).collect();
    assert_eq!(asked, ["l3", "l2", "l4", "l5", "l7", "l6", "l0", "l1"], "line 6 is sung from the fourth on");
    assert_eq!(last_lines(&events).len(), 8);
}

#[tokio::test]
async fn unsynced_lyrics_start_at_the_top() {
    for playhead in [None, Some(6)] {
        let (translator, cache, _dir) = four();
        all(run(request(Some("ko"), 6, playhead), translator.clone(), cache)).await;
        assert_eq!(translator.asked.lock().unwrap()[0].0, ["l0", "l1", "l2", "l3"], "{playhead:?}");
    }
}

#[tokio::test]
async fn a_translation_equal_to_the_line_is_dropped() {
    let (translator, cache, _dir) = four();
    let mut request = request(Some("ko"), 2, None);
    request.0.lines[1].1 = "same, words".into();
    let shown = last_lines(&all(run(request, translator, cache)).await);
    assert_eq!(shown, HashMap::from([("id0".to_string(), "[l0]x".to_string())]));
}

#[test]
fn a_line_ends_as_the_one_it_translates() {
    for (line, said, wanted) in [
        ("So long, my summer", "Adeus, meu verão.", "Adeus, meu verão"),
        ("The end.", "Fim.", "Fim."),
        ("终于结束了。", "Acabou.", "Acabou."),
        ("Wait", "Espera...", "Espera..."),
        ("Will you?", "Você vai?", "Você vai?"),
    ] {
        assert_eq!(ending_as(line, said), wanted);
    }
}

#[tokio::test]
async fn every_session_that_translates_starts_with_a_status() {
    let (translator, cache, _dir) = four();
    let go = |language| run(request(language, 4, None), translator.clone(), cache.clone());
    assert_eq!(all(go(None)).await, [unavailable("language")]);
    assert_eq!(all(go(Some("tr"))).await, [unavailable("language")]);
    assert_eq!(all(go(Some("pt"))).await, [unavailable("same-language")]);
    assert_eq!(translator.prepared.load(SeqCst), 0, "nothing is downloaded for them");
    assert_eq!(all(go(Some("ko"))).await[0], TranslationEvent::Status(TranslationStatus::Preparing { percent: 0 }));
}

#[tokio::test]
async fn a_cached_lyric_never_touches_the_model() {
    let (translator, cache, _dir) = four();
    let first = all(run(request(Some("ko"), 6, None), translator, cache.clone())).await;
    let other = Arc::new(Fake::default());
    // From another line, too.
    let again = all(run(request(Some("ko"), 6, Some(3)), other.clone(), cache)).await;
    assert_eq!(again, [TranslationEvent::Kept(last_lines(&first))], "whole and done at once");
    assert_eq!((other.prepared.load(SeqCst), other.asked.lock().unwrap().len()), (0, 0));
}

#[tokio::test]
async fn a_prepare_error_is_unavailable_with_its_reason() {
    let (_, cache, _dir) = four();
    let translator = Arc::new(Fake { prepare_error: Mutex::new(Some(TranslateError::Start("no".into()))), ..Fake::default() });
    let events = all(run(request(Some("ko"), 4, None), translator, cache)).await;
    assert_eq!(events, [TranslationEvent::Status(TranslationStatus::Preparing { percent: 0 }), unavailable("runtime")]);
}

#[tokio::test]
async fn changing_one_line_misses_the_cache() {
    let lines = texts(&["a", "b"]);
    let key = TranslationCache::key(Engine::Qwen, "ko", Target::Pt, &lines);
    assert_eq!(key, TranslationCache::key(Engine::Qwen, "ko", Target::Pt, &lines));
    let others = [
        TranslationCache::key(Engine::Qwen, "ko", Target::Pt, &texts(&["a", "c"])),
        TranslationCache::key(Engine::Qwen, "ko", Target::Pt, &texts(&["b", "a"])),
        TranslationCache::key(Engine::Qwen, "ko", Target::En, &lines),
        TranslationCache::key(Engine::Qwen, "ja", Target::Pt, &lines),
        TranslationCache::key(Engine::OpusEnPt, "ko", Target::Pt, &lines),
    ];
    assert!(!others.contains(&key));
}

#[tokio::test]
async fn a_lost_batch_leaves_its_lines_out_and_is_made_again_the_next_time() {
    let (_, cache, _dir) = four();
    let translator = Arc::new(Fake { size: 2, lost: Some(1), ..Fake::default() });
    let events = all(run(request(Some("ko"), 6, None), translator, cache.clone())).await;
    assert_eq!(statuses(&events).last(), Some(&TranslationStatus::Done));
    let mut ids: Vec<String> = last_lines(&events).into_keys().collect();
    ids.sort();
    assert_eq!(ids, ["id0", "id1", "id4", "id5"]);
    let (translator, ..) = four();
    all(run(request(Some("ko"), 6, None), translator.clone(), cache)).await;
    assert_eq!(translator.prepared.load(SeqCst), 1);
}

/// It is not shown, is no example for the lines after it, and is not kept.
#[tokio::test]
async fn a_line_that_goes_on_and_on_is_left_out() {
    let (_, cache, _dir) = four();
    let translator = Arc::new(Fake { size: 2, endless: Some("l2"), ..Fake::default() });
    let events = all(run(request(Some("ko"), 6, None), translator.clone(), cache.clone())).await;
    let shown = last_lines(&events);
    assert!(!shown.contains_key("id2") && shown.len() == 5, "{shown:?}");
    let before: Vec<usize> = translator.asked.lock().unwrap().iter().map(|(_, before)| *before).collect();
    assert_eq!(before, [0, 1, 1]);
    let (translator, ..) = four();
    all(run(request(Some("ko"), 6, None), translator.clone(), cache)).await;
    assert_eq!(translator.prepared.load(SeqCst), 1);
}

/// Neither shown nor an example for the lines after it, and it is not made again: the engine would write the same.
#[tokio::test]
async fn a_line_with_a_word_in_another_writing_has_no_translation() {
    let (_, cache, _dir) = four();
    let translator = Arc::new(Fake { size: 2, astray: Some("l2"), ..Fake::default() });
    let shown = last_lines(&all(run(request(Some("ko"), 6, None), translator.clone(), cache.clone())).await);
    assert!(!shown.contains_key("id2") && shown.len() == 5, "{shown:?}");
    let before: Vec<usize> = translator.asked.lock().unwrap().iter().map(|(_, before)| *before).collect();
    assert_eq!(before, [0, 1, 1]);
    assert_eq!(all(run(request(Some("ko"), 6, None), translator.clone(), cache)).await, [TranslationEvent::Kept(shown)]);
    assert_eq!(translator.prepared.load(SeqCst), 1);
}

/// Nothing is downloaded where it would be of no use.
#[tokio::test]
async fn what_the_machine_lacks_is_said_before_any_download() {
    let nothing_here = |cache: &std::path::Path| cache.read_dir().unwrap().next().is_none();
    let pins = pins_of(vec![], vec![], vec![]);
    for (engine, dll) in [(Engine::OpusEnPt, "VCOMP140.dll"), (Engine::OpusItcPt, "VCOMP140.dll"), (Engine::Qwen, "MSVCP140.dll")] {
        let cache = tempfile::tempdir().unwrap();
        let lacks = |dlls: &[&str]| Err(dlls.iter().map(|dll| dll.to_string()).collect());
        let error = Local::with(Duration::ZERO, lacks, cache.path(), pins.clone()).prepare(engine, Box::new(|_| {})).await.unwrap_err();
        assert!(matches!(&error, TranslateError::WindowsRuntimeMissing(dlls) if dlls.contains(&dll.to_string())), "{engine:?}: {error}");
        assert!(nothing_here(cache.path()), "{engine:?}");
    }
    let cache = tempfile::tempdir().unwrap();
    let no_build = Pins { llama: Arc::new(|_| None), ..pins };
    let error = Local::with(Duration::ZERO, |_| Ok(()), cache.path(), no_build).prepare(Engine::Qwen, Box::new(|_| {})).await.unwrap_err();
    assert_eq!(error.reason(), "unsupported");
    assert!(nothing_here(cache.path()), "2.5 GB for no server");
}

#[tokio::test]
async fn a_dropped_session_leaves_the_part_for_the_next() {
    use std::io::{Read, Write};
    let (_, cache, dir) = four();
    let model: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
    // The first answer stops half way; the second sends what is asked for from there.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model", listener.local_addr().unwrap());
    let (ranges, body) = (Arc::new(Mutex::new(Vec::new())), model.clone());
    let seen = ranges.clone();
    std::thread::spawn(move || {
        let mut open = Vec::new();
        for mut stream in listener.incoming().flatten() {
            let mut head = vec![0; 4096];
            let n = stream.read(&mut head).unwrap_or(0);
            let head = String::from_utf8_lossy(&head[..n]).to_lowercase();
            let from = head.lines().find_map(|line| line.strip_prefix("range: bytes=")?.trim().strip_suffix('-')?.parse::<usize>().ok());
            seen.lock().unwrap().push(from);
            let len = body.len();
            let reply = match from {
                None => format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n"),
                Some(from) => format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{len}\r\nContent-Length: {}\r\n\r\n", len - 1, len - from),
            };
            let _ = stream.write_all(reply.as_bytes());
            let _ = stream.write_all(match from { None => &body[..len / 2], Some(from) => &body[from..] });
            open.push(stream);
        }
    });
    let sha = sha256(&model);
    let pins = Pins { model: Arc::new(move |_| Asset { url: url.clone(), file: "qwen.gguf", sha256: sha.clone() }), llama: Arc::new(|_| None) };
    let translator = Arc::new(Fake { size: 4, pins: Some((dir.path().to_path_buf(), pins)), ..Fake::default() });
    let first = run(request(Some("ko"), 4, None), translator.clone(), cache.clone());
    let part = dir.path().join("models/qwen.gguf.part");
    let half = async {
        while std::fs::metadata(&part).map_or(0, |part| part.len()) < 100_000 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(60), half).await.expect("half of it arrives");
    drop(first);
    let events = tokio::time::timeout(Duration::from_secs(60), all(run(request(Some("ko"), 4, None), translator, cache))).await.unwrap();
    assert_eq!(statuses(&events).last(), Some(&TranslationStatus::Done));
    assert_eq!(*ranges.lock().unwrap(), [None, Some(100_000)]);
    assert_eq!(std::fs::read(dir.path().join("models/qwen.gguf")).unwrap(), model);
}

#[test]
fn the_statuses_read_as_the_page_expects_them() {
    let json = |status: TranslationStatus| serde_json::to_value(status).unwrap();
    assert_eq!(json(TranslationStatus::Preparing { percent: 7 }), json!({ "status": "preparing", "percent": 7 }));
    assert_eq!(json(TranslationStatus::Translating { done: 1, total: 2 }), json!({ "status": "translating", "done": 1, "total": 2 }));
    assert_eq!(json(TranslationStatus::Done), json!({ "status": "done" }));
    assert_eq!(json(TranslationStatus::Unavailable { reason: "model".into() }), json!({ "status": "unavailable", "reason": "model" }));
}
