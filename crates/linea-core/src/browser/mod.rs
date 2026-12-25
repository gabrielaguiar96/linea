//! The browser's extension, as the app sees it: what a YouTube tab reports, and the rule by which that says more of the
//! track the system already shows ([`enrich`]). The extension is never the clock's owner.
mod cell;
mod enrich;
mod key;
mod report;
#[cfg(test)]
mod tests;

pub use cell::{AttachBlocked, BridgeStatus, BrowserCell, BrowserState, Seen, BROWSER_FRESH_MS};
pub use enrich::{enrich, Enriched, EnrichedSource, BROWSER_MAX_SKEW_MS};
pub use key::extension_id_from_key;
pub use report::{validate, BrowserReport, Geometry, Names, Point, Provider, ReportError, Area, REPORT_VERSION};
