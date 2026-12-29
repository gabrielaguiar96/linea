// A local YouTube Music over the e2e catalog (fixtures/youtube-catalog.json), in its real wire format
// (WEB_REMIX's, the one crates/linea-core/src/youtube/music.rs parses): a control build started with
// LINEA_INNERTUBE_URL pointing here searches nowhere else.
// - `search` finds the catalog videos whose title, or channel and title, contains the query, ignoring case, as songs
//   (an art track, `ATV`) or videos (`OMV`) by the catalog's `kind`; `music/get_queue` describes the ids
//   it is given (title, channel, length, type), as YouTube Music does.
// - Every search request is kept, so a test can tell what the app asked.
// - Thumbnails come in YouTube Music's shapes, served from this fake itself (a control build lets the
//   pictures on LINEA_INNERTUBE_URL's origin through its host check, as thumbnails): a song's square
//   art as `yt3.googleusercontent.com` gives it (`/yt3/<id>=w544-h544-l90-rj`, 60 to 544 px square),
//   a video's 16:9 frames as `i.ytimg.com` does (`/vi/<id>/hqdefault.jpg`, `/vi/<id>/hq720.jpg`).
//   Each is a PNG of the size its URL names, in a colour of its own; image requests are counted.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { colourPair, coverPng } from "./cover-png";

export interface CatalogVideo {
  videoId: string;
  title: string;
  channel: string;
  durationS: number;
  /** A song (YouTube Music's art track) or a video, the default. */
  kind?: "song" | "video";
}

export const CATALOG: CatalogVideo[] = JSON.parse(readFileSync(join(import.meta.dir, "fixtures/youtube-catalog.json"), "utf8"));

const matching = (query: string) => CATALOG.filter((video) => `${video.channel} ${video.title}`.toLowerCase().includes(query.trim().toLowerCase()));

/** `"0:20"`, as YouTube Music's `lengthText`. */
const lengthText = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

/** What plays the video, with its music video type. */
const watchOf = (video: CatalogVideo) => ({
  watchEndpoint: {
    videoId: video.videoId,
    watchEndpointMusicSupportedConfigs: { watchEndpointMusicConfig: { musicVideoType: video.kind === "song" ? "MUSIC_VIDEO_TYPE_ATV" : "MUSIC_VIDEO_TYPE_OMV" } },
  },
});
/** A title run that links to the video. */
const watchRun = (video: CatalogVideo) => ({ text: video.title, navigationEndpoint: watchOf(video) });

function searchAnswer(query: string): unknown {
  const videos = matching(query);
  const sections =
    videos.length === 0
      ? [{ itemSectionRenderer: { contents: [{ messageRenderer: { text: { runs: [{ text: "No results found" }] } } }] } }]
      : [
          {
            musicShelfRenderer: {
              contents: videos.map((video) => ({
                musicResponsiveListItemRenderer: {
                  flexColumns: [
                    { musicResponsiveListItemFlexColumnRenderer: { text: { runs: [watchRun(video)] } } },
                    { musicResponsiveListItemFlexColumnRenderer: { text: { runs: [{ text: video.kind === "song" ? "Song" : "Video" }, { text: " • " }, { text: video.channel }] } } },
                  ],
                },
              })),
            },
          },
        ];
  return { contents: { tabbedSearchResultsRenderer: { tabs: [{ tabRenderer: { content: { sectionListRenderer: { contents: sections } } } }] } } };
}

/** YouTube Music's thumbnail sizes: a song's square art, a video's 16:9 frames (`get_queue`'s, measured). */
const SONG_SIZES = [60, 120, 180, 226, 302, 544];
/** The ones a card is asked at besides (`src/player/thumb.ts`), which no answer names. */
const CARD_SIZES = [240, 360];
/** The one the big cover is asked at, which no answer names. */
const COVER_SIZE = 1200;
const VIDEO_FRAMES = { hqdefault: [400, 225], hq720: [800, 450] } as const;

export function thumbnailsOf(video: Pick<CatalogVideo, "videoId" | "kind">, origin: string): { url: string; width: number; height: number }[] {
  if (video.kind === "song") return SONG_SIZES.map((n) => ({ url: `${origin}/yt3/${video.videoId}=w${n}-h${n}-l90-rj`, width: n, height: n }));
  return Object.entries(VIDEO_FRAMES).map(([name, [width, height]]) => ({ url: `${origin}/vi/${video.videoId}/${name}.jpg`, width, height }));
}

/** The picture at `path`, at the size its URL names; `null` for any other path or an unknown id. */
export function pictureAt(path: string): { width: number; height: number; id: string } | null {
  const song = /^\/yt3\/([\w-]+)=w(\d+)-h(\d+)-l90-rj$/.exec(path);
  if (song && [...SONG_SIZES, ...CARD_SIZES, COVER_SIZE].includes(Number(song[2])) && song[2] === song[3]) return { id: song[1], width: Number(song[2]), height: Number(song[3]) };
  const frame = /^\/vi\/([\w-]+)\/(hqdefault|hq720)\.jpg$/.exec(path);
  if (frame) {
    const [width, height] = VIDEO_FRAMES[frame[2] as keyof typeof VIDEO_FRAMES];
    return { id: frame[1], width, height };
  }
  return null;
}

function queueAnswer(ids: string[], origin: string): unknown {
  const queueDatas = ids.flatMap((id) => {
    const video = CATALOG.find((v) => v.videoId === id);
    return video
      ? [
          {
            content: {
              playlistPanelVideoRenderer: {
                videoId: video.videoId,
                title: { runs: [{ text: video.title }] },
                shortBylineText: { runs: [{ text: video.channel }] },
                lengthText: { runs: [{ text: lengthText(video.durationS) }] },
                thumbnail: { thumbnails: thumbnailsOf(video, origin) },
                navigationEndpoint: watchOf(video),
              },
            },
          },
        ]
      : [];
  });
  return { queueDatas };
}

export interface YouTubeFake {
  url: string;
  /** The `search` requests so far (each search also asks `music/get_queue` when it finds something). */
  searchHits: () => number;
  /** What was searched for so far, in order. */
  searched: () => string[];
  /** The paths of the pictures asked for so far. */
  pictureHits: () => string[];
  stop: () => void;
}

/** `next`'s tabs as YouTube Music gives them for a video: the one of the lyrics leads nowhere when it has none. */
function tabsOf(videoId: string, lyrics: boolean): unknown {
  const pageType = "MUSIC_PAGE_TYPE_TRACK_LYRICS";
  const endpoint = { browseEndpoint: { browseId: `MPLYt_${videoId}`, browseEndpointContextSupportedConfigs: { browseEndpointContextMusicConfig: { pageType } } } };
  const tabs = [{ tabRenderer: { title: "Up next" } }, { tabRenderer: { title: "Lyrics", endpoint, ...(lyrics ? {} : { unselectable: true }) } }];
  return { contents: { singleColumnMusicWatchNextResultsRenderer: { tabbedRenderer: { watchNextTabbedResultsRenderer: { tabs } } } } };
}

/** `lyrics`: YouTube Music's own, by the video's id; a video that is not there has none. */
export function startYouTubeFake(port: number, lyrics: Record<string, string> = {}): YouTubeFake {
  const searches: string[] = [];
  const pictures: string[] = [];
  const made = new Map<string, Uint8Array<ArrayBuffer>>();
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(req) {
      const url = new URL(req.url);
      if (req.method === "GET") {
        const picture = pictureAt(url.pathname);
        if (!picture || !CATALOG.some((v) => v.videoId === picture.id)) return new Response("not found", { status: 404 });
        pictures.push(url.pathname);
        const key = `${picture.id} ${picture.width}x${picture.height}`;
        if (!made.has(key)) {
          const [top, bottom] = colourPair(picture.id);
          made.set(key, coverPng(top, bottom, picture.width, picture.height));
        }
        return new Response(made.get(key), { headers: { "Content-Type": "image/png" } });
      }
      if (req.method !== "POST") return new Response("not found", { status: 404 });
      const body = (await req.json().catch(() => null)) as { query?: unknown; videoIds?: unknown; videoId?: unknown; browseId?: unknown } | null;
      if (url.pathname === "/youtubei/v1/search") {
        const query = typeof body?.query === "string" ? body.query : "";
        searches.push(query);
        return Response.json(searchAnswer(query));
      }
      if (url.pathname === "/youtubei/v1/music/get_queue") {
        const ids = Array.isArray(body?.videoIds) ? body.videoIds.filter((id): id is string => typeof id === "string") : [];
        return Response.json(queueAnswer(ids, url.origin));
      }
      if (url.pathname === "/youtubei/v1/next") return Response.json(tabsOf(String(body?.videoId), String(body?.videoId) in lyrics));
      const text = lyrics[String(body?.browseId).replace(/^MPLYt_/, "")];
      if (url.pathname === "/youtubei/v1/browse" && text) {
        const shelf = { musicDescriptionShelfRenderer: { description: { runs: [{ text }] }, footer: { runs: [{ text: "Source: nobody" }] } } };
        return Response.json({ contents: { sectionListRenderer: { contents: [shelf] } } });
      }
      return new Response("not found", { status: 404 });
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, searchHits: () => searches.length, searched: () => [...searches], pictureHits: () => [...pictures], stop: () => server.stop(true) };
}
