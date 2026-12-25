#!/bin/sh
# Records real answers of YouTube's video search (the WEB client, the audio sync's search), trimmed,
# as the linea-core youtube fixtures. Public video metadata only (id, title, channel, length,
# thumbnails), no lyrics. Run it from a residential IP: YouTube answers datacenter IPs with an
# anti-bot page. Needs curl and jq.
#   videos-search.json  "Olivia Rodrigo the cure": its first 6 videos and the first non-video
#                       renderer of that section (if any) and the other sections as empty objects,
#                       plus the first live stream of "lofi hip hop radio" (no lengthText)
#   videos-empty.json   a query with no results, in the known shape
#   videos-roses.json   the sync's query for the owner's track ("HarryStylesVEVO Harry Styles -
#                       Coming Up Roses (Official Video)", the artist and the title as Chrome reports
#                       them): its first 6 videos
# Names given as arguments (search, empty, roses) capture only those; none, all of them.
# The client version is the one the code sends (YOUTUBE_WEB_CLIENT_VERSION in videos.rs).
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/crates/linea-core/src/youtube/fixtures"
version="$(sed -n 's/^pub const YOUTUBE_WEB_CLIENT_VERSION: &str = "\(.*\)";$/\1/p' "$root/crates/linea-core/src/youtube/videos.rs")"
[ -n "$version" ] || { echo "YOUTUBE_WEB_CLIENT_VERSION not found in videos.rs" >&2; exit 1; }
mkdir -p "$dir"

search() { # search <query>: the raw answer on stdout
  jq -n --arg q "$1" --arg v "$version" \
    '{context: {client: {clientName: "WEB", clientVersion: $v, hl: "pt", gl: "BR"}}, query: $q, params: "EgIQAQ%3D%3D"}' |
    curl -sS --fail --max-time 10 -H 'Content-Type: application/json' --data @- \
      'https://www.youtube.com/youtubei/v1/search?prettyPrint=false'
}

# Keeps the envelope the parser walks and, per video, only the fields it reads. Every other
# renderer stays as an empty object, to show the parser skips it. Tracking ids are dropped.
trim='
def video: {videoId,
  title: {runs: [.title.runs[]? | {text}]},
  ownerText: {runs: [.ownerText.runs[]? | {text}]},
  thumbnail: {thumbnails: [.thumbnail.thumbnails[]? | {url, width, height}]}}
  + (if .lengthText then {lengthText: {simpleText: .lengthText.simpleText}} else {} end);
def item: if .videoRenderer then {videoRenderer: (.videoRenderer | video)} else {(keys[0]): {}} end;
def section: if .itemSectionRenderer
  then {itemSectionRenderer: {contents: [.itemSectionRenderer.contents[] | item]}}
  else {(keys[0]): {}} end;
{contents: {twoColumnSearchResultsRenderer: {primaryContents: {sectionListRenderer: {contents:
  [.contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents[] | section]}}}}}'

fail() { echo "capture-youtube-videos: $*" >&2; exit 1; }
# Everything is written in a temporary folder and moved over the fixtures only when all of it
# worked: a failed capture leaves the committed fixtures as they were.
tmp="$(mktemp -d)"
trap 'find "$tmp" -delete' EXIT

first6='.contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents[0].itemSectionRenderer.contents'

capture_search() {
  search "Olivia Rodrigo the cure" > "$tmp/videos-raw.json" || fail "the search for videos failed"
  search "lofi hip hop radio" > "$tmp/live-raw.json" || fail "the search for a live stream failed"
  jq -c "$trim" "$tmp/videos-raw.json" > "$tmp/videos.json" || fail "the videos answer is not in the known shape"
  jq -e '[.. | .videoRenderer? | select(. != null)] | length > 0' "$tmp/videos.json" > /dev/null ||
    fail "the videos answer has no videos"
  jq -c "$trim
    | [.. | .videoRenderer? | select(. != null and .lengthText == null)][0]
    | if . == null then error(\"no live stream found\") else {videoRenderer: .} end" \
    "$tmp/live-raw.json" > "$tmp/live.json" || fail "no live stream in the answer"
  # The first 6 videos and the first non-video renderer of the first section, then the live stream.
  jq --slurpfile live "$tmp/live.json" "$first6 |=
      ([.[] | select(.videoRenderer)][:6] + [.[] | select(.videoRenderer | not)][:1] + \$live)" \
    "$tmp/videos.json" > "$tmp/videos-search.json" || fail "could not assemble videos-search.json"
}

capture_empty() {
  search "zqxjv wpfkq lrmbt hgzvy" > "$tmp/empty-raw.json" || fail "the search with no results failed"
  jq "$trim" "$tmp/empty-raw.json" > "$tmp/videos-empty.json" || fail "the empty answer is not in the known shape"
  jq -e '.contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents | length > 0' \
    "$tmp/videos-empty.json" > /dev/null || fail "the empty answer has no sections"
}

capture_roses() {
  search "HarryStylesVEVO Harry Styles - Coming Up Roses (Official Video)" > "$tmp/roses-raw.json" || fail "the search for the owner's track failed"
  jq -c "$trim | $first6 |= [.[] | select(.videoRenderer)][:6]" "$tmp/roses-raw.json" > "$tmp/videos-roses.json" ||
    fail "the owner's track answer is not in the known shape"
  jq -e '[.. | .videoRenderer? | select(. != null)] | length > 0' "$tmp/videos-roses.json" > /dev/null ||
    fail "the owner's track answer has no videos"
}

names="${*:-search empty roses}"
for name in $names; do
  case "$name" in
    search | empty | roses) "capture_$name" ;;
    *) fail "unknown capture $name" ;;
  esac
done
for name in $names; do
  mv "$tmp/videos-$name.json" "$dir/videos-$name.json"
  echo "wrote $dir/videos-$name.json (client $version)"
done
