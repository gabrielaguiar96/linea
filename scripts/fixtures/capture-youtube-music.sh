#!/bin/sh
# Records real YouTube Music search answers, trimmed, as the linea-core youtube fixtures. Public
# metadata only (ids, titles, artists, lengths, thumbnails), no lyrics. Run it from a residential IP:
# YouTube answers datacenter IPs with an anti-bot page. Needs curl and jq.
#   ytm-search-exhibitionism.json  "exhibitionism": an album card, songs, videos, artists, playlists,
#                                  albums, podcast episodes and profiles, in YouTube Music's order
#   ytm-queue-exhibitionism.json   `music/get_queue` for its songs and videos, plus a live stream
#                                  (its length is not a duration)
#   ytm-search-rebecca.json        "Rebecca Black Exhibitionism": a video card first
#   ytm-queue-rebecca.json         `music/get_queue` for its songs and videos
#   ytm-search-roses.json          the audio sync's query for the owner's track (title "Harry Styles -
#                                  Coming Up Roses (Official Video)" by "HarryStylesVEVO", as
#                                  `equivalent_query` writes it): its official video first
#   ytm-queue-roses.json           `music/get_queue` for its songs and videos
# Names given as arguments (exhibitionism, rebecca, roses) capture only those; none, all of them.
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
  + (if .lengthText then {lengthText: {runs: [.lengthText.runs[]? | {text}]}} else {} end);
{queueDatas: [.queueDatas[] | {content: (.content |
  if .playlistPanelVideoRenderer then {playlistPanelVideoRenderer: (.playlistPanelVideoRenderer | panel)}
  else {playlistPanelVideoWrapperRenderer: {primaryRenderer: {playlistPanelVideoRenderer: (.playlistPanelVideoWrapperRenderer.primaryRenderer.playlistPanelVideoRenderer | panel)}}} end)}]}'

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
names="${*:-exhibitionism rebecca roses}"
for name in $names; do
  case "$name" in
    exhibitionism) capture exhibitionism "exhibitionism" "$live" ;;
    rebecca) capture rebecca "Rebecca Black Exhibitionism" ;;
    roses) capture roses "Harry Styles Coming Up Roses (Official Video)" ;;
    *) fail "unknown capture $name" ;;
  esac
done
for name in $names; do
  for kind in search queue; do mv "$tmp/ytm-$kind-$name.json" "$dir/ytm-$kind-$name.json"; done
  echo "wrote $dir/ytm-{search,queue}-$name.json (client $version)"
done
