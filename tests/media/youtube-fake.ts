// A local YouTube Music over the e2e catalog (fixtures/youtube-catalog.json), in its real wire format
// (WEB_REMIX's, the one crates/linea-core/src/youtube/music.rs parses): a control build started with
// LINEA_INNERTUBE_URL pointing here searches nowhere else.
// - `search` finds the catalog videos whose title contains the query, ignoring case, as songs (an
//   art track, `ATV`) or videos (`OMV`) by the catalog's `kind`; `music/get_queue` describes the ids
//   it is given (title, channel, length), as YouTube Music does.
// - Every search request is counted, so a test can tell the app asked.
// - Thumbnails are left empty: the app would fetch any thumbnail URL from i.ytimg.com, over the network.
import { readFileSync } from "node:fs";
import { join } from "node:path";

export interface CatalogVideo {
  videoId: string;
  title: string;
  channel: string;
  durationS: number;
  /** A song (YouTube Music's art track) or a video, the default. */
  kind?: "song" | "video";
  error?: number;
  adS?: number;
  /** What the player says during the ad: buffering (the default), or "playing" with the content's
   *  time frozen at 0 (the adversarial ad of player.e2e). */
  adState?: "playing";
}

export const CATALOG: CatalogVideo[] = JSON.parse(readFileSync(join(import.meta.dir, "fixtures/youtube-catalog.json"), "utf8"));

const matching = (query: string) => CATALOG.filter((video) => video.title.toLowerCase().includes(query.trim().toLowerCase()));

/** `"0:20"`, as YouTube Music's `lengthText`. */
const lengthText = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

/** A title run that links to the video, with its music video type. */
const watchRun = (video: CatalogVideo) => ({
  text: video.title,
  navigationEndpoint: {
    watchEndpoint: {
      videoId: video.videoId,
      watchEndpointMusicSupportedConfigs: { watchEndpointMusicConfig: { musicVideoType: video.kind === "song" ? "MUSIC_VIDEO_TYPE_ATV" : "MUSIC_VIDEO_TYPE_OMV" } },
    },
  },
});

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

function queueAnswer(ids: string[]): unknown {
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
                thumbnail: { thumbnails: [] },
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
  stop: () => void;
}

export function startYouTubeFake(port: number): YouTubeFake {
  let searches = 0;
  const server = Bun.serve({
    port,
    hostname: "127.0.0.1",
    async fetch(req) {
      const url = new URL(req.url);
      if (req.method !== "POST") return new Response("not found", { status: 404 });
      const body = (await req.json().catch(() => null)) as { query?: unknown; videoIds?: unknown } | null;
      if (url.pathname === "/youtubei/v1/search") {
        searches += 1;
        return Response.json(searchAnswer(typeof body?.query === "string" ? body.query : ""));
      }
      if (url.pathname === "/youtubei/v1/music/get_queue") {
        const ids = Array.isArray(body?.videoIds) ? body.videoIds.filter((id): id is string => typeof id === "string") : [];
        return Response.json(queueAnswer(ids));
      }
      return new Response("not found", { status: 404 });
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, searchHits: () => searches, stop: () => server.stop(true) };
}
