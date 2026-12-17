//! The frame that holds the official YouTube player, served from `http://localhost` (plan 5).
//!
//! The YouTube embed needs an HTTP(S) Referer (error 153 without one) and the app's own scheme sends
//! none, so the player lives in a frame served by this local server: the page from the app's scheme
//! frames `http://localhost:<port>/yt-frame.html`, which loads the IFrame Player API. The server binds
//! `127.0.0.1:0` once and keeps the socket until it is dropped.
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::borrow::Cow;
use std::sync::Arc;
#[cfg(feature = "control")]
use std::sync::Mutex;
use std::thread::JoinHandle;

/// The `devUrl` origin of `tauri.conf.json`: the page's origin in dev builds.
const DEV_URL_ORIGIN: &str = "http://localhost:5173";
const FRAME_JS: &str = include_str!("frame/yt-frame.js");
/// The fake player of the control build's tests, with its catalog in front: the fake page has no
/// `connect-src`, so the catalog comes in the script itself, from the one file the e2e reads too.
#[cfg(feature = "control")]
const FAKE_JS: &str = concat!(
    "window.lineaFakeCatalog = ",
    include_str!("../../../tests/media/fixtures/youtube-catalog.json"),
    ";\n",
    include_str!("frame/yt-fake.js")
);
/// The real-YouTube e2e's identity probe (plan 5, Task 8): control builds only.
#[cfg(feature = "control")]
const IDENTITY_JS: &str = include_str!("frame/yt-identity.js");
/// The scripts every page of this build loads right after `/yt-frame.js`: test instrumentation, so
/// none in a release build.
#[cfg(feature = "control")]
const PROBES: &[&str] = &["/yt-identity.js"];
#[cfg(not(feature = "control"))]
const PROBES: &[&str] = &[];
#[cfg(any(test, feature = "embed-gate"))]
const GATE_JS: &str = include_str!("frame/gate.js");
#[cfg(any(test, feature = "embed-gate"))]
const GATE_VIDEOS: &str = include_str!("../../../scripts/fixtures/embed-gate-videos.json");
/// The largest record the gate may post.
#[cfg(any(test, feature = "embed-gate"))]
const GATE_RECORD_MAX: usize = 64 * 1024;
const HTML: &str = "text/html; charset=utf-8";
const JAVASCRIPT: &str = "text/javascript; charset=utf-8";

/// Which player API the frame page loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameApi {
    /// The official IFrame Player API from `https://www.youtube.com/iframe_api`.
    YouTube,
    /// The fake player (`/yt-fake.js`) of the control build's tests (plan 5, Task 7).
    #[cfg(feature = "control")]
    Fake,
    /// The official API plus the embed gate's script (`/gate.js`), which records into `LINEA_GATE_OUT`.
    #[cfg(any(test, feature = "embed-gate"))]
    Gate,
}

impl FrameApi {
    /// The scripts the page loads after `/yt-frame.js`, in order.
    fn scripts(self) -> &'static [&'static str] {
        match self {
            FrameApi::YouTube => &["https://www.youtube.com/iframe_api"],
            #[cfg(feature = "control")]
            FrameApi::Fake => &["/yt-fake.js"],
            #[cfg(any(test, feature = "embed-gate"))]
            FrameApi::Gate => &["/gate.js", "https://www.youtube.com/iframe_api"],
        }
    }

    /// `script-src` and `frame-src`: YouTube's, or only the server's own for the fake player.
    fn sources(self) -> (&'static str, &'static str) {
        #[cfg(feature = "control")]
        if self == FrameApi::Fake {
            return ("'self'", "'self'");
        }
        ("'self' https://www.youtube.com", "https://www.youtube.com")
    }

    /// Only the gate posts back to the server; elsewhere `default-src 'none'` closes `connect-src`.
    fn connects(self) -> bool {
        #[cfg(any(test, feature = "embed-gate"))]
        return self == FrameApi::Gate;
        #[cfg(not(any(test, feature = "embed-gate")))]
        false
    }
}

/// The origins allowed to frame the page: the app's own scheme on this platform and, in dev builds
/// (page from the `devUrl`), the dev server. Called with `(cfg!(windows), tauri::is_dev())`; not
/// `debug_assertions`, since the e2e binary is a debug build with `custom-protocol`.
pub fn parent_origins(windows: bool, is_dev: bool) -> Vec<String> {
    let app = if windows { "http://tauri.localhost" } else { "tauri://localhost" };
    let mut origins = vec![app.to_string()];
    if is_dev {
        origins.push(DEV_URL_ORIGIN.to_string());
    }
    origins
}

/// The `Content-Security-Policy` of `/yt-frame.html`.
pub fn frame_csp(api: FrameApi, parents: &[String]) -> String {
    let (script, frame) = api.sources();
    let connect = if api.connects() { "connect-src 'self'; " } else { "" };
    format!("default-src 'none'; script-src {script}; frame-src {frame}; style-src 'unsafe-inline'; {connect}frame-ancestors {}", parents.join(" "))
}

/// The page `/yt-frame.html`: the player's element, the frame script and the API's script tag. The
/// parent origins go in an attribute for the frame script, so the page has no inline script.
pub fn frame_html(api: FrameApi, parents: &[String]) -> String {
    let scripts: String = std::iter::once("/yt-frame.js").chain(PROBES.iter().copied()).chain(api.scripts().iter().copied()).map(|src| format!("<script src=\"{src}\"></script>\n")).collect();
    format!(
        concat!(
            "<!doctype html>\n",
            "<html data-parent-origins=\"{parents}\">\n",
            "<head>\n",
            "<meta charset=\"utf-8\">\n",
            "<meta name=\"referrer\" content=\"strict-origin-when-cross-origin\">\n",
            "<title>YouTube</title>\n",
            "<style>html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}#player{{display:block;width:100%;height:100%;border:0}}</style>\n",
            "</head>\n",
            "<body>\n",
            "<div id=\"player\"></div>\n",
            "{scripts}",
            "</body>\n",
            "</html>\n"
        ),
        parents = escape_attribute(&parents.join(" ")),
        scripts = scripts,
    )
}

/// The control build's cookie echo (docs/plans/2026-12-17-youtube-premium-login.md): a hidden iframe of
/// `echo`, another site than the frame's, as YouTube's frame is, and that site's origin in the page's
/// `frame-src`. The e2e's server reads the `Cookie` header that iframe's requests carry.
#[cfg(feature = "control")]
fn with_echo(html: &str, csp: &str, echo: &tauri::Url) -> (String, String) {
    let iframe = format!(
        "<iframe id=\"linea-echo\" title=\"echo\" src=\"{}\" style=\"position:absolute;width:1px;height:1px;left:-10px;border:0\"></iframe>\n</body>",
        escape_attribute(echo.as_str())
    );
    let origin = echo.origin().ascii_serialization();
    (html.replacen("</body>", &iframe, 1), csp.replacen("; style-src", &format!(" {origin}; style-src"), 1))
}

fn escape_attribute(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The local server of the player's frame.
pub struct FrameServer {
    /// Only a control build can serve the fake player.
    #[cfg(feature = "control")]
    api: FrameApi,
    /// The control build's cookie echo, once the e2e asks for it ([`FrameServer::set_echo`]).
    #[cfg(feature = "control")]
    echo: Arc<Mutex<Option<tauri::Url>>>,
    server: Arc<tiny_http::Server>,
    addr: SocketAddr,
    thread: Option<JoinHandle<()>>,
}

impl FrameServer {
    /// Binds `127.0.0.1:0` and serves the frame from its own thread until dropped. In Gate mode the
    /// records go to the file named by `LINEA_GATE_OUT`, which must be set.
    pub fn start(api: FrameApi) -> io::Result<FrameServer> {
        Self::serve(api, parent_origins(cfg!(windows), tauri::is_dev()), gate_out(api)?)
    }

    fn serve(api: FrameApi, parents: Vec<String>, gate_out: Option<PathBuf>) -> io::Result<FrameServer> {
        #[cfg(not(any(test, feature = "embed-gate")))]
        let _ = gate_out;
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(io::Error::other)?;
        let addr = server.server_addr().to_ip().ok_or_else(|| io::Error::other("the frame server is not on an IP socket"))?;
        let server = Arc::new(server);
        #[cfg(feature = "control")]
        let echo = Arc::new(Mutex::new(None));
        let routes = Routes {
            #[cfg(feature = "control")]
            echo: Arc::clone(&echo),
            #[cfg(any(test, feature = "control", feature = "embed-gate"))]
            api,
            hosts: [format!("localhost:{}", addr.port()), format!("127.0.0.1:{}", addr.port())],
            html: frame_html(api, &parents),
            csp: frame_csp(api, &parents),
            #[cfg(any(test, feature = "embed-gate"))]
            gate_out,
        };
        let worker = Arc::clone(&server);
        let thread = std::thread::Builder::new().name("linea-frame".into()).spawn(move || {
            for request in worker.incoming_requests() {
                routes.respond(request);
            }
        })?;
        Ok(FrameServer {
            #[cfg(feature = "control")]
            api,
            #[cfg(feature = "control")]
            echo,
            server,
            addr,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// `http://localhost:<port>/yt-frame.html`.
    pub fn url(&self) -> String {
        format!("http://localhost:{}/yt-frame.html", self.port())
    }

    /// The pages served from now on frame `echo` too (control builds only: the Premium e2e).
    #[cfg(feature = "control")]
    pub fn set_echo(&self, echo: Option<tauri::Url>) {
        *self.echo.lock().unwrap_or_else(|e| e.into_inner()) = echo;
    }

    /// The frame runs the fake player; never in a release build, which has no fake.
    pub fn is_fake(&self) -> bool {
        #[cfg(feature = "control")]
        return self.api == FrameApi::Fake;
        #[cfg(not(feature = "control"))]
        false
    }
}

impl Drop for FrameServer {
    fn drop(&mut self) {
        self.server.unblock();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// How many videos the gate plays: its `done` record must count as many.
#[cfg(any(test, feature = "embed-gate"))]
pub fn gate_video_count() -> usize {
    serde_json::from_str::<Vec<serde_json::Value>>(GATE_VIDEOS).map(|videos| videos.len()).unwrap_or(0)
}

/// The gate's records file, from `LINEA_GATE_OUT`; only the gate has one.
#[cfg(any(test, feature = "embed-gate"))]
fn gate_out(api: FrameApi) -> io::Result<Option<PathBuf>> {
    match api {
        FrameApi::Gate => std::env::var_os("LINEA_GATE_OUT")
            .map(|out| Some(PathBuf::from(out)))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "LINEA_GATE_OUT is not set")),
        _ => Ok(None),
    }
}

#[cfg(not(any(test, feature = "embed-gate")))]
fn gate_out(_api: FrameApi) -> io::Result<Option<PathBuf>> {
    Ok(None)
}

/// What the server answers: only its own `Host` (else 421), exact method and path (else 404).
struct Routes {
    /// Only the fake player and the gate have routes of their own; the release serves the same
    /// routes for its one API.
    #[cfg(any(test, feature = "control", feature = "embed-gate"))]
    api: FrameApi,
    /// The only `Host` values answered: another one is a page from another name that resolves to
    /// 127.0.0.1 (DNS rebinding).
    hosts: [String; 2],
    html: String,
    csp: String,
    /// The control build's cookie echo ([`with_echo`]).
    #[cfg(feature = "control")]
    echo: Arc<Mutex<Option<tauri::Url>>>,
    #[cfg(any(test, feature = "embed-gate"))]
    gate_out: Option<PathBuf>,
}

impl Routes {
    /// The page and its CSP: the same for every request, but for a control build's echo.
    fn page(&self) -> (Cow<'_, str>, Cow<'_, str>) {
        #[cfg(feature = "control")]
        if let Some(echo) = self.echo.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let (html, csp) = with_echo(&self.html, &self.csp, echo);
            return (Cow::Owned(html), Cow::Owned(csp));
        }
        (Cow::Borrowed(&self.html), Cow::Borrowed(&self.csp))
    }

    #[allow(unused_mut)] // `request` is only read from in the gate's builds
    fn respond(&self, mut request: tiny_http::Request) {
        let path = request.url().split('?').next().unwrap_or_default().to_string();
        #[cfg(any(test, feature = "embed-gate"))]
        if self.api == FrameApi::Gate && path != "/gate-record" {
            log_request(&request);
        }
        let host = request.headers().iter().find(|h| h.field.equiv("Host")).map(|h| h.value.as_str());
        if !host.is_some_and(|host| self.hosts.iter().any(|ours| ours.eq_ignore_ascii_case(host))) {
            let _ = request.respond(status(421));
            return;
        }
        let reply = match (request.method(), path.as_str()) {
            (tiny_http::Method::Get, "/yt-frame.html") => {
                let (html, csp) = self.page();
                ok(HTML, &html).with_header(header("Content-Security-Policy", &csp)).with_header(header("Referrer-Policy", "strict-origin-when-cross-origin"))
            }
            (tiny_http::Method::Get, "/yt-frame.js") => ok(JAVASCRIPT, FRAME_JS),
            #[cfg(feature = "control")]
            (tiny_http::Method::Get, "/yt-fake.js") if self.api == FrameApi::Fake => ok(JAVASCRIPT, FAKE_JS),
            #[cfg(feature = "control")]
            (tiny_http::Method::Get, "/yt-identity.js") => ok(JAVASCRIPT, IDENTITY_JS),
            #[cfg(any(test, feature = "embed-gate"))]
            (tiny_http::Method::Get, "/gate.js") if self.api == FrameApi::Gate => ok(JAVASCRIPT, GATE_JS),
            #[cfg(any(test, feature = "embed-gate"))]
            (tiny_http::Method::Get, "/gate-videos.json") if self.api == FrameApi::Gate => ok("application/json", GATE_VIDEOS),
            #[cfg(any(test, feature = "embed-gate"))]
            (tiny_http::Method::Post, "/gate-record") if self.api == FrameApi::Gate => self.record(&mut request),
            _ => status(404),
        };
        let _ = request.respond(reply);
    }

    /// Appends the posted JSON value to the gate's file as one line.
    #[cfg(any(test, feature = "embed-gate"))]
    fn record(&self, request: &mut tiny_http::Request) -> tiny_http::Response<io::Cursor<Vec<u8>>> {
        use std::io::{Read, Write};
        let mut body = String::new();
        if request.as_reader().take(GATE_RECORD_MAX as u64 + 1).read_to_string(&mut body).is_err() || body.len() > GATE_RECORD_MAX {
            return status(400);
        }
        let Ok(record) = serde_json::from_str::<serde_json::Value>(&body) else { return status(400) };
        let Some(out) = &self.gate_out else { return status(500) };
        let written = std::fs::OpenOptions::new().create(true).append(true).open(out).and_then(|mut file| writeln!(file, "{record}"));
        match written {
            Ok(()) => status(204),
            Err(_) => status(500),
        }
    }
}

/// The gate's trail on stderr: how far a frame got, and what each webview sends to localhost.
#[cfg(any(test, feature = "embed-gate"))]
fn log_request(request: &tiny_http::Request) {
    let field = |name: &'static str| request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_owned()).unwrap_or_else(|| "-".into());
    eprintln!(
        "frame: {} {} referer={} origin={} dest={}",
        request.method(),
        request.url(),
        field("Referer"),
        field("Origin"),
        field("Sec-Fetch-Dest")
    );
}

fn header(name: &str, value: &str) -> tiny_http::Header {
    tiny_http::Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("a valid header")
}

fn ok(content_type: &str, body: &str) -> tiny_http::Response<io::Cursor<Vec<u8>>> {
    tiny_http::Response::from_data(body.as_bytes().to_vec())
        .with_header(header("Content-Type", content_type))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
}

fn status(code: u16) -> tiny_http::Response<io::Cursor<Vec<u8>>> {
    tiny_http::Response::from_data(Vec::new()).with_status_code(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};

    struct Reply {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl Reply {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
        }
    }

    /// One raw HTTP/1.1 request to the server, so the path reaches it exactly as written.
    fn send(server: &FrameServer, method: &str, path: &str, body: &str) -> Reply {
        send_to(server, &format!("localhost:{}", server.port()), method, path, body)
    }

    fn send_to(server: &FrameServer, host: &str, method: &str, path: &str, body: &str) -> Reply {
        let mut stream = TcpStream::connect(server.addr).expect("connect");
        write!(stream, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).expect("write");
        let mut raw = String::new();
        stream.read_to_string(&mut raw).expect("read");
        let (head, body) = raw.split_once("\r\n\r\n").expect("a full reply");
        let mut lines = head.lines();
        let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("status");
        let headers = lines.filter_map(|l| l.split_once(':')).map(|(n, v)| (n.trim().to_string(), v.trim().to_string())).collect();
        Reply { status, headers, body: body.to_string() }
    }

    fn get(server: &FrameServer, path: &str) -> Reply {
        send(server, "GET", path, "")
    }

    #[test]
    fn the_frame_server_listens_only_on_loopback() {
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        assert_eq!(server.addr.ip(), Ipv4Addr::LOCALHOST);
        assert_ne!(server.port(), 0);
        assert_eq!(server.url(), format!("http://localhost:{}/yt-frame.html", server.port()));
    }

    #[test]
    fn the_frame_page_has_the_player_csp() {
        let parents = parent_origins(cfg!(windows), tauri::is_dev());
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        let reply = get(&server, "/yt-frame.html");
        assert_eq!(reply.status, 200);
        let csp = reply.header("Content-Security-Policy").expect("a CSP");
        assert_eq!(
            csp,
            format!(
                "default-src 'none'; script-src 'self' https://www.youtube.com; frame-src https://www.youtube.com; style-src 'unsafe-inline'; frame-ancestors {}",
                parents.join(" ")
            )
        );
        assert_eq!(csp, frame_csp(FrameApi::YouTube, &parents));
        assert_eq!(reply.header("Referrer-Policy"), Some("strict-origin-when-cross-origin"));
        // The page says the same, and names its parents for the frame script (no inline script).
        assert!(reply.body.contains(r#"<meta name="referrer" content="strict-origin-when-cross-origin">"#));
        assert!(reply.body.contains(&format!(r#"data-parent-origins="{}""#, parents.join(" "))));
        assert!(reply.body.contains(r#"<script src="/yt-frame.js"></script>"#));
        assert!(reply.body.contains(r#"<script src="https://www.youtube.com/iframe_api"></script>"#));
        assert!(!reply.body.contains("<script>"));
        assert_eq!(get(&server, "/yt-frame.js").status, 200);
    }

    #[test]
    fn parent_origins_follow_the_platform() {
        assert_eq!(parent_origins(true, false), ["http://tauri.localhost"]);
        assert_eq!(parent_origins(true, true), ["http://tauri.localhost", "http://localhost:5173"]);
        assert_eq!(parent_origins(false, false), ["tauri://localhost"]);
        assert_eq!(parent_origins(false, true), ["tauri://localhost", "http://localhost:5173"]);
    }

    #[test]
    fn the_dev_origin_is_the_dev_url_of_the_app() {
        let conf: serde_json::Value = serde_json::from_str(include_str!("../../tauri.conf.json")).expect("tauri.conf.json");
        let dev_url = conf["build"]["devUrl"].as_str().expect("devUrl");
        assert_eq!(parent_origins(false, true)[1], dev_url.trim_end_matches('/'));
    }

    #[test]
    fn only_the_gate_may_connect() {
        let parents = parent_origins(false, false);
        assert!(frame_csp(FrameApi::Gate, &parents).contains("; connect-src 'self';"));
        assert!(!frame_csp(FrameApi::YouTube, &parents).contains("connect-src"));
        #[cfg(feature = "control")]
        assert!(!frame_csp(FrameApi::Fake, &parents).contains("connect-src"));
    }

    #[test]
    fn the_frame_server_serves_only_its_routes() {
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        for path in ["/", "/../Cargo.toml", "/yt-fake.js", "/gate.js", "/gate-videos.json", "/yt-frame.html/"] {
            assert_eq!(get(&server, path).status, 404, "GET {path}");
        }
        assert_eq!(send(&server, "POST", "/gate-record", r#"{"kind":"boot"}"#).status, 404);
        assert_eq!(send(&server, "POST", "/yt-frame.html", "").status, 404);
    }

    #[test]
    fn the_frame_server_answers_only_its_own_host() {
        // DNS rebinding: a page from another name that resolves to 127.0.0.1 sends its own Host.
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        let port = server.port();
        for host in [format!("localhost:{port}"), format!("127.0.0.1:{port}"), format!("LOCALHOST:{port}")] {
            assert_eq!(send_to(&server, &host, "GET", "/yt-frame.html", "").status, 200, "Host: {host}");
        }
        for host in ["evil.example".to_string(), format!("evil.example:{port}"), "localhost".to_string(), format!("localhost:{}", port.wrapping_add(1)), format!("[::1]:{port}")] {
            let reply = send_to(&server, &host, "GET", "/yt-frame.html", "");
            assert_eq!(reply.status, 421, "Host: {host}");
            assert!(reply.body.is_empty() && reply.header("Content-Security-Policy").is_none());
        }
    }

    /// The identity probe of the real-YouTube e2e (plan 5, Task 8) is test instrumentation: only the
    /// control build's page loads it and only its server serves it.
    #[test]
    fn only_the_control_build_has_the_identity_probe() {
        let parents = parent_origins(false, false);
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        let page = get(&server, "/yt-frame.html").body;
        let probe = get(&server, "/yt-identity.js");
        if cfg!(feature = "control") {
            assert!(page.contains("<script src=\"/yt-frame.js\"></script>\n<script src=\"/yt-identity.js\"></script>\n<script src=\"https://www.youtube.com/iframe_api\"></script>"), "{page}");
            assert_eq!(probe.status, 200);
            assert!(probe.body.contains("linea-identity-probe"));
        } else {
            assert!(!page.contains("yt-identity") && !frame_html(FrameApi::YouTube, &parents).contains("yt-identity"), "{page}");
            assert_eq!(probe.status, 404);
        }
    }

    /// The Premium e2e's echo: only a control build's page frames it, with its origin in `frame-src`,
    /// and only once asked; the release page never has it.
    #[test]
    fn only_the_control_build_frames_the_cookie_echo() {
        let server = FrameServer::start(FrameApi::YouTube).expect("start");
        let before = get(&server, "/yt-frame.html");
        assert!(!before.body.contains("linea-echo"));
        #[cfg(feature = "control")]
        {
            server.set_echo(Some(tauri::Url::parse("http://127.0.0.1:47915/echo?a=1&b=2").unwrap()));
            let after = get(&server, "/yt-frame.html");
            assert!(after.body.contains(r#"<iframe id="linea-echo" title="echo" src="http://127.0.0.1:47915/echo?a=1&amp;b=2""#), "{}", after.body);
            assert!(after.body.contains("</iframe>\n</body>\n</html>"), "the echo goes last in the body");
            let csp = after.header("Content-Security-Policy").unwrap();
            assert!(csp.contains("frame-src https://www.youtube.com http://127.0.0.1:47915; style-src"), "{csp}");
            server.set_echo(None);
            assert_eq!(get(&server, "/yt-frame.html").body, before.body);
        }
    }

    #[test]
    fn the_gate_knows_how_many_videos_it_plays() {
        assert_eq!(gate_video_count(), 32);
    }

    #[cfg(feature = "control")]
    #[test]
    fn the_fake_frame_loads_only_local_scripts() {
        let parents = parent_origins(false, false);
        let csp = frame_csp(FrameApi::Fake, &parents);
        assert!(csp.contains("script-src 'self';") && csp.contains("frame-src 'self';"));
        let page = frame_html(FrameApi::Fake, &parents);
        assert!(page.contains(r#"<script src="/yt-fake.js"></script>"#) && !page.contains("youtube.com"));
        let server = FrameServer::start(FrameApi::Fake).expect("start");
        assert!(server.is_fake());
        let fake = get(&server, "/yt-fake.js");
        assert_eq!(fake.status, 200);
        // The catalog comes in front of the fake: the page cannot fetch it (no `connect-src`).
        assert!(fake.body.starts_with("window.lineaFakeCatalog = ["), "{}", &fake.body[..80.min(fake.body.len())]);
        assert!(fake.body.contains("\"lineaplay01\"") && fake.body.contains("window.YT = { Player"));
        assert_eq!(send(&server, "POST", "/gate-record", "{}").status, 404);
    }

    #[test]
    fn the_gate_records_one_json_line_per_post() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("gate.jsonl");
        let server = FrameServer::serve(FrameApi::Gate, parent_origins(false, false), Some(out.clone())).expect("start");
        assert!(get(&server, "/yt-frame.html").body.contains(r#"<script src="/gate.js"></script>"#));
        assert_eq!(get(&server, "/gate.js").status, 200);
        let videos: serde_json::Value = serde_json::from_str(&get(&server, "/gate-videos.json").body).expect("json");
        assert_eq!(videos.as_array().map(Vec::len), Some(32));
        assert_eq!(send(&server, "POST", "/gate-record", "{\"kind\": \"boot\",\n \"n\": 1}").status, 204);
        assert_eq!(send(&server, "POST", "/gate-record", "not json").status, 400);
        assert_eq!(send(&server, "POST", "/gate-record", r#"{"kind":"done"}"#).status, 204);
        let lines: Vec<serde_json::Value> =
            std::fs::read_to_string(&out).expect("out").lines().map(|l| serde_json::from_str(l).expect("one JSON value per line")).collect();
        assert_eq!(lines, [serde_json::json!({"kind": "boot", "n": 1}), serde_json::json!({"kind": "done"})]);
    }
}
