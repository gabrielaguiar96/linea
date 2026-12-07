// Origem: lyric-overlay-plus 10c20deb:spikes/sync-gate/zh.mjs
//! Traditional to Simplified Chinese, character by character, with the OpenCC `TSCharacters.txt`
//! table (Apache-2.0, see THIRD_PARTY.md). The spike converted whole phrases (`tw` to `cn`).

use std::collections::HashMap;
use std::sync::OnceLock;

static TABLE_SOURCE: &str = include_str!("TSCharacters.txt");

fn table() -> &'static HashMap<char, char> {
    static TABLE: OnceLock<HashMap<char, char>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map = HashMap::new();
        for line in TABLE_SOURCE.lines() {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let (Some(key), Some(values)) = (parts.next(), parts.next()) else {
                continue;
            };
            let mut key_chars = key.chars();
            let (Some(from), None) = (key_chars.next(), key_chars.next()) else {
                continue;
            };
            // The first value is the preferred simplified form.
            let Some(to) = values.split(' ').next().and_then(|v| v.chars().next()) else {
                continue;
            };
            map.insert(from, to);
        }
        map
    })
}

pub(crate) fn to_simplified(ch: char) -> char {
    table().get(&ch).copied().unwrap_or(ch)
}
