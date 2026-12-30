//! What the window says of a new version, on its Home: only what may otherwise never go in. The tray says it too, but on
//! Windows and Linux a tray is easily never opened, and there the end of the session installs nothing (`rules`).
use serde::Serialize;

use super::rules::{may_wait_forever, Os};
use super::Status;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Notice {
    /// The package manager's to put in: the button opens its page.
    Available { version: String },
    /// It waits for the app to be quit, which closing the window may not do: the button does.
    Ready { version: String },
}

pub fn notice(os: Os, status: Status) -> Option<Notice> {
    match status {
        Status::Available { version, .. } if os == Os::Linux => Some(Notice::Available { version }),
        Status::Ready { version } if may_wait_forever(os) => Some(Notice::Ready { version }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available() -> Status {
        Status::Available { version: "0.2.0".into(), notes: None, url: "https://x".into() }
    }

    fn ready() -> Status {
        Status::Ready { version: "0.2.0".into() }
    }

    #[test]
    fn one_that_waits_is_said_where_the_end_of_the_session_does_not_put_it_in() {
        for os in [Os::Linux, Os::Windows] {
            assert_eq!(notice(os, ready()), Some(Notice::Ready { version: "0.2.0".into() }), "{os:?}");
        }
        assert_eq!(notice(Os::Mac, ready()), None);
    }

    #[test]
    fn a_version_only_told_is_said_on_linux() {
        assert_eq!(notice(Os::Linux, available()), Some(Notice::Available { version: "0.2.0".into() }));
        assert_eq!((notice(Os::Mac, available()), notice(Os::Windows, available())), (None, None));
    }

    #[test]
    fn nothing_is_said_before_there_is_a_version() {
        for os in [Os::Mac, Os::Linux, Os::Windows] {
            for status in [Status::Idle, Status::Checking, Status::UpToDate, Status::Downloading { version: "0.2.0".into(), percent: Some(3) }] {
                assert_eq!(notice(os, status), None);
            }
        }
    }

    #[test]
    fn the_page_reads_it() {
        assert_eq!(serde_json::to_string(&Notice::Ready { version: "0.2.0".into() }).unwrap(), r#"{"kind":"ready","version":"0.2.0"}"#);
    }
}
