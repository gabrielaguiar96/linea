#!/bin/sh
# Records real YouTube Music answers, trimmed, as the linea-core youtube fixtures. Signed out, with no
# cookie: public metadata only (ids, titles, artists, lengths, thumbnails), no lyrics and nothing of the
# visitor (each trim lists what it keeps). Run it from a residential IP: YouTube answers datacenter IPs
# with an anti-bot page. Needs curl and jq.
#   ytm-search-exhibitionism.json  "exhibitionism": an album card, songs, videos, artists, playlists,
#                                  albums, podcast episodes and profiles, in YouTube Music's order
#   ytm-queue-exhibitionism.json   `music/get_queue` for its songs and videos, plus a live stream
#                                  (its length is not a duration)
#   ytm-search-rebecca.json        "Rebecca Black Exhibitionism": a video card first
#   ytm-queue-rebecca.json         `music/get_queue` for its songs and videos
#   ytm-search-corsetry.json       "Rebecca Black Corsetry": the clip of a song YouTube Music gives an account with none
#   ytm-queue-corsetry.json        `music/get_queue` for its songs and videos, with the type of each
#   ytm-home-signed-out.json       `browse` of the Home nobody is signed in to: at most 6 cards per shelf
#   ytm-next-radio.json            `next` for the radio of the song "exhibitionism" finds: its first 8 songs
#   ytm-next-album.json            `next` for the album card "exhibitionism" finds, by its playlist id
# The Home of an account is never captured: `ytm-home-account.json` is written by hand.
# Names given as arguments (exhibitionism, rebecca, corsetry, home, radio, album) capture only those; none, all of them.
# The client version is the one the code sends (YOUTUBE_MUSIC_CLIENT_VERSION in music.rs).
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/crates/linea-core/src/youtube/fixtures"
version="$(sed -n 's/^pub const YOUTUBE_MUSIC_CLIENT_VERSION: &str = "\(.*\)";$/\1/p' "$root/crates/linea-core/src/youtube/music.rs")"
[ -n "$version" ] || { echo "YOUTUBE_MUSIC_CLIENT_VERSION not found in music.rs" >&2; exit 1; }
mkdir -p "$dir"
# A live stream with no end: `get_queue` gives it a length that is not one ("33.778:11:52").
live="jfKfPfyJRdk"

call() { # call <endpoint> <body fields as JSON>: the raw answer on stdout
  jq -n --arg v "$version" --argjson f "$2" '{context: {client: {clientName: "WEB_REMIX", clientVersion: $v, hl: "pt", gl: "BR"}}} + $f' |
    curl -sS --fail --max-time 10 -H 'Content-Type: application/json' -H 'Origin: https://music.youtube.com' --data @- \
      "https://music.youtube.com/youtubei/v1/$1?prettyPrint=false"
}

# Keeps the envelope the parser walks and, per item, the text and the watch endpoint (id and video
# type) of each column. Every other renderer stays as an empty object, to show the parser skips it.
# Tracking ids are dropped.
trim_search='
def watch: if .navigationEndpoint.watchEndpoint then {navigationEndpoint: {watchEndpoint: {videoId: .navigationEndpoint.watchEndpoint.videoId,
  watchEndpointMusicSupportedConfigs: .navigationEndpoint.watchEndpoint.watchEndpointMusicSupportedConfigs}}} else {} end;
def runs: {runs: [.runs[]? | {text} + watch]};
def listitem: {musicResponsiveListItemRenderer: ({
  flexColumns: [.flexColumns[] | {musicResponsiveListItemFlexColumnRenderer: {text: (.musicResponsiveListItemFlexColumnRenderer.text | runs)}}]}
  + (if .playlistItemData then {playlistItemData: {videoId: .playlistItemData.videoId}} else {} end))};
def item: if .musicResponsiveListItemRenderer then (.musicResponsiveListItemRenderer | listitem) else {(keys[0]): {}} end;
def section:
  if .musicCardShelfRenderer then {musicCardShelfRenderer: {title: (.musicCardShelfRenderer.title | runs), subtitle: (.musicCardShelfRenderer.subtitle | runs)}}
  elif .itemSectionRenderer then {itemSectionRenderer: {contents: [.itemSectionRenderer.contents[] | item]}}
  elif .musicShelfRenderer then {musicShelfRenderer: {contents: [.musicShelfRenderer.contents[] | item]}}
  else {(keys[0]): {}} end;
{contents: {tabbedSearchResultsRenderer: {tabs: [{tabRenderer: {content: {sectionListRenderer: {contents:
  [.contents.tabbedSearchResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents[] | section]}}}}]}}}'
# The ids of the songs and videos (what has a video type), in order, card first.
ids='[.. | .watchEndpoint? | select(. != null and .watchEndpointMusicSupportedConfigs.watchEndpointMusicConfig.musicVideoType != null) | .videoId] | reduce .[] as $id ([]; if index([$id]) then . else . + [$id] end)'
trim_queue='
def panel: {videoId, title: {runs: [.title.runs[]? | {text}]}, shortBylineText: {runs: [.shortBylineText.runs[]? | {text}]},
  thumbnail: {thumbnails: [.thumbnail.thumbnails[]? | {url, width, height}]}}
  + (if .lengthText then {lengthText: {runs: [.lengthText.runs[]? | {text}]}} else {} end)
  + {navigationEndpoint: {watchEndpoint: {watchEndpointMusicSupportedConfigs: {watchEndpointMusicConfig:
    {musicVideoType: .navigationEndpoint.watchEndpoint.watchEndpointMusicSupportedConfigs.watchEndpointMusicConfig.musicVideoType}}}}};
{queueDatas: [.queueDatas[] | {content: (.content |
  if .playlistPanelVideoRenderer then {playlistPanelVideoRenderer: (.playlistPanelVideoRenderer | panel)}
  else {playlistPanelVideoWrapperRenderer: {primaryRenderer: {playlistPanelVideoRenderer: (.playlistPanelVideoWrapperRenderer.primaryRenderer.playlistPanelVideoRenderer | panel)}}} end)}]}'

# The Home: per shelf its title and first cards; per card its texts, picture, and what a click and the play
# button open. A shelf or a card of another kind stays as an empty object.
trim_home='
def endpoint: (.watchEndpoint // empty | {watchEndpoint: {videoId, watchEndpointMusicSupportedConfigs: {watchEndpointMusicConfig: {musicVideoType: .watchEndpointMusicSupportedConfigs.watchEndpointMusicConfig.musicVideoType}}}}),
  (.watchPlaylistEndpoint // empty | {watchPlaylistEndpoint: {playlistId}}),
  (.browseEndpoint // empty | {browseEndpoint: {browseId, browseEndpointContextSupportedConfigs: {browseEndpointContextMusicConfig: {pageType: .browseEndpointContextSupportedConfigs.browseEndpointContextMusicConfig.pageType}}}});
def runs: {runs: [.runs[]? | {text} + (if .navigationEndpoint then {navigationEndpoint: (.navigationEndpoint | endpoint)} else {} end)]};
def picture: {musicThumbnailRenderer: {thumbnail: {thumbnails: [.musicThumbnailRenderer.thumbnail.thumbnails[]? | {url, width, height}]}}};
def overlay: {musicItemThumbnailOverlayRenderer: {content: {musicPlayButtonRenderer: {playNavigationEndpoint:
  (.musicItemThumbnailOverlayRenderer.content.musicPlayButtonRenderer.playNavigationEndpoint | endpoint)}}}};
def card:
  if .musicTwoRowItemRenderer then {musicTwoRowItemRenderer: (.musicTwoRowItemRenderer | {title: (.title | runs), subtitle: (.subtitle | runs),
    navigationEndpoint: (.navigationEndpoint | endpoint), thumbnailRenderer: (.thumbnailRenderer | picture)}
    + (if .thumbnailOverlay then {thumbnailOverlay: (.thumbnailOverlay | overlay)} else {} end))}
  elif .musicResponsiveListItemRenderer then {musicResponsiveListItemRenderer: (.musicResponsiveListItemRenderer | {thumbnail: (.thumbnail | picture),
    flexColumns: [.flexColumns[] | {musicResponsiveListItemFlexColumnRenderer: {text: (.musicResponsiveListItemFlexColumnRenderer.text | runs)}}]}
    + (if .overlay then {overlay: (.overlay | overlay)} else {} end))}
  else {(keys[0]): {}} end;
{contents: {singleColumnBrowseResultsRenderer: {tabs: [{tabRenderer: {content: {sectionListRenderer: {contents:
  [.contents.singleColumnBrowseResultsRenderer.tabs[0].tabRenderer.content.sectionListRenderer.contents[] |
    if .musicCarouselShelfRenderer then {musicCarouselShelfRenderer: {
      header: {musicCarouselShelfBasicHeaderRenderer: {title: {runs: [.musicCarouselShelfRenderer.header.musicCarouselShelfBasicHeaderRenderer.title.runs[] | {text}]}}},
      contents: [.musicCarouselShelfRenderer.contents[:6][] | card]}}
    else {(keys[0]): {}} end]}}}}]}}}'
# A `next` answer: the queue it opens, its first $max entries.
trim_next='
def panel: {videoId, title: {runs: [.title.runs[]? | {text}]}, shortBylineText: {runs: [.shortBylineText.runs[]? | {text}]},
  thumbnail: {thumbnails: [.thumbnail.thumbnails[]? | {url, width, height}]},
  navigationEndpoint: {watchEndpoint: {videoId: .navigationEndpoint.watchEndpoint.videoId, watchEndpointMusicSupportedConfigs: {watchEndpointMusicConfig:
    {musicVideoType: .navigationEndpoint.watchEndpoint.watchEndpointMusicSupportedConfigs.watchEndpointMusicConfig.musicVideoType}}}}}
  + (if .lengthText then {lengthText: {runs: [.lengthText.runs[]? | {text}]}} else {} end);
{contents: {singleColumnMusicWatchNextResultsRenderer: {tabbedRenderer: {watchNextTabbedResultsRenderer: {tabs: [{tabRenderer: {content: {musicQueueRenderer: {content: {playlistPanelRenderer: {contents:
  [.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[0].tabRenderer.content.musicQueueRenderer.content.playlistPanelRenderer.contents[:$max][] |
    if .playlistPanelVideoRenderer then {playlistPanelVideoRenderer: (.playlistPanelVideoRenderer | panel)}
    elif .playlistPanelVideoWrapperRenderer then {playlistPanelVideoWrapperRenderer: {primaryRenderer: {playlistPanelVideoRenderer: (.playlistPanelVideoWrapperRenderer.primaryRenderer.playlistPanelVideoRenderer | panel)}}}
    else {(keys[0]): {}} end]}}}}}}]}}}}}'

fail() { echo "capture-youtube-music: $*" >&2; exit 1; }
# Everything is written in a temporary folder and moved over the fixtures only when all of it
# worked: a failed capture leaves the committed fixtures as they were.
tmp="$(mktemp -d)"
trap 'find "$tmp" -delete' EXIT

capture() { # capture <name> <query> [extra id]
  call search "$(jq -n --arg q "$2" '{query: $q}')" > "$tmp/$1-raw.json" || fail "the search \"$2\" failed"
  jq -c "$trim_search" "$tmp/$1-raw.json" > "$tmp/ytm-search-$1.json" || fail "the \"$2\" answer is not in the known shape"
  jq -c "$ids + [\"${3:-}\"] | map(select(. != \"\"))" "$tmp/ytm-search-$1.json" > "$tmp/$1-ids.json"
  jq -e 'length > 0' "$tmp/$1-ids.json" > /dev/null || fail "the \"$2\" answer has no songs nor videos"
  call music/get_queue "$(jq -c '{videoIds: .}' "$tmp/$1-ids.json")" > "$tmp/$1-queue-raw.json" || fail "the queue of \"$2\" failed"
  jq -c "$trim_queue" "$tmp/$1-queue-raw.json" > "$tmp/ytm-queue-$1.json" || fail "the queue of \"$2\" is not in the known shape"
}
home() {
  call browse '{"browseId": "FEmusic_home"}' > "$tmp/home-raw.json" || fail "the Home failed"
  jq -c "$trim_home" "$tmp/home-raw.json" > "$tmp/ytm-home-signed-out.json" || fail "the Home is not in the known shape"
}
next() { # next <name> <body fields as JSON> <entries kept>
  call next "$2" > "$tmp/$1-raw.json" || fail "the $1 failed"
  jq -c --argjson max "$3" "$trim_next" "$tmp/$1-raw.json" > "$tmp/ytm-next-$1.json" || fail "the $1 is not in the known shape"
}
radio() { # the radio of "Exhibitionism", as YouTube Music's own page asks for it
  next radio '{"videoId": "FbuYgl5iMrA", "playlistId": "RDAMVMFbuYgl5iMrA", "isAudioOnly": true, "enablePersistentPlaylistPanel": true}' 8
}
album() { # the album card of the search "exhibitionism", by the playlist its play button plays
  call search '{"query": "exhibitionism"}' > "$tmp/album-search.json" || fail "the search \"exhibitionism\" failed"
  id="$(jq -r '[.. | .musicCardShelfRenderer? | select(. != null) | .buttons[].buttonRenderer.command.watchPlaylistEndpoint.playlistId | select(. != null)][0] // empty' "$tmp/album-search.json")"
  [ -n "$id" ] || fail "the search \"exhibitionism\" has no album card"
  next album "$(jq -n --arg id "$id" '{playlistId: $id}')" 100
}
names="${*:-exhibitionism rebecca corsetry home radio album}"
for name in $names; do
  case "$name" in
    exhibitionism) capture exhibitionism "exhibitionism" "$live" ;;
    rebecca) capture rebecca "Rebecca Black Exhibitionism" ;;
    corsetry) capture corsetry "Rebecca Black Corsetry" ;;
    home | radio | album) "$name" ;;
    *) fail "unknown capture $name" ;;
  esac
done
for file in "$tmp"/ytm-*.json; do
  mv "$file" "$dir/"
  echo "wrote $dir/$(basename "$file") (client $version)"
done
