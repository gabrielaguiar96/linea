<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte e src/lib/DockBar.svelte (a tela "tocando", a barra e o modo YouTube numa árvore só, desde 2026-12-24) -->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { flushSync, onDestroy, type Snippet, tick, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { type AccountButton, HOME, SONG } from "../home/home";
  import type { QueueOp, SearchResult, WirePlayer } from "./state";
  import type { Panels } from "../player/panels.svelte";
  import Caption from "../player/Caption.svelte";
  import { CAPTION } from "../player/caption";
  import { type AdRoom, FOOT_SHADE, IMMERSIVE, TOP_SHADE } from "../player/immersive";
  import { FRONT, cornersAt, holeAt, isOver } from "../player/layers";
  import PlayerChrome from "../player/PlayerChrome.svelte";
  import PlayerFrame from "../player/PlayerFrame.svelte";
  import PlayerLyrics from "../player/PlayerLyrics.svelte";
  import QueuePanel from "../player/QueuePanel.svelte";
  import SearchPanel from "../player/SearchPanel.svelte";
  import { PagePlace } from "../player/pagePlace.svelte";
  import { PAGE_FAILURES, UNPLAYABLE_REASONS, againKey, queueLead, shownText } from "../player/queue";
  import { SEARCH_FIELD } from "../player/searchFit";
  import { through } from "../player/through.svelte";
  import { fadeAsSeen, letGoOnLeaving } from "./animations";
  import { artworkFor } from "./artwork";
  import Backdrop from "./Backdrop.svelte";
  import CaptionButton from "./CaptionButton.svelte";
  import { HEIGHT_DOCK } from "./design";
  import { leapsOf } from "./crossing";
  import { DOCK, DOCK_RESIZE_EDGE, dockCenter } from "./dock";
  import { type FormButtons, type PlayerView, clipPicture } from "./forms";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import { isJoined, whiteInk } from "./joined";
  import { type LyricLine, dotsBetween, instrumentalRowWidth } from "./instrumental";
  import { NO_STAGE, type Stage } from "./lineStep";
  import { BOTTOM_BLOCK, COLUMN_BLOCK, LIST, LYRICS, META_LINE, PROGRESS, SEARCH, SHARP_BACKDROP, STRIP_ALERT, TOP_BAR, TRANSPORT, bottomBlockHeight, fadeMask, veilGradient, wordMark } from "./look";
  import LyricLines, { type FirstRow } from "./LyricLines.svelte";
  import LyricsStates from "./LyricsStates.svelte";
  import { lineLanguage } from "./lyricLanguage";
  import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
  import { type Flight, type Measures, SIZE_STEP, WEIGHT_STEP, away, during, inSteps, landed, speeds, turns } from "./morph";
  import { BAR_LINE, type LyricsLay, type PlayingSurface, barLineAlpha, barOnlyAlpha, asideBy, barSeen, barTextWidth, captionAside, captionFit, captionSeen, chromeAlpha, expandAlpha, homeAlpha, linesByClip, listAlpha, listAside, listSeen, lyricsBesideHome, meltOf, nextSeen, placesOf, shadesOf } from "./places";
  import ProgressBar from "./ProgressBar.svelte";
  import { type RowsWay, breaksOf, cutAt, piecesAt, rowShare } from "./rows";
  import { pictureAt } from "../player/thumb";
  import { type Stamp, stamped } from "./stamp";
  import StrokeIcon from "./StrokeIcon.svelte";
  import { isClip } from "./surface";
  import SyncPill from "./SyncPill.svelte";
  import type { PillFace } from "./syncPill";
  import Transport from "./Transport.svelte";
  import { lyricSeekFraction } from "./transport";
  import QueueButton from "./QueueButton.svelte";
  import Rating, { type RatingFace } from "./Rating.svelte";
  import Volume, { type VolumeFace } from "./Volume.svelte";
  import { WORD_TONE_ALPHAS, wordPieces } from "./wordHighlight";

  /**
   * The window while something plays, in all its forms: one column and two, with the cover (Music) or the clip (Video),
   * and the bar. One tree: the cover, the title, the artist, the progress, the transport and the lyrics are
   * the same elements in every form, each where the table says (`places.ts`), and between two forms they go from one
   * place to the other on one spring (`morph.ts`), with the window. Nothing leaves and comes back.
   *
   * - The cover is the column's whole background, nearly sharp (`SHARP_BACKDROP`); on the way to two columns it draws in
   *   to a square, and to the clip's place over the lyrics in the same column, and the blur and the veil go. Under it is the
   *   blurred backdrop the other forms wear. The clip opens the square to 16:9 and the picture becomes the video's; the page that plays comes over it only once it stays (`still`).
   * - The lyrics are laid out at once as the form they go to draws them, and drawn, by a transform, where they were: what
   *   goes from one place to the other is the current line. Every form's text is as wide in em (`LYRICS.em`), so no line
   *   wraps again. In the bar the list hands its current line to the bar's own, at the same place and size. A line longer
   *   than the bar's room ends in the row under it, where the next line is for one that fits (`barTail`).
   * - An ad is never hidden: in the clip's place, in the cover's, or, in one column, where the lyrics wait. The bar, which
   *   has no room for one, says there is one, as the artist's line does everywhere.
   * - Linea's Home is one more place to go to and come from (`surface` "home"), for the way alone: the song's pieces go to the
   *   bar at its foot, and the shelves, which the App has under all this, are seen as the background goes.
   * - In one column the clip is from edge to edge, and what the column has is over it or melts into its foot: the lyrics are
   *   on it, two lines of their own (`Caption`), or under it. In two columns nothing is over the video.
   *   What plays is under this page there, which is open in the clip's place (`open`, `player/through.svelte.ts`).
   * - Nothing is ever over an ad, from its first frame on: the clip is in front of all the rest (`player/layers.ts`), stays
   *   where it is on the screen, and what was over it leaves from behind it, up and down, as the window makes room
   *   (`adRoom`).
   *
   * The App asks for a flight around the change it makes: `depart`, the change, `arrive`.
   */
  let {
    surface,
    size,
    still,
    leaving = false,
    title,
    detail,
    hasTrack,
    cover,
    isPlaying,
    positionMs,
    durationMs,
    offsetMs,
    lines,
    synced,
    currentLineId,
    currentIndex,
    nextLine,
    lineEndsAtMs,
    wordIndex,
    pill,
    adRoom,
    ratio,
    lyricsOnVideo,
    panelRadius,
    aux = null,
    language = null,
    phase,
    cause,
    retrying = false,
    stage = NO_STAGE,
    player,
    fixture = false,
    forms,
    expandTo,
    panels,
    onPlayPause,
    onPlay,
    onTryAgain = undefined,
    onPrevious,
    onNext,
    onSeek = undefined,
    onQueue,
    onAutoplay,
    onChoose,
    onPlayResult,
    onAddResult,
    onRetry,
    onExpand,
    onHide,
    onMinimize,
    onHome,
    onLyricsOnVideo,
    volume = null,
    rating = null,
    tour = null,
    account = undefined,
    homeSong = true,
  }: {
    surface: PlayingSurface;
    /** The window's size, or the one it is on its way to: this fills it. */
    size: { width: number; height: number };
    /** The window has its own size: not on its way between two forms. */
    still: boolean;
    /** The clip gives its place to the cover in a moment: the page goes before its song does, and the clip's still stays. */
    leaving?: boolean;
    title: string;
    /** The artist, or what Linea's player has to say in its place. */
    detail: string;
    /** Whether there is a track at all: `title` is only what is displayed, an empty one is still a track. */
    hasTrack: boolean;
    cover: string | null;
    isPlaying: boolean;
    positionMs: number;
    durationMs: number;
    /** Lyric time = track position − offset. */
    offsetMs: number;
    /** With the instrumental rows (`instrumentalDisplayLines`): the current line is resolved on them. */
    lines: LyricLine[];
    synced: boolean;
    currentLineId: string | null;
    currentIndex: number;
    /** For the bar and for the clip: the line after the current one, when the current one ends, and its word being sung. */
    nextLine: string | null;
    lineEndsAtMs: number | null;
    wordIndex: number | null;
    /** The pill over the lyrics (`cuedSyncPill`, App's), or `null`. */
    pill: PillFace | null;
    /** The room the window has made for an ad, with the clip in one column. */
    adRoom: AdRoom | null;
    /** The clip's width by its height. */
    ratio: number;
    /** In one column the lyrics are on the clip. */
    lyricsOnVideo: boolean;
    /** The window's own corners: none where the desktop draws them. */
    panelRadius: number;
    aux?: Record<string, string[]> | null;
    /** The lyrics' language, when it is known. */
    language?: string | null;
    phase: LyricsPhase;
    cause: NoLyricsCause;
    /** The lyrics' "Try again" is running. */
    retrying?: boolean;
    stage?: Stage;
    /** Linea's player, for the clip and the queue. */
    player: WirePlayer | null;
    /** The snapshot rig: the frame is a block with the thumbnail, and nothing is invoked. */
    fixture?: boolean;
    /** The window's forms and the choice between the cover and the clip; `null` in the bar. */
    forms: FormButtons | null;
    /** The tall form the bar expands to, so its button names where it leads. */
    expandTo: "oneColumn" | "twoColumn";
    panels: Panels;
    onPlayPause: () => void;
    /** Play, whatever the button shows: the failed player's "Try again" goes on from the same place. */
    onPlay: () => void;
    /** The song shown is Linea's player's and it failed, which `detail` says: plays it again. */
    onTryAgain?: () => void;
    onPrevious: () => void;
    onNext: () => void;
    /** Absent, the progress only shows (R8). */
    onSeek?: (fraction: number) => void;
    onQueue: (op: QueueOp) => void;
    /** The queue's "Autoplay" switch. */
    onAutoplay: (on: boolean) => void;
    /** A result chosen in the search: beside the clip it is played and the search stays (`onPlayResult`). */
    onChoose: (result: SearchResult) => void;
    onPlayResult: (result: SearchResult) => void;
    onAddResult: (result: SearchResult) => Promise<unknown>;
    onRetry: () => void;
    onExpand: () => void;
    onHide: () => void;
    onMinimize: () => void;
    /** To Linea's Home; none where there is none. */
    onHome?: () => void;
    /** The lyrics on the clip, or under it. */
    onLyricsOnVideo: () => void;
    /** Whoever plays has a volume to change; without one there is no speaker, and all the rest stays where it is. */
    volume?: VolumeFace | null;
    /** Like and dislike, for a song of Linea's own player with an account; with none, the text has their room. */
    rating?: RatingFace | null;
    /** The first opening (`onboarding/`): its way past the song, and what it has in the lyrics' place after that. */
    tour?: { onSkip?: () => void; instead?: Snippet } | null;
    /** Home's, for its top bar on the way there (`PlayerChrome`). */
    account?: AccountButton;
    /** Home has the song's bar (`Asked`). */
    homeSong?: boolean;
  } = $props();

  const queue = $derived(player?.queue ?? []);
  const current = $derived(player?.current ?? null);
  const item = $derived(current === null ? null : (queue[current] ?? null));
  const clip = $derived(isClip(surface));

  /** What the player says in the artist's place, beside the clip: loading (quietly), failed, or why the item cannot
   *  play (both an alert). The page's own failures are said in the video's place, which is empty then. */
  const status = $derived(player?.status ?? { status: "idle" as const });
  const pageFailure = $derived(status.status === "failed" ? (PAGE_FAILURES[status.reason] ?? null) : null);
  const note = $derived.by((): { text: string; spinner: boolean; alert: boolean } | null => {
    if (!clip) return null;
    if (status.status === "loading") return leaving ? null : { text: t("playerLoading"), spinner: true, alert: false };
    if (pageFailure) return null;
    if (status.status === "failed") return { text: t("playerFailed"), spinner: false, alert: true };
    if (item?.unplayable) return { text: t(UNPLAYABLE_REASONS[item.unplayable]), spinner: false, alert: true };
    return null;
  });
  const shownTitle = $derived(clip ? ((!fixture && title) || (item ? (shownText(item, item.title) ?? t("youtubeVideo")) : t("nothingPlaying"))) : title);
  const shownDetail = $derived(note?.text ?? (clip && fixture && item && !rating?.leaving && !rating?.locked ? (shownText(item, item.channel) ?? "") : detail));

  const adTold = $derived(player?.shown === true && player.ad);
  // svelte-ignore state_referenced_locally
  const page = new PagePlace(() => player?.shown === true && player.ad, fixture);

  const currentLine = $derived(currentIndex >= 0 ? (lines[currentIndex] ?? null) : null);
  /** The way between two forms, while the window is on it. */
  let flight = $state.raw<Flight | null>(null);
  /** The bar's middle: the current line, the title with none, or that nothing plays. What the player has to say goes there too,
   *  and stays as the bar leaves for another form. */
  let barSaid: string | null = null;
  const barNote = $derived(surface === "bar" ? (barSaid = item !== null && (item.unplayable || status.status === "failed" || adTold || rating?.leaving) ? detail : null) : flight === null ? null : barSaid);
  const center = $derived(dockCenter({ hasTrack, title, currentLine: barNote ?? currentLine?.text ?? null }));
  const barLine = $derived(barNote === null && center === "line" ? currentLine : null);
  const barNext = $derived(barNote === null ? nextLine : null);
  const pieces = $derived(wordPieces(barLine?.words ?? [], wordIndex, "current"));
  const barText = $derived(barNote ?? (pieces.length > 0 ? pieces.map((piece) => piece.text).join("") : (barLine?.text ?? "")));

  // Where the bar's line is cut: the text wrapped once by the page itself in the bar's room (`.bar-measure`), read before
  // the frame is painted. It goes by the text and that room alone, so it stays the same for as long as the line is sung,
  // and on the way to another form, whose room is not the bar's.
  let barRoom = 0;
  const barWidth = $derived(surface === "bar" ? (barRoom = barTextWidth(size.width, hasTrack, volume !== null, rating !== null)) : barRoom);
  const barKey = $derived(`${barWidth} ${barText}`);
  let barMeasure = $state<HTMLElement | null>(null);
  let fontsLoaded = $state(0);
  let barCut = $state.raw<Stamp<{ at: number | null; dir: "ltr" | "rtl"; em: number | null }>>(null);
  $effect(() => {
    const count = () => (fontsLoaded += 1);
    document.fonts.addEventListener("loadingdone", count);
    return () => document.fonts.removeEventListener("loadingdone", count);
  });
  $effect(() => {
    void fontsLoaded;
    const text = barMeasure?.firstChild;
    if (!barMeasure || !(text instanceof Text)) return;
    const at = breaksOf([text])[0] ?? null;
    const range = document.createRange();
    range.selectNodeContents(text);
    // How wide it is, whole in its row.
    const em = at === null ? range.getBoundingClientRect().width / DOCK.linePx : null;
    barCut = { key: barKey, value: { at, dir: getComputedStyle(barMeasure).direction === "rtl" ? "rtl" : "ltr", em } };
  });
  const cut = $derived(stamped(barCut, barKey));
  /** What of the bar's line has no room in its row. */
  const barTail = $derived(cut === null || cut.at === null ? null : barText.slice(cut.at));

  const panelOpen = $derived(panels.panel !== "lyrics" || tour?.instead !== undefined);
  const placed = $derived(
    placesOf({
      surface,
      width: size.width,
      height: size.height,
      hasTrack,
      hasDetail: shownDetail !== "",
      alert: note?.alert ?? false,
      band: lines.length > 0,
      line: center === "line" || currentLine?.isInstrumental === true,
      next: hasTrack && (barTail !== null || barNext !== null),
      panel: panels.panel !== "lyrics",
      ad: page.ad,
      adRoom,
      ratio,
      volume: volume !== null,
      rate: rating !== null,
      queue: tour === null,
      homeSong,
    }),
  );
  const shown = $derived(placed.shown);
  /** One column, whose title, progress and transport are the same ones with the clip and with the cover. */
  const column = $derived(shown === "column" || isOver(surface));
  /** A form of the song's own size, and not the bar nor Home's. */
  const tall = $derived(shown !== "bar" && shown !== "home");
  /** The bar's second row is there: as it was in the bar, on the way to another form, which has no such row. */
  let barHadNext = false;
  const barHasNext = $derived(surface === "bar" ? (barHadNext = placed.next) : barHadNext);
  /** Where the bar's line is cut, in a bar with room for its end; `[]`: it is whole in its row, with "…" in one too low. */
  const barBreaks = $derived(barHasNext && cut !== null && cut.at !== null ? [cut.at] : []);
  const barRows = $derived({ text: cutAt(barText, barBreaks), pieces: piecesAt(pieces, barBreaks) });

  let volumeOpen = $state(false);
  /** Only where the speaker is: a bar that got too narrow for it, or a player with no volume, leaves `volumeOpen` as it was. */
  const over = $derived(flight === null && volume !== null && placed.at.speaker > 0.001 && (volumeOpen || volume.held) ? placed.pill : null);
  const covered = $derived(over?.covers ?? null);
  /** The pill opens over like and dislike where they are in the speaker's row. */
  const rateCovered = $derived(over !== null && (shown === "bar" || placed.player?.stripShape === "row"));
  const textLeaves = $derived(over?.text ?? false);

  // --- The way between two forms ---
  /** With no video's place to say it in, a failure is said in the artist's, with its way to try again. */
  const retries = $derived(onTryAgain !== undefined && !clip && (shown === "column" || shown === "wide") && flight === null);
  /** The time the flight is drawn at: the clock's, but for frames held up. */
  let clock = $state(0);
  /** Where the current line's top rests in the lyrics as laid out: what is kept in its place on the way. */
  let lineIn = $state(0);
  /** How far under that the current line is drawn in the lyrics on the way: another one began, which the list slides to, and
   *  which rests elsewhere if it wraps in more rows or fewer (`slides`). */
  let slide = $state(0);
  /** What the form left shows of the lyrics above and below what the next one does (`LyricLines`' `above`, `below`). */
  let beyond = $state.raw({ above: 0, below: 0 });
  /** Where the lyrics melt at their two ends in the form gone to (`LyricLines`' `ends`): they go with it. */
  let ends = $state.raw<Measures>({});
  /** A little longer than the flight: what the edges changed still passes (CSS). */
  let moving = $state(false);
  let lyricLines = $state<ReturnType<typeof LyricLines> | null>(null);

  // --- The two lines on the clip ---
  /** The current one's own size, as laid out. */
  let captionH = $state(0);
  let captionW = $state(0);
  /** It is on one row. */
  const captionWhole = $derived(captionH > 0 && captionH < 1.5 * CAPTION.sizes[0] * CAPTION.line);
  let captionBefore = 0;
  /** The text's room as laid out: the one it rests in, all the way there and back, or its rows would break anew on the way. */
  const captionRoom = $derived(placed.caption === null ? captionBefore : (captionBefore = placed.at.textW));
  /** The bar and the lyrics on the clip have lines of their own, and no list. */
  const listless = $derived(placed.lyrics === null);
  /** The form left had the list: on the way it is that one's lines that go, and else there is none to draw. */
  let leftList = $state(true);
  /** And the search or the queue over its clip: they go as the list does. */
  let leftPanel = $state(false);
  const captionNext = $derived.by(() => {
    for (let i = currentIndex + 1; i < lines.length; i++) if (!lines[i].isInstrumental && lines[i].text !== "") return lines[i];
    return null;
  });

  /** On the way from the clip to Home, which has no place for these lines either: where they were (`besideHome`). */
  const captionLeft = $derived(surface === "home" && !leftList && flight !== null && flight.from.caption > 0 ? flight.from : null);
  /** The lines of `clip`, the form with the lyrics on it, in a window as big as `at`: they go, and come, with nothing of them moving. */
  const besideHome = ({ textX, textPx, lineY, h }: Measures, at: Measures): Measures => ({ textX, textW: Math.max(0, at.w - 2 * textX), textPx, centre: 1, lineY: lineY + at.h - h });
  const to = $derived<Measures>({
    ...placed.at,
    ...ends,
    ...(placed.caption !== null ? { lineY: placed.caption.base - captionH } : surface === "bar" ? {} : captionLeft !== null ? besideHome(captionLeft, placed.at) : { lineY: placed.at.lyricsY + lineIn }),
  });
  const at = $derived(flight === null ? to : during(flight, to, clock));
  /** A piece stays in the page while it leaps, seen or not: what has the keyboard, or is held, is not lost on the way. */
  const there = (piece: "progress" | "queue" | "captionButton" | "rate" | "speaker") => at[piece] > 0.001 || placed.at[piece] > 0.001;
  /** An alert is whole white, and the spinner is no text: they come and go with the artist, whose place they have. */
  const noteSeen = $derived(Math.min(1, Math.max(0, at.artist / BOTTOM_BLOCK.artistAlpha)));
  /** The lyrics as laid out: the tall form's, and on the way to the bar still the one before it. */
  let before: LyricsLay | null = null;
  const lay = $derived(placed.lyrics === null ? before : (before = placed.lyrics));
  /** What the search and the queue go by where no list was laid out yet. */
  const laid = $derived<LyricsLay>(lay ?? { width: size.width, height: 1, fontPx: LYRICS.minPx, padX: 0, right: 0, centred: true, anchor: 0, anchorEdge: "middle", end: 0 });
  const listShown = $derived(lay !== null && (!listless || (flight !== null && leftList)));
  /** The search or the queue is over the clip, which has no list in their place. */
  const panelOver = $derived(panelOpen && (placed.caption !== null || (flight !== null && leftPanel)));
  /** The form with the list beside the clip, at rest: where the list is on the way from the lyrics on the clip, or to them. */
  let lastBeside: Measures | null = null;
  const besideRest = $derived(placed.at.beside > 0 ? (lastBeside = placed.at) : flight !== null && at.beside > 0 ? untrack(() => lastBeside) : null);
  /** The lyrics' own rectangle: on that way, where the list rests. */
  const box = $derived(flight !== null && besideRest !== null && !panelOver && turns(flight, to) ? besideRest : at);
  /** How the lyrics are drawn: at rest, as laid out. */
  const drawn = $derived.by(() => {
    if (lay === null || flight === null) return { scale: 1, x: 0, y: 0, measure: 0 };
    const scale = at.textPx / lay.fontPx;
    // The text on the clip is wider than the list's: the list's lines keep the same middle, in the width they were laid out in.
    const measure = at.caption > 0 ? Math.min(at.textW, (lay.width - lay.padX - lay.right) * scale) : at.textW;
    const shift = rowShare(at.centre, at.bar ?? 0, false) * (at.textW - measure);
    return { scale, measure: measure / scale, x: at.textX + shift - lay.padX * scale - box.lyricsX, y: at.lineY - lineIn * scale - box.lyricsY };
  });

  /** The lyrics' ends on the way, from their rectangle's. */
  const melted = $derived.by(() => {
    if (flight === null || panelOpen || at.headTo === undefined) return undefined;
    const end = (from: number, to: number) => (to > 0.5 ? { length: to, clear: Math.min(1, from / to) } : { length: 0, clear: 0 });
    const [head, foot] = [end(at.headFrom, at.headTo), end(at.footFrom, at.footTo)];
    return fadeMask(head.length, foot.length, { clear: head.clear, power: at.headCurve }, { clear: foot.clear, power: at.footCurve });
  });

  /** What is on the screen now, to go from it: before the change that takes the window to another form. */
  export function depart() {
    const now = performance.now();
    [leftList, leftPanel] = [listShown, panelOver];
    const top = listShown ? (lyricLines?.lineTop() ?? 0) : 0;
    const slid = listShown ? (lyricLines?.slid() ?? 0) : 0;
    const lineY = !listShown ? at.lineY : flight === null ? at.lyricsY + top : at.lineY + slides - slid * drawn.scale * slideShare;
    const speed = flight === null ? {} : speeds(flight, to, clock);
    // From the bar the lyrics come out of nothing, melted as where they go.
    const melts = !listShown || lyricLines === null ? {} : flight === null ? lyricLines.ends() : ends;
    const from: Measures = { ...at, ...(flight === null ? melts : {}), lineY };
    if (!listShown) for (const name in ends) delete from[name];
    ends = melts;
    flight = { from, speed, startedAtMs: now };
    clearTimeout(resting);
    moving = true;
    clock = now;
    // The lines as rows from here on, each on its own way: the next form's own alignment is never drawn on it.
    if (listShown) cutRows();
    lineIn = top;
    slide = slid;
  }
  /** The first row of each line near the current one: the bar's line is over the current one's as they turn into each other. */
  let firstRows = $state.raw<ReadonlyMap<string, FirstRow>>(new Map());
  function cutRows() {
    firstRows = lyricLines === null ? new Map() : lyricLines.cutRows();
  }
  /** The page off the clip's place, or the ad's, before the way there: `leave` says the window is no longer still. By the
   *  place itself (`PagePlace`), or the page put away would read as the ad's end, and its box would go for a moment. */
  export async function uncover(leave: () => void) {
    const covers = clip || page.ad;
    leave();
    flushSync();
    if (covers) await page.settled();
  }
  /** The content's own size now, which is not the window's on the way. */
  export const content = () => ({ width: at.w, height: at.h });
  /** Once the page is where the screen's last change put it. */
  export function placedPage(): Promise<unknown> {
    flushSync();
    return page.settled();
  }

  let frame = 0;
  const LATE_FRAME_MS = 50;
  /**
   * The flight to the form the window was just given, all in the turn that gave it: `way` is the window's own on the
   * desktop, from its place and by how much, past a screen's edge; `framed`, the desktop draws around it, and is told at
   * each step how far the content goes; `onLanded`, once every piece is where it goes.
   */
  export async function arrive(way: { from: [number, number]; by: [number, number]; framed: boolean }, onLanded: () => void) {
    flushSync();
    if (flight === null) return onLanded();
    if (aside !== null) awaited = onLanded;
    lyricLines?.wholeRows();
    if (!listless && lyricLines !== null && lay !== null) {
      // The lines rest where the new form puts them, before the first frame of the way (`LyricLines`' follow ticks).
      const settle = async () => {
        lyricLines?.measure();
        flushSync();
        for (let i = 0; i < 4; i++) await tick();
      };
      beyond = { above: 0, below: 0 };
      await settle();
      if (lyricLines === null) rest(); // the list went meanwhile: there is no way without it
      if (flight === null || lyricLines === null) return onLanded();
      const from = flight.from;
      const scale = from.textPx / lay.fontPx;
      const top = lyricLines.lineTop();
      ends = lyricLines.ends();
      const body = from.lineY - top * scale;
      lineIn = top;
      beyond = { above: Math.max(0, (body - from.lyricsY) / scale), below: Math.max(0, (from.lyricsY + from.lyricsH - body) / scale - lay.height) };
      flushSync();
      await settle();
      if (flight === null) return onLanded();
    }
    if (flight.from.home > 0.99 && placed.caption !== null) flight = { ...flight, from: { ...flight.from, ...besideHome(to, flight.from) } };
    // Cut anew, as the new form wraps them.
    cutRows();
    flight = { ...flight, startedAtMs: clock, leaps: leapsOf(flight, to) };
    let last = performance.now();
    const goes = way.by[0] !== 0 || way.by[1] !== 0;
    cancelAnimationFrame(frame);
    const step = () => {
      if (flight === null) return;
      const now = performance.now();
      // A frame held up (the window's new size takes some) makes the way longer, never a jump.
      const passed = Math.min(LATE_FRAME_MS, now - last);
      clock += passed;
      last = now;
      slide = lyricLines ? lyricLines.slideOn(passed) + lyricLines.lineTop() - lineIn : 0;
      const over = landed(flight, clock);
      if (goes) {
        const share = over ? 1 : 1 - away(flight, clock);
        void invoke("place_window", { x: way.from[0] + way.by[0] * share, y: way.from[1] + way.by[1] * share });
      }
      // The size at the end lets it go (`resize_window`).
      if (way.framed && !over) void invoke("outline_window", { content: content() });
      if (over) {
        rest();
        onLanded();
      } else frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
  }

  /** The room for an ad comes or goes (`aside`), or is there: the page that plays stays in sight for all of it. */
  export function asideFor(way: Aside | null) {
    aside = way;
    flushSync();
  }
  /** Who waits for that way to end, however it does. */
  let awaited: (() => void) | null = null;

  let resting: ReturnType<typeof setTimeout> | undefined;
  /** Every piece where it goes, at once. */
  export function rest() {
    cancelAnimationFrame(frame);
    flight = null;
    lyricLines?.wholeRows();
    lyricLines?.slideAlone();
    beyond = { above: 0, below: 0 };
    clearTimeout(resting);
    resting = setTimeout(() => (moving = false), 400);
    awaited?.();
    awaited = null;
  }
  onDestroy(() => {
    awaited?.();
    cancelAnimationFrame(frame);
    clearTimeout(resting);
  });

  // --- The clip, and the ad wherever it goes ---
  /** The window makes room for an ad in one column, or takes it back: the page is seen all the way (`App.adMoves`, `App.adSteps`), and in the first
   *  still on the screen, and what the window shows slides from behind it. `by`: how far up the window's own top went for it, and
   *  so how far down in it the content begins; `grown`, that the window has the room now. `turns`: the window goes any moment between
   *  `height` and the size with the room, its top by `by`, and what it shows follows its height by itself, before anyone tells of it. */
  type Aside = { by: number; up: number; grown: boolean; turns?: { height: number; by: number } };
  let aside = $state.raw<Aside | null>(null);
  /** How far down the window what it shows is drawn. */
  const lowered = $derived(aside === null ? 0 : aside.by * (1 - at.up / Math.max(1, aside.up)));
  /** The same as the window's own height says it. */
  const follows = $derived(aside?.turns && aside.turns.by > 0 ? `clamp(0px, 100vh - ${aside.turns.height}px, ${aside.turns.by}px)` : null);
  /** The clip is over all the rest: while an ad is on, until the window has taken its room back. */
  const front = $derived(isOver(surface) && (page.ad || adRoom !== null || aside !== null));
  $effect(() => {
    const rect = aside !== null ? { x: at.coverX, y: at.coverY + lowered, width: at.coverW, height: at.coverH } : still && flight === null && !(clip && leaving) ? placed.ad : null;
    page.keep(rect && { rect, clip, over: isOver(surface) && !front, corners: cornersAt(rect, { width: size.width, height: aside?.grown ? Infinity : size.height }, placed.at.adR, panelRadius) });
  });
  /** The page that plays is under this one, which shows it: nothing of the window's own is painted in the clip's place but what goes over it. */
  const open = $derived(through.open && isOver(surface) && !front && flight === null);
  /** The clip hides them: beside it, in the room the window made for the ad, they are there all along. */
  const hides = $derived(isOver(surface) && (aside !== null || (page.ad && adRoom === null)));
  /** What the ad hid comes back over the clip in a moment, and not at once. */
  let returns = $state(false);
  let wasHidden = false;
  $effect.pre(() => {
    const now = hides;
    const back = wasHidden && !now && !front && isOver(surface);
    wasHidden = now;
    returns = back;
    if (!back) return;
    const timer = setTimeout(() => (returns = false), RETURNS_MS);
    return () => clearTimeout(timer);
  });
  const RETURNS_MS = 200;
  /** Never 0: WebKit throws away what it drew of it, and the first frame it is back in has holes (measured on macOS). */
  const UNSEEN = 0.002;
  onDestroy(() => page.destroy());
  /** The ad's place is drawn, under the page and on the way to the next form. */
  const adShown = $derived(page.ad && (flight !== null || (!clip && placed.ad !== null)));
  /** The video's place is drawn: with the clip, and on the way from it. */
  const framed = $derived(clip || (flight !== null && at.clip > 0.01));

  // The playing video's thumbnail, as a `data:` URL (the page's images are `'self' data:` only), stamped with the
  // thumbnail it came from so a new video never wears the last one's.
  const thumbnailUrl = $derived(pictureAt(item?.thumbnailUrl));
  let thumbnailLoad = $state<Stamp<string>>(null);
  const thumbnail = $derived(stamped(thumbnailLoad, thumbnailUrl));
  $effect(() => {
    const url = thumbnailUrl;
    if (url === null) return;
    return artworkFor(url, (dataUrl) => dataUrl !== null && (thumbnailLoad = { key: url, value: dataUrl }), true);
  });
  // The still of the song's clip, for the video's place: there before the song turns to its clip, and until its place is
  // gone when the song turns back or the next one has none.
  const clipUrl = $derived(item === null ? null : pictureAt(clipPicture(item)));
  let lastClipUrl: string | null = null;
  const stillUrl = $derived(clipUrl !== null ? (lastClipUrl = clipUrl) : leaving || !clip ? lastClipUrl : null);
  let stillLoad = $state<Stamp<string>>(null);
  const clipStill = $derived(stamped(stillLoad, stillUrl));
  $effect(() => {
    const url = stillUrl;
    if (url === null) return;
    return artworkFor(url, (dataUrl) => dataUrl !== null && (stillLoad = { key: url, value: dataUrl }), true);
  });
  /** One picture behind everything in every form, so it never changes with the form: the song's cover, or the video's. */
  const behind = $derived(cover ?? thumbnail);
  let behindRead = $state(false);

  const chromeShown = $derived(chromeAlpha(at.bar ?? 0));
  /** The top bar's buttons, which the bar has none of: on the way there, the ones it had. */
  let lastForms: FormButtons | null = null;
  const chromeForms = $derived(surface === "bar" ? untrack(() => lastForms) : (lastForms = forms));
  /** Music | Video, which Home has not: it goes before Home's own come, and comes back after they went. */
  const viewAlpha = $derived(chromeAlpha(at.home));
  let lastView: PlayerView | null = null;
  const viewLeft = $derived(surface === "home" ? untrack(() => lastView) : (lastView = surface === "bar" ? null : (forms?.view ?? null)));
  // `viewLeft` first: it is read in every form, or it would not know at Home what the one before had.
  const viewGoes = $derived(viewLeft !== null && surface === "home" && viewAlpha > 0);
  const chromeButtons = $derived(chromeForms !== null && viewGoes ? { ...chromeForms, view: viewLeft } : chromeForms);
  let wasHome = false;
  const chromeHome = $derived(surface === "bar" ? untrack(() => wasHome) : (wasHome = surface === "home"));
  const canSeekLine = $derived(onSeek !== undefined && durationMs > 0 && (column || shown === "wide"));
  function seekLine(line: LyricLine): void {
    if (line.timestampMs === null || line.timestampMs === undefined) return;
    onSeek?.(lyricSeekFraction(line.timestampMs, durationMs, offsetMs));
  }

  /** The lines on the clip, as drawn: none where the page says that it failed, with its "Try again"; of the size the way gives them, coming as the list's own goes. */
  const captionScale = $derived((at.textPx / CAPTION.sizes[0]) * captionFit(at));
  /** In its form from the first step of the way there, unseen: where it goes is by its height (`to`). */
  const captionShown = $derived((placed.caption !== null || at.caption > 0.001) && !page.ad && !panelOpen && pageFailure === null && lines.length > 0 && synced);

  /** How far from its place the current line is drawn on the way: as far as it is in the list (`slide`), and the less of the
   *  list there is the less, since the bar's line and the clip's rest in their place. The list and those two all go by it: each
   *  by its own, a line that began on the way to the bar was seen twice, up to 50 px apart. */
  const slideShare = $derived(listAlpha(at.bar) * listAlpha(at.caption));
  const slides = $derived(flight === null ? 0 : slide * drawn.scale * slideShare);
  /** Where the bar's line is, and the clip's: on the way, over the current one, and it starts where that one's first row does, in the middle
   *  in one column. */
  const barLineY = $derived(at.lineY + slides);
  /** The instrumental's dots on the way, as drawn; and in what is drawn `scale` times as big. */
  const dots = $derived(dotsBetween(at.bar ?? 0, DOCK.linePx * BAR_LINE.line));
  const dotsIn = (scale: number) => ({ size: dots.size / scale, gap: dots.gap / scale, down: dots.down / scale });
  const firstRow = $derived(currentLineId === null ? undefined : firstRows.get(currentLineId));
  const firstRowEm = $derived(firstRow === undefined || lay === null ? 0 : firstRow.width / lay.fontPx);
  /** The line on the clip is the same drawing as the one it turns into, the bar's or the list's: whole in one row, both of them. */
  const captionOne = $derived(captionWhole && (at.bar > 0 ? barBreaks.length === 0 : (firstRow?.whole ?? false)));
  const captionAlpha = $derived(captionSeen(at, captionOne) * linesByClip(at.home));
  /** The line on the clip, as a row: it turns into the bar's as the list's does. */
  const captionRow = $derived(!leftList && at.caption > 0);
  const captionEm = $derived(captionWhole ? captionW / CAPTION.sizes[0] : 0);
  /** How much wider than laid out the list's row and the bar's line are drawn as they turn into each other: WebKitGTK rounds the
   *  width of each letter by the size of the type, and the same line laid out at the two sizes ended up to 6 px apart. The line on
   *  the clip and the list's too: that one is as wide as this one by the time both are seen. */
  const stretch = $derived.by(() => {
    // The interlude's dots are no letters: each row's have a size of their own.
    if (flight !== null && at.bar === 0 && listShown && !currentLine?.isInstrumental && captionEm > 0 && firstRow?.whole && firstRowEm > 0)
      return { list: 1, bar: 1, clip: 1 + (firstRowEm / captionEm - 1) * Math.min(1, Math.max(0, (1 - at.caption) / 0.2)) };
    const own = captionRow ? captionEm : firstRow?.whole ? firstRowEm : 0;
    if (flight === null || own === 0 || !cut?.em) return { list: 1, bar: 1, clip: 1 };
    const em = own + (cut.em - own) * (at.bar ?? 0);
    return { list: em / own, bar: em / cut.em, clip: em / own };
  });
  const firstRowW = $derived(captionRow ? captionW * captionScale * stretch.clip : currentLine?.isInstrumental ? instrumentalRowWidth(dots.size, dots.gap) : firstRowEm * at.textPx);
  const barTextX = $derived(at.textX + (flight === null ? 0 : rowShare(at.centre, at.bar ?? 0, firstRow?.fromRight ?? false) * (at.textW - firstRowW)));
  const rowsWay: RowsWay = $derived({
    left: rowShare(at.centre, at.bar ?? 0, false),
    right: rowShare(at.centre, at.bar ?? 0, true),
    measure: drawn.measure,
    rest: 1 - barLineAlpha(at.bar ?? 0),
    stretch: stretch.list,
  });

  const px = (value: number) => `${value}px`;
  const boxOf = (x: number, y: number, width: number, height: number) => `left:${x}px;top:${y}px;width:${Math.max(0, width)}px;height:${Math.max(0, height)}px`;
  /** A text drawn at `now`'s size and place, laid out at the size it goes to: only a transform changes on the way. */
  function text(x: number, y: number, width: number, size: number, goesTo: number) {
    const scale = flight === null ? 1 : size / goesTo;
    const turn = scale === 1 ? "" : `transform:scale(${scale});`;
    return `left:${x}px;top:${y}px;width:${Math.max(0, width / scale)}px;font-size:${goesTo}px;line-height:${META_LINE};${turn}`;
  }
  const drag = $derived(clip && !column ? undefined : "");
  const looksSharp = $derived(shown === "column" && flight === null);
  const sheet = $derived(Math.min(1, Math.max(0, at.sheet)));
  const coverFilter = $derived(sheet > 0.001 ? `blur(${SHARP_BACKDROP.blurPx * sheet}px) brightness(${1 - (1 - SHARP_BACKDROP.brightness) * sheet})` : undefined);
  const listOpacity = $derived(panelOver ? (placed.caption !== null ? undefined : listAlpha(at.bar ?? 0) * lyricsBesideHome(at.bar ?? 0, at.home)) : at.bar > 0 || at.lyrics < 1 || at.caption > 0 || at.home > 0 ? listAlpha(at.bar ?? 0) * Math.max(0, at.lyrics) * listSeen(at, besideRest) * lyricsBesideHome(at.bar ?? 0, at.home) * (at.topShade > 0 ? linesByClip(at.home) : 1) : undefined);
  const shades = $derived(shadesOf(at));
  /** How much of Home's shelves is seen, under all this. */
  const homeSeen = $derived(homeAlpha(at.home));
  /** Between the bar and one column the cover is on its way to be the whole window: its far edges melt, or they would cross
   *  the window as two hard lines. */
  const coverMask = $derived.by(() => {
    const bar = at.bar ?? 0;
    if (flight === null || sheet < 0.001 || bar < 0.01 || bar > 0.99) return undefined;
    const melts = 45 * Math.min(1, 4 * bar * (1 - bar));
    return `linear-gradient(to right, #000 ${100 - melts}%, transparent), linear-gradient(to bottom, #000 ${100 - melts}%, transparent)`;
  });
  const pillShown = $derived(pill !== null && !panelOpen && (placed.caption !== null ? !page.ad : lines.length > 0 && listShown));
  const pillAlpha = $derived(Math.max(0, (placed.caption !== null ? 1 : at.lyrics) * listAlpha(at.bar ?? 0)));
  const expandLabel = $derived(expandTo === "twoColumn" ? t("expandWide") : t("expandColumn"));
  /** The lyrics leave for what the first opening has in their place. */
  const TOUR_FADE_MS = 350;
  /** Under the clip the search's field has the column's edges, and the rows are 4 px out, as ever. */
  const listInset = $derived(surface === "clipColumn" ? BOTTOM_BLOCK.marginX - SEARCH.fieldInsetX : 0);
  /** The search and the queue come in the place the window opens for them, and never as a cut. */
  const soft = () => ({ duration: placed.caption !== null ? 160 : 0 });
  /** How the clip's foot melts into the window's background: half a wave, which has no edge at either end. */
  const MELT = Array.from({ length: 9 }, (_, i) => [i / 8, +((1 - Math.cos((Math.PI * i) / 8)) / 2).toFixed(3)] as const);
  const progressLook = $derived(column ? COLUMN_BLOCK.progress : PROGRESS);
</script>

<!-- `data-player-size` is the size the layout was computed from: the e2e reads a layout once it says the size the
     window was given. `data-form-moving`: on its way between two forms. -->
<div
  class="playing window-shape"
  class:ptc={shown === "column" || shown === "wide"}
  class:yt={clip}
  class:dock={shown === "bar"}
  class:returns
  class:under={surface === "clipColumn"}
  style:transform={follows !== null ? `translateY(${follows})` : lowered > 0.01 ? `translateY(${lowered}px)` : undefined}
  style:clip-path={follows !== null && aside?.grown === false ? `inset(${aside.up}px 0 0 0)` : undefined}
  style:width={flight === null ? undefined : px(at.w)}
  style:height={flight === null ? undefined : px(at.h)}
  data-floors={shown === "column" ? "sharp" : "blurred"}
  data-form-moving={flight === null ? undefined : ""}
  data-clip-through={open ? "" : undefined}
  data-player-layout={placed.player?.mode}
  data-player-size="{size.width}x{size.height}"
  data-player-status={clip ? status.status : undefined}
  data-player-reason={clip && status.status === "failed" ? status.reason : undefined}
  data-player-tinted={clip ? String(behindRead) : undefined}
  data-player-backdrop={clip ? String(behindRead) : undefined}
  data-tauri-drag-region={drag}
>
  <!-- The window's one background, behind everything, laid out for the size it goes to and stretched on the way. -->
  <div class="playing__behind" style="width:{size.width}px;height:{size.height}px;{flight === null ? '' : `transform:scale(${at.w / Math.max(1, size.width)}, ${at.h / Math.max(1, size.height)})`}" style:opacity={homeSeen > 0 ? 1 - homeSeen : undefined} style:clip-path={open ? holeAt({ x: at.coverX, y: at.coverY, width: at.coverW, height: at.coverH }, size) : undefined}>
    <Backdrop src={behind} aspect={cover !== null ? "square" : "16:9"} look={looksSharp ? "sharp" : "blurred"} covered={looksSharp && cover !== null} bind:cellsRead={behindRead} />
  </div>

  {#if at.home > 0 && homeSong}<div class="home-bar" style:height="{HOME.bar}px" style:background={SONG.fill} style:opacity={homeSeen}></div>{/if}

  <!-- The cover: the column's whole background, the square of two columns, the bar's. Under the video, its picture. -->
  <div
    class="cover"
    class:ptc__cover={shown === "wide"}
    class:is-empty={cover === null}
    style={boxOf(at.coverX, at.coverY, at.coverW, at.coverH)}
    style:border-radius={px(Math.max(0, at.coverR))}
    style:opacity={at.coverA < 1 ? Math.max(0, at.coverA) : undefined}
    style:box-shadow={at.shadow > 0.001 ? `0 ${at.shadowY}px ${Math.max(0, at.shadowBlur)}px rgba(0,0,0,${at.shadow})` : undefined}
    style:visibility={clip && flight === null ? "hidden" : undefined}
    style:mask-image={coverMask}
    style:-webkit-mask-image={coverMask}
    style:background={cover === null ? `rgba(255,255,255,${0.12 * (1 - sheet)})` : undefined}
    data-tauri-drag-region={drag}
  >
    {#if cover !== null}
      <img src={cover} alt="" style:filter={coverFilter} style:transform={sheet > 0.001 ? `scale(${1 + (SHARP_BACKDROP.scale - 1) * sheet})` : undefined} data-tauri-drag-region={drag} />
      {#if sheet > 0.001}<div class="cover__veil" style:background={veilGradient(SHARP_BACKDROP)} style:opacity={sheet} data-tauri-drag-region={drag}></div>{/if}
    {:else if sheet < 1}
      <!-- Decorative: it carries no contrast mark. -->
      <span style:opacity={1 - sheet}><StrokeIcon name="note" size={Math.round(Math.min(at.coverW, at.coverH) / (tall ? 4 : 2))} /></span>
    {/if}
  </div>

  {#if framed}
    {#each placed.player?.bands ?? [] as band, index (index)}
      <div class="yt__band" style={boxOf(band.x, band.y, band.width, band.height)} data-player-band data-tauri-drag-region></div>
    {/each}
    {#if placed.player}
      <div class="yt__strip" style={boxOf(placed.player.strip.x, placed.player.strip.y, placed.player.strip.width, placed.player.strip.height)} data-strip-shape={placed.player.stripShape} data-tauri-drag-region></div>
    {/if}
    <div class="clip" style:z-index={front ? FRONT : undefined} style:opacity={open ? UNSEEN : flight === null ? undefined : Math.min(1, Math.max(0, at.clip))}>
      <PlayerFrame radius={Math.max(0, at.coverR)} shadow={at.shadow > 0.001 ? `0 ${at.shadowY}px ${Math.max(0, at.shadowBlur)}px rgba(0,0,0,${at.shadow})` : undefined} rect={{ x: at.coverX, y: at.coverY, width: at.coverW, height: at.coverH }} still={still && flight === null} placeholder={fixture} thumbnail={clipStill ?? thumbnail} fills={clipStill !== null} failure={pageFailure && { text: t(pageFailure), retry: t(againKey(status)), onRetry: onPlay }} />
    </div>
  {/if}

  {#if at.melt > 0.001}
    <!-- The window's background again, a still picture, over the clip's foot. -->
    {@const [sx, sy] = [at.w / Math.max(1, size.width), at.h / Math.max(1, size.height)]}
    {@const [from, to] = meltOf(at, size.height)}
    {@const melts = `linear-gradient(to bottom, ${MELT.map(([share, alpha]) => `rgba(0,0,0,${alpha}) ${from + (to - from) * share}px`).join(",")})`}
    <div class="playing__behind" style="width:{size.width}px;height:{size.height}px;transform:scale({sx}, {sy})" style:opacity={Math.min(1, at.melt) * (1 - homeSeen)} style:mask-image={melts} style:-webkit-mask-image={melts} data-clip-melt>
      <Backdrop src={behind} aspect={cover !== null ? "square" : "16:9"} look="blurred" />
    </div>
  {/if}
  {#if at.topShade > 0.001 || at.footShade > 0.001}
    {@const lower = shades.scale < 1 ? `transform:scaleY(${shades.scale})` : ""}
    <div class="shades" style={boxOf(shades.x, shades.y, shades.width, shades.height)}>
      {#if at.topShade > 0.001}<div class="shade" style="top:0;height:{IMMERSIVE.top.end}px;background:{TOP_SHADE};transform-origin:top;{lower}" style:opacity={Math.min(1, at.topShade) * (1 - homeSeen)} data-clip-shade="top"></div>{/if}
      {#if at.footShade > 0.001}<div class="shade" style="bottom:0;height:{IMMERSIVE.foot.end}px;background:{FOOT_SHADE};transform-origin:bottom;{lower}" style:opacity={Math.min(1, at.footShade) * (1 - homeSeen)} data-clip-shade="foot"></div>{/if}
    </div>
  {/if}
  {#if panelOver && placed.caption !== null && !page.ad && adRoom === null}<div class="shade" style="top:0;bottom:0;background:rgba(0,0,0,{IMMERSIVE.panel})" transition:fade={{ duration: 200 }} {@attach letGoOnLeaving} data-clip-shade="panel"></div>{/if}
  {#if captionShown}
    <div class="caption-place" style:opacity={captionAlpha} in:fadeAsSeen={{ duration: flight === null ? 200 : 0 }} out:fadeAsSeen={{ duration: 140 }} {@attach letGoOnLeaving}>
      <Caption
        line={currentLine}
        next={captionNext}
        {language}
        {wordIndex}
        positionMs={positionMs - offsetMs}
        endsAtMs={lineEndsAtMs}
        x={at.textX + captionAside(at) + (at.textW - captionRoom * captionScale * stretch.clip) / 2}
        width={captionRoom}
        bottom={barLineY + captionH * captionScale}
        scale={captionScale}
        stretch={stretch.clip}
        shift={(rowShare(asideBy(at) > 0 ? 1 : at.centre, at.bar ?? 0, false) - 0.5) * (at.textW - captionW * captionScale * stretch.clip)}
        nextAlpha={nextSeen(at)}
        onTheWay={flight !== null}
        bind:height={captionH}
        bind:wide={captionW}
      />
    </div>
  {/if}

  {#if adShown}
    <!-- A clip's is the clip's own, also on its way. -->
    <div class="ad" style={clip && flight !== null ? boxOf(at.coverX, at.coverY, at.coverW, at.coverH) : boxOf(at.adX, at.adY, at.adW, at.adH)} style:border-radius={px(Math.max(0, at.adR))} style:opacity={at.bar > 0 ? chromeShown : undefined} data-ad-place data-tauri-drag-region></div>
  {/if}

  <!-- The lyrics, their states, the queue or the search, in the form's own rectangle. -->
  {#if panelOver || (listShown && lay !== null)}
    {@const lay = laid}
    {@const room = (panelOver && placed.caption !== null) || (panelOpen && flight === null) ? placed.room : { x: box.lyricsX + (box === besideRest ? listAside(at, box) : 0), y: box.lyricsY, width: box.lyricsW, height: box.lyricsH }}
    <div
      class="lyrics"
      class:ptc__body={!clip || panelOver}
      class:yt__panel={clip && !panelOver}
      class:is-beside={placed.player?.mode === "beside"}
      style={boxOf(room.x, room.y, room.width, room.height)}
      style:--list-side="{shown === "wide" || placed.player?.mode === "beside" ? LIST.sideBesideX : LIST.sideX}px"
      style:opacity={listOpacity}
      style:visibility={listOpacity === 0 ? "hidden" : undefined}
      style:mask-image={melted}
      style:-webkit-mask-image={melted}
      transition:fadeAsSeen={soft()} {@attach letGoOnLeaving}
      role={clip ? "tabpanel" : undefined}
      data-tauri-drag-region={(clip && !column) || panelOpen ? undefined : ""}
    >
      {#if tour?.instead}
        {@render tour.instead()}
      {:else if panelOpen}
        <div class="lyrics__panel ptc__panel" style:padding-inline="{listInset}px">
          {#if panels.panel === "queue"}
            <div class="lyrics__queue" style:padding-bottom={clip && !panelOver ? undefined : `${SEARCH_FIELD.bar.bottom}px`}>
              <QueuePanel {queue} {current} kept={panels} radio={player} {onAutoplay} onSearch={() => void panels.goSearch(false)} lead={placed.player ? queueLead(placed.player.mode, placed.room.height) : 0} onOp={onQueue} />
            </div>
          {:else}
            <SearchPanel session={panels.search} onPlay={clip ? onPlayResult : onChoose} onAdd={onAddResult} under={placed.player?.mode === "below" || surface === "clipColumn" ? "strip" : "bar"} />
          {/if}
        </div>
      {:else if lines.length > 0}
        <div class="lyrics__body" out:fade={{ duration: tour ? TOUR_FADE_MS : 0 }} {@attach letGoOnLeaving} style="width:{lay.width}px;height:{lay.height}px;{flight === null ? '' : `transform:translate(${drawn.x}px,${drawn.y + slides - slide * drawn.scale}px) scale(${drawn.scale})`}">
          <LyricLines
            bind:this={lyricLines}
            {lines}
            {currentLineId}
            {synced}
            {positionMs}
            calibrationOffsetMs={offsetMs}
            fontPx={lay.fontPx}
            padX={lay.padX}
            centred={lay.centred}
            shadow={shown === "column" || moving ? LYRICS.columnShadow : null}
            backdrop={shown === "column" ? "sharp" : "blurred"}
            anchor={lay.anchor}
            anchorEdge={lay.anchorEdge}
            pill={pill !== null}
            reserveBand
            above={beyond.above}
            below={beyond.below}
            {moving}
            dots={flight === null ? null : dotsIn(drawn.scale)}
            way={flight === null ? null : rowsWay}
            bare={flight !== null}
            end={lay.end}
            {aux}
            {language}
            {stage}
            onSeekLine={canSeekLine ? seekLine : undefined}
            drag={!clip || column}
          />
        </div>
      {:else if clip}
        <div class="lyrics__panel" style:padding-inline="{listInset}px">
          <PlayerLyrics {phase} {cause} {retrying} {queue} {current} lead={placed.player ? queueLead(placed.player.mode, placed.room.height) : 0} {onQueue} {onRetry} />
        </div>
      {:else}
        <LyricsStates {phase} {hasTrack} />
      {/if}
    </div>
  {/if}
  {#if pillShown && pill !== null}
    <div class="lyrics__pill" style={boxOf(at.lyricsX, at.lyricsY, at.lyricsW, at.lyricsH)} style:opacity={pillAlpha < 1 ? pillAlpha : undefined} style:visibility={pillAlpha === 0 ? "hidden" : undefined}>
      <SyncPill text={pill.text} label={pill.label} percent={pill.percent} kind={pill.kind} top={at.pillY - at.lyricsY} left={at.pillX - at.lyricsX} right={laid.right} centre={at.pillCentre} measure={at.pillW} dark={isOver(surface)} retry={pill.retry} {onRetry} sync />
    </div>
  {/if}

  {#if column}
    <div class="block" style="left:{BOTTOM_BLOCK.marginX}px;right:{BOTTOM_BLOCK.marginX}px;bottom:{BOTTOM_BLOCK.marginBottom}px;height:{bottomBlockHeight()}px" data-optic="bottom-block" data-tauri-drag-region></div>
  {/if}
  {#if shown === "wide"}
    <div class="ptc__meta" style={boxOf(at.titleX, at.titleY, at.titleW, at.transportY + at.transportH / 2 - at.titleY)} data-tauri-drag-region></div>
  {/if}

  <!-- The title and the artist: in the bar, the title only while there is no line, nor the dots, in its place. -->
  {#if shown !== "bar" || flight !== null || (center !== "line" && !currentLine?.isInstrumental)}
    <span class="text" class:leaves={textLeaves} class:rests={flight === null} dir="auto" style={text(at.titleX, at.titleY, at.titleW, at.titlePx, placed.at.titlePx)} style:font-weight={flight === null ? at.titleWeight : inSteps(at.titleWeight, WEIGHT_STEP)} style:opacity={at.title < 1 ? Math.max(0, at.title) : undefined} data-contrast={textLeaves ? undefined : shown === "bar" ? "current" : "meta"} data-content data-tauri-drag-region
      >{shown === "bar" && center === "idle" ? t("nothingPlaying") : shownTitle}</span
    >
  {/if}
  {#if shownDetail !== "" && (shown !== "bar" || flight !== null)}
    <span
      class="text text--detail"
      class:leaves={textLeaves}
      class:rests={flight === null}
      style={text(at.artistX, at.artistY, at.artistW, at.artistPx, placed.at.artistPx)}
      style:font-weight={note?.alert ? STRIP_ALERT.weight : undefined}
      style:color={note?.alert ? `rgba(255,255,255,${noteSeen})` : `rgba(255,255,255,${Math.max(0, at.artist)})`}
      data-contrast={textLeaves ? undefined : "meta"}
      data-content={note ? undefined : ""}
      data-player-note={note ? "" : undefined}
      data-note-alert={note?.alert ? "" : undefined}
      data-tauri-drag-region
    >
      <!-- Decorative: the text beside it says the player is loading. -->
      {#if note?.spinner}<span class="text__spinner" style:opacity={noteSeen < 1 ? noteSeen : undefined} aria-hidden="true"></span>{/if}<span class="text__in" dir="auto" data-tauri-drag-region>{shownDetail}</span>
      {#if retries}<button class="text__retry" type="button" data-action="retryPlayer" onclick={onTryAgain}><span data-contrast="control">{t(againKey(status))}</span></button>{/if}
    </span>
  {/if}

  {#if there("progress")}
    <div class="progress-place" class:is-bar={shown === "bar"} style="left:{at.progressX}px;top:{at.progressY}px;width:{Math.max(0, at.progressW)}px" style:opacity={at.progress < 1 ? at.progress : undefined} data-tauri-drag-region>
      <ProgressBar song={stage.track} {positionMs} {durationMs} onSeek={column || shown === "wide" ? onSeek : undefined} height={Math.max(0, at.progressH)} look={{ ...progressLook, timeAlpha: progressLook.timeAlpha * Math.max(0, at.times) }} scale={(flight === null ? at.timesPx : inSteps(at.timesPx, SIZE_STEP)) / progressLook.timePx} showTimes={shown !== "bar" || flight !== null} />
    </div>
  {/if}

  {#if at.transport > 0.001}
    <div class="transport-place" style="left:{at.transportX}px;top:{at.transportY}px;height:{at.transportH}px" style:opacity={at.transport < 1 ? at.transport : undefined} data-tauri-drag-region>
      <Transport {isPlaying} size={shown === "bar" ? "bar" : placed.player?.stripShape === "row" ? "compact" : "regular"} glyphs={{ play: at.play, skip: at.skip, gap: at.gap }} {onPrevious} {onPlayPause} {onNext} covered={covered === "queue" ? null : covered} />
    </div>
  {/if}
  {#if surface === "bar" || at.bar > 0}
    <!-- Never seen: the bar's line in the bar's own room and type, to see where it wraps. A pixel less, for what a line in
         pieces may take more. -->
    <div class="bar-measure" dir="auto" style="width:{Math.max(0, barWidth - 1)}px;font-size:{DOCK.linePx}px;line-height:{BAR_LINE.line};font-weight:{DOCK.lineWeight}" aria-hidden="true" bind:this={barMeasure}>{barText}</div>
  {/if}
  {#snippet sung(row: number)}
    {#each barRows.pieces[row] ?? [] as { index, piece, text } (index)}<span style={whiteInk(text, WORD_TONE_ALPHAS[piece.tone])} data-contrast={textLeaves ? undefined : wordMark("current", piece.tone)} data-tauri-drag-region>{text}</span>{/each}
  {/snippet}
  {#if at.bar > 0}
    <!-- The bar's own: its line, that line's end or the one after it, and the button that expands it. -->
    {#if center === "line" || currentLine?.isInstrumental}
      {@const scale = at.textPx / DOCK.linePx}
      <div
        class="bar-line"
        class:leaves={textLeaves}
        class:rests={flight === null}
        dir={cut?.dir ?? "auto"}
        lang={barLine === null ? undefined : lineLanguage(language, barLine.text)}
        style="left:{barTextX}px;top:{barLineY}px;width:{Math.max(0, (at.lyricsX + at.lyricsW - barTextX) / scale)}px;font-size:{DOCK.linePx}px;line-height:{BAR_LINE.line};font-weight:{DOCK.lineWeight};{flight === null ? '' : `transform:scale(${scale * stretch.bar},${scale})`}"
        style:opacity={flight === null ? undefined : barLineAlpha(at.bar) * barSeen(at, captionOne) * chromeAlpha(at.home)}
        data-contrast={textLeaves || pieces.length > 0 ? undefined : "current"}
        data-content
        data-tauri-drag-region
      >
        {#if barNote === null && barLine === null && currentLine?.isInstrumental}
          {@const own = dotsIn(scale)}
          <span class="bar-line__dots" style:padding-top="{own.down}px" data-tauri-drag-region><InstrumentalDots startMs={currentLine.timestampMs ?? 0} endsAtMs={lineEndsAtMs} positionMs={positionMs - offsetMs} size={own.size} gap={own.gap} /></span>
        {:else if pieces.length > 0}
          {@render sung(0)}
        {:else}
          {barRows.text[0]}
        {/if}
      </div>
    {/if}
    {#if barHasNext && (barBreaks.length > 0 || barNext !== null)}
      {@const scale = at.textPx / DOCK.linePx}
      {@const ends = barBreaks.length > 0}
      <!-- Letters that touch recede whole, by the row's own opacity (`isJoined`). -->
      {@const whole = !ends && isJoined(barNext ?? "")}
      <!-- The current line's end, in its own ink; or the next lyric line, which recedes as every line off the current one
           does (`inactive`). Both in the same row, so that nothing moves from one lyric line to the next. -->
      <div
        class="bar-line"
        class:leaves={textLeaves}
        class:rests={flight === null}
        dir={ends ? cut?.dir : "auto"}
        lang={ends ? (barLine === null ? undefined : lineLanguage(language, barLine.text)) : lineLanguage(language, barNext ?? "")}
        style="left:{barTextX}px;top:{barLineY + (DOCK.linePx * BAR_LINE.line + BAR_LINE.gap) * scale}px;width:{Math.max(0, at.lyricsX + at.lyricsW - barTextX)}px;font-size:{DOCK.nextPx}px;line-height:{BAR_LINE.next};{ends ? `font-weight:${DOCK.endWeight}` : whole ? '' : `color:rgba(255,255,255,${DOCK.nextAlpha})`}"
        style:opacity={whole ? (textLeaves ? 0 : DOCK.nextAlpha) * (flight === null ? 1 : barOnlyAlpha(at.bar) * barSeen(at, captionOne)) : flight === null ? undefined : barOnlyAlpha(at.bar) * barSeen(at, captionOne)}
        data-contrast={textLeaves ? undefined : !ends ? "inactive" : pieces.length > 0 ? undefined : "current"}
        data-bar-row={ends ? "end" : "next"}
        data-content
        data-tauri-drag-region
      >
        {#if !ends}
          {barNext}
        {:else if pieces.length > 0}
          {@render sung(1)}
        {:else}
          {barRows.text[1]}
        {/if}
      </div>
    {/if}
    <button
      class="expand"
      type="button"
      style="right:{DOCK.padX}px;top:{at.transportY}px;height:{Math.min(at.h, placed.at.h, HEIGHT_DOCK)}px;width:{TRANSPORT.bar.skip + 12}px"
      style:color={TOP_BAR.activeColor}
      style:opacity={flight === null ? undefined : expandAlpha(at.bar)}
      onclick={onExpand}
      title={expandLabel}
      aria-label={expandLabel}
      data-action="expand"
    >
      <StrokeIcon name="expand" size={TRANSPORT.bar.skip} contrast="control" />
    </button>
    <!-- The window's bottom edge stays its resize: this strip has no drag mark. -->
    <div class="bar-edge" style:height="{DOCK_RESIZE_EDGE}px" aria-hidden="true"></div>
  {/if}

  <!-- At the ends of the transport's row, each at a point of it: the queue, and the speaker, whose pill is over the rest, the bar's line too. -->
  {#if there("queue")}
    <div class="row-end" style="left:{at.queueX}px;top:{at.queueY}px" style:opacity={at.queue < 1 ? at.queue : undefined}>
      <QueueButton queue={{ lit: panels.panel === "queue", onPress: () => panels.press("queue") }} size={at.queueSize} covered={covered === "queue"} />
    </div>
  {/if}
  {#if there("captionButton")}
    <div class="row-end" style="left:{at.captionX}px;top:{at.queueY}px" style:opacity={at.captionButton < 1 ? at.captionButton : undefined}>
      <CaptionButton on={lyricsOnVideo} size={at.queueSize} onPress={onLyricsOnVideo} />
    </div>
  {/if}
  {#if rating && there("rate")}
    <div class="row-end" style="left:{at.rateX}px;top:{at.rateY}px" style:opacity={at.rate < 1 ? at.rate : undefined}>
      <Rating {rating} size={at.rateSize} apart={at.rateApart} covered={rateCovered} />
    </div>
  {/if}
  {#if volume && there("speaker")}
    <div class="row-end" style="left:{at.speakerX}px;top:{at.speakerY}px" style:opacity={at.speaker < 1 ? at.speaker : undefined}>
      <Volume {volume} size={at.speakerSize} width={placed.pill.width} flat={clip} solid={isOver(surface)} still={flight === null} bind:open={volumeOpen} />
    </div>
  {/if}

  {#if shown !== "bar" || chromeShown > 0.001}
    <!-- Across the window, above the lyrics, whose rectangle starts under it, and never over the video. -->
    <div class="chrome" class:yt__top={clip} style="width:{at.w}px;height:{TOP_BAR.height}px" style:opacity={chromeShown < 1 ? chromeShown : undefined} style:pointer-events={shown === "bar" ? "none" : undefined} data-regular-chrome={clip ? undefined : ""}>
      <PlayerChrome panel={panels.panel} onPanel={(tab) => panels.press(tab)} {onHide} {onMinimize} onHome={chromeHome ? undefined : onHome} forms={chromeButtons} {viewAlpha} panels={tour === null} searches={!chromeHome} queue={chromeHome} account={chromeHome ? account : undefined} onSkip={tour?.onSkip} />
    </div>
  {/if}
</div>

<style>
  .playing {
    position: relative;
    width: 100%;
    height: 100%;
    color: #fff;
    /* The rounded edge, its own layer and its clip: `.window-shape` (tokens.css). */
  }
  .playing__behind {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: 0 0;
    pointer-events: none;
  }
  .cover,
  .home-bar,
  .lyrics,
  .lyrics__pill,
  .block,
  .ptc__meta,
  .yt__strip,
  .yt__band {
    position: absolute;
    box-sizing: border-box;
  }
  .home-bar {
    right: 0;
    bottom: 0;
    left: 0;
  }
  .cover {
    display: grid;
    place-items: center;
    overflow: hidden;
    -webkit-mask-composite: source-in;
    mask-composite: intersect;
    color: rgba(255, 255, 255, 0.6);
  }
  .cover img,
  .cover__veil {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .shades {
    position: absolute;
    overflow: hidden;
    pointer-events: none;
  }
  .shade,
  .caption-place {
    position: absolute;
    right: 0;
    left: 0;
    pointer-events: none;
  }
  .caption-place {
    top: 0;
    bottom: 0;
    overflow: hidden;
  }
  .ad {
    position: absolute;
    background: #000;
  }
  .clip {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .clip > :global(*) {
    pointer-events: auto;
  }
  .lyrics {
    overflow: hidden;
  }
  .lyrics__body {
    position: absolute;
    top: 0;
    left: 0;
    transform-origin: 0 0;
  }
  .lyrics__panel,
  .lyrics__queue {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    min-height: 0;
  }
  .lyrics__panel > :global(*),
  .lyrics__queue > :global(*) {
    flex: 1;
    min-height: 0;
  }
  .lyrics__pill {
    pointer-events: none;
  }
  .lyrics__pill > :global(*) {
    pointer-events: auto;
  }
  .text,
  .bar-line {
    position: absolute;
    overflow: hidden;
    color: #fff;
    /* On the left whatever the script, whose own end is the one cut (`dir`). */
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    transform-origin: 0 0;
  }
  .rests {
    transition: opacity 0.16s ease;
  }
  .leaves {
    opacity: 0;
  }
  .text--detail {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .text__in {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .text__retry {
    flex: none;
    padding: 0;
    border: 0;
    color: #fff;
    background: none;
    font: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 2px;
    cursor: pointer;
  }
  .text__retry:focus-visible {
    outline-offset: -2px;
  }
  .text__spinner {
    flex: none;
    width: 11px;
    height: 11px;
    box-sizing: border-box;
    border: 1.5px solid rgba(255, 255, 255, 0.25);
    border-top-color: rgba(255, 255, 255, 0.85);
    border-radius: 50%;
    animation: text-spin 0.9s linear infinite;
  }
  .bar-line,
  .bar-measure {
    letter-spacing: -0.01em;
  }
  .bar-measure {
    position: absolute;
    top: 0;
    left: 0;
    visibility: hidden;
    overflow-wrap: anywhere;
    pointer-events: none;
  }
  .bar-line__dots {
    display: block;
    box-sizing: border-box;
    height: 1.2em;
  }
  /* Where the text would be, as in the lyrics: the line after it starts there too. */
  .bar-line__dots :global(.instr) {
    margin-inline: 0;
  }
  .progress-place {
    position: absolute;
  }
  .progress-place.is-bar {
    pointer-events: none;
  }
  .transport-place {
    position: absolute;
    display: flex;
    transform: translate(-50%, -50%);
  }
  .row-end {
    position: absolute;
    width: 0;
  }
  .transport-place > :global(.transport) {
    height: 100%;
  }
  .expand {
    position: absolute;
    display: grid;
    place-items: center;
    padding: 0;
    border: 0;
    background: none;
    transform: translateY(-50%);
    cursor: pointer;
  }
  .expand:focus-visible {
    border-radius: 6px;
  }
  .bar-edge {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
  }
  .chrome {
    position: absolute;
    top: 0;
    left: 0;
    z-index: 20;
  }
  /* With the lyrics under the clip only the top bar was behind it. */
  .returns > :is(.chrome, .shade, .shades),
  .returns:not(.under) > :is(.text, .lyrics, .lyrics__pill, .progress-place, .transport-place, .row-end) {
    animation: returns 0.2s ease;
  }
  @keyframes returns {
    from {
      opacity: 0;
    }
  }
  @keyframes text-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .text__spinner {
      animation: none;
    }
    .rests {
      transition: none;
    }
    .returns > * {
      animation: none;
    }
  }
</style>
