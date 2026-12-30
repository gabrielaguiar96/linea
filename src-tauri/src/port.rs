//! The app's servers on ports of this machine, which one app alone can have: the bridge's (`bridge::server`) and, in control
//! builds, the control CLI's. "Restart now" opens the next app with this process still there (on the Mac the two lived 23 ms
//! together, 2026-12-25): each port is left before that, or the next app would go without it for its whole life.
use std::net::TcpListener;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use tiny_http::{Request, Server};

/// More than a server takes to leave its port.
const LEAVES_WITHIN: Duration = Duration::from_secs(1);

/// Serves until it is dropped: its port is free as that returns.
pub struct Serving(Option<Arc<Server>>);

impl Serving {
    /// Each request is answered in its turn, on a thread that does not hold the server: an answer may wait for the main
    /// thread (`attached::refresh` asks it for the window's scale), which is the one that ends the app.
    pub fn new(server: Server, mut answer: impl FnMut(Request) + Send + 'static) -> Self {
        let server = Arc::new(server);
        let listening = server.clone();
        let (asked, requests) = mpsc::channel();
        std::thread::spawn(move || {
            for request in listening.incoming_requests() {
                if asked.send(request).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || requests.into_iter().for_each(&mut answer));
        Self(Some(server))
    }

    /// Its address, as the `Host` of a request names it.
    #[cfg(test)]
    pub fn host(&self) -> String {
        self.0.as_ref().unwrap().server_addr().to_string()
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        let Some(server) = self.0.take() else { return };
        let address = server.server_addr().to_ip();
        server.unblock();
        // The last one to let it go closes it: this, or the thread that listens.
        drop(server);
        let from = Instant::now();
        while address.is_some_and(|address| TcpListener::bind(address).is_err()) {
            if from.elapsed() > LEAVES_WITHIN {
                return tracing::warn!(?address, "a server keeps its port as the app ends");
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The app's, for as long as it runs; `None` from then on.
pub struct Open(Mutex<Option<Vec<Serving>>>);

impl Default for Open {
    fn default() -> Self {
        Self(Mutex::new(Some(Vec::new())))
    }
}

impl Open {
    /// One that comes as the app ends leaves its port at once: the next app may be waiting for it.
    pub fn keep(&self, serving: Serving) {
        if let Some(open) = self.0.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            open.push(serving);
        }
    }

    fn leave(&self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// The app is ending: nobody answers from here on.
pub fn leave_all(app: &AppHandle) {
    if let Some(open) = app.try_state::<Open>() {
        open.leave();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream};

    fn asked(address: SocketAddr) -> TcpStream {
        let mut client = TcpStream::connect(address).unwrap();
        client.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        client
    }

    #[test]
    fn a_dropped_server_has_left_its_port() {
        let serving = Serving::new(Server::http("127.0.0.1:0").unwrap(), |request| drop(request.respond(tiny_http::Response::from_string("here"))));
        let address = serving.host().parse().unwrap();
        // Who asked still holds its connection, as a client that keeps it alive.
        let mut client = asked(address);
        assert!(client.read(&mut [0; 64]).unwrap() > 0);
        assert!(TcpListener::bind(address).is_err(), "it is still there");
        drop(serving);
        assert!(TcpListener::bind(address).is_ok());
    }

    #[test]
    fn a_server_that_comes_as_the_app_ends_keeps_no_port() {
        let open = Open::default();
        let serving = || Serving::new(Server::http("127.0.0.1:0").unwrap(), |_request| ());
        let (first, late) = (serving(), serving());
        let addresses: Vec<SocketAddr> = [&first, &late].map(|serving| serving.host().parse().unwrap()).into();
        open.keep(first);
        assert!(TcpListener::bind(addresses[0]).is_err());
        open.leave();
        open.keep(late);
        for address in addresses {
            assert!(TcpListener::bind(address).is_ok());
        }
    }

    /// The main thread is in the package that goes in, for seconds, and then in the end of the app.
    #[test]
    fn an_answer_that_waits_keeps_no_port() {
        let (tell, told) = mpsc::channel();
        let (_never, main) = mpsc::channel::<()>();
        let serving = Serving::new(Server::http("127.0.0.1:0").unwrap(), move |_request| {
            tell.send(()).unwrap();
            let _ = main.recv();
        });
        let address = serving.host().parse().unwrap();
        let _client = asked(address);
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        drop(serving);
        assert!(TcpListener::bind(address).is_ok());
    }
}
