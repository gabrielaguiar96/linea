//! What the e2e reads on the app's stderr besides its log (`crate::log`).

/// The line a control build writes on stderr when `RunEvent::Exit` runs: the e2e reads it to tell the
/// app's own exit path from an exit elsewhere (`a_sigterm_saves_the_position_and_exits_143`).
pub const EXIT_LINE: &str = "linea: RunEvent::Exit";

/// `RunEvent::Exit` ran: [`EXIT_LINE`], on stderr, whatever the log's filter.
pub fn exit_reached() {
    eprintln!("{EXIT_LINE}");
}
