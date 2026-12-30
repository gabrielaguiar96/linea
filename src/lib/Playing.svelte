<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/PlayingTwoCol.svelte e src/lib/DockBar.svelte (a tela "tocando", a barra e o modo YouTube numa árvore só, desde 2026-12-24) -->
<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { flushSync, onDestroy, type Snippet, tick, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { type AccountButton, HOME, SONG } from "../home/home";
  import type { QueueOp, SearchResult, WirePlayer } from "./state";
  import type { Panels } from "../player/panels.svelte";
  import PlayerChrome from "../player/PlayerChrome.svelte";
  import PlayerFrame from "../player/PlayerFrame.svelte";
  import PlayerLyrics from "../player/PlayerLyrics.svelte";
  import QueuePanel from "../player/QueuePanel.svelte";
  import SearchPanel from "../player/SearchPanel.svelte";
  import { PagePlace } from "../player/pagePlace.svelte";
  import { PAGE_FAILURES, UNPLAYABLE_REASONS, againKey, queueLead, shownText } from "../player/queue";
  import { SEARCH_FIELD } from "../player/searchFit";
  import { letGoOnLeaving } from "./animations";
  import { artworkFor } from "./artwork";
  import Backdrop from "./Backdrop.svelte";
  import { HEIGHT_DOCK } from "./design";
  import { leapsOf } from "./crossing";
  import { DOCK, DOCK_RESIZE_EDGE, dockCenter } from "./dock";
  import type { FormButtons } from "./forms";
  import { t } from "./i18n";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import { isJoined, whiteInk } from "./joined";
  import { type LyricLine, dotsBetween, instrumentalRowWidth } from "./instrumental";
  import { NO_STAGE, type Stage } from "./lineStep";
  import { BOTTOM_BLOCK, COLUMN_BLOCK, LIST, LYRICS, META_LINE, PROGRESS, SHARP_BACKDROP, STRIP_ALERT, TOP_BAR, TRANSPORT, bottomBlockHeight, fadeMask, veilGradient, wordMark } from "./look";
  import LyricLines, { type FirstRow } from "./LyricLines.svelte";
  import LyricsStates from "./LyricsStates.svelte";
  import { lineLanguage } from "./lyricLanguage";
  import type { LyricsPhase, NoLyricsCause } from "./lyricsPhase";
  import { type Flight, type Measures, SIZE_STEP, WEIGHT_STEP, away, during, inSteps, landed, speeds } from "./morph";
  import { BAR_LINE, type LyricsLay, type PlayingSurface, barLineAlpha, barOnlyAlpha, barTextWidth, chromeAlpha, expandAlpha, homeAlpha, listAlpha, lyricsBesideHome, placesOf } from "./places";
  import ProgressBar from "./ProgressBar.svelte";
  import { type RowsWay, breaksOf, cutAt, piecesAt, rowShare } from "./rows";
  import { pictureAt } from "../player/thumb";
  import { type Stamp, stamped } from "./stamp";
  import StrokeIcon from "./StrokeIcon.svelte";
  import SyncPill from "./SyncPill.svelte";
  import Transport from "./Transport.svelte";
  import { lyricSeekFraction } from "./transport";
  import QueueButton from "./QueueButton.svelte";
  import Rating, { type RatingFace } from "./Rating.svelte";
  import Volume, { type VolumeFace } from "./Volume.svelte";
  import { WORD_TONE_ALPHAS, wordPieces } from "./wordHighlight";

  /**
   * The window while something plays, in all its forms: one column, two columns with the cover (Music) or the clip
   * (Video), and the bar. One tree: the cover, the title, the artist, the progress, the transport and the lyrics are
   * the same elements in every form, each where the table says (`places.ts`), and between two forms they go from one
   * place to the other on one spring (`morph.ts`), with the window. Nothing leaves and comes back.
   *
   * - The cover is the column's whole background, nearly sharp (`SHARP_BACKDROP`); on the way to two columns it draws in
   *   to a square, and the blur and the veil go. Under it is the blurred backdrop the other forms wear. The clip opens the
   *   square to 16:9 and the picture becomes the video's; the page that plays comes over it only once it stays (`still`).
   * - The lyrics are laid out at once as the form they go to draws them, and drawn, by a transform, where they were: what
   *   goes from one place to the other is the current line. Every form's text is as wide in em (`LYRICS.em`), so no line
   *   wraps again. In the bar the list hands its current line to the bar's own, at the same place and size. A line longer
   *   than the bar's room ends in the row under it, where the next line is for one that fits (`barTail`).
   * - An ad is never hidden: in the clip's place, in the cover's, or, in one column, where the lyrics wait. The bar, which
   *   has no room for one, says there is one, as the artist's line does everywhere.
   * - Linea's Home is one more place to go to and come from (`surface` "home"), for the way alone: the song's pieces go to the
   *   bar at its foot, and the shelves, which the App has under all this, are seen as the background goes.
   * - Nothing sits over the video: no glass, scrim, drag area or control. The rectangles never overlap it.
   *
   * The App asks for a flight around the change it makes: `depart`, the change, `arrive`.
   */
  let {
    surface,
    size,
    still,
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
    /** For the bar: the line after the current one, when the current one ends, and its word being sung. */
    nextLine: string | null;
    lineEndsAtMs: number | null;
    wordIndex: number | null;
    /** The pill over the lyrics (`cuedSyncPill`, App's, drawn by `syncPillKind`), or `null`. */
    pill: { text: string; kind: "working" | "done" | "plain"; label?: string | null; percent?: number | null } | null;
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
  const clip = $derived(surface === "youtube");

  /** What the player says in the artist's place, beside the clip: loading (quietly), failed, or why the item cannot
   *  play (both an alert). The page's own failures are said in the video's place, which is empty then. */
  const status = $derived(player?.status ?? { status: "idle" as const });
  const pageFailure = $derived(status.status === "failed" ? (PAGE_FAILURES[status.reason] ?? null) : null);
  const note = $derived.by((): { text: string; spinner: boolean; alert: boolean } | null => {
    if (!clip) return null;
    if (status.status === "loading") return { text: t("playerLoading"), spinner: true, alert: false };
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
      volume: volume !== null,
      rate: rating !== null,
      queue: tour === null,
      homeSong,
    }),
  );
  const shown = $derived(placed.shown);
  /** A form with a list of lyrics, and not the bar's line nor Home. */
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

  const to = $derived<Measures>(shown === "bar" ? { ...placed.at, ...ends } : { ...placed.at, ...ends, lineY: placed.at.lyricsY + lineIn });
  const at = $derived(flight === null ? to : during(flight, to, clock));
  /** A piece stays in the page while it leaps, seen or not: what has the keyboard, or is held, is not lost on the way. */
  const there = (piece: "progress" | "queue" | "rate" | "speaker") => at[piece] > 0.001 || placed.at[piece] > 0.001;
  /** An alert is whole white, and the spinner is no text: they come and go with the artist, whose place they have. */
  const noteSeen = $derived(Math.min(1, Math.max(0, at.artist / BOTTOM_BLOCK.artistAlpha)));
  /** The lyrics as laid out: the tall form's, and on the way to the bar still the one before it. */
  let before: LyricsLay | null = null;
  const lay = $derived(placed.lyrics === null ? before : (before = placed.lyrics));
  const listShown = $derived(lay !== null && (tall || flight !== null));
  /** How the lyrics are drawn: at rest, as laid out. */
  const drawn = $derived.by(() => {
    if (lay === null || flight === null) return { scale: 1, x: 0, y: 0 };
    const scale = at.textPx / lay.fontPx;
    return { scale, x: at.textX - lay.padX * scale - at.lyricsX, y: at.lineY - lineIn * scale - at.lyricsY };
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
    const top = listShown ? (lyricLines?.lineTop() ?? 0) : 0;
    const slid = listShown ? (lyricLines?.slid() ?? 0) : 0;
    const lineY = !listShown ? at.lineY : flight === null ? at.lyricsY + top : at.lineY + slides - slid * drawn.scale * listAlpha(at.bar);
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
    if (lyricLines !== null) firstRows = lyricLines.cutRows();
  }
  /** The page off the clip's place, or the ad's, before the way there: `leave` says the window is no longer still. By the
   *  place itself (`PagePlace`), or the page put away would read as the ad's end, and its box would go for a moment. */
  export async function uncover(leave: () => void) {
    const covers = clip || page.ad;
    leave();
    flushSync();
    if (covers) await page.sent;
  }
  /** The content's own size now, which is not the window's on the way. */
  export const content = () => ({ width: at.w, height: at.h });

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
    lyricLines?.wholeRows();
    if (tall && lyricLines !== null && lay !== null) {
      // The lines rest where the new form puts them, before the first frame of the way (`LyricLines`' follow ticks).
      const settle = async () => {
        lyricLines?.measure();
        flushSync();
        for (let i = 0; i < 4; i++) await tick();
      };
      beyond = { above: 0, below: 0 };
      await settle();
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

  let resting: ReturnType<typeof setTimeout> | undefined;
  /** Every piece where it goes, at once. */
  export function rest() {
    cancelAnimationFrame(frame);
    flight = null;
    lyricLines?.wholeRows();
    lyricLines?.slideAlone();
    beyond = { above: 0, below: 0 };
    resting = setTimeout(() => (moving = false), 400);
  }
  onDestroy(() => {
    cancelAnimationFrame(frame);
    clearTimeout(resting);
  });

  // --- The clip, and the ad wherever it goes ---
  $effect(() => {
    const rect = still && flight === null ? placed.ad : null;
    page.keep(rect, clip);
  });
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
  /** One picture behind everything in every form, so it never changes with the form: the song's cover, or the video's. */
  const behind = $derived(cover ?? thumbnail);
  let behindRead = $state(false);

  const chromeShown = $derived(chromeAlpha(at.bar ?? 0));
  /** The top bar's buttons, which the bar has none of: on the way there, the ones it had. */
  let lastForms: FormButtons | null = null;
  const chromeForms = $derived(surface === "bar" ? untrack(() => lastForms) : (lastForms = forms));
  let wasHome = false;
  const chromeHome = $derived(surface === "bar" ? untrack(() => wasHome) : (wasHome = surface === "home"));
  const canSeekLine = $derived(onSeek !== undefined && durationMs > 0 && (shown === "column" || shown === "wide"));
  function seekLine(line: LyricLine): void {
    if (line.timestampMs === null || line.timestampMs === undefined) return;
    onSeek?.(lyricSeekFraction(line.timestampMs, durationMs, offsetMs));
  }

  /** How far from its place the current line is drawn on the way: as far as it is in the list (`slide`), and the less of the
   *  list there is the less, since the bar's line rests in its place. The list and the bar's line both go by it: each by its
   *  own, a line that began on the way to the bar was seen twice, up to 50 px apart. */
  const slides = $derived(flight === null ? 0 : slide * drawn.scale * listAlpha(at.bar));
  /** Where the bar's line is: on the way, over the current one, and it starts where that one's first row does, in the middle
   *  in one column. */
  const barLineY = $derived(at.lineY + slides);
  /** The instrumental's dots on the way, as drawn; and in what is drawn `scale` times as big. */
  const dots = $derived(dotsBetween(at.bar ?? 0, DOCK.linePx * BAR_LINE.line));
  const dotsIn = (scale: number) => ({ size: dots.size / scale, gap: dots.gap / scale, down: dots.down / scale });
  const firstRow = $derived(currentLineId === null ? undefined : firstRows.get(currentLineId));
  const firstRowEm = $derived(firstRow === undefined || lay === null ? 0 : firstRow.width / lay.fontPx);
  const firstRowW = $derived(currentLine?.isInstrumental ? instrumentalRowWidth(dots.size, dots.gap) : firstRowEm * at.textPx);
  const barTextX = $derived(at.textX + (flight === null ? 0 : rowShare(at.centre, at.bar ?? 0, firstRow?.fromRight ?? false) * (at.textW - firstRowW)));
  /** How much wider than laid out the list's row and the bar's line are drawn as they turn into each other: WebKitGTK rounds the
   *  width of each letter by the size of the type, and the same line laid out at the two sizes ended up to 6 px apart. */
  const stretch = $derived.by(() => {
    if (flight === null || !firstRow?.whole || firstRowEm === 0 || !cut?.em) return { list: 1, bar: 1 };
    const em = firstRowEm + (cut.em - firstRowEm) * (at.bar ?? 0);
    return { list: em / firstRowEm, bar: em / cut.em };
  });
  const rowsWay: RowsWay = $derived({
    left: rowShare(at.centre, at.bar ?? 0, false),
    right: rowShare(at.centre, at.bar ?? 0, true),
    measure: at.textW / drawn.scale,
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
  const drag = $derived(clip ? undefined : "");
  const looksSharp = $derived(shown === "column" && flight === null);
  const sheet = $derived(Math.min(1, Math.max(0, at.sheet)));
  const coverFilter = $derived(sheet > 0.001 ? `blur(${SHARP_BACKDROP.blurPx * sheet}px) brightness(${1 - (1 - SHARP_BACKDROP.brightness) * sheet})` : undefined);
  const listOpacity = $derived(at.bar > 0 || at.lyrics < 1 || at.home > 0 ? listAlpha(at.bar ?? 0) * Math.max(0, at.lyrics) * lyricsBesideHome(at.bar ?? 0, at.home) : undefined);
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
  const pillShown = $derived(pill !== null && lines.length > 0 && !panelOpen && listShown);
  const expandLabel = $derived(expandTo === "twoColumn" ? t("expandWide") : t("expandColumn"));
  /** The lyrics leave for what the first opening has in their place. */
  const TOUR_FADE_MS = 350;
  const progressLook = $derived(shown === "column" ? COLUMN_BLOCK.progress : PROGRESS);
</script>

<!-- `data-player-size` is the size the layout was computed from: the e2e reads a layout once it says the size the
     window was given. `data-form-moving`: on its way between two forms. -->
<div
  class="playing window-shape"
  class:ptc={shown === "column" || shown === "wide"}
  class:yt={clip}
  class:dock={shown === "bar"}
  style:width={flight === null ? undefined : px(at.w)}
  style:height={flight === null ? undefined : px(at.h)}
  data-floors={shown === "column" ? "sharp" : "blurred"}
  data-form-moving={flight === null ? undefined : ""}
  data-player-layout={placed.player?.mode}
  data-player-size="{size.width}x{size.height}"
  data-player-status={clip ? status.status : undefined}
  data-player-reason={clip && status.status === "failed" ? status.reason : undefined}
  data-player-tinted={clip ? String(behindRead) : undefined}
  data-player-backdrop={clip ? String(behindRead) : undefined}
  data-tauri-drag-region={drag}
>
  <!-- The window's one background, behind everything, laid out for the size it goes to and stretched on the way. -->
  <div class="playing__behind" style="width:{size.width}px;height:{size.height}px;{flight === null ? '' : `transform:scale(${at.w / Math.max(1, size.width)}, ${at.h / Math.max(1, size.height)})`}" style:opacity={homeSeen > 0 ? 1 - homeSeen : undefined}>
    <Backdrop src={behind} aspect={cover !== null ? "square" : "16:9"} look={looksSharp ? "sharp" : "blurred"} bind:cellsRead={behindRead} />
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
    <div class="clip" style:opacity={flight === null ? undefined : Math.min(1, Math.max(0, at.clip))}>
      <PlayerFrame rect={{ x: at.coverX, y: at.coverY, width: at.coverW, height: at.coverH }} still={still && flight === null} placeholder={fixture} {thumbnail} failure={pageFailure && { text: t(pageFailure), retry: t(againKey(status)), onRetry: onPlay }} />
    </div>
  {/if}

  {#if adShown}
    <div class="ad" style={boxOf(at.adX, at.adY, at.adW, at.adH)} style:border-radius={px(Math.max(0, at.adR))} style:opacity={at.bar > 0 ? chromeShown : undefined} data-ad-place data-tauri-drag-region></div>
  {/if}

  <!-- The lyrics, their states, the queue or the search, in the form's own rectangle. -->
  {#if listShown && lay !== null}
    {@const room = panelOpen && flight === null ? placed.room : { x: at.lyricsX, y: at.lyricsY, width: at.lyricsW, height: at.lyricsH }}
    <div
      class="lyrics"
      class:ptc__body={!clip}
      class:yt__panel={clip}
      class:is-beside={placed.player?.mode === "beside"}
      style={boxOf(room.x, room.y, room.width, room.height)}
      style:--list-side="{shown === "wide" || placed.player?.mode === "beside" ? LIST.sideBesideX : LIST.sideX}px"
      style:opacity={listOpacity}
      style:visibility={listOpacity === 0 ? "hidden" : undefined}
      style:mask-image={melted}
      style:-webkit-mask-image={melted}
      role={clip ? "tabpanel" : undefined}
      data-tauri-drag-region={clip || panelOpen ? undefined : ""}
    >
      {#if tour?.instead}
        {@render tour.instead()}
      {:else if panelOpen}
        <div class="lyrics__panel ptc__panel">
          {#if panels.panel === "queue"}
            <div class="lyrics__queue" style:padding-bottom={clip ? undefined : `${SEARCH_FIELD.bar.bottom}px`}>
              <QueuePanel {queue} {current} kept={panels} radio={player} {onAutoplay} onSearch={() => void panels.goSearch(false)} lead={placed.player ? queueLead(placed.player.mode, placed.room.height) : 0} onOp={onQueue} />
            </div>
          {:else}
            <SearchPanel session={panels.search} onPlay={clip ? onPlayResult : onChoose} onAdd={onAddResult} under={placed.player?.mode === "below" ? "strip" : "bar"} />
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
            drag={!clip}
          />
        </div>
      {:else if clip}
        <PlayerLyrics {phase} {cause} {retrying} {queue} {current} lead={placed.player ? queueLead(placed.player.mode, placed.room.height) : 0} {onQueue} {onRetry} />
      {:else}
        <LyricsStates {phase} {hasTrack} />
      {/if}
    </div>
    {#if pillShown && pill !== null}
      <div class="lyrics__pill" style={boxOf(at.lyricsX, at.lyricsY, at.lyricsW, at.lyricsH)} style:opacity={listOpacity} style:visibility={listOpacity === 0 ? "hidden" : undefined}>
        <SyncPill text={pill.text} label={pill.label ?? null} percent={pill.percent ?? null} kind={pill.kind} top={at.pillY - at.lyricsY} left={at.pillX - at.lyricsX} right={lay.right} centre={at.centre} measure={at.textW} sync />
      </div>
    {/if}
  {/if}

  {#if shown === "column"}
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
      <ProgressBar song={stage.track} {positionMs} {durationMs} onSeek={shown === "column" || shown === "wide" ? onSeek : undefined} height={Math.max(0, at.progressH)} look={{ ...progressLook, timeAlpha: progressLook.timeAlpha * Math.max(0, at.times) }} scale={(flight === null ? at.timesPx : inSteps(at.timesPx, SIZE_STEP)) / progressLook.timePx} showTimes={shown !== "bar" || flight !== null} />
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
        style:opacity={flight === null ? undefined : barLineAlpha(at.bar) * chromeAlpha(at.home)}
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
        style:opacity={whole ? (textLeaves ? 0 : DOCK.nextAlpha) * (flight === null ? 1 : barOnlyAlpha(at.bar)) : flight === null ? undefined : barOnlyAlpha(at.bar)}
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
  {#if rating && there("rate")}
    <div class="row-end" style="left:{at.rateX}px;top:{at.rateY}px" style:opacity={at.rate < 1 ? at.rate : undefined}>
      <Rating {rating} size={at.rateSize} apart={at.rateApart} covered={rateCovered} />
    </div>
  {/if}
  {#if volume && there("speaker")}
    <div class="row-end" style="left:{at.speakerX}px;top:{at.speakerY}px" style:opacity={at.speaker < 1 ? at.speaker : undefined}>
      <Volume {volume} size={at.speakerSize} width={placed.pill.width} flat={clip} still={flight === null} bind:open={volumeOpen} />
    </div>
  {/if}

  {#if shown !== "bar" || chromeShown > 0.001}
    <!-- Across the window, above the lyrics, whose rectangle starts under it, and never over the video. -->
    <div class="chrome" class:yt__top={clip} style="width:{at.w}px;height:{TOP_BAR.height}px" style:opacity={chromeShown < 1 ? chromeShown : undefined} style:pointer-events={shown === "bar" ? "none" : undefined} data-regular-chrome={clip ? undefined : ""}>
      <PlayerChrome panel={panels.panel} onPanel={(tab) => panels.press(tab)} {onHide} {onMinimize} onHome={chromeHome ? undefined : onHome} forms={chromeForms} panels={tour === null} searches={!chromeHome} queue={chromeHome} account={chromeHome ? account : undefined} onSkip={tour?.onSkip} />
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
  }
</style>
