use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use linea_core::lyrics::lrclib::{response_to_document, LrcLibLyricsResponse};
use linea_core::playback::{Translated, TranslationProvider, TranslationRequest};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::languages::table;
use crate::verse::key_of;
use crate::{is_translated, Remote, Target};

/// A server that gives `answers` one by one, and what it was asked: the whole of each request. With no answer left, it hangs up.
async fn server(answers: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let heard = asked.clone();
    tokio::spawn(async move {
        let mut answers = answers.into_iter();
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = Vec::new();
            let mut part = [0; 4096];
            while !whole(&request) {
                match stream.read(&mut part).await {
                    Ok(n) if n > 0 => request.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            heard.lock().unwrap().push(String::from_utf8(request).unwrap());
            if let Some(answer) = answers.next() {
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        }
    });
    (url, asked)
}

fn whole(request: &[u8]) -> bool {
    let text = String::from_utf8_lossy(request);
    let Some((head, body)) = text.split_once("\r\n\r\n") else { return false };
    let length = head.lines().find_map(|line| line.to_lowercase().strip_prefix("content-length:")?.trim().parse().ok());
    body.len() >= length.unwrap_or(0)
}

fn answer(status: &str, headers: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n{headers}\r\n{body}", body.len())
}

fn lines(said: &[(&str, &str)]) -> String {
    let lines: HashMap<_, _> = said.iter().map(|(line, said)| (key_of(line).unwrap(), said)).collect();
    answer("200 OK", "", &json!({ "lines": lines }).to_string())
}

fn request() -> TranslationRequest {
    let line = |id: &str, text: &str| (id.to_string(), text.to_string());
    TranslationRequest {
        source: "netease".into(),
        id: 42,
        language: "ja",
        target: Target::Pt,
        lines: vec![line("a", "夜の海"), line("b", "君の声"), line("c", "夜の海…"), line("d", "♪")],
    }
}

fn said(of: &[(&str, &str)]) -> Translated {
    Translated::Lines(of.iter().map(|(id, text)| (id.to_string(), text.to_string())).collect())
}

/// A year ago, for a translation kept then.
fn long_ago() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() - 365 * 24 * 60 * 60
}

#[tokio::test]
async fn it_sends_which_lyrics_and_nothing_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let (url, asked) = server(vec![lines(&[("夜の海", "o mar da noite"), ("another line", "outra")])]).await;
    let remote = Remote::new(&format!("{url}/"), dir.path().join("translations"));
    // By what each line says, wherever it is: the line sung twice has it twice, and one the server has not has none.
    assert_eq!(remote.translate(&request()).await, said(&[("a", "o mar da noite"), ("c", "o mar da noite")]));
    let asked = asked.lock().unwrap().clone();
    let (head, body) = asked[0].split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /v1/translate HTTP/1.1\r\n"), "{head}");
    assert_eq!(serde_json::from_str::<Value>(body).unwrap(), json!({ "source": "netease", "id": 42, "target": "pt" }));
    let mut names: Vec<_> = head.lines().skip(1).filter_map(|line| line.split(':').next()).map(str::to_lowercase).collect();
    names.sort();
    assert_eq!(names, ["accept", "content-length", "content-type", "host", "user-agent"], "nothing that tells who asks");
    assert!(head.contains("Linea/0.1.0"), "{head}");
}

#[tokio::test]
async fn the_second_time_nobody_is_asked() {
    let dir = tempfile::tempdir().unwrap();
    let (url, asked) = server(vec![lines(&[("君の声", "a sua voz")])]).await;
    for _ in 0..2 {
        // As the app opens again too.
        assert_eq!(Remote::new(&url, dir.path().into()).translate(&request()).await, said(&[("b", "a sua voz")]));
    }
    assert_eq!(asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn an_old_one_is_asked_for_again_and_does_while_there_is_no_other() {
    let dir = tempfile::tempdir().unwrap();
    let (url, asked) = server(vec![answer("503 Service Unavailable", "retry-after: 900\r\n", ""), lines(&[("夜の海", "o mar à noite")])]).await;
    let remote = Remote::new(&url, dir.path().into());
    let old = HashMap::from([(key_of("夜の海").unwrap(), "mar noite".to_string())]);
    remote.cache.put_at(&request(), &old, long_ago()).await;
    assert_eq!(remote.kept(&request()).await, Some(HashMap::from([("a".into(), "mar noite".into()), ("c".into(), "mar noite".into())])), "shown at once");
    assert_eq!(asked.lock().unwrap().len(), 0, "with nobody asked");
    assert_eq!(remote.translate(&request()).await, said(&[("a", "mar noite"), ("c", "mar noite")]), "the month is spent, and it is still there");
    let new = said(&[("a", "o mar à noite"), ("c", "o mar à noite")]);
    assert_eq!(remote.translate(&request()).await, new);
    assert_eq!(remote.translate(&request()).await, new);
    assert_eq!(asked.lock().unwrap().len(), 2, "the new one is kept");
}

#[tokio::test]
async fn one_taken_back_by_the_server_goes_from_here_too() {
    let dir = tempfile::tempdir().unwrap();
    let (url, _) = server(vec![answer("200 OK", "", r#"{"lines":{}}"#)]).await;
    let remote = Remote::new(&url, dir.path().into());
    let old = HashMap::from([(key_of("夜の海").unwrap(), "mar noite".to_string())]);
    remote.cache.put_at(&request(), &old, long_ago()).await;
    assert_eq!(remote.translate(&request()).await, Translated::Never);
    assert!(remote.cache.get(&request()).await.is_none());
}

#[tokio::test]
async fn what_it_cannot_have_now_it_is_told_when_to_ask_for() {
    let dir = tempfile::tempdir().unwrap();
    let later = |s| Translated::Later { after: Duration::from_secs(s) };
    let answers = vec![
        (answer("503 Service Unavailable", "retry-after: 86400\r\n", ""), later(86_400)),
        (answer("429 Too Many Requests", "retry-after: 60\r\n", ""), later(60)),
        (answer("502 Bad Gateway", "", "<html>"), later(60)),
        (answer("200 OK", "", "not what a server of ours says"), later(60)),
        (answer("200 OK", "", &format!(r#"{{"lines":{{"a":"{}"}}}}"#, "a".repeat(600 * 1024))), later(60)),
        (answer("400 Bad Request", "", ""), Translated::Never),
    ];
    let (url, _) = server(answers.iter().map(|(answer, _)| answer.clone()).collect()).await;
    let remote = Remote::new(&url, dir.path().join("translations"));
    for (answer, expected) in &answers {
        assert_eq!(remote.translate(&request()).await, *expected, "{}", answer.lines().next().unwrap());
    }
    assert_eq!(remote.translate(&request()).await, later(0), "hung up");
    let nobody = Remote::new("http://127.0.0.1:1", dir.path().join("translations"));
    assert_eq!(nobody.translate(&request()).await, later(0), "no network");
    assert!(!dir.path().join("translations").exists(), "nothing of a failure is kept");
}

#[test]
fn only_the_measured_languages_are_asked_for() {
    assert_eq!(table().keys().collect::<Vec<_>>(), ["pt"], "a target of the table is one of `Target`");
    assert_eq!(table()["pt"], ["ko", "ja", "zh", "en", "es", "fr", "vi"]);
    let remote = Remote::new("http://127.0.0.1:1", "never made".into());
    for target in Target::ALL {
        assert!(table()[target.code()].iter().all(|language| is_translated(language, target) && remote.speaks(language, target)));
    }
    for language in ["pt", "de", "it", "ru", ""] {
        assert!(!is_translated(language, Target::Pt), "{language}");
    }
}

/// The app and the server cut the lyrics of a catalog in the same lines, no more and no fewer, and call each one by the same
/// key: the server's test (`tests/verses.check.ts`) reads the same file.
#[test]
fn the_lines_on_the_screen_are_the_servers() {
    let contract: Vec<Value> = serde_json::from_str(include_str!("../../../server/translate/contract/lyrics.json")).unwrap();
    assert!(contract.len() > 10);
    for case in contract {
        let name = case["name"].as_str().unwrap();
        let song = json!({ "id": 7, "trackName": "a song", "artistName": "Linea", "syncedLyrics": case["lyrics"]["synced"], "plainLyrics": case["lyrics"]["plain"] });
        let document = response_to_document(serde_json::from_value::<LrcLibLyricsResponse>(song).unwrap(), "lrclib").expect(name);
        let shown: BTreeSet<_> = document.lines.iter().filter_map(|line| key_of(&line.text)).collect();
        let verses = case["verses"].as_object().unwrap();
        assert_eq!(shown, verses.keys().cloned().collect(), "{name}");
        for (key, text) in verses {
            assert_eq!(key_of(text.as_str().unwrap()).as_ref(), Some(key), "{name}: {text}");
        }
    }
}
