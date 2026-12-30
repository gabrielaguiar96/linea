// Where every piece of the playing window is, in each of its forms: one table, one number per measure, and the forms'
// spring takes each number from one form's to the next one's (`morph.ts`). The pieces are the same in all of them
// (`Playing.svelte`): the cover, the title, the artist, the progress, the transport and the lyrics. The sums are each
// screen's own (`columnLayout`, `wideLayout`, `playerLayout`, `dockProgressRect`). Linea's Home is one of the places they go
// to and come from: the song's bar at its foot, which Home draws by itself once they are there.
import { HOME, SONG, WORDS, adBox, songBar } from "../home/home";
import { CAPTION } from "../player/caption";
import { CLIP_COLUMN, columnClip } from "../player/columnClip";
import { type AdRoom, IMMERSIVE, immersiveClip } from "../player/immersive";
import { type PlayerLayout, type Rect, VIDEO_MIN, VIDEO_RADIUS, lyricsAnchor, lyricsAnchorEdge, lyricsText, pillTopOf, playerLayout } from "../player/layout";
import { DOCK, dockBarHeight, dockProgressRect } from "./dock";
import { BOTTOM_BLOCK, COLUMN_BLOCK, ENDS, LYRICS, META_LINE, PILL, PROGRESS, RATE, STRIP_ALERT, TRANSPORT, VOLUME_PILL, WIDE_COVER, bottomBlockHeight, lyricFontPx, rateInk } from "./look";
import type { Measures } from "./morph";
import { type AnchorEdge, COLUMN_ANCHOR, columnLayout, columnLyricsEnd, wideLayout, wideList } from "./playingLayout";
import type { Surface } from "./surface";
import { SYNC_PILL_BAND } from "./syncPill";

/** The surfaces drawn with the same pieces; nothing playing and no lyrics are screens of their own. */
export type PlayingSurface = Extract<Surface, "column" | "wide" | "immersive" | "clipColumn" | "youtube" | "bar" | "home">;
const PLAYING: readonly Surface[] = ["column", "wide", "immersive", "clipColumn", "youtube", "bar"] satisfies PlayingSurface[];
/** Home is a screen of its own too, but for the way there and back. */
export const isPlaying = (surface: Surface): surface is Exclude<PlayingSurface, "home"> => PLAYING.includes(surface);

/** What is drawn: a wide window with no room for its cover draws the column. */
export type Shown = "column" | "wide" | "clip" | "bar" | "home";

/** How a tall form lays its lyrics out, before the way there scales them. */
export interface LyricsLay {
  /** The lyrics' box, with the text's measure (`LYRICS.em`) between its insets. */
  width: number;
  height: number;
  fontPx: number;
  padX: number;
  right: number;
  /** Every row in the middle of the text's box, and not at its start. */
  centred: boolean;
  anchor: number;
  anchorEdge: AnchorEdge;
  end: number;
}

/** `column`: the clip over the lyrics, with the column's own block under them; `over`: the block and the lyrics on the clip. */
export type ClipSides = Pick<PlayerLayout, "video" | "strip" | "stripShape" | "bands"> & { mode: PlayerLayout["mode"] | "column" | "over" };

export interface Placed {
  shown: Shown;
  at: Measures;
  /** The lyrics' list; `null` in the bar and with the lyrics on the clip, which have lines of their own, and at Home. */
  lyrics: LyricsLay | null;
  /** The two lines on the clip, in the list's place: where the current one ends. */
  caption: { base: number } | null;
  /** Where the search and the queue go. */
  room: Rect;
  /** Where an ad goes: the clip's place, or the cover's or the lyrics'. `null` in the bar, which only says there is one. */
  ad: Rect | null;
  /** What is around the clip, and what drags there. */
  player: ClipSides | null;
  /** The bar shows its second row, the end of the current line or the line after it: a bar as low as 54 px has no room for
   *  it over the progress. */
  next: boolean;
  /** The volume's pill, open. */
  pill: Pill;
}

/** `play`: the play and the next. */
export type Covered = "next" | "play" | "queue" | null;
/** How wide the volume's pill opens, and which of its row's buttons it goes over, which leaves meanwhile. */
export interface Pill {
  width: number;
  covers: Covered;
  /** The text of its row leaves too: what would be left of it says nothing. */
  text: boolean;
}
/** The pill in a row that starts with a text, at `start`: over it, never past where it begins. */
export function pillOver(speakerX: number, start: number): Pick<Pill, "width" | "text"> {
  const reach = speakerX + VOLUME_PILL.past;
  // A window under the least one the app asks for, which a tiling desktop gives, has less room than the pill needs.
  const width = Math.max(VOLUME_PILL.least, Math.min(VOLUME_PILL.most, reach - start));
  return { width, text: reach - width - start < VOLUME_PILL.tells };
}

export interface Asked {
  surface: PlayingSurface;
  width: number;
  height: number;
  hasTrack: boolean;
  /** There is an artist, or something said in its place. */
  hasDetail: boolean;
  /** What is said there is an alert (`STRIP_ALERT`). */
  alert: boolean;
  /** The pill's band is kept (there are lines). */
  band: boolean;
  /** The bar shows the current line, not the title; and has something for the row under it. */
  line: boolean;
  next: boolean;
  /** The search or the queue is open. */
  panel: boolean;
  /** An ad plays. */
  ad: boolean;
  /** The room the window has made for it, with the clip in one column: until it has, everything is where it was. */
  adRoom: AdRoom | null;
  /** The clip's width by its height. */
  ratio: number;
  /** Whoever plays has a volume to change. */
  volume: boolean;
  /** The song can be liked and disliked: it is Linea's own, and there is an account. */
  rate: boolean;
  /** The queue's button is there: not in the first opening. */
  queue: boolean;
  /** Home has the song's bar: not while what the window has was left paused before Linea opened. */
  homeSong?: boolean;
}

/** The bar's line and the one under it: their line boxes and the gap between them. */
export const BAR_LINE = { line: 1.2, next: 1.3, gap: 2 } as const;
/** Around a glyph, its button's hit area. */
const HIT = 12;
export const transportWidth = (play: number, skip: number, gap: number) => 2 * skip + play + 2 * gap + HIT;

const cover = (x: number, y: number, width: number, height: number, radius: number, shadow: readonly [number, number, number]): Measures => ({
  coverX: x,
  coverY: y,
  coverW: width,
  coverH: height,
  coverR: radius,
  coverA: 1,
  shadowY: shadow[0],
  shadowBlur: shadow[1],
  shadow: shadow[2],
});
const transport = (x: number, y: number, height: number, size: { play: number; skip: number; gap: number }): Measures => ({
  transportX: x,
  transportY: y,
  transportH: height,
  // The queue's button and the speaker are in its row.
  queueY: y,
  speakerY: y,
  play: size.play,
  skip: size.skip,
  gap: size.gap,
});

/** The queue's button, its box's left edge at `queueX`, and the speaker, its ink's right edge at `speakerX`. */
const ends = (asked: Pick<Asked, "volume" | "queue">, queueX: number, speakerX: number, size: number): Measures => ({
  queueX,
  queueSize: size,
  // The button that takes the lyrics on the clip or under it, beside the queue's.
  captionX: queueX + size + ENDS.apart,
  queue: asked.queue ? 1 : 0,
  speakerX,
  speakerSize: size,
  speaker: asked.volume ? 1 : 0,
});
/** Like and dislike: the ink of the last one ends at `right`, and the middle of both is at `middle`. */
const rateAt = (asked: Pick<Asked, "rate">, right: number, middle: number, size: number, apart: number): Measures => ({
  rateX: right,
  rateY: middle,
  rateSize: size,
  rateApart: apart,
  rate: asked.rate ? 1 : 0,
});
/** What they take of the text beside them: nothing where there are none, and it goes to the end. */
const rateRoom = (asked: Pick<Asked, "rate">, size: number, apart: number) => (asked.rate ? rateInk(size, apart) + RATE.text : 0);
/** From this width the row has the regular transport, and down to the other it goes to the `small` one. */
const ROW_WIDTH = { regular: 236, small: 150 } as const;
/** The least between the transport and a button at an end of its row: a cover smaller still has them past its own sides. */
const ROW_APART = 10;

/** The row of a transport in the middle of a progress `width` wide, with a button at each end: its sizes, and how far from
 *  the middle the ends are. */
export function fittedRow(width: number, scale = 1) {
  const share = Math.min(1, Math.max(0, (width / scale - ROW_WIDTH.small) / (ROW_WIDTH.regular - ROW_WIDTH.small)));
  const { regular, small } = TRANSPORT;
  const between = (least: number, most: number) => (least + (most - least) * share) * scale;
  const [play, skip, gap] = [between(small.play, regular.play), between(small.skip, regular.skip), between(small.gap, regular.gap)];
  const size = between(ENDS.bar, ENDS.tall);
  const half = Math.max(width / 2, play / 2 + gap + skip + ROW_APART * scale + (1 - 2 * ENDS.queueInk) * size);
  const most = half + VOLUME_PILL.past - play / 2 - VOLUME_PILL.apart * scale;
  const pillW = Math.min(VOLUME_PILL.most, Math.max(VOLUME_PILL.least, most));
  const reaches = half + VOLUME_PILL.past - pillW;
  const covers: Covered = pillW > most ? "play" : reaches < play / 2 + gap + skip + VOLUME_PILL.apart / 2 ? "next" : null;
  return { glyphs: { play, skip, gap }, size, half, pill: { width: pillW, covers, text: false } satisfies Pill };
}
/** That row, `middle` on the window's x. */
const rowAt = (asked: Pick<Asked, "volume" | "queue">, middle: number, y: number, height: number, width: number, scale = 1): Measures => {
  const { glyphs, size, half } = fittedRow(width, scale);
  return { ...transport(middle, y, height, glyphs), ...ends(asked, middle - half - ENDS.queueInk * size, middle + half, size) };
};

/** The title, the artist, the progress and the transport one under the other: side by side, and under a clip with room. */
function stacked(asked: Asked, x: number, y: number, width: number, scale: number): Measures {
  const w = WIDE_COVER;
  const b = BOTTOM_BLOCK;
  const artistY = y + (w.titlePx * META_LINE + w.artistGap) * scale;
  const textEnd = artistY + w.artistPx * META_LINE * scale;
  const progressY = artistY + (w.artistPx * META_LINE + w.progressGap) * scale;
  const row = fittedRow(width, scale).size;
  const size = row * RATE.share;
  // Under a small cover, whose transport is closer too, the gap gives way to the title.
  const apart = (RATE.apart - 6 * ((ENDS.tall - row / scale) / (ENDS.tall - ENDS.bar))) * scale;
  const textW = width - rateRoom(asked, size, apart);
  return {
    titleX: x,
    titleY: y,
    titleW: textW,
    titlePx: w.titlePx * scale,
    titleWeight: b.titleWeight,
    artistX: x,
    artistY,
    artistW: textW,
    artistPx: w.artistPx * scale,
    artist: w.artistAlpha,
    ...rateAt(asked, x + width, (y + textEnd) / 2, size, apart),
    progressX: x,
    progressY,
    progressW: width,
    progressH: PROGRESS.height * scale,
    timesPx: PROGRESS.timePx * scale,
    ...rowAt(asked, x + width / 2, progressY + (PROGRESS.height + b.timeGap + b.timeRow + b.transportGap + b.transportRow / 2) * scale, b.transportRow * scale, width, scale),
  };
}

/** The ad's place on the way (to and from the bar's cover too), and how much of the lyrics shows. */
const adAt = ({ x, y, width, height }: Rect, radius: number, lyrics: number): Measures => ({ adX: x, adY: y, adW: width, adH: height, adR: radius, lyrics });

/** The column's ad, in the lyrics' place: 16:9, in the middle; over the search or the queue, which keep the rest: a low
 *  window's ad still takes `least`, or all there is. */
export const AD_OVER_PANEL = { share: 0.45, gap: 8, least: 90 } as const;
export function columnAd(room: Rect, marginX: number, panel: boolean): { ad: Rect; room: Rect } {
  const most = panel ? Math.max(room.height * AD_OVER_PANEL.share, Math.min(room.height, AD_OVER_PANEL.least)) : room.height;
  const width = Math.max(0, Math.min(room.width - 2 * marginX, (most * 16) / 9));
  const height = (width * 9) / 16;
  const ad = { x: room.x + (room.width - width) / 2, y: room.y + (panel ? 0 : (room.height - height) / 2), width, height };
  if (!panel) return { ad, room };
  const top = height + AD_OVER_PANEL.gap;
  return { ad, room: { ...room, y: room.y + top, height: Math.max(0, room.height - top) } };
}

/** What only the clip in one column has: the shades over it, with how far past its picture they go at each side, and its foot that
 *  melts, the two lines of the lyrics on it, their button, and how far down an ad puts the video; and what it has not: a list beside it. */
const PLAIN: Measures = { beside: 0, topShade: 0, footShade: 0, shadeL: 0, shadeT: 0, shadeR: 0, shadeB: 0, melt: 0, caption: 0, captionButton: 0, up: 0 };
/** Whole measures a tall form shares: the bar's line is nowhere, and everything of the window is there. */
const TALL: Measures = { ...PLAIN, bar: 0, home: 0, title: 1, progress: 1, times: 1, transport: 1 };

function lyricsAt(room: Rect, lay: LyricsLay, pillTop: number): Measures {
  const text = room.x + lay.padX;
  return {
    lyricsX: room.x,
    lyricsY: room.y,
    lyricsW: room.width,
    lyricsH: room.height,
    textX: text,
    textPx: lay.fontPx,
    // How wide the text is, and how far each row goes from its start to the middle of it.
    textW: lay.width - lay.padX - lay.right,
    centre: lay.centred ? 1 : 0,
    // Where the current line is, only the lyrics laid out can say (`Playing.svelte`).
    lineY: room.y,
    // The pill is of the list's text, also where the lyrics are elsewhere.
    pillCentre: lay.centred ? 1 : 0,
    pillW: lay.width - lay.padX - lay.right,
    pillX: text,
    pillY: room.y + pillTop,
  };
}

/** The lyrics' box with its text no wider than `LYRICS.em`, so the lines wrap alike in every form; centred, in the middle of the room. */
function lay(room: Rect, fontPx: number, pad: number, rest: Pick<LyricsLay, "anchor" | "anchorEdge"> & { centred?: boolean; end?: number }): LyricsLay {
  const text = Math.max(0, Math.min(room.width - 2 * pad, LYRICS.em * fontPx));
  const side = rest.centred ? (room.width - text) / 2 : pad;
  return { width: 2 * side + text, height: room.height, fontPx, padX: side, right: side, centred: false, end: 0, ...rest };
}

function columnPlaces(asked: Asked): Placed {
  const { width, height } = asked;
  const b = BOTTOM_BLOCK;
  const c = COLUMN_BLOCK;
  const { lyrics: room, block } = columnLayout(width, height);
  const top = height - b.marginBottom - bottomBlockHeight();
  const line = c.titlePx * c.lineHeight;
  // Each text's box is `META_LINE` tall, in the middle of the drawing's line.
  const inset = (line - c.titlePx * META_LINE) / 2;
  const first = top + (b.row - (asked.hasDetail ? 2 : 1) * line) / 2 + inset;
  const progressY = top + b.row + b.rowGap;
  const rateSize = fittedRow(block.width).size * RATE.share;
  const textW = block.width - rateRoom(asked, rateSize, RATE.apart);
  const band = asked.band ? SYNC_PILL_BAND : 0;
  const ad = columnAd(room, b.marginX, asked.ad && asked.panel);
  // A window as low as 300 px has room for one row and a half of the widest type: there the type gives way, so a current
  // line that wraps in two shows whole.
  const twoRows = Math.floor((room.height - band) / (2 * LYRICS.lineHeight));
  const fontPx = Math.min(lyricFontPx(width - 2 * LYRICS.columnPadX), Math.max(LYRICS.minPx, twoRows));
  const lyrics = lay(room, fontPx, LYRICS.columnPadX, {
    centred: true,
    anchor: COLUMN_ANCHOR,
    anchorEdge: "middle",
    end: columnLyricsEnd(room.height - band),
  });
  return {
    shown: "column",
    at: {
      ...TALL,
      w: width,
      h: height,
      // The cover is the whole window, behind everything.
      ...cover(0, 0, width, height, 0, [0, 0, 0]),
      sheet: 1,
      clip: 0,
      titleX: block.x,
      titleY: first,
      titleW: textW,
      titlePx: c.titlePx,
      titleWeight: c.titleWeight,
      artistX: block.x,
      artistY: first + line,
      artistW: textW,
      artistPx: c.artistPx,
      artist: c.artistAlpha,
      ...rateAt(asked, block.x + block.width, top + b.row / 2, rateSize, RATE.apart),
      progressX: block.x,
      progressY,
      progressW: block.width,
      progressH: PROGRESS.height,
      timesPx: c.progress.timePx,
      ...rowAt(asked, width / 2, progressY + PROGRESS.height + b.timeGap + b.timeRow + b.transportGap + b.transportRow / 2, b.transportRow, block.width),
      ...lyricsAt(room, lyrics, PILL.top),
      ...adAt(ad.ad, VIDEO_RADIUS, asked.ad && !asked.panel ? 0 : 1),
    },
    lyrics,
    caption: null,
    room: ad.room,
    ad: ad.ad,
    player: null,
    next: asked.next,
    pill: fittedRow(block.width).pill,
  };
}

function widePlaces(asked: Asked): Placed | null {
  const wide = wideLayout(asked.width, asked.height);
  if (wide === null) return null;
  const square = { x: wide.cover.x, y: wide.cover.y, width: wide.cover.size, height: wide.cover.size };
  const lyrics = lay(wide.lyrics, lyricFontPx(wide.lyrics.width), 0, { anchor: wide.anchor, anchorEdge: "middle" });
  return {
    shown: "wide",
    at: {
      ...TALL,
      w: asked.width,
      h: asked.height,
      ...cover(wide.cover.x, wide.cover.y, wide.cover.size, wide.cover.size, WIDE_COVER.radius, [12, 40, 0.45]),
      sheet: 0,
      clip: 0,
      ...stacked(asked, wide.meta.x, wide.meta.y, wide.meta.width, wide.meta.scale),
      ...lyricsAt(wide.lyrics, lyrics, PILL.top),
      // The cover's own place, so that nothing else moves for it.
      ...adAt(square, WIDE_COVER.radius, 1),
    },
    lyrics,
    caption: null,
    ad: square,
    room: asked.panel ? wideList(wide.cover, wide.lyrics, asked.width) : wide.lyrics,
    player: null,
    next: asked.next,
    pill: fittedRow(wide.meta.width, wide.meta.scale).pill,
  };
}

const CLIP_SHADOW = [9, 24, 0.32] as const;

function clipPlaces(asked: Asked): Placed {
  const player = playerLayout(asked.width, asked.height);
  const { video, strip, panel, text } = player;
  const top = strip.y + player.stripGap;
  const width = text.right - text.left;
  const type = lyricsText(player);
  const lyrics = lay(panel, type.fontPx, type.padX, { anchor: lyricsAnchor(player), anchorEdge: lyricsAnchorEdge(player) });
  const b = BOTTOM_BLOCK;
  const compact = TRANSPORT.compact;
  const controls = transportWidth(compact.play, compact.skip, compact.gap);
  const detailPx = asked.alert ? STRIP_ALERT.px : b.artistPx;
  const line = 44;
  const titleY = top + (line - b.titlePx * META_LINE - (asked.hasDetail ? 2 + detailPx * META_LINE : 0)) / 2;
  // In a row of its own the transport ends it: the speaker is before it, as in the bar, and the queue before that.
  const [size, apart] = [ENDS.row, ROW_GAP];
  const from = text.right - controls + HIT / 2;
  const speakerX = from - apart;
  const queueX = (asked.volume ? speakerX - (ENDS.ink - ENDS.body) * size - apart : speakerX) - (1 - ENDS.queueInk) * size;
  // Before the queue come like and dislike, and before them the text.
  const rateSize = ENDS.row * RATE.share;
  const rateRight = (asked.queue ? queueX + ENDS.queueInk * size : from) - apart;
  const metaW = Math.max(0, (asked.rate ? rateRight - rateInk(rateSize, RATE.apart) : asked.queue ? queueX : from) - 16 - text.left);
  const under: Measures =
    player.stripShape === "stack"
      ? stacked(asked, text.left, top, width, player.scale)
      : {
          titleX: text.left,
          titleY,
          titleW: metaW,
          titlePx: b.titlePx,
          titleWeight: b.titleWeight,
          artistX: text.left,
          artistY: titleY + b.titlePx * META_LINE + 2,
          artistW: metaW,
          artistPx: detailPx,
          artist: b.artistAlpha,
          ...rateAt(asked, rateRight, top + line / 2, rateSize, RATE.apart),
          progressX: text.left,
          progressY: top + line + 3,
          progressW: width,
          progressH: PROGRESS.height,
          timesPx: PROGRESS.timePx,
          ...transport(text.right - controls / 2, top + line / 2, line, compact),
          ...ends(asked, queueX, speakerX, size),
        };
  return {
    shown: "clip",
    at: {
      ...TALL,
      w: asked.width,
      h: asked.height,
      ...cover(video.x, video.y, video.width, video.height, VIDEO_RADIUS, CLIP_SHADOW),
      sheet: 0,
      clip: 1,
      ...under,
      artist: asked.alert ? 1 : (under.artist ?? 1),
      ...lyricsAt(panel, lyrics, pillTopOf(player)),
      beside: 1,
      ...adAt(video, VIDEO_RADIUS, 1),
    },
    lyrics,
    caption: null,
    ad: video,
    room: panel,
    player,
    next: asked.next,
    pill:
      player.stripShape === "stack"
        ? fittedRow(width, player.scale).pill
        : { ...pillOver(speakerX, text.left), covers: "queue" },
  };
}

const FLAT = [0, 0, 0] as const;

/** The button that takes the lyrics on the clip or under it, where its row has room for one more: not in the narrowest window
 *  a drag goes through. */
const captionButton = (at: Measures) => (at.transportX - at.play / 2 - at.gap - at.skip - (at.captionX + at.queueSize) >= ROW_APART - ENDS.queueInk * at.queueSize ? at.queue : 0);

/** The column with the clip on top, from edge to edge, and the lyrics where `columnClip` says. */
function columnClipPlaces(asked: Asked): Placed {
  const { video, lyrics: under, block, bands } = columnClip(asked.width, asked.height, asked.adRoom !== null);
  const column = columnPlaces(asked);
  const lyrics = lay(under.room, under.fontPx, LYRICS.columnPadX, { centred: true, anchor: under.anchor, anchorEdge: "middle", end: under.end });
  const over = asked.adRoom === null ? 1 : 0;
  return {
    ...column,
    shown: "clip",
    at: {
      ...column.at,
      ...cover(video.x, video.y, video.width, video.height, 0, FLAT),
      sheet: 0,
      clip: 1,
      topShade: over,
      shadeL: video.x * over,
      shadeR: (asked.width - video.x - video.width) * over,
      melt: over,
      captionButton: captionButton(column.at),
      up: video.y,
      artist: asked.alert ? 1 : COLUMN_BLOCK.artistAlpha,
      ...lyricsAt(under.room, lyrics, PILL.top),
      ...adAt(video, 0, 1),
    },
    lyrics,
    ad: video,
    room: { ...under.room, height: under.room.height - under.end },
    player: { mode: "column", video, strip: block, stripShape: "stack", bands },
  };
}

/** The column with everything where the cover's has it, over the clip; in an ad, around it. */
function immersivePlaces(asked: Asked): Placed {
  const { width, height, adRoom } = asked;
  const column = columnPlaces({ ...asked, ad: false });
  const { clip, up, beside } = immersiveClip(width, height, adRoom, asked.ratio);
  const top = height - BOTTOM_BLOCK.marginBottom - bottomBlockHeight();
  const radius = beside === null ? 0 : VIDEO_RADIUS;
  const over = adRoom === null ? 1 : 0;
  return {
    ...column,
    shown: "clip",
    at: {
      ...column.at,
      ...cover(clip.x, clip.y, clip.width, clip.height, radius, FLAT),
      sheet: 0,
      clip: 1,
      topShade: over,
      footShade: over,
      shadeL: clip.x * over,
      shadeT: clip.y * over,
      shadeR: (width - clip.x - clip.width) * over,
      shadeB: (height - clip.y - clip.height) * over,
      caption: over,
      captionButton: captionButton(column.at),
      up,
      artist: asked.alert ? 1 : over ? IMMERSIVE.detail : COLUMN_BLOCK.artistAlpha,
      times: over ? IMMERSIVE.detail / COLUMN_BLOCK.progress.timeAlpha : 1,
      textX: CAPTION.padX,
      textW: Math.max(0, width - 2 * CAPTION.padX),
      textPx: CAPTION.sizes[0],
      centre: 1,
      lyrics: 1,
      ...adAt(clip, radius, 1),
    },
    lyrics: null,
    caption: { base: top - IMMERSIVE.captionGap - CAPTION.nextPx * CAPTION.nextLine - CAPTION.gap },
    room: beside ?? column.room,
    ad: clip,
    player: { mode: "over", video: clip, strip: { x: 0, y: top, width, height: height - top }, stripShape: "stack", bands: [] },
  };
}

/** The clip's row: between the title, the queue, the speaker and the transport. */
const ROW_GAP = 24;

/** The bar's expand button, and what is before it. */
const EXPAND = TRANSPORT.bar.skip + HIT;

/** In the bar, from the speaker's ink to the transport's, and the rest of it to the text, which has never less than `text`,
 *  what the narrowest window leaves it: a bar with no room for both has no speaker. */
const BAR_SPEAKER = { after: 16, before: 20, text: 104 } as const;

/** Like and dislike in the bar, between the text and the speaker: `before` its ink. A window narrower than `from` has none. */
const BAR_RATE = { apart: 11, before: 28, from: 430 } as const;
const barRates = (width: number, rate: boolean) => rate && width >= BAR_RATE.from;

/** What the bar has on its right, before its padding: like and dislike, the speaker and the transport, with a track, and the
 *  button that expands it. */
const barControls = (hasTrack: boolean, volume: boolean, rate: boolean) =>
  EXPAND +
  (hasTrack
    ? transportWidth(TRANSPORT.bar.play, TRANSPORT.bar.skip, TRANSPORT.bar.gap) + TRANSPORT.bar.gap - HIT + (volume ? BAR_SPEAKER.after + BAR_SPEAKER.before : 0) + (rate ? rateInk(RATE.bar, BAR_RATE.apart) + BAR_RATE.before : 0)
    : 0);
const BAR_TEXT_X = DOCK.padX + DOCK.cover + DOCK.gap;

/** The room the bar's text has in a window `width` wide: what the current line is cut by (`Playing.svelte`). */
export const barTextWidth = (width: number, hasTrack: boolean, volume: boolean, rate: boolean): number =>
  Math.max(0, width - DOCK.padX - barControls(hasTrack, volume && barSpeaks(width), barRates(width, rate)) - DOCK.gap - BAR_TEXT_X);
const barSpeaks = (width: number) => width - DOCK.padX - barControls(true, true, false) - DOCK.gap - BAR_TEXT_X >= BAR_SPEAKER.text;

function barPlaces(asked: Asked): Placed {
  const { width, height } = asked;
  const volume = asked.volume && asked.hasTrack && barSpeaks(width);
  const rate = asked.hasTrack && barRates(width, asked.rate);
  const strip = dockBarHeight(height);
  const top = (height - strip) / 2;
  const { play, skip, gap } = TRANSPORT.bar;
  const progress = dockProgressRect(width, strip, width - DOCK.padX - barControls(asked.hasTrack, volume, rate));
  const x = BAR_TEXT_X;
  const text = barTextWidth(width, asked.hasTrack, asked.volume, asked.rate);
  const lineH = DOCK.linePx * BAR_LINE.line;
  const nextLine = BAR_LINE.gap + DOCK.nextPx * BAR_LINE.next;
  const next = asked.next && (strip + lineH + nextLine) / 2 <= progress.y;
  const nextH = next ? nextLine : 0;
  const lineY = top + (strip - lineH - nextH) / 2;
  const transportX = width - DOCK.padX - EXPAND - (gap - HIT) - transportWidth(play, skip, gap) / 2;
  const speakerX = transportX - play / 2 - gap - skip - BAR_SPEAKER.after;
  const rateX = (volume ? speakerX - (ENDS.ink - ENDS.body) * ENDS.bar : speakerX + BAR_SPEAKER.after) - BAR_RATE.before;
  return {
    shown: "bar",
    at: {
      w: width,
      h: height,
      ...PLAIN,
      bar: 1,
      home: 0,
      ...cover(DOCK.padX, top + (strip - DOCK.cover) / 2, DOCK.cover, DOCK.cover, DOCK.coverRadius, [1, 8, 0.3]),
      sheet: 0,
      clip: 0,
      // The title has the line's place while there is no line; the artist has none here.
      title: asked.line ? 0 : 1,
      titleX: x,
      titleY: lineY + (lineH - DOCK.linePx * META_LINE) / 2,
      titleW: text,
      titlePx: DOCK.linePx,
      titleWeight: DOCK.lineWeight,
      artistX: x,
      artistY: lineY + lineH + BAR_LINE.gap,
      artistW: text,
      artistPx: DOCK.nextPx,
      artist: 0,
      ...rateAt({ rate }, rateX, top + strip / 2, RATE.bar, BAR_RATE.apart),
      progress: asked.hasTrack ? 1 : 0,
      progressX: progress.x,
      progressY: top + progress.y,
      progressW: progress.width,
      progressH: progress.height,
      times: 0,
      timesPx: PROGRESS.timePx,
      transport: asked.hasTrack ? 1 : 0,
      ...transport(transportX, top + strip / 2, strip, TRANSPORT.bar),
      // The queue has no button here: it goes to where the clip's row has it.
      ...ends({ volume, queue: false }, speakerX - 2 * ENDS.bar - BAR_SPEAKER.before, speakerX, ENDS.bar),
      lyricsX: x,
      lyricsY: 0,
      lyricsW: text,
      lyricsH: height,
      textX: x,
      textPx: DOCK.linePx,
      textW: LYRICS.em * DOCK.linePx,
      centre: 0,
      lineY,
      pillCentre: 0,
      pillW: LYRICS.em * DOCK.linePx,
      pillX: x,
      pillY: 0,
      ...adAt({ x: DOCK.padX, y: top + (strip - DOCK.cover) / 2, width: DOCK.cover, height: DOCK.cover }, DOCK.coverRadius, asked.ad ? 0 : 1),
    },
    lyrics: null,
    caption: null,
    ad: null,
    room: { x, y: 0, width: text, height },
    player: null,
    next,
    pill: { ...pillOver(speakerX, x), covers: null },
  };
}

/** The song's bar at Home's foot (`Home.svelte`). The lyrics have no place there: they go where they are, in a window as big. */
function homePlaces(asked: Asked): Placed {
  const { width, height } = asked;
  const under = widePlaces(asked) ?? columnPlaces(asked);
  const there = asked.homeSong ? 1 : 0;
  const bar = songBar(width);
  const { play, skip } = TRANSPORT.compact;
  const { title, detail } = WORDS.regular;
  const middle = height - (HOME.bar - SONG.inset) / 2;
  const controls = transportWidth(play, skip, bar.between);
  const speakerX = width - bar.right - controls - bar.gap;
  const x = bar.left + SONG.cover + SONG.apart;
  const textW = Math.max(0, (asked.volume ? speakerX - ENDS.ink * ENDS.row - bar.gap : speakerX) - x);
  const top = middle - (title.line + (asked.hasDetail ? detail.line : 0)) / 2;
  const inLine = (type: { px: number; line: number }) => (type.line - type.px * META_LINE) / 2;
  return {
    ...under,
    shown: "home",
    at: {
      ...under.at,
      home: 1,
      ...cover(bar.left, middle - SONG.cover / 2, SONG.cover, SONG.cover, SONG.radius, [0, 0, 0]),
      coverA: there,
      sheet: 0,
      title: there,
      titleX: x,
      titleY: top + inLine(title),
      titleW: textW,
      titlePx: title.px,
      titleWeight: title.weight,
      artistX: x,
      artistY: top + title.line + inLine(detail),
      artistW: textW,
      artistPx: detail.px,
      artist: there * SONG.artistAlpha,
      progress: there,
      progressX: 0,
      progressY: height - HOME.bar,
      progressW: width,
      progressH: PROGRESS.height,
      times: 0,
      timesPx: PROGRESS.timePx,
      transport: there,
      ...transport(width - bar.right - controls / 2, middle, 32, { play, skip, gap: bar.between }),
      // Home's bar has no like and dislike: they leave where they would be, before the speaker.
      ...rateAt({ rate: false }, x + textW, middle, ENDS.row * RATE.share, RATE.apart),
      // The queue's button is the top bar's there.
      ...ends({ volume: asked.volume && there === 1, queue: false }, speakerX - 2 * ENDS.row - bar.gap, speakerX, ENDS.row),
      ...adAt(adBox({ width, height }), VIDEO_RADIUS, 1),
    },
    lyrics: null,
    ad: null,
  };
}

export function placesOf(asked: Asked): Placed {
  switch (asked.surface) {
    case "home":
      return homePlaces(asked);
    case "bar":
      return barPlaces(asked);
    case "immersive":
      return immersivePlaces(asked);
    case "clipColumn":
      return columnClipPlaces(asked);
    case "youtube":
      return clipPlaces(asked);
    case "wide":
      return widePlaces(asked) ?? columnPlaces(asked);
    case "column":
      return columnPlaces(asked);
  }
}

/** The top bar goes before the bar comes, and the lyrics' list hands its line to the bar's, both at one place and size. */
export const chromeAlpha = (bar: number) => Math.min(1, Math.max(0, 1 - 2 * bar));
export const listAlpha = (bar: number) => Math.min(1, Math.max(0, 2 - 2 * bar));
export const barLineAlpha = (bar: number) => Math.min(1, Math.max(0, 2 * bar));
/** The lyrics leave before Home's shelves come, as the top bar does before the bar, and never one through the other; between
 *  Home and the bar there are none. */
export const lyricsBesideHome = (bar: number, home: number) => (home > 0 ? chromeAlpha(bar + home) : 1);
/** The clip's own lines, on it or under it, leave for Home before it does, which goes down through where they are, and come back
 *  once it is almost as big as it was: they are never over its edge. */
export const linesByClip = (home: number) => Math.min(1, Math.max(0, 1 - home / 0.18));
/** 0 at `from`, 1 at `to`. */
const ramp = (value: number, from: number, to: number) => Math.min(1, Math.max(0, (value - from) / (to - from)));
/** The way is between the lyrics on the clip and those beside it: no line goes from one to the other, over the clip's edge and its
 *  buttons. The clip's own go with it (`captionAside`), and the list is seen only where it rests, with the clip past it. */
export const asideBy = (at: Measures) => ramp(at.beside, 0, 0.2);
const by = (share: number, one: number, other: number) => one + (other - one) * share;
/** How much is seen of the current line on the clip as it turns into another form's: all of it until that one is there, where the
 *  two are the same letters in the same place (`one`); and where they wrap each in its own way, nothing by the time the other comes. */
export const captionSeen = (at: Measures, one: boolean) => by(asideBy(at), one ? ramp(at.caption, 0, 0.4) : ramp(at.caption, 0.75, 1), ramp(at.caption, 0.4, 0.65));
/** Of the line after it, of what is seen of that one: beside the list the two go together. */
export const nextSeen = (at: Measures) => by(asideBy(at), ramp(at.caption, 0.75, 1), 1);
/** What is beside the clip comes with the clip's edge about to be past it. */
const besideSeen = (at: Measures) => ramp(at.caption, 0.24, 0);
/** And of the bar's line, by the lines on the clip: over them all the way where it is the same drawing, and else once it is beside the clip. */
export const barSeen = (at: Measures, one: boolean) => (one ? by(asideBy(at), 1, besideSeen(at)) : besideSeen(at));
/** And of the list. */
const otherSeen = (at: Measures) => by(asideBy(at), ramp(at.caption, 0.75, 0.4), besideSeen(at));
/** How far to the left of where it rests the list beside the clip is, in a window that is still too narrow for it: it goes with its right side. */
export const listAside = (at: Measures, rest: Measures) => Math.min(0, at.w - rest.w);
/** The list beside the clip, `rest` with both where they rest, comes as the clip's edge goes past where it begins. */
export function listSeen(at: Measures, rest: Measures | null): number {
  if (rest === null) return otherSeen(at);
  const past = [[at.coverX + at.coverW - listAside(at, rest), rest.coverX + rest.coverW, rest.textX], [at.coverY + at.coverH, rest.coverY + rest.coverH, rest.lyricsY]]
    .filter(([, edge, list]) => list > edge)
    .map(([now, edge, list]) => (now - edge) / (list - edge));
  return Math.min(otherSeen(at), by(asideBy(at), 1, Math.max(ramp(at.caption, 0.03, 0), ramp(Math.min(...past, 2.2), 2.2, 0))));
}
/** How far from where the text is laid out the clip's lines are drawn: on the way to the list beside it, in the clip's own middle. */
export const captionAside = (at: Measures) => asideBy(at) * (at.coverX + at.coverW / 2 - (at.textX + at.textW / 2));
/** And how much smaller, as the clip and its shades are. */
export const captionFit = (at: Measures) => by(asideBy(at), 1, Math.min(1, shadesOf(at).width / Math.max(1, at.textW + 2 * at.textX)));
/** The clip's shades are of the clip, and go with it: the window, at rest, and what the clip has of it on the way; and lower, with
 *  their whole fall, over a clip that is lower than any at rest. */
export function shadesOf(at: Measures): Rect & { scale: number } {
  const height = Math.max(0, at.coverH + at.shadeT + at.shadeB);
  return { x: at.coverX - at.shadeL, y: at.coverY - at.shadeT, width: Math.max(0, at.coverW + at.shadeL + at.shadeR), height, scale: Math.min(1, height / VIDEO_MIN.height) };
}
/** From where to where the clip's foot melts into the background, in px of that picture, which is laid out `height` high and
 *  stretched to the window as it goes. */
export function meltOf(at: Measures, height: number): [from: number, to: number] {
  const stretched = at.h / Math.max(1, height);
  const foot = at.coverY + at.coverH;
  return [(foot - CLIP_COLUMN.melt * shadesOf(at).scale) / stretched, foot / stretched];
}
export const homeAlpha = (home: number) => Math.min(1, Math.max(0, 2 * home - 1));
export const barOnlyAlpha = (bar: number) => Math.min(1, Math.max(0, 2 * bar - 1));
/** The bar's own button is there only as the bar is about to be, so that no other goes by over it. */
export const expandAlpha = (bar: number) => Math.min(1, Math.max(0, (bar - 0.95) / 0.048));
