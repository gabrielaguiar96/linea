//! The bridge's server: two routes, each of them for the extension alone (`security`).
use std::io::Read;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use linea_core::browser::{validate, BridgeStatus, BrowserCell, BrowserReport};
use serde::{Deserialize, Serialize};
use tiny_http::{Header, Request, Response, Server};

use super::preference::{PreferenceStore, Preferences};
use super::security::{check, Head, MAX_BODY_BYTES};
use crate::port::Serving;

/// What the tab that reported is told: whether the lyrics are on its video, and whether YouTube's own captions go meanwhile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    pub attached: bool,
    pub hide_captions: bool,
}

/// What the bridge serves.
pub struct Served {
    pub cell: BrowserCell,
    pub preferences: PreferenceStore,
    /// The answer to a report, once the cell has it.
    pub reply: Box<dyn Fn(&BrowserReport) -> Reply + Send + Sync>,
    /// Told of every report the cell took and of every preference changed, before the answer (`attached::refresh`).
    changed: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Served {
    pub fn new(cell: BrowserCell, preferences: PreferenceStore) -> Self {
        let told = cell.clone();
        let reply = move |report: &BrowserReport| {
            Reply { attached: told.attached_to(report.tab_id), hide_captions: told.timed_on(report.tab_id) && report.hide_captions_pref }
        };
        Self { cell, preferences, reply: Box::new(reply), changed: OnceLock::new() }
    }

    /// Who follows the tabs and the preference: one, for the app's whole life.
    pub fn followed_by(&self, changed: impl Fn() + Send + Sync + 'static) {
        let _ = self.changed.set(Box::new(changed));
    }

    /// The person's choice, from the extension's page or from the tray.
    pub fn prefer(&self, to: Preferences) {
        self.preferences.set(to);
        self.tell();
    }

    fn tell(&self) {
        if let Some(changed) = self.changed.get() {
            changed();
        }
    }
}

/// How often a port that another program has is asked for again.
pub const AGAIN: Duration = Duration::from_secs(3);

/// Listens on `127.0.0.1:port`, the only one the extension knows, and `opened` keeps it. While something else has it the
/// cell says so, the app goes on without the extension, and that same port is asked for every `again` until it is free.
pub fn start(port: u16, again: Duration, served: Arc<Served>, opened: impl FnOnce(Serving) + Send + 'static) {
    match listen(port, &served) {
        Ok(serving) => opened(serving),
        Err(error) => {
            tracing::warn!(%error, port, "the browser's extension has no way in: the port is taken");
            served.cell.set_bridge(BridgeStatus::PortBusy);
            std::thread::spawn(move || {
                let serving = loop {
                    std::thread::sleep(again);
                    if let Ok(serving) = listen(port, &served) {
                        break serving;
                    }
                };
                tracing::info!(port, "the port is free: the browser's extension has its way in");
                opened(serving);
            });
        }
    }
}

fn listen(port: u16, served: &Arc<Served>) -> Result<Serving, Box<dyn std::error::Error + Send + Sync>> {
    let server = Server::http(("127.0.0.1", port))?;
    served.cell.set_bridge(BridgeStatus::On);
    let (host, served) = (server.server_addr().to_string(), served.clone());
    Ok(Serving::new(server, move |request| answer(request, &host, &served)))
}

struct Answer {
    status: u16,
    body: String,
    headers: Vec<(&'static str, String)>,
}

impl Answer {
    fn refused(status: u16) -> Self {
        Self { status, body: String::new(), headers: vec![] }
    }
}

fn answer(mut request: Request, host: &str, served: &Served) {
    let answer = respond(&mut request, host, served);
    let mut response = Response::from_string(answer.body).with_status_code(answer.status);
    // Tiny_http's own guess is plain text.
    response = response.with_header(header("Content-Type", "application/json"));
    for (name, value) in &answer.headers {
        response = response.with_header(header(name, value));
    }
    let _ = request.respond(response);
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("a header of ours is ASCII")
}

/// The one header of that name; `None` too when there are two, which nobody honest sends.
fn only<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    let mut all = request.headers().iter().filter(|header| header.field.equiv(name));
    all.next().filter(|_| all.next().is_none()).map(|header| header.value.as_str())
}

fn respond(request: &mut Request, host: &str, served: &Served) -> Answer {
    let method = request.method().to_string();
    let head = Head { method: &method, host: only(request, "Host"), origin: only(request, "Origin"), content_type: only(request, "Content-Type") };
    let origin = match check(&head, host) {
        Ok(origin) => origin,
        Err(status) => return Answer::refused(status),
    };
    let route: fn(&[u8], &Served) -> Option<String> = match request.url() {
        "/v1/report" => |body, served| to_json(&Told { ok: true, reply: take_report(serde_json::from_slice(body).ok()?, served)? }),
        "/v1/preferences" => |body, served| to_json(&preferences(serde_json::from_slice(body).ok()?, served)),
        _ => return Answer::refused(404),
    };
    let allowed = ("Access-Control-Allow-Origin", origin.to_string());
    match method.as_str() {
        "OPTIONS" => {
            let headers = vec![
                allowed,
                ("Access-Control-Allow-Methods", "POST".into()),
                ("Access-Control-Allow-Headers", "content-type".into()),
                // What a browser asks before a page's request goes to this very machine.
                ("Access-Control-Allow-Private-Network", "true".into()),
            ];
            Answer { status: 204, body: String::new(), headers }
        }
        "POST" => {
            let mut body = Vec::new();
            // Read, and not believed: a body need not say its length.
            let read = request.as_reader().take(MAX_BODY_BYTES as u64 + 1).read_to_end(&mut body);
            if read.is_err() || body.len() > MAX_BODY_BYTES {
                return Answer { headers: vec![allowed], ..Answer::refused(413) };
            }
            match route(&body, served) {
                Some(body) => Answer { status: 200, body, headers: vec![allowed] },
                None => Answer { headers: vec![allowed], ..Answer::refused(422) },
            }
        }
        _ => Answer::refused(404),
    }
}

fn to_json(value: &impl Serialize) -> Option<String> {
    serde_json::to_string(value).ok()
}

#[derive(Serialize)]
struct Told {
    ok: bool,
    #[serde(flatten)]
    reply: Reply,
}

/// A tab's report, from the bridge or from the control CLI. `None`: not one.
pub fn take_report(report: BrowserReport, served: &Served) -> Option<Reply> {
    validate(&report).ok()?;
    served.preferences.meet();
    if report.left {
        tracing::info!(late_ms = linea_core::playback::now_ms().saturating_sub(report.position_at_ms), "a page's last word came");
    }
    served.cell.accept(report.clone());
    served.tell();
    Some((served.reply)(&report))
}

/// `{}` only asks. A preference of a newer extension's is not one of this app's.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Asked {
    #[serde(default)]
    attach_to_video: Option<bool>,
}

fn preferences(asked: Asked, served: &Served) -> Preferences {
    if let Some(attach_to_video) = asked.attach_to_video {
        served.prefer(Preferences { attach_to_video });
    }
    served.preferences.get()
}
