#!/bin/sh
# Records real InnerTube search answers, trimmed, as the linea-core youtube fixtures. Public video
# metadata only (id, title, channel, length, thumbnails), no lyrics. Run it from a residential IP:
# YouTube answers datacenter IPs with an anti-bot page. Needs curl and jq.
#   innertube-search.json  "Olivia Rodrigo the cure": its first 6 videos and the first non-video
#                          renderer of that section (if any) and the other sections as empty objects,
#                          plus the first live stream of "lofi hip hop radio" (no lengthText)
#   innertube-empty.json   a query with no results, in the known shape
# The client version is the one the code sends (INNERTUBE_CLIENT_VERSION in innertube.rs).
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$root/crates/linea-core/src/youtube/fixtures"
version="$(sed -n 's/^pub const INNERTUBE_CLIENT_VERSION: &str = "\(.*\)";$/\1/p' "$root/crates/linea-core/src/youtube/innertube.rs")"
[ -n "$version" ] || { echo "INNERTUBE_CLIENT_VERSION not found in innertube.rs" >&2; exit 1; }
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

fail() { echo "capture-innertube: $*" >&2; exit 1; }
# Everything is written in a temporary folder and moved over the fixtures only when all of it
# worked: a failed capture leaves the committed fixtures as they were.
tmp="$(mktemp -d)"
trap 'find "$tmp" -delete' EXIT

search "Olivia Rodrigo the cure" > "$tmp/videos-raw.json" || fail "the search for videos failed"
search "lofi hip hop radio" > "$tmp/live-raw.json" || fail "the search for a live stream failed"
search "zqxjv wpfkq lrmbt hgzvy" > "$tmp/empty-raw.json" || fail "the search with no results failed"

jq -c "$trim" "$tmp/videos-raw.json" > "$tmp/videos.json" || fail "the videos answer is not in the known shape"
jq -e '[.. | .videoRenderer? | select(. != null)] | length > 0' "$tmp/videos.json" > /dev/null ||
  fail "the videos answer has no videos"
jq -c "$trim
  | [.. | .videoRenderer? | select(. != null and .lengthText == null)][0]
  | if . == null then error(\"no live stream found\") else {videoRenderer: .} end" \
  "$tmp/live-raw.json" > "$tmp/live.json" || fail "no live stream in the answer"
# The first 6 videos and the first non-video renderer of the first section, then the live stream.
jq --slurpfile live "$tmp/live.json" '
  .contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents[0].itemSectionRenderer.contents |=
    ([.[] | select(.videoRenderer)][:6] + [.[] | select(.videoRenderer | not)][:1] + $live)' \
  "$tmp/videos.json" > "$tmp/innertube-search.json" || fail "could not assemble innertube-search.json"
jq "$trim" "$tmp/empty-raw.json" > "$tmp/innertube-empty.json" || fail "the empty answer is not in the known shape"
jq -e '.contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents | length > 0' \
  "$tmp/innertube-empty.json" > /dev/null || fail "the empty answer has no sections"

mv "$tmp/innertube-search.json" "$dir/innertube-search.json"
mv "$tmp/innertube-empty.json" "$dir/innertube-empty.json"
echo "wrote $dir/innertube-search.json and innertube-empty.json (client $version)"
