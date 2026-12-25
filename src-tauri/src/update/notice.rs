//! What the window says of a new version, on its Home. Only on Linux, and only what nothing else does: elsewhere a version
//! goes in as the person quits, and the tray says the rest.
use serde::Serialize;

use super::rules::Os;
use super::Status;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Notice {
    /// The package manager's to put in: the button opens its page.
    Available { version: String },
    /// It waits for the app to end, and with no tray nothing ends it (closing the window hides it): the button does.
    Ready { version: String },
}

/// `tray`: whether the desktop shows one, asked only when it matters.
pub fn notice(os: Os, status: Status, tray: impl FnOnce() -> bool) -> Option<Notice> {
    match status {
        _ if os != Os::Linux => None,
        Status::Available { version, .. } => Some(Notice::Available { version }),
        Status::Ready { version } if !tray() => Some(Notice::Ready { version }),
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
    fn a_version_only_told_is_said_with_a_tray_or_not() {
        for tray in [true, false] {
            assert_eq!(notice(Os::Linux, available(), || tray), Some(Notice::Available { version: "0.2.0".into() }));
        }
    }

    #[test]
    fn one_that_waits_is_said_only_where_no_tray_can_end_the_app() {
        assert_eq!(notice(Os::Linux, ready(), || false), Some(Notice::Ready { version: "0.2.0".into() }));
        assert_eq!(notice(Os::Linux, ready(), || true), None);
    }

    #[test]
    fn nothing_is_said_on_the_other_systems_nor_before_there_is_a_version() {
        for os in [Os::Mac, Os::Windows] {
            assert_eq!((notice(os, available(), || false), notice(os, ready(), || false)), (None, None));
        }
        for status in [Status::Idle, Status::Checking, Status::UpToDate, Status::Downloading { version: "0.2.0".into(), percent: Some(3) }] {
            assert_eq!(notice(Os::Linux, status, || panic!("asked of the tray")), None);
        }
    }

    #[test]
    fn the_page_reads_it() {
        assert_eq!(serde_json::to_string(&Notice::Ready { version: "0.2.0".into() }).unwrap(), r#"{"kind":"ready","version":"0.2.0"}"#);
    }
}
