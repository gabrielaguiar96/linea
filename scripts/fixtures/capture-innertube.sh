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

videos="$(search "Olivia Rodrigo the cure" | jq -c "$trim")"
live="$(search "lofi hip hop radio" | jq -c "$trim
  | [.. | .videoRenderer? | select(. != null and .lengthText == null)][0]
  | if . == null then error(\"no live stream found\") else {videoRenderer: .} end")"
# The first 6 videos and the first non-video renderer of the first section, then the live stream.
echo "$videos" | jq --argjson live "$live" '
  .contents.twoColumnSearchResultsRenderer.primaryContents.sectionListRenderer.contents[0].itemSectionRenderer.contents |=
    ([.[] | select(.videoRenderer)][:6] + [.[] | select(.videoRenderer | not)][:1] + [$live])' \
  > "$dir/innertube-search.json"
search "zqxjv wpfkq lrmbt hgzvy" | jq "$trim" > "$dir/innertube-empty.json"
echo "wrote $dir/innertube-search.json and innertube-empty.json (client $version)"
