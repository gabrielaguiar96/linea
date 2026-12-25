#!/bin/sh
# Records the shape of real YouTube Music answers about a video's lyrics, as the fixtures of linea-core's
# lyrics/ytm.rs. Signed out, with no cookie. No song's words are kept: the text and the ids are replaced by invented
# ones, and only what the parser reads is left. Run it from a residential IP. Needs curl and jq.
#   ytm-next.json       `next` for a video that has lyrics
#   ytm-no-lyrics.json  `next` for a video that is no song: the tab is there, and leads nowhere
#   ytm-browse.json     the page of the lyrics of the first
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/crates/linea-core/src/lyrics/fixtures"
version="$(sed -n 's/^pub const YOUTUBE_MUSIC_CLIENT_VERSION: &str = "\(.*\)";$/\1/p' "$root/crates/linea-core/src/youtube/music.rs")"
[ -n "$version" ] || { echo "YOUTUBE_MUSIC_CLIENT_VERSION not found in music.rs" >&2; exit 1; }
song="OA2YUsJyQI0"
no_song="jNQXAC9IVRw"

call() { # call <endpoint> <body fields as JSON>: the raw answer on stdout
  jq -n --arg v "$version" --argjson f "$2" '{context: {client: {clientName: "WEB_REMIX", clientVersion: $v, hl: "en"}}} + $f' |
    curl -sS --fail --max-time 10 -H 'Content-Type: application/json' -H 'Origin: https://music.youtube.com' --data @- \
      "https://music.youtube.com/youtubei/v1/$1?prettyPrint=false"
}

trim_next='
def tab: {title} + (if .unselectable then {unselectable} else {} end)
  + (if .endpoint.browseEndpoint then {endpoint: {browseEndpoint: {browseId: (.endpoint.browseEndpoint.browseId | sub("^(?<kind>MP[A-Z]+t(_yv)?_).*"; "\(.kind)\($id)")),
      browseEndpointContextSupportedConfigs: .endpoint.browseEndpoint.browseEndpointContextSupportedConfigs}}} else {} end);
{contents: {singleColumnMusicWatchNextResultsRenderer: {tabbedRenderer: {watchNextTabbedResultsRenderer: {tabs:
  [.contents.singleColumnMusicWatchNextResultsRenderer.tabbedRenderer.watchNextTabbedResultsRenderer.tabs[] | {tabRenderer: (.tabRenderer | tab)}]}}}}}'
trim_browse='
{contents: {sectionListRenderer: {contents: [.contents.sectionListRenderer.contents[] | if .musicDescriptionShelfRenderer then
  {musicDescriptionShelfRenderer: (.musicDescriptionShelfRenderer | {
    description: {runs: [.description.runs[0] | {text: "invented line one\ninvented line two\n\ninvented line three\ninvented line four"}]},
    maxCollapsedLines, maxExpandedLines, footer: {runs: [.footer.runs[]? | {text}]}})}
  else {(keys[0]): {}} end]}}}'

next="$(call next "{\"videoId\": \"$song\"}")"
page="$(printf '%s' "$next" | jq -r '[.. | .browseEndpoint? | select(.browseEndpointContextSupportedConfigs.browseEndpointContextMusicConfig.pageType? == "MUSIC_PAGE_TYPE_TRACK_LYRICS") | .browseId][0]')"
printf '%s' "$next" | jq --arg id lineaTest01 "$trim_next" > "$dir/ytm-next.json"
call next "{\"videoId\": \"$no_song\"}" | jq --arg id lineaTest02 "$trim_next" > "$dir/ytm-no-lyrics.json"
call browse "{\"browseId\": \"$page\"}" | jq "$trim_browse" > "$dir/ytm-browse.json"
