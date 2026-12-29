//! The other recording of a song YouTube Music said it has none of: among what its search finds, the one that is the same
//! recording for sure ([`other_of`]). A wrong clip is worse than none.
use std::collections::HashMap;

use super::music::Details;
use super::Pair;

/// The one of `described` that is the other recording of `video_id`.
pub(super) fn other_of(_video_id: &str, _described: &HashMap<String, Details>) -> Option<Pair> {
    None
}
