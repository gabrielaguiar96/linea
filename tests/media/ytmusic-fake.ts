// A local YouTube Music page that misbehaves like the real one (docs/spikes/ytmusic/results.md): the page's
// webview of a control build opens it instead of music.youtube.com. The player's misbehaviour is in
// ytmusic-fake-page.js; here is what the page is served and answered with, over its own catalog
// (fixtures/ytmusic-catalog.json, written by hand):
// - `/`: the page, its Home drawn in the page's own data and not asked for;
// - `youtubei/v1/browse` (the Home) and `next` (an album, a playlist, a mix, a song's radio), in the wire format
//   linea-core reads, with the noise the real ones carry: tracking, and what they say of the account;
// - signed in, a Home asked for in the page's first seconds gets no answer at all;
// - in the page, a frame of another origin, as the real one has (Google's): it is not the page going anywhere;
// - `/consent` and `/signin`, stand-ins for Google's pages, on another origin (`localhost`, not `127.0.0.1`) as
//   the real ones are. Both come back through a third site, on another port of this one's host (as YouTube's own, which
//   leaves the cookie for all of its sites), and only then to the page. Only who is not signed in is asked for consent.
// What the page made heard is kept, so a test can ask for silence.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { colourPair, coverPng } from "./cover-png";
import { toneWav, waveAnswer } from "./tone-server";
import { pictureAt, thumbnailsOf } from "./youtube-fake";

export interface PageVideo {
  videoId: string;
  title: string;
  channel: string;
  durationS: number;
  /** A song (no clip) or a video, the default. */
  kind?: "song" | "video";
  /** The ads before it and after it, one right after the other. */
  adBeforeS?: number[];
  adAfterS?: number[];
  /** The page asks "are you still there?" and pauses, this far in the song. */
  youThereAtS?: number;
  bad?: "blocked" | "private" | "removed";
  /** This many loads of it end in `ump.spsrejectfailure`. */
  refusals?: number;
  /** It has audio, the page's own: `fixtures/sync-fixture.webm`. */
  sings?: boolean;
  /** It is heard: a tone all along (`fixtures/tone-60.webm`), in the player's own `<video>`. */
  sounds?: boolean;
  /** Its `SourceBuffer`'s, when not "segments": the times are not the song's any more. */
  mode?: "sequence";
  /** It stays unstarted for good. */
  stuck?: boolean;
}

export interface PageList {
  /** The id its play button plays (`Opens::Collection`). */
  id: string;
  kind: "album" | "playlist" | "mix";
  title: string;
  videoIds: string[];
}

export interface PageCatalog {
  videos: PageVideo[];
  lists: PageList[];
  /** What the page itself goes on with; the first is the last song the account heard. */
  pageQueue: string[];
}

export const PAGE_CATALOG: PageCatalog = JSON.parse(readFileSync(join(import.meta.dir, "fixtures/ytmusic-catalog.json"), "utf8"));
/** The account's name, invented: it must never leave the page. */
export const ACCOUNT_NAME = "Pessoa Inventada";

export interface PageOptions {
  signedIn: boolean;
  /** When the account's last song is put over whatever plays (1.6 to 3.7 s measured); `null`: never. */
  restoreAtMs: number | null;
  /** That song plays by itself. */
  restorePlays: boolean;
  /** When the page has its player: the real one takes up to 26 s. */
  playerAtMs: number;
  /** For how long a load stays unstarted on its way, on a computer that is slow or busy (over 0.6 s seen). */
  slowMs: number;
  /** Every document goes for another one, this long after it opens. */
  reloadsAtMs: number | null;
  /** When the Home is on the page. */
  drawsAtMs: number;
  /** Signed in, for how long after the page opens a Home, or a description of songs or of one, that it asks for gets no answer. */
  silentMs: number;
  /** Every video gets YouTube's anti-bot screen. */
  antiBot: boolean;
  /** The id the player goes by in an ad: the song's, as seen before a song, or one of the ad's own. */
  adIds: "song" | "own";
  /** In an ad the player has no answer to say what song it comes with. */
  adsUnnamed: boolean;
  /** The ad before a song comes with no event of the song before it. */
  adAtOnce: boolean;
  /** What the page plays by itself, instead of the catalog's. */
  pageQueue: string[] | null;
  /** The page sends its requests as an address and a stream. */
  streams: boolean;
  /** Gone to twice at once, a place is asked for once (`null`, as measured), or twice, with the first called off or not. */
  rushes: "abort" | "both" | null;
  /** How long each Home asked for takes to be answered; after the last, no time. */
  homeMs: number[];
  /** How long after `onError` the player says what the error is. */
  errorLagMs: number;
  /** A tone really plays from the first load to a stop, so that the system shows the page's session. Only where it may be heard. */
  real: boolean;
  /** The volume each song or ad that comes brings with it, in order; with none left, there is no change. */
  volumes: { volume: number; muted: boolean }[];
}

export const PAGE_DEFAULTS: PageOptions = { signedIn: false, restoreAtMs: 2000, restorePlays: false, playerAtMs: 0, slowMs: 0, reloadsAtMs: null, drawsAtMs: 200, silentMs: 8000, antiBot: false, adIds: "song", adsUnnamed: false, adAtOnce: false, errorLagMs: 0, pageQueue: null, streams: false, rushes: null, homeMs: [], volumes: [], real: false };

/** What was heard: a song, or an ad over it, from when to when (`toMs`: `null` while it goes on). */
export interface Sound {
  videoId: string;
  ad: boolean;
  fromMs: number;
  toMs: number | null;
}

/** `window.ytmusicFake`, which the page's script reads. */
export interface PageData extends PageOptions {
  catalog: PageCatalog;
  accountName: string;
  /** The Home's shelves as the page has them at first. */
  sections: unknown[];
  /** What it asks for the next ones with. */
  nextShelves: string | null;
  /** Every sound is also posted to the server. */
  reports: boolean;
}

const text = (value: string) => ({ runs: [{ text: value }] });
const byId = (videoId: string) => PAGE_CATALOG.videos.find((video) => video.videoId === videoId);
const watchOf = (video: PageVideo) => ({
  watchEndpoint: {
    videoId: video.videoId,
    watchEndpointMusicSupportedConfigs: { watchEndpointMusicConfig: { musicVideoType: video.kind === "song" ? "MUSIC_VIDEO_TYPE_ATV" : "MUSIC_VIDEO_TYPE_OMV" } },
  },
});
const pictureOf = (video: PageVideo, origin: string) => ({ musicThumbnailRenderer: { thumbnail: { thumbnails: thumbnailsOf(video, origin) } } });
const overlayOf = (endpoint: unknown) => ({ musicItemThumbnailOverlayRenderer: { content: { musicPlayButtonRenderer: { playNavigationEndpoint: endpoint } } } });

function videoCard(video: PageVideo, origin: string): unknown {
  return {
    musicTwoRowItemRenderer: {
      title: text(video.title),
      subtitle: text(video.channel),
      navigationEndpoint: watchOf(video),
      thumbnailRenderer: pictureOf(video, origin),
      thumbnailOverlay: overlayOf(watchOf(video)),
    },
  };
}

function songRow(video: PageVideo, origin: string): unknown {
  const column = (value: unknown) => ({ musicResponsiveListItemFlexColumnRenderer: { text: value } });
  return {
    musicResponsiveListItemRenderer: {
      // A row's picture is small, as the real one's: 120 px at most.
      thumbnail: { musicThumbnailRenderer: { thumbnail: { thumbnails: thumbnailsOf(video, origin).filter(({ width }) => width <= 120) } } },
      flexColumns: [column({ runs: [{ text: video.title, navigationEndpoint: watchOf(video) }] }), column(text(video.channel))],
      overlay: overlayOf(watchOf(video)),
    },
  };
}

const albumPlays = (list: PageList) => ({ watchEndpoint: { ...watchOf(byId(list.videoIds[0])!).watchEndpoint, playlistId: list.id } });

/** What an account's Home opens with: a grid of cards that have a title alone. `noisy`: as the page gets it. */
function gridSection(origin: string, noisy: boolean): unknown {
  const { videos, lists } = PAGE_CATALOG;
  const onTap = (innertubeCommand: unknown) => ({ commandContext: { onTap: { innertubeCommand }, ...(noisy && { loggingContext: { name: ACCOUNT_NAME } }) } });
  const page = (browseId: string, pageType: string) => ({ browseEndpoint: { browseId, browseEndpointContextSupportedConfigs: { browseEndpointContextMusicConfig: { pageType } } } });
  const card = (title: string, video: PageVideo, to: unknown, plays: unknown) => ({
    lockupViewModel: {
      metadata: { lockupMetadataViewModel: { title: { content: title }, ...(noisy && { byline: { content: ACCOUNT_NAME } }) } },
      contentImage: { thumbnailViewModel: { image: { sources: thumbnailsOf(video, origin) }, overlays: [noisy ? { thumbnailBadgeViewModel: { text: ACCOUNT_NAME } } : {}, { thumbnailHoverOverlayViewModel: { rendererContext: onTap(plays) } }] } },
      rendererContext: onTap(to),
      ...(noisy && { contentType: "LOCKUP_CONTENT_TYPE_SPEED_DIAL" }),
    },
  });
  const songs = videos.filter((video) => video.kind === "song" && video.channel === "Linea E2E" && !video.bad).slice(0, 5);
  const album = lists.find((list) => list.kind === "album")!;
  const contents = [
    ...songs.map((video) => card(video.title, video, watchOf(video), watchOf(video))),
    card(album.title, byId(album.videoIds[0])!, page(`page-of-${album.id}`, "MUSIC_PAGE_TYPE_ALBUM"), albumPlays(album)),
    card("Linea E2E", videos[0], page("UClinea", "MUSIC_PAGE_TYPE_ARTIST"), { watchPlaylistEndpoint: { playlistId: "RDEMlinea" } }),
  ];
  return { musicGridCarouselShelfViewModel: { header: { sectionHeaderViewModel: { headline: { content: GRID_TITLE } } }, contents, ...(noisy && { headerTrailingButton: { buttonViewModel: { title: ACCOUNT_NAME } } }) } };
}
export const GRID_TITLE = "Seleção rápida";
const sectionOf = (shelf: unknown) => ({ musicCarouselShelfRenderer: shelf });
/** The Home's sections, as linea-core reads them. */
export const homeSections = (signedIn: boolean, origin: string): unknown[] => [...(signedIn ? [gridSection(origin, false)] : []), ...homeShelves(signedIn, origin).map(sectionOf)];
const noisySections = (signedIn: boolean, origin: string): unknown[] => [...(signedIn ? [gridSection(origin, true)] : []), ...noisyShelves(signedIn, origin).map(sectionOf)];

function listCard(list: PageList, origin: string): unknown {
  // An account's albums play their list from its first song.
  const plays = list.kind === "album" ? albumPlays(list) : { watchPlaylistEndpoint: { playlistId: list.id } };
  const page = list.kind === "album" ? "MUSIC_PAGE_TYPE_ALBUM" : "MUSIC_PAGE_TYPE_PLAYLIST";
  // A person's playlist has its owner's name under it (`noisyShelves`), which stays in the page.
  const opens = { browseEndpoint: { browseId: `page-of-${list.id}`, browseEndpointContextSupportedConfigs: { browseEndpointContextMusicConfig: { pageType: page } } } };
  return {
    musicTwoRowItemRenderer: {
      title: text(list.title),
      ...(list.kind === "playlist" ? {} : { subtitle: text("Linea E2E") }),
      navigationEndpoint: list.kind === "mix" ? plays : opens,
      thumbnailRenderer: pictureOf(byId(list.videoIds[0])!, origin),
      ...(list.kind === "mix" ? {} : { thumbnailOverlay: overlayOf(plays) }),
    },
  };
}

/** The Home's shelves, as linea-core reads them: `signedIn` has the account's, and more of them. */
export function homeShelves(signedIn: boolean, origin: string): { header: unknown; contents: unknown[] }[] {
  const { videos, lists } = PAGE_CATALOG;
  const shelf = (title: string, contents: unknown[]) => ({ header: { musicCarouselShelfBasicHeaderRenderer: { title: text(title) } }, contents });
  const songs = videos.filter((video) => video.kind === "song" && video.channel === "Linea E2E");
  const clips = videos.filter((video) => video.kind !== "song" && !video.bad && video.channel === "Linea E2E");
  const shelves = [shelf("Músicas para começar", songs.map((video) => songRow(video, origin))), shelf("Vídeos em alta", clips.slice(0, 6).map((video) => videoCard(video, origin)))];
  if (signedIn) shelves.unshift(shelf("Ouça de novo", [...lists.map((list) => listCard(list, origin)), videoCard(videos[0], origin)]));
  return shelves;
}

/** The next parts of the Home, by what the page asks for each with, and what comes after it. */
const MORE_HOME: Record<string, { titles: string[]; next: string | null }> = {
  "token-of-part-2": { titles: ["Mixes para você", "Álbuns", "Vídeos novos"], next: "token-of-part-3" },
  "token-of-part-3": { titles: ["Para relaxar"], next: null },
};
const FIRST_NEXT = "token-of-part-2";
export function moreShelves(token: string, origin: string): { header: unknown; contents: unknown[] }[] {
  const { videos, lists } = PAGE_CATALOG;
  const cards = [...lists.map((list) => listCard(list, origin)), videoCard(videos[0], origin)];
  return MORE_HOME[token].titles.map((title) => ({ header: { musicCarouselShelfBasicHeaderRenderer: { title: text(title) } }, contents: cards }));
}
const nextData = (token: string | null) => (token ? { continuations: [{ nextContinuationData: { continuation: token, clickTrackingParams: "tracking" } }] } : {});

/** The same shelves as the page gets them: with tracking, the account's name and picture in the first header, and
 *  its name again under a playlist of its own. */
function noisyShelves(signedIn: boolean, origin: string, shelves = homeShelves(signedIn, origin)): unknown[] {
  return shelves.map((shelf, index) => {
    const header = (shelf.header as { musicCarouselShelfBasicHeaderRenderer: object }).musicCarouselShelfBasicHeaderRenderer;
    const account = signedIn && index === 0 ? { strapline: text(ACCOUNT_NAME), thumbnail: { musicThumbnailRenderer: { thumbnail: { thumbnails: [{ url: `${origin}/account.png` }] } } } } : {};
    const contents = shelf.contents.map((card) => {
      const two = (card as { musicTwoRowItemRenderer?: { subtitle?: unknown } }).musicTwoRowItemRenderer;
      return two && !two.subtitle ? { musicTwoRowItemRenderer: { ...two, subtitle: { runs: [{ text: ACCOUNT_NAME }, { text: " • " }, { text: "3 músicas" }] } } } : card;
    });
    return { ...shelf, contents, header: { musicCarouselShelfBasicHeaderRenderer: { ...header, ...account, trackingParams: "tracking" } }, trackingParams: "tracking", itemSize: "COLLECTION_STYLE_ITEM_SIZE_MEDIUM" };
  });
}

const contextOf = (signedIn: boolean) => ({
  visitorData: "visitor",
  serviceTrackingParams: [{ service: "GFEEDBACK", params: [{ key: "logged_in", value: signedIn ? "1" : "0" }] }],
});

function homeAnswer(signedIn: boolean, origin: string): unknown {
  const contents = [{ musicTastebuilderShelfRenderer: { primaryText: text("Quais artistas você ouve?") } }, ...noisySections(signedIn, origin)];
  return {
    responseContext: contextOf(signedIn),
    contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: { title: "Início", tabIdentifier: "FEmusic_home", endpoint: { browseEndpoint: { browseId: "FEmusic_home" } }, content: { sectionListRenderer: { contents, ...nextData(FIRST_NEXT), trackingParams: "tracking" } } } }] } },
    header: { accountPhoto: `${origin}/account.png`, name: ACCOUNT_NAME },
  };
}

/** The Home's next part. The real one has a `contents` too, with none of the shelves in it. */
function moreAnswer(token: string, signedIn: boolean, origin: string): unknown {
  const contents = noisyShelves(signedIn, origin, moreShelves(token, origin)).map(sectionOf);
  return {
    responseContext: contextOf(signedIn),
    contents: { singleColumnBrowseResultsRenderer: { tabs: [{ tabRenderer: {} }] } },
    continuationContents: { sectionListContinuation: { contents, ...nextData(MORE_HOME[token].next), trackingParams: "tracking" } },
  };
}

/** The songs of a list, or of the radio of a song (`RDAMVM<id>`: itself, then the rest of the playable ones). */
function songsOf(playlistId: string): string[] | null {
  const list = PAGE_CATALOG.lists.find((l) => l.id === playlistId);
  if (list) return list.videoIds;
  const seed = /^RDAMVM(.+)$/.exec(playlistId)?.[1];
  if (!seed || !byId(seed)) return null;
  return [seed, ...PAGE_CATALOG.videos.filter((v) => !v.bad && !v.stuck && !v.refusals && v.channel === "Linea E2E" && v.videoId !== seed).map((v) => v.videoId)];
}

/** The songs an account's lists give with their clip. */
export const CLIPS: Record<string, string> = { lineasong02: "lineaplong1" };
/** How long a clip's own opening is, before the song begins in it. */
export const CLIP_OPENING_MS = 30_000;

/** The entries of `ids` in a queue, each `from` its list; one with a clip comes with it to an account alone. */
function entriesOf(ids: string[], signedIn: boolean, origin: string, from: { playlistId?: string }): unknown[] {
  const lengthText = (seconds: number) => text(`${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`);
  const panel = (id: string) => {
    const video = byId(id)!;
    const watch = watchOf(video).watchEndpoint;
    return {
      playlistPanelVideoRenderer: {
        videoId: id,
        title: text(video.title),
        shortBylineText: text(video.channel),
        lengthText: lengthText(video.durationS),
        thumbnail: { thumbnails: thumbnailsOf(video, origin) },
        navigationEndpoint: { watchEndpoint: { ...watch, ...from } },
        trackingParams: "tracking",
      },
    };
  };
  const segmentMap = (id: string) => ({
    segment: [{ primaryVideoStartTimeMilliseconds: "0", counterpartVideoStartTimeMilliseconds: String(CLIP_OPENING_MS), durationMilliseconds: String(byId(id)!.durationS * 1_000) }],
  });
  return ids.map((id) => {
    const clip = signedIn ? CLIPS[id] : undefined;
    return clip ? { playlistPanelVideoWrapperRenderer: { primaryRenderer: panel(id), counterpart: [{ counterpartRenderer: panel(clip), segmentMap: segmentMap(id) }] } } : panel(id);
  });
}

/** `next`'s answer for a list; one it does not have is a queue with nothing in it. */
function nextAnswer(playlistId: string, signedIn: boolean, origin: string): unknown {
  const ids = songsOf(playlistId);
  const contents = ids && entriesOf(ids, signedIn, origin, { playlistId });
  const queue = contents ? { content: { playlistPanelRenderer: { title: ACCOUNT_NAME, playlistId, contents, isInfinite: false } } } : {};
  const tabs = [{ tabRenderer: { title: "A seguir", content: { musicQueueRenderer: queue } } }, { tabRenderer: { title: "Letra" } }];
  return {
    responseContext: contextOf(signedIn),
    contents: { singleColumnMusicWatchNextResultsRenderer: { tabbedRenderer: { watchNextTabbedResultsRenderer: { tabs } } } },
    currentVideoEndpoint: {},
  };
}

/** What the account thinks of each video, in YouTube Music's words; of one that is not here, nothing. */
export type Ratings = Map<string, "LIKE" | "DISLIKE">;
const RATES: Record<string, "LIKE" | "DISLIKE" | null> = { like: "LIKE", dislike: "DISLIKE", removelike: null };

/** `next`'s answer for a video alone: itself, and the button of the page's player with its rating. With no account it has the
 *  same words, "INDIFFERENT" (seen in public answers). */
function songAnswer(id: string, signedIn: boolean, origin: string, ratings: Ratings): unknown {
  const contents = [...entriesOf([id], signedIn, origin, {}), { automixPreviewVideoRenderer: {} }];
  const tabs = [{ tabRenderer: { title: "A seguir", content: { musicQueueRenderer: { content: { playlistPanelRenderer: { contents } } } } } }];
  const target = { videoId: id };
  const likeStatus = (signedIn && ratings.get(id)) || "INDIFFERENT";
  const serviceEndpoints = ["LIKE", "DISLIKE", "INDIFFERENT"].map((status) => ({ likeEndpoint: { status, target } }));
  return {
    responseContext: contextOf(signedIn),
    contents: { singleColumnMusicWatchNextResultsRenderer: { tabbedRenderer: { watchNextTabbedResultsRenderer: { tabs } } } },
    currentVideoEndpoint: { watchEndpoint: target },
    playerOverlays: { playerOverlayRenderer: { actions: [{ likeButtonRenderer: { target, likeStatus, trackingParams: "tracking", likesAllowed: true, serviceEndpoints } }] } },
  };
}

/** Of a page opened a moment ago, whether this call of an account's is left with no answer (`silentMs`). */
export const isSilentAtFirst = (path: string, body: { videoId?: unknown }) => /\/(browse|get_queue)$/.test(path) || (path.endsWith("/next") && body?.videoId !== undefined);

/** The body of one InnerTube call: the page's own are compressed. */
export async function innertubeBody(request: Request): Promise<any> {
  const sent = new Uint8Array(await request.arrayBuffer());
  const plain = request.headers.get("content-encoding") === "gzip" ? Bun.gunzipSync(sent) : sent;
  return JSON.parse(new TextDecoder().decode(plain) || "null");
}

/** The answer to one InnerTube call; `null` for one it does not know. `token`: what its address asks to go on with. */
export function innertubeAnswer(path: string, body: { browseId?: unknown; playlistId?: unknown; videoId?: unknown; videoIds?: unknown; target?: { videoId?: unknown } }, signedIn: boolean, origin: string, token: string | null = null, ratings: Ratings = new Map()): unknown {
  if (path === "/youtubei/v1/browse" && token !== null) return token in MORE_HOME ? moreAnswer(token, signedIn, origin) : null;
  if (path === "/youtubei/v1/browse" && body.browseId === "FEmusic_home") return homeAnswer(signedIn, origin);
  if (path === "/youtubei/v1/next" && typeof body.playlistId === "string") return nextAnswer(body.playlistId, signedIn, origin);
  if (path === "/youtubei/v1/next" && typeof body.videoId === "string" && byId(body.videoId)) return songAnswer(body.videoId, signedIn, origin, ratings);
  const rate = /^\/youtubei\/v1\/like\/(\w+)$/.exec(path)?.[1] ?? "";
  const rated = body.target?.videoId;
  if (rate in RATES && typeof rated === "string") {
    if (!signedIn) return { error: { code: 401, status: "UNAUTHENTICATED" } };
    const to = RATES[rate];
    if (to) ratings.set(rated, to);
    else ratings.delete(rated);
    return { responseContext: contextOf(signedIn) };
  }
  if (path === "/youtubei/v1/music/get_queue" && Array.isArray(body.videoIds)) {
    const ids = body.videoIds.filter((id) => byId(id));
    return { responseContext: contextOf(signedIn), queueDatas: entriesOf(ids, signedIn, origin, {}).map((content) => ({ content })) };
  }
  return null;
}

/** What a page opened with `options` is given. */
export function pageData(options: PageOptions, origin: string, reports: boolean): PageData {
  return { ...options, catalog: PAGE_CATALOG, accountName: ACCOUNT_NAME, sections: noisySections(options.signedIn, origin), nextShelves: FIRST_NEXT, reports };
}

/** The page's own settings (`window.ytcfg`), as far as Linea may read them, and one it may not. */
export const pageConfig = (signedIn: boolean): Record<string, unknown> => ({
  LOGGED_IN: signedIn,
  INNERTUBE_CONTEXT: { client: { clientName: "WEB_REMIX", clientVersion: "1.20261213.16.00", hl: "pt", gl: "BR", visitorData: "visitor" }, user: { onBehalfOfUser: "account-id" } },
});

/** The song that sings, cut as the page is given it: its start, and then a cluster (10 s) at a time. */
export const SONG_PIECES: Uint8Array<ArrayBuffer>[] = (() => {
  const file = readFileSync(join(import.meta.dir, "fixtures/sync-fixture.webm"));
  const cuts = [0];
  for (let at = file.indexOf("1f43b675", 0, "hex"); at >= 0; at = file.indexOf("1f43b675", at + 1, "hex")) cuts.push(at);
  return cuts.map((from, n) => new Uint8Array(file.subarray(from, cuts[n + 1])));
})();

/** The song that `sounds` (scripts/fixtures/make-tone-webm.sh). */
const TONE = readFileSync(join(import.meta.dir, "fixtures/tone-60.webm"));
const SCRIPT = readFileSync(join(import.meta.dir, "ytmusic-fake-page.js"), "utf8");
const html = (body: string) => new Response(`<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><title>YouTube Music</title></head><body>${body}</body></html>`, { headers: { "Content-Type": "text/html; charset=utf-8" } });
/** JSON inside a script of the page. */
const inScript = (value: unknown) => JSON.stringify(value).replaceAll("<", "\\u003c");

const STYLE = `
  body { margin: 0; background: #030303; color: #fff; font: 14px sans-serif; }
  ytmusic-browse-response, ytmusic-section-list-renderer { display: block; }
  ytmusic-carousel-shelf-renderer { display: block; height: 250px; }
  .player-page { transform: translateY(10px); }
  ytmusic-player { display: flex; }
  ytmusic-player[playback-mode="ATV_PREFERRED"] #song-video { display: none; }
  #movie_player { position: relative; width: 640px; height: 360px; background: #000; }
  #movie_player video { width: 100%; height: 100%; background: #2a6; }
  .ytp-chrome-bottom, .ytp-ad-skip-button { position: absolute; bottom: 8px; }
  .ytp-ad-skip-button { display: none; right: 8px; }
  .ad-showing .ytp-ad-skip-button { display: block; }`;

/** As tall as Google's, more than its place in the sheet, with the keyboard in the field as it loads. `bornWidth`: the width it had before it was seen. */
const SIGN_IN = `<script>window.bornWidth = innerWidth</script><h1>Fazer login</h1><p style="height:140px">Use sua conta</p><form method="post" action="/signin"><input name="who" autofocus style="height:54px"><div style="height:260px"></div><button>Avançar</button></form>`;

/** Where nothing listens. A port browsers refuse, as 1, would be no load at all. */
export const NOBODY = "http://127.0.0.1:17919/";

/** Neither Google's nor YouTube's, and nothing answers there (`YtmusicFake.company` is one that does). */
export const ELSEWHERE = "http://example.invalid/";

/** YouTube's question: a yes and a no lead to the same place. */
const CONSENT = `<h1>Antes de continuar</h1><p style="height:140px">O YouTube usa cookies</p><form method="post" action="/consent"><button name="answer" value="no">Rejeitar tudo</button><button name="answer" value="yes">Aceitar tudo</button></form>`;

/** The cookie each of Google's pages comes back with. */
const COOKIES = { consent: "fake-consent=1", signin: "fake-account=1" };

export interface YtmusicFake {
  url: string;
  /** What the next page to open is like; `signedIn` is the cookie's, not this. `signInLost`, `consentLost`: they leave no cookie.
   *  `documentMs`, `listMs`, `signInMs`: how long the page's document, the songs of a list, and Google's page take to be
   *  answered. `signInGone`: Google's page is somewhere nothing answers. `signInRefuses`: it comes as a 403. `signInFrame`: it has a frame of another site (`ELSEWHERE`). `noMore`: the Home's next part never is.
   *  `rateMs`: how long a change of a rating takes to be answered. `rateRefused`: it is not made, and the answer says so. */
  options: Omit<PageOptions, "signedIn"> & { needsConsent: boolean; consentLost: boolean; signInLost: boolean; documentMs: number; listMs: number; signInMs: number; signInGone: boolean; signInRefuses: boolean; signInFrame: boolean; noMore: boolean; rateMs: number; rateRefused: boolean };
  /** Every sound the page made, in order. */
  sounds: () => Sound[];
  /** The InnerTube calls so far: the endpoint, what it named, and whether it came with the account. */
  calls: () => { endpoint: string; id: string; signedIn: boolean }[];
  /** How many calls of the page that is there were left with no answer (`silentMs`): each keeps a connection. */
  unanswered: () => number;
  /** What the account thinks of each video, as YouTube Music has it. */
  ratings: Ratings;
  /** The account's session ends: the next page to open is signed out. */
  expire: () => void;
  /** The network goes, or comes back: media, and the page itself. What it says it sounded still arrives. */
  cut: (down: boolean) => void;
  /** How many times the page was opened. */
  openings: () => number;
  /** What was answered to the question of consent, in order. */
  answered: () => string[];
  /** The page of a site that is neither Google's nor YouTube's, and answers; and how many times it was asked for. */
  company: string;
  companySeen: () => number;
  stop: () => void;
}

/** `pictures`: where the thumbnails come from, when the app only takes them from there; else from this page. */
export function startYtmusicFake(port: number, given: Partial<YtmusicFake["options"]> = {}, pictures: string | null = null): YtmusicFake {
  const { signedIn: _, ...defaults } = PAGE_DEFAULTS;
  const options = { ...defaults, needsConsent: false, consentLost: false, signInLost: false, documentMs: 0, listMs: 0, signInMs: 0, signInGone: false, signInRefuses: false, signInFrame: false, noMore: false, rateMs: 0, rateRefused: false, ...given };
  const ratings: Ratings = new Map();
  /** What the page said it made heard, and when: by its own clock, since the browser may hold a request for seconds. */
  const said: { now: { videoId: string; ad: boolean } | null; atMs: number; nth: number }[] = [];
  const sounds = (): Sound[] => {
    const inOrder = [...said].sort((a, b) => a.atMs - b.atMs || a.nth - b.nth);
    return inOrder.flatMap(({ now, atMs }, i) => (now ? [{ ...now, fromMs: atMs, toMs: inOrder[i + 1]?.atMs ?? null }] : []));
  };
  const calls: ReturnType<YtmusicFake["calls"]> = [];
  let openedAt = 0;
  let unanswered = 0;
  let homeMs: number[] = []; // of the page open now
  let expired = false;
  let down = false;
  let openings = 0;
  const answered: string[] = [];
  let companySeen = 0;
  const tone = toneWav(60);
  /** YouTube's own site, between Google's pages and the page. A cookie is of a host, whatever the port. */
  const between: Bun.Server<undefined> = Bun.serve({
    port: 0,
    hostname: "127.0.0.1",
    fetch: (req) => {
      const from = new URL(req.url).pathname === "/consent" ? "consent" : "signin";
      const lost = from === "consent" ? options.consentLost : options.signInLost;
      if (from === "signin" && !lost) expired = false;
      return new Response(null, { status: 303, headers: { Location: `http://127.0.0.1:${server.port}/`, ...(lost ? {} : { "Set-Cookie": `${COOKIES[from]}; Path=/; Max-Age=86400` }) } });
    },
  });
  const server: Bun.Server<undefined> = Bun.serve({
    port,
    hostname: "127.0.0.1",
    idleTimeout: 60,
    async fetch(req) {
      const url = new URL(req.url);
      const google = `http://localhost:${url.port}`;
      const cookies = (req.headers.get("cookie") ?? "").split("; ");
      const signedIn = !expired && cookies.includes(COOKIES.signin);
      if (req.method === "GET") {
        if (url.pathname === "/fake/stream") return new Response(null, { status: down ? 503 : 204 });
        const piece = /^\/fake\/song\/(\d+)$/.exec(url.pathname);
        if (piece) return SONG_PIECES[Number(piece[1])] ? new Response(SONG_PIECES[Number(piece[1])]) : new Response(null, { status: 404 });
        if (url.pathname === "/fake/tone.webm") return new Response(TONE);
        if (url.pathname === "/tone.wav") return waveAnswer(req, tone);
        if (url.pathname === "/frame") return html("<p>A frame</p>");
        if (url.pathname === "/company") {
          companySeen += 1;
          return html("<h1>A company's sign-in</h1>");
        }
        if (url.pathname === "/consent") return html(CONSENT);
        if (url.pathname === "/signin") {
          await Bun.sleep(options.signInMs);
          if (options.signInGone) return Response.redirect(NOBODY, 303);
          if (options.signInFrame) return html(`${SIGN_IN}<iframe src="${ELSEWHERE}" width="1" height="1"></iframe>`);
          return options.signInRefuses ? new Response(SIGN_IN, { status: 403, headers: { "Content-Type": "text/html; charset=utf-8" } }) : html(SIGN_IN);
        }
        // Where the sign-in may not go, reached through its own site; and a page of it that never is answered.
        if (url.pathname === "/signin/away") return Response.redirect(ELSEWHERE, 303);
        if (url.pathname === "/signin/never") return new Promise<Response>(() => {});
        if (url.pathname === "/" && down) return new Promise<Response>(() => {});
        if (url.pathname === "/") {
          openings += 1;
          await Bun.sleep(options.documentMs);
          if (options.needsConsent && !signedIn && !cookies.includes(COOKIES.consent)) return Response.redirect(`${google}/consent`, 303);
          openedAt = Date.now();
          unanswered = 0;
          said.push({ now: null, atMs: openedAt, nth: Infinity }); // the page before this one is gone, and said no goodbye
          homeMs = [...options.homeMs];
          const data = inScript(pageData({ ...options, signedIn }, pictures ?? url.origin, true));
          return html(`<style>${STYLE}</style><script>window.ytcfg = { get: (key) => (${inScript(pageConfig(signedIn))})[key] }; window.ytmusicFake = ${data};</script><script>${SCRIPT}</script><iframe src="${google}/frame" width="1" height="1"></iframe>`);
        }
        const picture = pictureAt(url.pathname);
        if (!picture || !byId(picture.id)) return new Response("not found", { status: 404 });
        const [top, bottom] = colourPair(picture.id);
        return new Response(coverPng(top, bottom, picture.width, picture.height), { headers: { "Content-Type": "image/png" } });
      }
      const from = url.pathname.slice(1);
      if (from === "consent") answered.push(new URLSearchParams(await req.text()).get("answer") ?? "nothing");
      if (from === "consent" || from === "signin") return Response.redirect(`http://127.0.0.1:${between.port}/${from}`, 303);
      const body = await innertubeBody(req).catch(() => null);
      if (url.pathname === "/fake/sound") {
        if (body !== null) said.push(body); // cut short: its page is going, and the next one says so (above)
        return new Response(null, { status: 204 });
      }
      if (url.pathname.startsWith("/youtubei/v1/like/") && options.rateRefused) {
        await Bun.sleep(options.rateMs);
        return Response.json({ error: { code: 400, status: "FAILED_PRECONDITION" } }, { status: 400 });
      }
      const answer = innertubeAnswer(url.pathname, body ?? {}, signedIn, pictures ?? url.origin, url.searchParams.get("continuation"), ratings);
      if (!answer) return new Response("not found", { status: 404 });
      const endpoint = url.pathname.split("/").at(-1)!;
      calls.push({ endpoint, id: String(url.searchParams.get("continuation") ?? body.browseId ?? body.playlistId ?? body.videoIds ?? body.videoId ?? body.target?.videoId), signedIn });
      if (isSilentAtFirst(url.pathname, body) && signedIn && Date.now() - openedAt < options.silentMs) return (unanswered += 1), new Promise<Response>(() => {});
      if (endpoint === "browse" && options.noMore && url.searchParams.has("continuation")) return new Promise<Response>(() => {});
      if (endpoint === "browse" && !url.searchParams.has("continuation")) await Bun.sleep(homeMs.shift() ?? 0);
      if (url.pathname.startsWith("/youtubei/v1/like/")) await Bun.sleep(options.rateMs);
      if (endpoint === "next" && body.playlistId !== undefined && !String(body.playlistId).startsWith("RDAMVM")) await Bun.sleep(options.listMs);
      return Response.json(answer);
    },
  });
  return { url: `http://127.0.0.1:${server.port}`, options, sounds, calls: () => [...calls], unanswered: () => unanswered, ratings, expire: () => void (expired = true), cut: (to) => void (down = to), openings: () => openings, answered: () => [...answered], company: `http://company.localhost:${server.port}/company`, companySeen: () => companySeen, stop: () => (server.stop(true), between.stop(true)) };
}
