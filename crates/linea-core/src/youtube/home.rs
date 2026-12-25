//! What is on YouTube Music's Home, read from a `browse` answer (`FEmusic_home`).
use std::collections::BTreeMap;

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
    /// them is left out); for a collection, YouTube Music's own line ("Album • Artist"). Empty: the card has none.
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
                // A card with no second line names no artist: the page does, once the song is there.
                channel: Some(self.detail).filter(|artist| !artist.is_empty()),
                duration_ms: None,
                thumbnail_url: self.thumbnail_url,
                unplayable: None,
                pair: None,
                from: ItemSource::Innertube,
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

const SECTIONS: &str = "/contents/singleColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents";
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
        .pointer(SECTIONS)
        .and_then(Value::as_array)
        .ok_or(SearchError::Changed)?;
    let mut shelves = Vec::new();
    let mut unknown = false;
    for section in sections {
        let (title, shelf) = if let Some(shelf) = section.get("musicCarouselShelfRenderer") {
            (text_of(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]), shelf)
        } else if let Some(grid) = section.get("musicGridCarouselShelfViewModel") {
            (content_of(&grid["header"]["sectionHeaderViewModel"]["headline"]), grid)
        } else {
            unknown |= !SKIPPED_SECTIONS.iter().any(|known| section.get(*known).is_some());
            continue;
        };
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

/// One section of a Home answer, as the types YouTube Music names and how many there are of each: what a Home is made of,
/// and what of it is left out, with no title, no name and no id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Section {
    /// Its renderer.
    pub section: String,
    /// `"<renderer> <where it leads> <plays | left-out | unknown>"`.
    pub cards: BTreeMap<String, usize>,
    /// The hosts of the pictures of the cards that play, `refused` where none is taken from.
    pub pictures: BTreeMap<String, usize>,
}

/// The sections of a Home answer, in order.
pub fn sections(answer: &Value) -> Vec<Section> {
    let sections = answer.pointer(SECTIONS).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let count = |of: &mut BTreeMap<String, usize>, what: String| *of.entry(what).or_default() += 1;
    let counted = |section: &Value| {
        let (mut cards, mut pictures) = (BTreeMap::new(), BTreeMap::new());
        let (name, shelf) = first_of(section);
        for card in shelf["contents"].as_array().map(Vec::as_slice).unwrap_or_default() {
            let fate = match item(card) {
                Card::Plays(item) => {
                    if let Some(url) = &item.thumbnail_url {
                        let refused = if crate::artwork::is_allowed(url) { "" } else { " refused" };
                        count(&mut pictures, crate::artwork::host_of(url) + refused);
                    }
                    "plays"
                }
                Card::LeftOut => "left-out",
                Card::Unknown => "unknown",
            };
            count(&mut cards, format!("{} {} {fate}", first_of(card).0, lines(card).and_then(|lines| lines.endpoint).map_or("nowhere".into(), leads)));
        }
        Section { section: name, cards, pictures }
    };
    sections.iter().map(counted).collect()
}

/// The first thing in `node`, and what it is called.
fn first_of(node: &Value) -> (String, &Value) {
    node.as_object().and_then(|node| node.iter().next()).map_or(("nothing".into(), &Value::Null), |(name, value)| (type_name(name), value))
}

/// A name YouTube Music gives a type; what does not look like one is not said.
fn type_name(name: &str) -> String {
    let is_one = name.len() <= 64 && name.bytes().all(|byte| byte.is_ascii_alphabetic() || b"_-".contains(&byte));
    if is_one { name } else { "other" }.into()
}

/// Where a card leads, as a type: a video's, a page's, or the endpoint's own.
fn leads(endpoint: &Value) -> String {
    let named = endpoint.get("watchEndpoint").and_then(video_type).or_else(|| page_type(endpoint));
    named.map_or_else(|| first_of(endpoint).0, type_name)
}

/// What the parser makes of one card, or of where it leads.
enum Card<T> {
    Plays(T),
    /// Known, and nothing Linea plays.
    LeftOut,
    /// In a shape the parser does not know.
    Unknown,
}

/// What there is of a card, whichever its shape.
struct Lines<'a> {
    title: Option<String>,
    detail: &'a Value,
    /// Where a click on it leads.
    endpoint: Option<&'a Value>,
    /// What its play button does.
    plays: &'a Value,
    pictures: &'a Value,
}

/// One card: a picture with two lines (`musicTwoRowItemRenderer`), a song's row (`musicResponsiveListItemRenderer`), whose
/// lines are its first two columns, a picture with its title alone (`lockupViewModel`, the grid's), or a row of several
/// lines (`musicMultiRowListItemRenderer`, a podcast's episode).
fn lines(card: &Value) -> Option<Lines<'_>> {
    if let Some(card) = card.get("musicTwoRowItemRenderer") {
        Some(Lines { title: text_of(&card["title"]), detail: &card["subtitle"], endpoint: card.get("navigationEndpoint"), plays: button_of(&card["thumbnailOverlay"]), pictures: pictures_of(&card["thumbnailRenderer"]) })
    } else if let Some(row) = card.get("musicResponsiveListItemRenderer") {
        let column = |at: usize| &row["flexColumns"][at]["musicResponsiveListItemFlexColumnRenderer"]["text"];
        let endpoint = column(0)["runs"].as_array().and_then(|runs| runs.iter().find_map(|run| run.get("navigationEndpoint")));
        Some(Lines { title: text_of(column(0)), detail: column(1), endpoint, plays: button_of(&row["overlay"]), pictures: pictures_of(&row["thumbnail"]) })
    } else if let Some(row) = card.get("musicMultiRowListItemRenderer") {
        Some(Lines { title: text_of(&row["title"]), detail: &Value::Null, endpoint: row.get("onTap"), plays: button_of(&row["overlay"]), pictures: pictures_of(&row["thumbnail"]) })
    } else if let Some(card) = card.get("lockupViewModel") {
        let picture = &card["contentImage"]["thumbnailViewModel"];
        let over = picture["overlays"].as_array().and_then(|over| over.iter().find_map(|over| over.get("thumbnailHoverOverlayViewModel")));
        let title = content_of(&card["metadata"]["lockupMetadataViewModel"]["title"]);
        Some(Lines { title, detail: &Value::Null, endpoint: on_tap(card), plays: over.and_then(on_tap).unwrap_or(&Value::Null), pictures: &picture["image"]["sources"] })
    } else {
        None
    }
}

fn button_of(overlay: &Value) -> &Value {
    &overlay["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]
}

fn pictures_of(picture: &Value) -> &Value {
    &picture["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
}

/// What a press of a view model asks for.
fn on_tap(model: &Value) -> Option<&Value> {
    model.pointer("/rendererContext/commandContext/onTap/innertubeCommand")
}

/// The text of a view model's field.
fn content_of(field: &Value) -> Option<String> {
    field["content"].as_str().map(str::to_string)
}

fn item(card: &Value) -> Card<HomeItem> {
    let Some(Lines { title, detail, endpoint, plays, pictures }) = lines(card) else { return Card::Unknown };
    let (Some(title), Some(endpoint)) = (title, endpoint) else { return Card::Unknown };
    let opens = match opens(endpoint, plays) {
        Card::Plays(opens) => opens,
        Card::LeftOut => return Card::LeftOut,
        Card::Unknown => return Card::Unknown,
    };
    let detail = match opens {
        Opens::Video { .. } => artists_of(detail),
        Opens::Collection { .. } => text_of(detail).unwrap_or_default(),
    };
    // YouTube Music writes a second line of a no-break space alone, and ends others in one.
    let detail = detail.trim().to_string();
    let thumbnail_url = pictures.as_array().and_then(largest);
    Card::Plays(HomeItem { opens, title, detail, thumbnail_url })
}

/// What a card plays, by where a click on it leads: a video, a list that only plays (a mix with no page of
/// its own), or the page of an album or a playlist, which plays the list its play button (`plays`) does.
fn opens(endpoint: &Value, plays: &Value) -> Card<Opens> {
    if let Some(watch) = endpoint.get("watchEndpoint") {
        return match (watch["videoId"].as_str().filter(|id| !id.is_empty()), video_type(watch)) {
            (Some(id), Some(video_type)) => kind_of(video_type).map_or(Card::LeftOut, |kind| Card::Plays(Opens::Video { video_id: id.to_string(), kind })),
            _ => Card::Unknown,
        };
    }
    let list = if endpoint.get("watchPlaylistEndpoint").is_some() {
        endpoint
    } else {
        match page_type(endpoint) {
            Some(page) if COLLECTION_PAGES.contains(&page) => plays,
            Some(_) => return Card::LeftOut,
            None => return Card::Unknown,
        }
    };
    list_of(list).map_or(Card::Unknown, |id| Card::Plays(Opens::Collection { id: id.to_string() }))
}

/// The list an endpoint plays: by itself, or from a song of it, which is how an account's albums come.
fn list_of(endpoint: &Value) -> Option<&str> {
    let plays = endpoint.get("watchPlaylistEndpoint").or_else(|| endpoint.get("watchEndpoint"))?;
    plays["playlistId"].as_str().filter(|id| !id.is_empty())
}

/// The type of the page an endpoint leads to.
fn page_type(endpoint: &Value) -> Option<&str> {
    endpoint.pointer("/browseEndpoint/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType")?.as_str()
}

/// The artists of a song's or a video's second line: its text before the first dot, after which YouTube
/// Music writes the play count.
fn artists_of(line: &Value) -> String {
    let runs = line["runs"].as_array().map(Vec::as_slice).unwrap_or_default();
    runs.iter().filter_map(|run| run["text"].as_str()).take_while(|text| text.trim() != "•").collect()
}
