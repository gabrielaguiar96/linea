//! Diagnostics shim: the old app wrote structured events to its own log; here they go to
//! `tracing` at debug level so transplanted call sites keep their event names.

pub(crate) fn log_event<T: std::fmt::Debug + ?Sized>(event: &str, payload: &T) {
    tracing::debug!(event, ?payload);
}
