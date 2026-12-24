//! What is on YouTube Music's Home, read from a `browse` answer (`FEmusic_home`).
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::player::{ItemSource, QueueItem};

use super::music::{kind_of, video_type};
use super::{largest, text_of, ResultKind, SearchError};

/// One shelf of the Home, under the title YouTube Music gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeShelf {
    pub title: String,
    pub items: Vec<HomeItem>,
}

/// One card of the Home: only what plays in Linea is one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeItem {
    pub opens: Opens,
    pub title: String,
    /// The second line. For a song or a video, its artists alone (the play count YouTube Music writes after
    /// them is left out); for a collection, YouTube Music's own line ("Album • Artist").
    pub detail: String,
    pub thumbnail_url: Option<String>,
}

impl HomeItem {
    /// The song or the video it is, as a queue item (its length is the player's to say); `Err`: it is the list of this id.
    pub fn song(self) -> Result<QueueItem, String> {
        match self.opens {
            Opens::Collection { id } => Err(id),
            Opens::Video { video_id, .. } => Ok(QueueItem {
                video_id,
                title: Some(self.title),
                channel: Some(self.detail),
                duration_ms: None,
                thumbnail_url: self.thumbnail_url,
                unplayable: None,
                from: ItemSource::Innertube,
                artists: Vec::new(),
            }),
        }
    }
}

/// What a card plays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Opens {
    Video { video_id: String, kind: ResultKind },
    /// An album, a playlist or a mix, by the id of the playlist its play button plays (`OLAK5uy_…`, `PL…`,
    /// `RD…`): the one id YouTube Music's `next` answers with the tracks for all three
    /// ([`super::radio::songs`]). Never the id of its page (`MPREb_…`, `VL…`), which `next` answers with nothing.
    Collection { id: String },
}

/// The sections a Home may hold besides shelves, which the parser knows it may skip: the taste picker of
/// the signed-out page.
const SKIPPED_SECTIONS: [&str; 1] = ["musicTastebuilderShelfRenderer"];
/// The pages whose card plays as a list of tracks. Any other page (an artist, a podcast) is left out.
const COLLECTION_PAGES: [&str; 2] = ["MUSIC_PAGE_TYPE_ALBUM", "MUSIC_PAGE_TYPE_PLAYLIST"];

/// The shelves of a Home answer, in order, with only the cards that play in Linea: songs, videos, albums,
/// playlists and mixes. Artists, podcasts and episodes are left out, and so is a shelf left with no card.
/// - No `singleColumnBrowseResultsRenderer` section list: `Changed`.
/// - No card kept, and a section or a card the parser does not know: `Changed`, since a Home in a shape
///   it does not read must not look like an empty one. Otherwise no shelves.
pub fn shelves(answer: &Value) -> Result<Vec<HomeShelf>, SearchError> {
    let sections = answer
        .pointer("/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents")
        .and_then(Value::as_array)
        .ok_or(SearchError::Changed)?;
    let mut shelves = Vec::new();
    let mut unknown = false;
    for section in sections {
        let Some(shelf) = section.get("musicCarouselShelfRenderer") else {
            unknown |= !SKIPPED_SECTIONS.iter().any(|known| section.get(*known).is_some());
            continue;
        };
        let title = text_of(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]);
        let (Some(title), Some(cards)) = (title, shelf["contents"].as_array()) else {
            unknown = true;
            continue;
        };
        let mut items = Vec::new();
        for card in cards {
            match item(card) {
                Card::Plays(item) => items.push(item),
                Card::LeftOut => {}
                Card::Unknown => unknown = true,
            }
        }
        if !items.is_empty() {
            shelves.push(HomeShelf { title, items });
        }
    }
    if shelves.is_empty() && unknown {
        return Err(SearchError::Changed);
    }
    Ok(shelves)
}

/// What the parser makes of one card, or of where it leads.
enum Card<T> {
    Plays(T),
    /// Known, and nothing Linea plays.
    LeftOut,
    /// In a shape the parser does not know.
    Unknown,
}

/// One card: a picture with two lines (`musicTwoRowItemRenderer`), or a song's row
/// (`musicResponsiveListItemRenderer`), whose lines are its first two columns.
fn item(card: &Value) -> Card<HomeItem> {
    let (title, detail, endpoint, overlay, picture) = if let Some(card) = card.get("musicTwoRowItemRenderer") {
        (&card["title"], &card["subtitle"], card.get("navigationEndpoint"), &card["thumbnailOverlay"], &card["thumbnailRenderer"])
    } else if let Some(row) = card.get("musicResponsiveListItemRenderer") {
        let column = |at: usize| &row["flexColumns"][at]["musicResponsiveListItemFlexColumnRenderer"]["text"];
        let endpoint = column(0)["runs"].as_array().and_then(|runs| runs.iter().find_map(|run| run.get("navigationEndpoint")));
        (column(0), column(1), endpoint, &row["overlay"], &row["thumbnail"])
    } else {
        return Card::Unknown;
    };
    let (Some(title), Some(endpoint)) = (text_of(title), endpoint) else { return Card::Unknown };
    let opens = match opens(endpoint, overlay) {
        Card::Plays(opens) => opens,
        Card::LeftOut => return Card::LeftOut,
        Card::Unknown => return Card::Unknown,
    };
    let detail = match opens {
        Opens::Video { .. } => artists_of(detail),
        Opens::Collection { .. } => text_of(detail).unwrap_or_default(),
    };
    let thumbnail_url = picture["musicThumbnailRenderer"]["thumbnail"]["thumbnails"].as_array().and_then(largest);
    Card::Plays(HomeItem { opens, title, detail, thumbnail_url })
}

/// What a card plays, by where a click on it leads: a video, a list that only plays (a mix with no page of
/// its own), or the page of an album or a playlist, which plays what its play button (`overlay`) does.
fn opens(endpoint: &Value, overlay: &Value) -> Card<Opens> {
    if let Some(watch) = endpoint.get("watchEndpoint") {
        return match (watch["videoId"].as_str().filter(|id| !id.is_empty()), video_type(watch)) {
            (Some(id), Some(video_type)) => kind_of(video_type).map_or(Card::LeftOut, |kind| Card::Plays(Opens::Video { video_id: id.to_string(), kind })),
            _ => Card::Unknown,
        };
    }
    let list = if endpoint.get("watchPlaylistEndpoint").is_some() {
        endpoint
    } else {
        match endpoint.pointer("/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType").and_then(Value::as_str) {
            Some(page) if COLLECTION_PAGES.contains(&page) => &overlay["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"],
            Some(_) => return Card::LeftOut,
            None => return Card::Unknown,
        }
    };
    match list["watchPlaylistEndpoint"]["playlistId"].as_str().filter(|id| !id.is_empty()) {
        Some(id) => Card::Plays(Opens::Collection { id: id.to_string() }),
        None => Card::Unknown,
    }
}

/// The artists of a song's or a video's second line: its text before the first dot, after which YouTube
/// Music writes the play count.
fn artists_of(line: &Value) -> String {
    let runs = line["runs"].as_array().map(Vec::as_slice).unwrap_or_default();
    runs.iter().filter_map(|run| run["text"].as_str()).take_while(|text| text.trim() != "•").collect()
}
