<script lang="ts">
  // The floating window: one state event in, one surface out (spec 4.1). The surfaces are the
  // ported ones; this file only derives their props and turns their gestures into `control_media`.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
  import { flushSync, onMount, tick, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { letGoOnLeaving } from "./lib/animations";
  import AttachedStrip from "./lib/AttachedStrip.svelte";
  import FloatingPanel from "./lib/FloatingPanel.svelte";
  import IdleScreen from "./lib/IdleScreen.svelte";
  import { forgetReading } from "./lib/LyricLines.svelte";
  import type { VolumeFace } from "./lib/Volume.svelte";
  import type { RatingFace } from "./lib/Rating.svelte";
  import { KEY_EVENT, type WindowKey, onMac, windowKey } from "./lib/shortcuts";
  import { VolumeControl, volumeShortcut } from "./lib/volume";
  import NoLyricsScreen from "./lib/NoLyricsScreen.svelte";
  import Playing from "./lib/Playing.svelte";
  import { activeLineId, steadyLineId } from "./lib/activeLine";
  import { artworkFor } from "./lib/artwork";
  import { COMPACT_DEBOUNCE_MS, compactSize, restoreStillValid, STATE_TICK_MS } from "./lib/autoCompact";
  import { DOCK_DEFAULT_HEIGHT, nextLyricLine } from "./lib/dock";
  import { fixtureFor } from "./lib/fixtures";
  import { FIRST_SETTINGS, type Form, type FormButton, type FormButtons, type Picture, type TallForm, type Turning, type WindowSettings, fitClip, formOf, kept, press, recordingOf, sizeOf, stillTurning, turnTo } from "./lib/forms";
  import { IDLE, TOP_BAR } from "./lib/look";
  import { locale, t } from "./lib/i18n";
  import { type Hold, armHold, consumeHold, seekArrived } from "./lib/hold";
  import { retryLyrics, retryShown } from "./lib/retry";
  import { instrumentalDisplayLines, instrumentalEndsAtMs, type LyricLine } from "./lib/instrumental";
  import type { Stage } from "./lib/lineStep";
  import { nextChange } from "./lib/nextChange";
  import { isPlaying } from "./lib/places";
  import { interpolatedPositionMs } from "./lib/playhead";
  import { type Stamp, stamped } from "./lib/stamp";
  import { applyState, type Clock, clockInput, initialView, type QueueOp, type SearchResult, trackKey, transportPlaying, type WirePlayer, type WireState, type WireVolume } from "./lib/state";
  import { StateFeed, type StateNews } from "./lib/stateFeed";
  import {
    compactFor,
    fixWindowAt,
    isWindowSize,
    lyricsPhaseFor,
    playerSizeToKeep,
    isClip,
    surfaceFor,
    WINDOW_MIN_SIZE,
  } from "./lib/surface";
  import { type SurfaceAction, toControl } from "./lib/surfaceAction";
  import { cuedSyncPill } from "./lib/syncPillCue.svelte";
  import { currentWordIndex } from "./lib/wordHighlight";
  import { type BeforeAd, windowForAd } from "./player/adWindow";
  import { painted, paintedAt, through } from "./player/through.svelte";
  import { near } from "./player/fit";
  import type { AdRoom } from "./player/immersive";
  import { PANEL_RADIUS, isOver } from "./player/layers";
  import { playerMinSize } from "./player/layout";
  import { againKey, PAGE_FAILURES, shownText, UNPLAYABLE_REASONS } from "./player/queue";
  import { LOOK_AGAIN_MS, type WindowNow, looked, placeOf } from "./player/modeWindow";
  import { Panels } from "./player/panels.svelte";
  import Home from "./home/Home.svelte";
  import { type Account, accountOf, begins, HOME_MIN, HOME_SIZE, type HomeNews, newest, SHEET, type SheetOf, type SignIn } from "./home/home";
  import SignInSheet from "./home/SignInSheet.svelte";
  import demoCover from "./onboarding/cover.jpg?inline";
  import Ink from "./onboarding/Ink.svelte";
  import { DEMO_SIZES, demoActs, demoSettings, demoView, formAt as formOfVerse, type Offer, seen, SONG_MS, songFrom, songLines, SUNG_MS } from "./onboarding/onboarding";
  import Places from "./onboarding/Places.svelte";
  import RegularWindow from "./player/RegularWindow.svelte";
  import { createSearchSession } from "./player/search";

  /** As `#linea`'s transition. */
  const STRIP_FADE_MS = 120;
  type Size = { width: number; height: number };
  type Settings = WindowSettings;

  /** `?fixture=<name>&tone=<dark|light|white|thumbnail>` renders a fixed surface (the snapshot rig); it changes nothing else. */
  const fixture = (() => {
    const query = new URLSearchParams(location.search);
    const tone = query.get("tone");
    return fixtureFor(query.get("fixture") ?? "", tone === "light" || tone === "white" || tone === "thumbnail" ? tone : "dark");
  })();

  /** `&form=immersive|clipColumn|youtube`: the form the rig shows the clip in; an ad's in the first two with `&ad=on`, the
   *  window as the shot sizes it, and `&ratio=` the clip's own shape. */
  const rig = fixture === null ? null : new URLSearchParams(location.search);
  const rigClip = (["immersive", "clipColumn"] as const).find((form) => form === rig?.get("form")) ?? "youtube";
  const rigAd = rig?.get("ad") === "on";
  /** `&volume=open`: the rig sees the pill, which opens under the pointer or with the focus alone. */
  const volumeHeld = rig?.get("volume") === "open";

  /** `&rating=`: the rig's song can be liked and disliked, and was, or is on its way out, or has an ad over it. */
  const ratingHeld = ((): Partial<WirePlayer> => {
    const held = fixture === null ? null : new URLSearchParams(location.search).get("rating");
    const after = ((fixture?.youtube ?? fixture?.regular?.queue)?.current ?? 0) + 1;
    switch (held) {
      case "none":
      case "liked":
      case "disliked":
        return { rates: true, rating: held };
      case "leaving":
        return { rates: true, rating: "disliked", leavingTo: after };
      case "ad":
        return { rates: true, rating: "liked", ad: true };
      default:
        return {};
    }
  })();

  /** What the players say. */
  let heard = $state(initialView);
  /** The first opening's own song (`onboarding/`), which the window shows as it would any player's: its clock, whether the
   *  places to listen have the lyrics' place already, the form the person picked, and the settings to go back to. */
  let demo = $state.raw<{ clock: Clock; places: boolean; picked: Form | null; own: Settings } | null>(null);
  const demoLines = songLines(locale());
  /** What the window shows. */
  const view = $derived(demo === null ? heard : demoView(locale(), demoLines, demoCover, demo.clock));
  /** The cover as loaded (`null`: it could not be), stamped with its URL: shown only while that URL is the track's. */
  let coverLoad = $state<Stamp<string | null>>(null);
  let now = $state(Date.now());
  /** The window's size or, on its way between two forms, the one it goes to (`change`). */
  let size = $state<Size>({ width: window.innerWidth, height: window.innerHeight });
  let settings = $state<Settings>(FIRST_SETTINGS);
  /** The saved settings and the first state have arrived (`openFirst`): before that a locked bar reads as unlocked
   *  and a track as none, so nothing is drawn and the mini-player's rule decides nothing (`compactFor`). */
  let settingsLoaded = $state(false);
  /** The window is on screen, with its first screen at its size: only `openFirst` sizes it before that. */
  let opened = $state(false);
  /** What Rust tells of the state, put together. */
  const feed = new StateFeed(
    () => invoke<StateNews | null>("state_now"),
    (state) => {
      // Before the first one worth deciding from (`first_state`, `settingsLoaded`), "no track" may only mean that it is
      // not known yet.
      if (opened) onState(state);
      else if (settingsLoaded) held = state;
    },
  );
  /** The last state that came while it opens: `openFirst` takes it when it can still size the window for it. */
  let held: WireState | null = null;
  /** Nobody can see the window. */
  let hidden = $state(document.hidden);
  /** After a seek, show the target until the player reports it (or a few reports pass). */
  let seekHold = $state<Hold<number> | null>(null);
  /** After play/pause, show the asked state until the player reports it: the state has it a moment later,
   *  and a second click before it would otherwise send the same action again. */
  let playHold = $state<Hold<boolean> | null>(null);
  let seekShownAt = $state<{ positionMs: number; atMs: number } | null>(null);

  const hasTrack = $derived(fixture ? (fixture.hasTrack ?? true) : view.title !== null);
  const lyrics = $derived(fixture ? { phase: fixture.lyricsPhase ?? "found", cause: fixture.noLyricsCause ?? "track" } : lyricsPhaseFor(view.status));
  // Strings, so they only notify when they change: `lyrics` is a new object at every state, and an effect keyed on it
  // would restart before its debounce ever fired.
  const lyricsPhase = $derived(lyrics.phase);
  /** What there is to tell of the lyrics to who does not see them: that they are looked for, and that there are none. */
  const lyricsSaid = $derived.by(() => {
    if (!hasTrack || surface === "home") return "";
    if (lyricsPhase === "resolving") return t("loadingLyrics");
    return lyricsPhase === "none" ? t(lyrics.cause === "stalled" ? "stalledTitle" : "noLyrics") : "";
  });
  /** Linea's YouTube player: the fixture's queue in the rig, the state's otherwise. */
  const RIG_PLAYER: WirePlayer = { queue: [], current: null, status: { status: "idle" }, shown: true, visible: true, frameReady: true, session: 0, loadingPlays: false, autoplay: true, automatic: 0, radio: "idle", ad: false };
  const rigQueue = fixture?.regular?.queue;
  const player = $derived<WirePlayer | null>(
    rigQueue
      ? { ...RIG_PLAYER, ...rigQueue.radio, ...ratingHeld, queue: rigQueue.items, current: rigQueue.current }
      : fixture?.youtube
      ? {
          ...RIG_PLAYER,
          ...fixture.youtube.radio,
          ...ratingHeld,
          queue: fixture.youtube.queue,
          current: fixture.youtube.current,
          status: fixture.youtube.status,
          ad: rigAd || ratingHeld.ad === true,
          loadingPlays: fixture.youtube.status.status === "loading" && fixture.isPlaying,
        }
      : view.player,
  );
  /** The item of Linea's player that is the window's track; `null` when the track is another player's. */
  const playerItem = $derived(player === null || player.current === null || (!fixture && view.videoId === null) ? null : (player.queue[player.current] ?? null));
  /** The other recording, just asked for: the player turns to it in a moment, or once its ad is over. */
  let turning = $state.raw<Turning | null>(null);
  /** The clip's width by its height, once its player says; until then, as nearly all are. */
  const clipRatio = $derived(Number(rig?.get("ratio")) || (player?.picture ? player.picture[0] / player.picture[1] : 16 / 9));
  /** The recording that plays, or is to; `null` for another player's track. */
  const recording = $derived(playerItem === null ? null : turning?.ids.includes(playerItem.videoId) ? turning.view : recordingOf(playerItem, player?.clip));
  /** What the tall forms show of this track. */
  const picture = $derived<Picture>(recording === "video" ? "clip" : "cover");
  /** What they show now: `picture`, once its turn comes (`settlePicture`). */
  let pictureShown = $state<Picture>("cover");
  /** The room the window has made for an ad, with the clip in one column (`settleAd`). */
  let adRoom = $state.raw<AdRoom | null>(rigAd && rigClip !== "youtube" ? { panel: rigClip === "immersive" && (fixture?.youtube?.tab ?? "lyrics") !== "lyrics" } : null);
  /** The window is the mini-player, until it has another form's size. */
  let mini = $state(false);
  /** The way Home, in the top bar; in the rig, only over the Home itself and where it is asked for. */
  const onHome = !fixture || fixture.surface === "home" || fixture.withHome ? goHome : undefined;
  /** The person is there: as the app opens with nothing playing, and by the house of the top bar. */
  let atHome = $state(fixture?.surface === "home");
  /** On the way to Home or back: both are drawn, Home under the pieces of the song's screen (`Playing`). */
  let passes = $state(false);
  /** Home's size as the window left it. */
  let homeLeft = $state.raw<Size | null>(null);
  /** The mark is over the window: the first opening's beginning. `sooner`: a song plays already, and is under it. */
  let ink = $state.raw<{ sooner: boolean } | null>(fixture?.onboarding?.ink === undefined ? null : { sooner: false });
  /** The places to listen are there. */
  const placesShown = $derived(demo?.places ?? fixture?.onboarding?.places ?? false);
  /** The sheet of Google's sign-in, over Home and over the places to listen; or of YouTube's question, over any screen. */
  let signIn = $state<SignIn>(fixture?.signIn ?? "closed");
  let sheetOf = $state<SheetOf>(fixture?.sheetOf ?? "account");
  /** The window is on the browser's video, or on its way there or back (`strip`): Rust has it, and nothing here sizes it. */
  let lent = $state(false);
  /** The strip is what the window shows. */
  let attached = $state(fixture?.surface === "attached");
  const surface = $derived(
    attached
      ? "attached"
      : fixture?.youtube
      ? rigClip
      : fixture?.surface === "idle"
      ? "idle"
      : fixture?.surface === "dock"
      ? "bar"
      : fixture?.surface === "twoColumn"
        ? "wide"
        : surfaceFor({ form: formOf(size, settings, pictureShown), hasTrack, phase: lyricsPhase, dockLocked: settings.dockLocked, clip: pictureShown === "clip", lyricsOnVideo: settings.lyricsOnVideo, mini, home: atHome }),
  );

  /** Only between Home and a form of the song's: one that ends, or has no lyrics, on the way has a screen of its own at once. */
  const passing = $derived(passes && (surface === "home" || isPlaying(surface)));
  /** The song's screen as drawn: in one of its forms, or on the way to Home. */
  const drawn = $derived(isPlaying(surface) ? surface : surface === "home" && passing ? "home" : null);
  const homeSize = $derived(surface === "home" ? size : (homeLeft ?? size));
  /** Home on the way: as big as the content is by then, its background filling that, and all of its shelves in it, smaller
   *  where there is less room, so that none is cut. */
  const homeWay = $derived.by(() => {
    const content = passing ? screen?.content() : undefined;
    if (!content) return null;
    const scale = Math.min(content.width / homeSize.width, content.height / homeSize.height);
    const x = (content.width - homeSize.width * scale) / 2;
    const fill = `translate(${-x / scale}px) scale(${content.width / homeSize.width / scale}, ${content.height / homeSize.height / scale})`;
    return {
      box: `width:${content.width}px;height:${content.height}px`,
      room: `width:${homeSize.width}px;height:${homeSize.height}px;transform:translate(${x}px) scale(${scale})`,
      fill,
    };
  });

  /** The play/pause button: what it shows and what a press asks (`transportPlaying` owns the rule). */
  const playing = $derived(fixture ? fixture.isPlaying : (playHold?.target ?? transportPlaying(view)));
  /** Whether the clock moves: the playhead and the seek display follow it, never the button, so a
   *  clock the player holds (a stalled ad) keeps holding the lyrics. */
  const clockMoves = $derived(fixture ? false : (playHold?.target ?? view.clock?.playing ?? false));
  const positionMs = $derived.by(() => {
    if (fixture) return fixture.positionMs;
    if (seekShownAt) {
      const shownAt = seekShownAt.positionMs + (clockMoves ? (now - seekShownAt.atMs) * (view.clock?.rate ?? 1) : 0);
      return Math.max(0, durationMs > 0 ? Math.min(durationMs, shownAt) : shownAt);
    }
    return view.clock ? interpolatedPositionMs(clockInput(view.clock), now) : 0;
  });
  const durationMs = $derived(fixture ? fixture.durationMs : (view.clock?.durationMs ?? 0));
  const synced = $derived(fixture ? (fixture.synced ?? true) : view.synced);
  const sync = $derived(fixture ? (fixture.sync ?? null) : view.sync);
  const offsetMs = $derived(fixture ? 0 : view.calibrationOffsetMs);
  const lines = $derived<LyricLine[]>(fixture ? fixture.lines : view.lines);
  // The surfaces add instrumental rows; the active line is resolved over that same list.
  const displayLines = $derived(instrumentalDisplayLines(lines, { synced, approximateTiming: false, durationMs }));
  /** The line on the screen, for the next one to be told by (`steadyLineId`). */
  let lit: string | null = null;
  const currentLineId = $derived.by(() => {
    if (fixture) return synced ? fixture.currentLineId : null;
    // Where the person asked to be is no late word of the clock.
    lit = seekShownAt ? activeLineId(displayLines, positionMs, offsetMs, synced) : steadyLineId(displayLines, lit, positionMs, offsetMs, synced);
    return lit;
  });
  // The pill over the lyrics: one rule (`pillFace`, its cue) and one owner, for every surface. The
  // gallery holds an ended sync's cue, so its shot never depends on the clock.
  const pill = cuedSyncPill(() => ({ lines, synced, sync, onClip: surface === "immersive" ? { ...lyrics, retrying } : null }), { hold: fixture !== null });
  const currentIndex = $derived(displayLines.findIndex((line) => line.id === currentLineId));

  const coverUrl = $derived(view.artwork.status === "found" ? view.artwork.url : null);
  const cover = $derived(stamped(coverLoad, coverUrl));
  /** There may be one, and it is not here yet. */
  const coverComes = $derived(view.artwork.status === "loading" || (coverUrl !== null && coverLoad?.key !== coverUrl));

  const shown = $derived({
    // Linea's player gives a video with no title yet by its id: it is a track, and the id is no title to read.
    title: fixture?.title ?? (view.videoId !== null && view.title !== null ? (shownText({ videoId: view.videoId }, view.title) ?? t("youtubeVideo")) : (view.title ?? "")),
    artist: fixture?.artist ?? view.artist ?? "",
    cover: fixture?.onboarding ? demoCover : (fixture?.cover ?? cover),
  });
  /** The lines' auxiliary lines (the romanization, and the translation of plan 6). */
  const aux = $derived(fixture ? (fixture.aux ?? null) : view.aux);
  const language = $derived(fixture ? (fixture.language ?? null) : view.language);

  /** The person's own jumps in this window: the lyrics go straight to where one lands. */
  let seeks = $state(0);
  const track = $derived(fixture ? "" : trackKey(view));
  /** What the lyrics' change of line depends on that only this window knows (`straight`). */
  const stage = $derived<Stage>({ track, seeks, hidden });
  /** Bumped at every action: a refusal only clears the holds of the action it answers. */
  let actionGeneration = 0;
  function clearHolds() {
    playHold = null;
    seekHold = null;
    seekShownAt = null;
  }

  function act(action: SurfaceAction) {
    if (fixture) return;
    if (demo !== null) {
      // No player hears of it.
      if (action.kind !== "playPause" && action.kind !== "play") seeks++;
      now = Date.now();
      demo = { ...demo, clock: demoActs(demo.clock, action, now) };
      return;
    }
    const request = toControl(action, playing);
    if (request.action === "play" || request.action === "pause") playHold = armHold(request.action === "play");
    if (request.action === "seek" && request.positionMs !== undefined) {
      seeks++;
      seekHold = armHold(request.positionMs);
      // From this very moment: with the clock's last frame, a little before it, a seek to a line's start showed the
      // line before for a frame.
      now = Date.now();
      seekShownAt = { positionMs: request.positionMs, atMs: now };
    }
    const generation = ++actionGeneration;
    void invoke<boolean>("control_media", { action: request.action, positionMs: request.positionMs }).then((applied) => {
      // The player refused: stop showing what it would have done.
      if (!applied && generation === actionGeneration) clearHolds();
    });
  }

  let loudness = $state<WireVolume | null>(null);
  const loud = new VolumeControl(
    (percent) => invoke<boolean>("set_volume", { percent }),
    () => invoke<number | null>("ask_volume"),
    (level) => (loudness = level),
  );
  /** The volume of whoever plays, for the forms that have a place for it: none in the first opening, whose song no player has. */
  const volume = $derived.by((): VolumeFace | null => {
    const level = fixture ? (fixture.onboarding ? null : fixture.volume === undefined ? 62 : fixture.volume) : demo !== null ? null : loudness;
    if (level === null) return null;
    if (fixture) return { level, held: volumeHeld, step: noop, to: noop, drag: noop, release: noop, mute: noop };
    return { level, step: (by) => loud.step(by), to: (to) => loud.to(to), drag: (to) => loud.drag(to), release: () => loud.release(), mute: () => loud.mute() };
  });

  /** "Try again" on lyrics that did not load: the track it was pressed on, from the press until the
   *  state shows its lyrics or the core answers "not found" (`retryShown`); shown only while that track
   *  is the one playing (the gallery's fixture sets it, since no one presses there). */
  let retryingTrack = $state<string | null>(null);
  const retrying = $derived(fixture ? (fixture.retrying ?? false) : retryShown(retryingTrack, trackKey(view), lyricsPhase));
  // The lyrics shown, or another track: the press is over.
  $effect(() => {
    if (retryingTrack !== null && !retryShown(retryingTrack, trackKey(view), lyricsPhase)) retryingTrack = null;
  });
  async function retryNow() {
    if (retrying) return;
    const track = trackKey(view);
    retryingTrack = track;
    // Found: kept until the state shows the lyrics (the next tick), so the pill never comes back enabled.
    const found = await retryLyrics();
    if (!found && retryingTrack === track) retryingTrack = null;
  }

  function seekToFraction(fraction: number) {
    if (durationMs > 0) act({ kind: "seek", positionMs: fraction * durationMs });
  }

  /** The window as it is, never as the page last saw it. */
  async function windowNow(): Promise<WindowNow> {
    const now = await invoke<Omit<WindowNow, "room"> & { room: Size | null }>("window_now");
    return { ...now, room: now.room ?? { width: Infinity, height: Infinity } };
  }

  /** Every size the program gives the window (`window_size.rs`): what it grew never puts it past its screen, and
   *  a drag from before it is forgotten. Answers with the size it really has then. At the end of a `way`, the size the
   *  window had for it: one that has another by then keeps it. */
  const resize = (next: Size, way: Size | null = null, stays: Stays = {}) => invoke<Size>("resize_window", { width: next.width, height: next.height, way, stays });
  /** What of the window keeps its place on the screen as it takes another size, besides its top left corner: its right end
   *  (`right`), or what is this far `down` from its top. */
  type Stays = { right?: boolean; down?: number };

  /** Window geometry changes run one at a time, in order: two chains never interleave. */
  let geometry: Promise<unknown> = Promise.resolve();
  function inWindow(operation: () => Promise<unknown>): void {
    geometry = geometry.then(operation).catch(() => {});
  }

  /** Release the fixed size of the no-lyrics mini-player. */
  async function unfix() {
    const appWindow = getCurrentWindow();
    await appWindow.setMaxSize(null);
    await appWindow.setMinSize(new LogicalSize(WINDOW_MIN_SIZE.width, WINDOW_MIN_SIZE.height));
  }

  // --- From one form to another ---
  let screen = $state<ReturnType<typeof Playing> | null>(null);
  /** The window has its own size. Between two forms it is bigger than what it shows, and its `resize` says nothing. */
  let still = $state(true);
  /** The change of form the window is on: a later one takes its place on the way. */
  let turn = 0;
  /** The desktop rounds the window and draws around it (`desktop.rs`): one frame, its own (`tokens.css`). */
  let framed = $state(false);
  /** The size the window was given for that way (`stretch_window`). */
  let stretched: Size | null = null;
  const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

  /** The page has the window's new size too: it comes a little after the window's. */
  function pageIs(wanted: Size): Promise<void> {
    const there = () => near({ width: window.innerWidth, height: window.innerHeight }, wanted, 1);
    if (there()) return Promise.resolve();
    return new Promise((resolve) => {
      const done = () => {
        clearTimeout(late);
        window.removeEventListener("resize", look);
        resolve();
      };
      const look = () => there() && done();
      const late = setTimeout(done, 300);
      window.addEventListener("resize", look);
    });
  }

  /** The window's own size again, `to`, once what it shows is there. `straight`: with no way before it. */
  async function landOn(to: Size, mine: number, straight = false, stays: Stays = {}) {
    if (still || mine !== turn) return;
    // The person took the border on the way (`stretch_window` forgets any drag from before it): the size is theirs. With
    // no way there was no time to: a drag the window still tells of is from before, and the form asked for takes its size.
    // A size that came from the desktop on the way stays too (`resize`).
    const now = straight ? null : await windowNow().catch(() => null);
    const theirs = now !== null && now.drag !== null;
    if (theirs && framed) await invoke("outline_window", { content: null }).catch(() => {});
    const has = theirs ? now.size : await resize(to, straight ? null : stretched, stays).catch(() => to);
    await pageIs(has);
    // As it landed, whoever gave it that size: until here the window's sizes are not heard (`onResize`).
    const landed = await windowNow().catch(() => null);
    if (mine !== turn) return;
    size = landed?.size ?? has;
    passes = false;
    hear();
  }

  /** The window's sizes are heard from here on (`onResize`), and it is asked for the one it has: one that came before told
   *  nobody, nor did a border dragged by then. */
  function hear() {
    still = true;
    const mine = turn;
    inWindow(async () => {
      const had = size;
      const now = await windowNow().catch(() => null);
      if (!still || mine !== turn) return;
      // One heard meanwhile is newer than this answer.
      if (now !== null && size === had && !near(size, now.size, 1)) size = now.size;
      if (now === null || now.drag !== null) await look();
    });
  }

  /**
   * The window goes to `to`, and `mutate` makes what it shows the new form. With a form of `Playing` on both sides the
   * content flies there (`morph.ts`), and the window only holds both on the way: it takes the biggest of each measure at
   * once and the exact size at the end, since sized at each step it was up to 86 px off what the page had drawn
   * (measured on Linux, `docs/plans/2026-12-24-modos-da-janela.md`). Hidden, under the first opening's mark, or with reduced
   * motion, straight there.
   * It answers once the way has begun, so another change can take its place.
   *
   * `ad`: the room the new form has for an ad. With none, the window gives back how far up it went for one.
   */
  async function change(to: Size, mutate: () => void, { ad = null, right = false }: { ad?: AdRoom | null; right?: boolean } = {}) {
    const stays = { right: right && opened, down: ad === null ? lifted : 0 };
    const shows = () => {
      if (ad === null) lifted = 0;
      adRoom = ad;
      mutate();
    };
    if (!opened || hidden || ink !== null || calm()) return straight(to, shows, stays);
    if (atHome) {
      // The song's screen comes over Home, with its pieces where Home has them.
      [homeLeft, passes] = [{ ...size }, true];
      flushSync();
    }
    const from = screen;
    if (from === null) return straight(to, shows, stays);
    const mine = ++turn;
    // No page over the clip's place, nor the ad's, from the first step on.
    await from.uncover(() => (still = false));
    const way = await invoke<{ from: [number, number]; by: [number, number]; size: Size }>("stretch_window", { content: from.content(), to, stays }).catch(() => null);
    // The window did not make room for the way: it goes there without one.
    if (way === null) return straight(to, shows, stays);
    stretched = way.size;
    if (screen !== from) {
      // What it showed is gone meanwhile (the track ended).
      [size, mini] = [to, false];
      shows();
      return landOn(to, mine);
    }
    from.depart();
    [size, mini] = [to, false];
    shows();
    if (atHome) passes = true;
    flushSync();
    if (screen !== from) return landOn(to, mine);
    await from.arrive({ ...way, framed }, () => inWindow(() => landOn(to, mine)));
  }
  /** The window at `to` at once, with the new form in it. */
  function straight(to: Size, mutate: () => void, stays: Stays = {}) {
    const mine = ++turn;
    still = false;
    screen?.rest();
    passes = false;
    [size, mini] = [to, false];
    mutate();
    return landOn(to, mine, true, stays);
  }
  // Out of sight there are no frames to go by, and a screen that is no more goes nowhere: the window takes its size.
  $effect(() => {
    const gone = opened && !still && (hidden || drawn === null);
    if (!gone || fixture) return;
    untrack(() => {
      screen?.rest();
      const mine = turn;
      // Its size by then: closed while the window made room for a form (`change`), that form is only on after this, and
      // the size from before it brought the old one back.
      inWindow(async () => {
        if (still || mine !== turn) return;
        screen?.rest();
        await landOn({ ...size }, mine);
      });
    });
  });

  /** The demonstration's are nobody's, and are not kept; nor is anything before the mark is gone, which says that the first
   *  opening was seen. */
  function saveSettings(next: Settings) {
    settings = next;
    if (demo === null && ink === null) void invoke("set_settings", { settings: next });
  }

  /** The sizes to go back to from a mini-player or from Home, the window's own then among them, whoever gave it. Never
   *  saved: only a drag of the border chooses a size to remember (`look`). */
  let away: Settings | null = null;

  /** The form of the window at `size`: the one the person had, under a mini-player or Home. */
  const formAt = (size: Size): Form => homeFrom?.form ?? compactForm ?? formOf(size, settings, pictureShown);

  /** The recordings asked for, in the order they were pressed. */
  let recorded: Promise<unknown> = Promise.resolve();
  /** A form's button, which never touches the player, or the other recording of the song (`press`'s table): that one plays
   *  from the same point, now and first in the next songs. */
  function pressed(button: FormButton) {
    if (fixture) return;
    // From now on: no verse comes before what was pressed.
    if (demo !== null && button !== "music" && button !== "video") demo = { ...demo, picked: press(button, { form: "one", twoColumns: settings.twoColumns }) };
    if (button === "music" || button === "video") {
      const asked = playerItem && (turning = turnTo(playerItem, button, turning));
      if (settings.playerView !== button) saveSettings({ ...settings, playerView: button });
      // The page leaves the clip's place first: as it turns to the song it is black.
      recorded = Promise.all([recorded, button === "music" ? screen?.placedPage() : null])
        .then(() => invoke("player_recording", { view: button }))
        .catch(() => {
          if (turning === asked) turning = null; // and not what was pressed after it
        });
      if (button === "music") return; // the window stays in its form (`settlePicture`)
    }
    inWindow(async () => {
      await look(); // a border let go of just now
      const now = await windowNow();
      const at = placeNow(now);
      const from = formAt(at);
      const form = press(button, { form: from, twoColumns: settings.twoColumns });
      if (demo !== null && button !== "video") demo = { ...demo, picked: form }; // after that border's
      const fixed = compactForm !== null;
      // The mini-player has no clip: from there it opens at once, also to the form it came from.
      const opens = fixed && button === "video" && hasTrack;
      if (form === from && !opens && !atHome) return;
      const shows = hasTrack ? picture : pictureShown;
      if (form === "bar") {
        const { width } = demo !== null ? { width: DEMO_SIZES.bar } : fixed ? sizeOf(from as TallForm, pictureShown, away ?? settings, now.room) : homeFrom?.form === "bar" ? homeFrom : at;
        away = null;
        await release();
        // Shown as a bar at once, locked: a resize event on the way never reads a tall locked bar (`still`).
        return change({ width, height: DOCK_DEFAULT_HEIGHT }, () => {
          leftHome();
          saveSettings({ ...settings, twoColumns: from === "two", dockLocked: true });
        });
      }
      await release();
      await take(form, shows, now.room, form === from && !atHome);
    });
  }

  /** The window's size as the person has it: on the way between two forms, the one it goes to. */
  const placeNow = (now: WindowNow): Size => (still ? placeOf(now) : { ...size });

  /** The window in a tall form that shows `shows`: at the person's size there, or the mini-player's when that is all its
   *  screen has. `same`: only the picture changes, and the window's right end stays where it is, with the hand that pressed. */
  async function take(form: TallForm, shows: Picture, room: Size, same = false) {
    const taken = () => {
      leftHome();
      pictureShown = shows;
      saveSettings({ ...settings, dockLocked: false, twoColumns: form === "two" });
    };
    const fixed = !hasTrack || (lyricsPhase === "none" && shows !== "clip");
    if (!fixed) {
      const ad = adFor(form, shows);
      const to = sizeOf(form, shows, away ?? settings, room, ad);
      away = null;
      return change(to, taken, { ad, right: same });
    }
    [adRoom, lifted] = [null, 0];
    taken();
    stop();
    [compactForm, mini] = [form, true];
    compactApplied = compactTarget();
    compactScreen = hasTrack ? "nolyrics" : "idle";
    await fixCompact(null, compactApplied);
  }

  // --- Linea's Home: a screen of its own over the form the window is in, which it goes back to ---
  /** There is music in the window (`begins`): not what was left paused as Linea opened. */
  let began = $state(false);
  /** The person came by the house: they leave by what they choose, not by what another player does. */
  let wentHome = false;
  /** That form, and the bar's width. */
  let homeFrom = $state<{ form: Form; width: number } | null>(null);
  /** The person goes on to a song: the one asked for (`null`, the one there is), and the one before it. */
  let going = $state<{ to: string | null; before: string | null } | null>(null);

  function goHome() {
    if (fixture) return;
    going = null;
    inWindow(async () => {
      if (atHome) return;
      await look();
      const now = await windowNow();
      const at = placeNow(now);
      const from = formAt(at);
      if (compactForm === null) away = kept(settings, at, from, pictureShown, adRoom);
      await release();
      wentHome = true;
      await enterHome(from, at, now.room);
    });
  }

  /** Home in the window at `at`: it grows to `HOME_SIZE` where it is smaller. */
  async function enterHome(from: Form, at: Size, room: Size, barWidth = at.width) {
    const side = (name: "width" | "height") => (at.width < HOME_SIZE.width || at.height < HOME_SIZE.height ? Math.min(room[name], HOME_SIZE[name]) : at[name]);
    // The first opening's song has nothing to go to there: it goes as Home comes under it (`demoLeaves`).
    await (demo !== null ? straight : change)({ width: side("width"), height: side("height") }, () => {
      homeFrom = { form: from, width: barWidth };
      atHome = true;
      if (demo !== null) endDemo();
      if (panels.panel === "search") panels.panel = "lyrics"; // Home has its own, and no 🔍 to close this one
    });
    await leastHome();
  }
  const leastHome = () => getCurrentWindow().setMinSize(new LogicalSize(HOME_MIN.width, HOME_MIN.height));

  // --- The first opening (`onboarding/`): the window as it is from then on, with a song of its own until there is another ---
  function startDemo() {
    // Its song waits for the mark to open. With reduced motion no form goes by, nor any verse: the places are there at once.
    demo = { clock: { ...songFrom(Date.now()), playing: false }, places: calm(), picked: null, own: settings };
    settings = demoSettings(settings);
    ink = calm() ? null : { sooner: false };
  }
  /** It is not seen again, and the window is the person's. */
  function endDemo() {
    if (demo === null) return;
    const next = seen(demo.own, demo.picked, settings);
    demo = null;
    saveSettings(next);
  }
  /** The mark opens: onto a song that plays in a player, or onto the demonstration, whose song begins. */
  function inkOpens(inMs: number) {
    if (demo !== null) demo = { ...demo, clock: songFrom(Date.now() + inMs) };
  }
  /** With a song on, the mark was all there was to see. */
  function inkGone() {
    ink = null;
    saveSettings(settings);
  }
  /** The demonstration's place in its song. */
  const demoMs = $derived(demo === null ? null : positionMs);
  const asksForm = $derived(demoMs === null || demo?.places || demo?.picked ? null : formOfVerse(demoMs));
  // The window takes the form of the verse, until the person picks one.
  $effect(() => {
    if (asksForm === null || !opened) return;
    inWindow(async () => {
      await borderRests();
      if (asksForm !== null) await demoTakes(asksForm);
    });
  });
  async function demoTakes(form: Form) {
    const now = await windowNow();
    const from = formAt(placeNow(now));
    if (form === from) return;
    if (form !== "bar") return take(form, "cover", now.room);
    await change({ width: DEMO_SIZES.bar, height: DOCK_DEFAULT_HEIGHT }, () => saveSettings({ ...settings, twoColumns: true, dockLocked: true }));
  }
  $effect(() => {
    if (demoMs === null) return;
    if (demoMs >= SUNG_MS && !untrack(() => demo?.places)) showPlaces();
    if (demoMs >= SONG_MS) demo = { ...demo!, clock: songFrom(Date.now()) };
  });
  /** The places to listen, where the lyrics were: a bar has no room for them, and the form of a verse is no one's. */
  function showPlaces() {
    if (demo === null || demo.places) return;
    demo = { ...demo, places: true };
    inWindow(async () => {
      await borderRests();
      if (demo === null) return;
      const from = formAt(placeNow(await windowNow()));
      if (from === "bar" || (demo.picked === null && from !== "two")) await demoTakes("two");
    });
  }
  /** Nobody sees it: the song waits. */
  let demoWaits = false;
  $effect(() => {
    const away = hidden;
    untrack(() => {
      if (demo === null || demoWaits === away || (away && !demo.clock.playing)) return;
      demoWaits = away;
      act({ kind: away ? "playPause" : "play" });
    });
  });
  /** On to Home, to pick a song. */
  function demoGoesHome() {
    if (fixture) return;
    inWindow(async () => {
      await borderRests();
      if (demo === null) return;
      const now = await windowNow();
      [wentHome, demoLeaves] = [true, true];
      flushSync(); // over Home from before that is there
      setTimeout(() => (demoLeaves = false), DEMO_LEAVES_MS);
      await enterHome(formAfter(), placeNow(now), now.room, DEMO_SIZES.bar);
    });
  }
  /** Home comes under it as it goes. */
  let demoLeaves = $state(false);
  const DEMO_LEAVES_MS = 600;
  /** The form Linea is in from the demonstration on. */
  const formAfter = (): Form => {
    const { dockLocked, twoColumns } = seen(demo!.own, demo!.picked, settings);
    return dockLocked ? "bar" : twoColumns ? "two" : "one";
  };
  // A song plays, in any player: the window is for its lyrics, and there is nothing left to show. Not over somebody who is
  // signing in: it waits for the sheet, and a song that is over by then leaves them where they were, at the places.
  $effect(() => {
    if (demo !== null && began && opened && !sheetShown) inWindow(demoGivesWay);
  });
  async function demoGivesWay() {
    await borderRests();
    if (sheetWindow !== null) await settleSheet(); // its height, and the least that came with it, go first
    if (demo === null || !began || sheetShown) return;
    const form = formAfter();
    const now = await windowNow();
    const at = placeNow(now);
    const from = formAt(at);
    // A tall window is no locked bar: the bar's settings come with its size.
    if (form === "bar" && from !== "bar") return change({ width: DEMO_SIZES.bar, height: DOCK_DEFAULT_HEIGHT }, endDemo);
    endDemo();
    // Their own size too: the demonstration's is not it.
    const to = form === "bar" ? null : sizeOf(form, picture, settings, now.room);
    if (to !== null && (form !== from || to.width !== at.width || to.height !== at.height)) await take(form as TallForm, picture, now.room);
  }

  /** On to a song's own screen, once the state has it: nothing playing is never seen on the way. */
  function goOn(to: string | null) {
    if (atHome && !fixture) going = { to, before: heard.videoId };
  }
  const goesOn = $derived(atHome && going !== null && hasTrack && (going.to === null || view.videoId === going.to || view.videoId !== going.before));
  $effect(() => {
    if (goesOn && opened) inWindow(leaveHome);
  });

  async function leaveHome() {
    if (!goesOn || homeFrom === null) return;
    const { form, width } = homeFrom;
    const now = await windowNow();
    await unfix();
    await (form === "bar" ? change({ width, height: DOCK_DEFAULT_HEIGHT }, leftHome) : take(form, picture, now.room));
  }
  function leftHome() {
    sheetWindow = null; // the window has another screen's size, never again Home's from before the sheet
    [atHome, homeFrom, going, wentHome] = [false, null, null, false];
    demoLeaves = false; // the screen that was going stays, and hears what is pressed
  }

  /** The window is given another size than the way's: that way is over. */
  function stop() {
    turn++;
    screen?.rest();
    passes = false;
    hear();
  }

  /** The mini-player's fixed size let go of, or Home's least: under it no smaller form has its size. */
  async function release() {
    if (compactApplied === null && !atHome) return;
    compactApplied = null;
    compactForm = null;
    await unfix();
  }

  /** The cover and the clip change places in the form the window is in, each with its window, as the recording that plays
   *  does. Between two tracks nothing changes. */
  async function settlePicture() {
    if (!hasTrack || picture === pictureShown) return;
    await look();
    const next = picture;
    const now = await windowNow();
    const at = placeNow(now);
    const form = formAt(at);
    if (atHome || compactForm !== null || form === "bar") {
      pictureShown = next; // out of sight
      return;
    }
    await take(form, next, now.room, true);
  }
  $effect(() => {
    void [picture, hasTrack];
    if (!fixture && opened) inWindow(settlePicture);
  });

  // --- An ad with the clip in one column: nothing is over it, and what was has room of its own around it ---
  /** One is on. */
  const adOn = $derived(player?.shown === true && player.ad);
  /** The room a form has for it. */
  const adFor = (form: Form, shows: Picture): AdRoom | null => (form === "one" && shows === "clip" && adOn ? { panel: settings.lyricsOnVideo && panelOpen } : null);
  /** How far up the window's top went for it, which it gives back. */
  let lifted = 0;
  let beforeAd: BeforeAd | null = null;

  /** The room for the ad there is, for the panel that opened or closed meanwhile, or none (`windowForAd`). */
  async function settleAd() {
    if (!isOver(surface)) return;
    await look();
    if (!isOver(surface)) return;
    const ad = adFor("one", "clip");
    if (ad?.panel === adRoom?.panel) return;
    const now = await windowNow();
    const at = placeNow(now);
    const sizes = kept(settings, at, "one", "clip", adRoom);
    const asked = sizeOf("one", "clip", sizes, now.room, ad);
    const hugs = near(sizeOf("one", "clip", sizes, now.room, adRoom), at, 1);
    const { to, before } = windowForAd({ at, hugs, asked, had: adRoom, ad, before: beforeAd });
    beforeAd = before;
    const seen = screen !== null && still && opened && !hidden;
    if (seen && ad?.panel !== true && adRoom?.panel !== true) await adMoves(ad, to, now.drag);
    else if (seen && ad !== null) await adSteps(ad, at, to);
    else await change(to, () => {}, { ad });
  }
  $effect(() => {
    void [adOn, panelOpen, surface];
    if (!fixture && opened) inWindow(settleAd);
  });

  /**
   * The ad goes beside the queue or the search, or back from there, in one step and never out of sight: on a way as the other
   * forms have (`change`) its place would have the clip's still meanwhile. A window that grows does it first, so that the ad is whole.
   */
  async function adSteps(ad: AdRoom, at: Size, to: Size) {
    const mine = ++turn;
    screen!.asideFor({ by: 0, up: TOP_BAR.height, grown: false });
    still = false;
    if (to.height > at.height) await pageIs(await resize(to).catch(() => at));
    [size, adRoom] = [to, ad];
    await screen?.placedPage();
    await landOn(to, mine, true);
    screen?.asideFor(null);
  }

  /**
   * The window makes room for an ad, `ad`, or takes it back, and the video stays still on the screen all the way: the window
   * grows up and down in one step with the page that plays kept where it is (`ad_room`), and only then what was over the
   * video leaves from behind it; back, it goes under the video first. Every other change of the window waits for all of it.
   * With reduced motion, and where the desktop frames the window, what was over the video is in its place at once.
   */
  async function adMoves(ad: AdRoom | null, to: Size, had: WindowNow["drag"]) {
    const from = screen!;
    const mine = ++turn;
    const up = TOP_BAR.height;
    from.asideFor({ by: ad === null ? lifted : 0, up, grown: ad === null });
    still = false;
    flushSync();
    if (ad !== null) {
      // What the window shows goes down in it as its top goes up, by the window's own height: told of it, it would be some frames late.
      const lift = await invoke<number>("ad_lift", { to, up }).catch(() => 0);
      from.asideFor({ by: 0, up, grown: false, turns: { height: size.height, by: lift } });
      await painted();
      const by = await invoke<number>("ad_room", { to, up }).catch(() => null);
      if (by === null) {
        from.asideFor(null);
        return straight(to, () => (adRoom = ad));
      }
      lifted = by;
      from.asideFor({ by, up, grown: true });
      await drawnAt(to);
    }
    stretched = ad === null ? { ...size } : to;
    const goes = !framed && !calm();
    if (goes) from.depart();
    [size, adRoom] = [to, ad];
    flushSync();
    if (goes && screen === from) await new Promise<void>((resolve) => void from.arrive({ from: [0, 0], by: [0, 0], framed: false }, resolve));
    // The border taken on the way: the size is the person's (`landOn`). One let go before it, which the window tells of until
    // it has another size, is not that.
    const theirs = ad === null && (await windowNow().then(({ drag }) => drag !== null && !(had?.over && drag.over && near(had.from, drag.from, 0)), () => false));
    if (ad === null && !theirs) {
      from.asideFor({ by: lifted, up, grown: true, turns: { height: to.height, by: lifted } });
      await painted();
      await invoke("ad_room", { to, up: -lifted }).catch(() => {});
    }
    if (ad === null) {
      lifted = 0;
      from.asideFor({ by: 0, up, grown: false });
      if (!theirs) await drawnAt(to);
    }
    // Until the window is at rest: before it, the page would be put away for a moment, and its still seen in the video's place.
    await landOn(to, mine, ad === null && !theirs);
    from.asideFor(null);
  }

  /** Until the page is painted at the size `ad_room` gave it, what is under the clip is held where it was (`foot.rs`), and nothing begins
   *  that nobody would see. */
  async function drawnAt(to: Size) {
    await paintedAt(to.height);
    await invoke("ad_drawn").catch(() => {});
  }

  /** The lyrics on the clip, or under it. */
  function swapLyrics() {
    if (fixture) return;
    inWindow(async () => {
      if (!isOver(surface)) return;
      await look();
      const now = await windowNow();
      const next = { ...settings, lyricsOnVideo: !settings.lyricsOnVideo };
      const ad = adOn ? { panel: next.lyricsOnVideo && panelOpen } : null;
      beforeAd = null;
      await change(sizeOf("one", "clip", next, now.room, ad), () => saveSettings(next), { ad, right: true });
    });
  }

  /** The gallery's buttons: drawn, nothing resizes. */
  const noop = () => {};
  const hideWindow = () => {
    if (!fixture) void invoke("close_window");
  };
  /** The music goes on minimized (only closing stops it). */
  const minimizeWindow = () => {
    if (!fixture) void getCurrentWindow().minimize();
  };

  // No lyrics or nothing playing: the window becomes the fixed mini-player, at the size of what it shows
  // (`compactSize`); lyrics back: the size the owner had.
  let compactApplied: Size | null = null;
  /** The form the window goes back to from the mini-player. */
  let compactForm = $state<TallForm | null>(null);
  const panels = new Panels(
    fixture
      ? createSearchSession(null, fixture.youtube ? { query: fixture.youtube.query ?? "", results: fixture.youtube.results, searching: fixture.youtube.searching, error: fixture.youtube.error } : (fixture.regular ?? null))
      : createSearchSession((query) => invoke<SearchResult[]>("player_search", { query })),
    fixture?.youtube?.tab ?? fixture?.regular?.panel ?? (fixture?.regular ? "search" : "lyrics"),
  );
  /** The search or the queue is open. */
  const panelOpen = $derived(panels.panel !== "lyrics");
  // The page that plays takes seconds to come up: it does while the person types.
  $effect(() => {
    if (panels.panel === "search" && !fixture) void invoke("player_prepare").catch(() => {});
  });
  // The search gives its place back to the lyrics once the song chosen is on.
  $effect(() => {
    if (panels.chosen !== null && view.videoId === panels.chosen) [panels.chosen, panels.panel] = [null, "lyrics"];
  });
  /** Space, Ctrl+F or Esc, on any screen of the window's (`windowKey`). Under a sheet and over the first opening's own screens
   *  they are nobody's; its song only plays and pauses. */
  function keyPressed(key: WindowKey) {
    if (sheetShown || ink !== null || placesShown || surface === "attached") return;
    if (key === "play") {
      if (hasTrack) act({ kind: "playPause" });
    } else if (demo !== null) {
      return;
    } else if (key === "close") {
      // The bar shows neither: what was open is there again with the form that has it.
      if (surface !== "bar") void panels.close(surface === "home");
    } else if (surface === "bar") {
      // No room for it there: in the form the bar opens to, as the bar's own button.
      typesNext = true;
      pressed("expand");
    } else void panels.goSearch(surface === "home");
  }
  let typesNext = $state(false);
  $effect(() => {
    if (!typesNext || surface === "bar" || !still) return;
    typesNext = false;
    void untrack(() => panels.goSearch(surface === "home"));
  });
  /** A result chosen in the search plays at once (`player_choose`: Rust pauses the system player and plays it), in the
   *  form the window is in. */
  function choose(result: SearchResult) {
    if (fixture || panels.chosen !== null) return;
    panels.chosen = result.videoId;
    goOn(result.videoId);
    void invoke<WirePlayer>("player_choose", { result }).catch(() => ([panels.chosen, panels.panel] = [null, "lyrics"]));
  }
  /** The mini-player's size for what the window shows now. */
  const compactTarget = () => compactSize({ surface: hasTrack ? "nolyrics" : "idle", panelOpen, stalled: lyrics.cause === "stalled" });
  /** Its height: a number, so the 4 Hz state never restarts the debounce. */
  const compactHeight = $derived(compactTarget().height);
  /** The screen the mini-player was last sized for: another size on the same one (a panel opened, the pill came) is not a track change, so it does not wait. */
  let compactScreen: string | null = null;

  /** The window fixed at the mini-player's `to`, from the one it was fixed at (`from`), if any. */
  async function fixCompact(from: Size | null, to: Size) {
    const appWindow = getCurrentWindow();
    await fixWindowAt(
      {
        setMinSize: (min) => appWindow.setMinSize(new LogicalSize(min.width, min.height)),
        setMaxSize: (max) => appWindow.setMaxSize(new LogicalSize(max.width, max.height)),
        setSize: resize,
      },
      from,
      to,
    );
  }

  /** Whether the window should be the mini-player now; `null`, it keeps the size it has (`compactFor`). The clip has a
   *  screen without lyrics too: back in its form, it waits for none. */
  const compactNow = () => (compactForm !== null && hasTrack && pictureShown === "clip" ? false : compactFor(surface, lyricsPhase, settingsLoaded));

  /** The window made the mini-player of the screen there is, or given back the size from before it: `compact`, as it was
   *  asked for. What came while this waited its turn (another form, a track with lyrics) has the last word. */
  async function settleCompact(compact: boolean) {
    if (compact) {
      if (compactNow() !== true) return;
      const from = compactApplied;
      const to = compactTarget();
      if (from !== null && from.width === to.width && from.height === to.height) return void (compactScreen = surface);
      // The size to give back is the one before the mini-player, never one of its own.
      if (from === null) {
        await look();
        const at = placeNow(await windowNow());
        if (compactNow() !== true) return;
        away = kept(settings, at, formOf(at, settings, pictureShown), pictureShown, adRoom);
        [compactForm, mini] = [away.twoColumns ? "two" : "one", true];
      }
      stop();
      compactScreen = surface;
      compactApplied = compactTarget();
      await fixCompact(from, compactApplied);
    } else if (compactApplied !== null) {
      await uncompact(change);
    }
  }

  /** The mini-player's window given back the size from before it. */
  async function uncompact(go: (to: Size, mutate: () => void) => Promise<unknown>) {
    if (compactApplied === null) return;
    const now = await windowNow();
    const back = compactForm !== null && restoreStillValid(placeOf(now), compactApplied) && !settings.dockLocked ? compactForm : null;
    await release();
    const sizes = away ?? settings;
    away = null;
    if (back) {
      const ad = adFor(back, pictureShown);
      await go(sizeOf(back, pictureShown, sizes, now.room, ad), () => (adRoom = ad));
    }
    else mini = false;
  }

  $effect(() => {
    if (fixture || !opened || lent || sheetShown) return;
    void compactHeight;
    const compact = compactNow();
    if (compact === null) return;
    const timer = setTimeout(() => inWindow(() => settleCompact(compact)), compact && compactApplied !== null && compactScreen === surface ? 0 : COMPACT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  // --- On the browser's video (`src-tauri/src/attached/`): Rust says when and where, the page hands the window over ---
  /** What Rust said last. */
  let stripWanted = false;
  /** The strip is there, until this is called. */
  let stripOver: (() => void) | null = null;
  /** Nothing of the window is seen, while it goes from one place to the other. */
  let veiled = $state(false);
  function onStrip(wanted: boolean) {
    stripWanted = wanted;
    if (wanted) inWindow(strip);
    else stripOver?.();
  }

  /** What the window shows goes, or comes back: by a timer, since a page out of sight has no frames. */
  async function veil(on: boolean) {
    if (veiled === on) return;
    veiled = on;
    flushSync();
    if (on && !hidden && !calm()) await new Promise((resolve) => setTimeout(resolve, STRIP_FADE_MS));
  }

  /** The window goes to the video, stays while it is wanted there, and comes back as it was. Every other change of the window
   *  waits for all of it (`inWindow`). */
  async function strip() {
    if (!stripWanted || atHome || demo !== null || ink !== null) return;
    lent = true;
    try {
      await veil(true);
      // At rest, at a size of the person's: what it goes back to.
      if (!still) {
        screen?.rest();
        await landOn({ ...size }, turn);
      }
      await look();
      await uncompact(straight);
      if (!stripWanted) return;
      attached = true;
      flushSync();
      const there = await invoke<Size | null>("strip_enter");
      if (there === null) return;
      await pageIs(there);
      await veil(false);
      if (stripWanted) await new Promise<void>((resolve) => (stripOver = resolve));
    } finally {
      stripOver = null;
      await veil(true);
      // `null`: Rust took it back by itself, or it never went.
      const back = await invoke<Size | null>("strip_leave").catch(() => null);
      const now = back ?? (await windowNow().then(placeOf, () => null));
      if (now !== null) {
        await pageIs(now);
        size = now;
      }
      attached = false;
      lent = false;
      hear();
      await veil(false);
    }
  }
  /** Rust is told from the start, once the page can hear it back. */
  let hears = $state(false);
  $effect(() => {
    if (hears) void invoke("strip_home", { atHome: atHome || demo !== null || ink !== null }).catch(() => {});
  });

  const demoing = $derived(demo !== null);
  /** Who never had the browser's extension is told of it, where nothing plays and as Linea first opens: Rust says who. */
  let offer = $state<Offer>(fixture?.onboarding?.offer ?? (fixture?.invited ? "new" : "none"));
  const askOffer = () => void invoke<Offer>("extension_offer").then((is) => (offer = is), () => {});
  $effect(() => {
    if (!fixture && (surface === "idle" || demoing)) askOffer();
  });
  // Installed meanwhile, in the browser: it is ticked by itself.
  $effect(() => {
    if (fixture || !placesShown || offer !== "new") return;
    const again = setInterval(askOffer, 1_500);
    return () => clearInterval(again);
  });
  const openExtension = () => void (fixture || invoke("open_extension_page"));

  /** What the first opening adds to the window's own screen. */
  const tour = $derived.by(() => {
    if (!demoing && !fixture?.onboarding) return null;
    return placesShown ? { instead: places } : { onSkip: showPlaces };
  });

  /** Whose Home is on the screen, once it says. */
  let account = $state<Account | null>(fixture?.onboarding?.account ?? null);
  $effect(() => {
    if (surface !== "home" && !passing && !demoing && !fixture) account = null; // it may change meanwhile, from the tray; on the way out Home is still there, and says it once
  });
  // The places to listen say it too, and the Home they lead to is there by then.
  $effect(() => {
    if (!demoing || fixture) return;
    const takes = newest((home) => (account = accountOf(home)));
    const told = listen<HomeNews>("linea://music-home", ({ payload }) => takes(payload));
    void told.then(() => invoke<HomeNews>("music_home", { opens: false, pressed: false })).then(takes, () => {});
    return () => void told.then((unlisten) => unlisten());
  });
  /** The account's menu is open: an ad would be over it. */
  let menuOpen = $state(false);
  const onSignIn = () => void (fixture || invoke("music_sign_in"));
  const signOut = () => void (fixture || invoke("music_sign_out"));
  /** YouTube's question comes to where the person asked for a song. */
  const asksHere = $derived(signIn !== "closed" && sheetOf === "consent" && surface !== "attached");
  /** Neither the bar nor the mini-player has room for the sheet. */
  const noRoom = $derived(surface === "bar" || compactForm !== null);
  const sheetShown = $derived(signIn !== "closed" && (surface === "home" || (placesShown && surface !== "bar") || (asksHere && !noRoom)));
  /** Nothing under Google's sheet, or under the first opening's mark, is there for the keyboard. */
  const covered = $derived(sheetShown || (ink !== null && !fixture));
  $effect(() => {
    if (!fixture && signIn !== "closed" && !sheetShown && !asksHere) void invoke("music_sign_in_cancel");
  });
  /** From those the window goes Home for it, and back to the song once it is closed, answered or not. */
  let wentForSheet = false;
  $effect(() => {
    const [goes, over] = [asksHere && noRoom && !atHome, signIn === "closed" && atHome];
    if (fixture || !opened) return;
    if (goes) {
      wentForSheet = true;
      goHome();
    } else if (over && wentForSheet) {
      wentForSheet = false;
      goOn(null);
    }
  });
  $effect(() => {
    void sheetShown;
    if (!fixture) inWindow(settleSheet);
  });

  /** The window from before the sheet, and as it was made for it; `null` while there is none. */
  let sheetWindow: { before: Size; asked: Size } | null = null;
  /** Google's page needs more height than Home: the window has it while the sheet is there. */
  async function settleSheet() {
    const shown = sheetShown;
    if (shown === (sheetWindow !== null)) return;
    const now = await windowNow();
    if (shown !== sheetShown) return;
    const before = placeOf(now);
    const setMinSize = (min: Size) => getCurrentWindow().setMinSize(new LogicalSize(min.width, min.height));
    if (shown) {
      const least = (side: "width" | "height") => Math.max(before[side], Math.min(now.room[side], SHEET.window[side]));
      const asked = { width: least("width"), height: least("height") };
      if (asked.width !== before.width || asked.height !== before.height) await resize(asked);
      sheetWindow = { before, asked };
      return setMinSize({ width: Math.min(asked.width, SHEET.window.width), height: Math.min(asked.height, SHEET.window.height) });
    }
    const { before: old, asked } = sheetWindow!;
    sheetWindow = null;
    await (atHome ? leastHome() : unfix());
    if (restoreStillValid(before, asked)) await resize(old);
  }

  /** The window's first turn, while it is still hidden (Rust `opening.rs`): the first screen is whatever `surface`
   *  says of the first state worth deciding from, the window takes that screen's size at once (no track before it,
   *  so no debounce), and only then is it shown. The states that come meanwhile are held: the last one is taken when the
   *  window has its size, and sized for again when it asks for another. So the screen drawn and the size are always of
   *  one state. Nothing here waits for a frame or a timer, which a hidden page may not have. Whatever fails, the window
   *  is shown. */
  async function openFirst() {
    try {
      const [saved, first] = await Promise.all([
        // Unreadable, they are the defaults (unlocked).
        invoke<Settings>("get_settings").catch(() => settings),
        invoke<StateNews | null>("first_state").then((news) => news && feed.all(news)).catch(() => null),
      ]);
      // The size as the window has it: a page never shown may have none.
      const now = await windowNow();
      const tall = placeOf(now);
      framed = document.documentElement.toggleAttribute("data-framed", now.framed);
      settings = { ...FIRST_SETTINGS, ...saved };
      size = tall;
      held = first;
      const silent = first === null || (!first.player?.shown && !begins(false, applyState(initialView, first)));
      // The first time of all: a song that plays is what Linea is for, and with none there is its own. Linea's player,
      // opened by the tray, has something to show already.
      if (!settings.onboarded && silent) startDemo();
      else if (!settings.onboarded) {
        ink = calm() || first?.player?.shown ? null : { sooner: true };
        saveSettings(seen(settings, null));
      }
      const home = demo === null && first !== null && silent;
      settingsLoaded = true;
      // As it was closed: the bar, or a tall form at its size. With nothing playing, at Home, which leads there.
      const form: Form = settings.dockLocked ? "bar" : settings.twoColumns ? "two" : "one";
      const last = form === "bar" ? { width: tall.width, height: DOCK_DEFAULT_HEIGHT } : sizeOf(form, pictureShown, settings, now.room);
      if (home) await enterHome(form, last, now.room);
      else if (!near(last, tall, 1)) await resize(last);
      for (let sized = ""; ; ) {
        takeHeld();
        const compact = compactNow() === true;
        const asked = [picture, atHome, going !== null, compact, compact && compactHeight].join();
        if (asked === sized) break;
        sized = asked;
        await settlePicture();
        await leaveHome();
        await settleCompact(compact);
        size = placeOf(await windowNow());
        await tick();
      }
    } finally {
      settingsLoaded = true;
      await invoke("window_ready").finally(() => {
        opened = true;
        takeHeld();
      });
    }
  }

  function takeHeld() {
    const last = held;
    held = null;
    if (last !== null) onState(last);
  }

  /** The border is in nobody's hand, and what they did with it is known: no size of the window's own comes over it. */
  async function borderRests() {
    for (await look(); lookAgain !== undefined; await look()) await new Promise((resolve) => setTimeout(resolve, LOOK_AGAIN_MS));
  }

  let lookAgain: ReturnType<typeof setTimeout> | undefined;
  /** The person may have dragged the border: `looked` says what that asks for (spec 10.1). */
  async function look() {
    clearTimeout(lookAgain);
    lookAgain = undefined;
    if (!still || atHome || compactForm !== null) return;
    // The window keeps its drag until another size: a reading that failed is only asked again.
    const now = await windowNow().catch(() => null);
    const clip = isClip(surface);
    const asked = now && looked(clip ? (from, to, room) => fitClip(from, to, room, settings, adRoom) : settings.dockLocked ? "bar" : "free", now);
    if (now === null || asked === "again") lookAgain = setTimeout(() => inWindow(look), LOOK_AGAIN_MS);
    else if (asked === "unlock") {
      saveSettings({ ...settings, dockLocked: false });
      await look(); // the same drag gave the form it came to its size
    }
    else if (asked !== null && !clip) {
      const form = formOf(now.size, settings, pictureShown);
      saveSettings(kept(settings, now.size, form, pictureShown));
      // The form the person gave it by the border is theirs, as one picked: no verse takes it away.
      if (demo !== null) demo = { ...demo, picked: form };
    }
    else if (asked !== null) {
      // The form is the one it was let go in: fitted, one column with the lyrics on the clip is as wide as two.
      const form = formOf(now.size, settings, "clip");
      if (form !== "bar") settings = { ...settings, twoColumns: form === "two" };
      if (form === "two") [adRoom, lifted] = [null, 0];
      // The size to remember is the one it really has.
      const size = asked.fit !== null ? await resize(asked.fit).catch(() => now.size) : now.size;
      const [width, height] = form === "two" ? playerSizeToKeep(size, playerMinSize(now.follows)) : [size.width, size.height];
      saveSettings(kept(settings, { width, height }, form, "clip", adRoom));
    }
  }

  function queueOp(op: QueueOp) {
    if (op.op === "play") goOn(player?.queue[op.index]?.videoId ?? null);
    if (!fixture) void invoke<WirePlayer>("player_queue", { op }).catch(() => {});
  }

  /** The queue's "Autoplay", just asked for: shown at once, and the state has it a moment later. */
  let autoplayAsked = $state<boolean | null>(null);
  const queued = $derived(player && { ...player, autoplay: autoplayAsked ?? player.autoplay });
  function setAutoplay(on: boolean) {
    if (fixture) return;
    autoplayAsked = on;
    void invoke<WirePlayer>("player_autoplay", { on }).catch(() => (autoplayAsked = null));
  }
  $effect(() => {
    if (autoplayAsked !== null && player?.autoplay === autoplayAsked) autoplayAsked = null;
  });

  /** A search result into the queue: "Play" puts it next and plays it, "Add" (the ＋ of both windows)
   *  appends it and plays nothing, with the mode open or closed. One call each: Rust adds and plays in
   *  one step, and builds the queue item from the result. Resolves once the queue has it. */
  function addResult(result: SearchResult, play: boolean): Promise<unknown> {
    if (fixture) return Promise.resolve();
    return invoke<WirePlayer>("player_add", { result, next: play, play });
  }

  /** Like and dislike, for a song of Linea's own player: none for another player's, nor with no account. */
  const rating = $derived.by((): RatingFace | null => {
    if (playerItem === null || !player?.rates) return null;
    const { videoId } = playerItem;
    return {
      at: player.rating ?? "none",
      locked: player.shown && player.ad,
      leaving: player.leavingTo !== undefined,
      // The state says at once what the press did, and takes it back if YouTube Music does not take it.
      onPress: (button) => void (fixture || invoke("player_rate", { videoId, button }).catch(() => {})),
    };
  });
  /** The song that comes in the place of the one just disliked. */
  const skipsTo = $derived.by(() => {
    const next = playerItem === null || player?.leavingTo === undefined ? null : (player.queue[player.leavingTo] ?? null);
    return next === null ? null : t("skippingTo").replace("{title}", () => shownText(next, next.title) ?? t("youtubeVideo"));
  });

  /** What Linea's player has to say of its song, where the artist goes: an ad plays, it failed, another comes in its place,
   *  or this one cannot play. */
  const playerNote = $derived.by(() => {
    if (playerItem === null) return null;
    if (player?.shown && player.ad) return t("playerAd");
    if (player?.status.status === "failed") {
      const page = PAGE_FAILURES[player.status.reason];
      // The page's own failures are said in the clip's place where there is one, empty then.
      if (page === undefined || !isClip(surface)) return t(page ?? "playerFailed");
    }
    if (skipsTo !== null) return skipsTo;
    return playerItem.unplayable ? t(UNPLAYABLE_REASONS[playerItem.unplayable]) : null;
  });

  const tryAgain = $derived(playerItem !== null && !(player?.shown && player.ad) && player?.status.status === "failed" ? () => act({ kind: "play" }) : undefined);

  /** The song's bar at Home. */
  const homeSong = $derived(hasTrack && (began || fixture !== null) ? { title: shown.title, artist: playerNote ?? shown.artist, cover: shown.cover, coverComes: !fixture && coverComes, isPlaying: playing, positionMs, durationMs } : null);
  const accountButton = $derived({ account, given: fixture?.menu ? { menu: fixture.menu } : undefined, onOpen: (open: boolean) => (menuOpen = open), onSignIn, onSignOut: signOut });

  /** The forms' buttons in the top bar: none with nothing playing, and without lyrics only the screens there are. */
  const forms = $derived.by((): FormButtons | null => {
    if (surface === "idle" || surface === "bar") return null;
    const at = surface === "home" ? null : surface === "youtube" || surface === "wide" ? "two" : "one";
    // The one recording a song has is no choice, and at Home there is no cover to change for the clip.
    const both = playerItem?.pair !== undefined && surface !== "home";
    const shown: Form[] = surface !== "nolyrics" ? ["one", "two", "bar"] : ["bar"];
    return { at, shown, view: both ? recording : null, onPress: pressed };
  });

  // The cover follows the track: a load lands stamped with its URL, so a late answer for a
  // previous track never shows (the `cover` above checks the stamp).
  $effect(() => {
    const url = coverUrl;
    if (url === null) return;
    return artworkFor(url, (dataUrl) => (coverLoad = { key: url, value: dataUrl }), true);
  });

  function onState(next: WireState) {
    const before = trackKey(heard);
    // Open with nothing in it is away too: Rust looks 4 times a second, and a player that closes, opens and plays
    // between two of its looks is never seen closed.
    const [silent, away] = [!began, !heard.player?.shown || heard.player.current === null];
    heard = applyState(heard, next);
    now = Date.now();
    loud.hears(next.volume ?? null, next.nowPlaying?.source ?? null);
    began = begins(began, heard);
    // Linea's player takes over, from a cover or the tray: on to its own song, which the state may not have yet, never to
    // what was left paused elsewhere. Or another player began, and its lyrics are what the window is for.
    if (heard.player?.shown) {
      const item = away && heard.player.current !== null ? heard.player.queue[heard.player.current] : null;
      if (item) goOn(item.videoId);
    } else if (silent && began && !wentHome) goOn(null);
    // A pending play/pause or seek belongs to the track it was asked on.
    if (trackKey(heard) !== before) {
      clearHolds();
      forgetReading();
    }
    settleAsked();
  }

  /** What the person asked for and the players do not say yet: over once they do, or after a few looks at what they say. */
  function settleAsked() {
    if (turning !== null) turning = stillTurning(turning, { item: playerItem, current: player?.current ?? null, hasTrack });
    if (playHold !== null) playHold = consumeHold(playHold, transportPlaying(heard)).hold;
    if (seekHold !== null) {
      const polled = heard.clock ? interpolatedPositionMs(clockInput(heard.clock), Date.now()) : 0;
      const target = seekShownAt ? seekShownAt.positionMs + (clockMoves ? (Date.now() - seekShownAt.atMs) * (heard.clock?.rate ?? 1) : 0) : seekHold.target;
      const { hold, apply } = consumeHold({ ...seekHold, target }, polled, seekArrived);
      seekHold = hold;
      if (apply) seekShownAt = null;
    }
  }
  const awaited = $derived(playHold !== null || seekHold !== null || (turning?.mayPass ?? 0) > 0);
  // The state says nothing while nothing changes, as when a player does not do what it was asked: it is looked at again.
  $effect(() => {
    if (!awaited) return;
    const again = setInterval(settleAsked, STATE_TICK_MS);
    return () => clearInterval(again);
  });

  // The playhead goes on only at the moments when something on the screen changes (`nextChange`), and only while visible and
  // playing. Hidden or paused, nothing moves; back, it is on the right spot at once (`onVisibility`).
  const songMoves = $derived(fixture === null && !hidden && clockMoves);
  $effect(() => {
    if (songMoves) now = Date.now();
  });
  /** Every waking, for the next one: the clock may say the same moment twice. */
  let wakes = $state(0);
  $effect(() => {
    void wakes;
    const rate = view.clock?.rate ?? 1;
    if (!songMoves || rate <= 0) return;
    const next = nextChange({
      positionMs,
      durationMs,
      pixels: size.width * devicePixelRatio,
      scale: devicePixelRatio,
      lines: synced ? displayLines : [],
      current: currentIndex,
      offsetMs,
      marks: demo === null ? [] : [SUNG_MS],
    });
    if (next === null) return;
    const timer = setTimeout(() => {
      now = Date.now();
      wakes++;
    }, Math.max(1, Math.ceil((next - positionMs) / rate - (Date.now() - now))));
    return () => clearTimeout(timer);
  });

  onMount(() => {
    if (!fixture) {
      // Nothing sizes the window, nor saves over the settings, before this.
      inWindow(openFirst);
    }
    const stop = fixture ? Promise.resolve(() => {}) : listen<StateNews>("linea://state", (event) => feed.news(event.payload));
    // What was told before anyone listened.
    if (!fixture) void stop.then(() => feed.ask());
    const onResize = () => {
      if (!still || attached) return; // the window's, on the way or on the video: not a size of anyone's
      const has = { width: window.innerWidth, height: window.innerHeight };
      if (!fixture && !isWindowSize(has)) return; // minimized on Windows: it comes back with the size it had
      size = has;
      // During a drag it is looked at again already.
      if (!fixture && lookAgain === undefined && !atHome) inWindow(look);
    };
    const onKey = (event: KeyboardEvent) => {
      const key = windowKey(event, onMac());
      if (key !== null) {
        event.preventDefault(); // nor does the browser's own search open
        if (!event.repeat) keyPressed(key);
        return;
      }
      const by = volume === null ? 0 : volumeShortcut(event, onMac());
      if (by === 0) return;
      event.preventDefault();
      volume?.step(by);
    };
    const onVisibility = () => {
      // Back: what went by out of sight is caught up with before anyone sees it, still as hidden.
      if (hidden && !document.hidden) {
        now = Date.now();
        flushSync();
        if (!fixture) void feed.ask();
      }
      hidden = document.hidden;
    };
    const stopSignIn = fixture ? Promise.resolve(() => {}) : listen<{ at: SignIn; of: SheetOf }>("linea://music-sign-in", ({ payload }) => ([signIn, sheetOf] = [payload.at, payload.of]));
    const stopThrough = fixture ? Promise.resolve(() => {}) : through.follow();
    const stopStrip = fixture ? Promise.resolve(() => {}) : listen<boolean>("linea://strip", (event) => onStrip(event.payload));
    const stopKeys = fixture ? Promise.resolve(() => {}) : listen<WindowKey>(KEY_EVENT, (event) => keyPressed(event.payload));
    if (!fixture) void stopStrip.then(() => (hears = true));
    window.addEventListener("resize", onResize);
    window.addEventListener("keydown", onKey);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      clearTimeout(lookAgain);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("keydown", onKey);
      void stop.then((unlisten) => unlisten());
      void stopSignIn.then((unlisten) => unlisten());
      void stopStrip.then((unlisten) => unlisten());
      void stopThrough.then((unlisten) => unlisten());
      void stopKeys.then((unlisten) => unlisten());
    };
  });
</script>

<!-- Who does not see the artist's line hears it, and can still keep the song. -->
<p class="told" role="status">{skipsTo ?? ""}</p>
<main
  id="linea"
  class:veiled
  data-surface={surface}
  data-lyrics-state={fixture ? "found" : view.status}
  data-first-opening={ink !== null ? "mark" : placesShown ? "places" : demo !== null ? "song" : undefined}
  style:width={still ? undefined : `${size.width}px`}
  style:height={still ? undefined : `${size.height}px`}
>
  {#if !fixture && !settingsLoaded}
    <!-- Nothing yet: the window is hidden. -->
  {:else if surface === "attached"}
    <AttachedStrip
      title={shown.title}
      cover={shown.cover}
      phase={lyrics.phase}
      line={displayLines[currentIndex] ?? null}
      {language}
      lineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      wordIndex={currentWordIndex(displayLines, currentLineId, positionMs - offsetMs)}
      positionMs={positionMs - offsetMs}
    />
  {:else}
    {#if drawn === null || passing}
    {@const home = surface === "home" || passing}
    <div class="under" style={homeWay?.box}>
    <FloatingPanel background={surface === "idle" || home ? IDLE.background : undefined} inert={covered || passing}>
      <div class="room" style={homeWay?.room} data-tauri-drag-region>
      <!-- The bar and its search (`RegularWindow`); the surface under it, given the search to show in
           the lyrics' place. -->
      <RegularWindow
        {panels}
        width={home ? homeSize.width : size.width}
        idle={surface === "idle"}
        queueOnTop={surface !== "nolyrics"}
        searches={!home}
        onHome={home ? undefined : onHome}
        onHide={hideWindow}
        onMinimize={minimizeWindow}
        {forms}
        onChoose={choose}
        onAddResult={(result) => addResult(result, false)}
        queue={player?.queue ?? []}
        current={player?.current ?? null}
        radio={queued}
        onQueue={queueOp}
        onAutoplay={setAutoplay}
        account={home ? accountButton : undefined}
        bare={passing}
      >
        {#snippet content(panel)}
          {#if surface === "idle"}
            <IdleScreen onOpenHome={goHome} onOpenExtension={offer === "new" ? openExtension : undefined} />
          {:else if home}
            <Home
              width={homeSize.width}
              height={homeSize.height}
              {passing}
              fill={homeWay?.fill}
              ad={player?.shown === true && player.ad}
              covered={sheetShown || menuOpen}
              given={fixture?.home ?? null}
              {panel}
              {volume}
              song={homeSong}
              onPlayed={goOn}
              onSong={() => goOn(null)}
              onSearch={(session) => (panels.home = session)}
              onAccount={(is) => (account = fixture?.onboarding?.account ?? is)}
              onSignOut={signOut}
              onPlayPause={() => act({ kind: "playPause" })}
              onPrevious={() => act({ kind: "previous" })}
              onNext={() => act({ kind: "next" })}
              onSeek={fixture ? undefined : seekToFraction}
            />
          {:else}
            <NoLyricsScreen
              title={shown.title}
              artist={playerNote ?? shown.artist}
              cover={shown.cover}
              cause={lyrics.cause}
              {positionMs}
              {durationMs}
              isPlaying={playing}
              onPlayPause={() => act({ kind: "playPause" })}
              onPrevious={() => act({ kind: "previous" })}
              onNext={() => act({ kind: "next" })}
              onSeek={fixture ? undefined : seekToFraction}
              onRetry={fixture ? noop : retryNow}
              {retrying}
              onTryAgain={tryAgain}
              againText={t(againKey(player?.status))}
              ad={player?.shown === true && player.ad}
              offline={fixture !== null}
              {panel}
              queue={{ lit: panels.panel === "queue", onPress: () => panels.press("queue") }}
              {volume}
              {rating}
            />
          {/if}
        {/snippet}
      </RegularWindow>
      </div>
    </FloatingPanel>
    </div>
    {/if}
    {#if drawn !== null}
    <!-- The demonstration goes as Home comes under it. -->
    <div class="song" class:song--leaves={demoLeaves} inert={covered} out:fade={{ duration: demoLeaves && !calm() ? DEMO_LEAVES_MS : 0 }} {@attach letGoOnLeaving}>
    <Playing
      bind:this={screen}
      surface={drawn}
      {size}
      {still}
      leaving={hasTrack && pictureShown === "clip" && picture === "cover"}
      title={shown.title}
      detail={playerNote ?? shown.artist}
      {hasTrack}
      cover={shown.cover}
      isPlaying={fixture?.youtube ? transportPlaying({ videoId: "", player, clock: null }) : playing}
      {positionMs}
      {durationMs}
      {offsetMs}
      lines={displayLines}
      {synced}
      {currentLineId}
      {currentIndex}
      nextLine={nextLyricLine(displayLines, currentIndex)}
      lineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      wordIndex={drawn === "bar" || drawn === "immersive" || drawn === "home" ? currentWordIndex(displayLines, currentLineId, positionMs - offsetMs) : null}
      pill={pill.face}
      {adRoom}
      ratio={clipRatio}
      lyricsOnVideo={fixture ? surface !== "clipColumn" : settings.lyricsOnVideo}
      panelRadius={framed ? 0 : PANEL_RADIUS}
      onLyricsOnVideo={swapLyrics}
      {aux}
      {language}
      phase={lyrics.phase}
      cause={lyrics.cause}
      onRetry={fixture ? noop : retryNow}
      {retrying}
      {stage}
      player={queued}
      fixture={fixture !== null}
      {volume}
      {rating}
      {forms}
      expandTo={settings.twoColumns ? "twoColumn" : "oneColumn"}
      {panels}
      onPlayPause={() => act({ kind: "playPause" })}
      onPlay={() => act({ kind: "play" })}
      onTryAgain={tryAgain}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      onSeek={fixture ? undefined : seekToFraction}
      onQueue={queueOp}
      onAutoplay={setAutoplay}
      onChoose={choose}
      onPlayResult={(result) => void addResult(result, true).catch(() => {})}
      onAddResult={(result) => addResult(result, false)}
      onExpand={() => pressed("expand")}
      onHide={hideWindow}
      onMinimize={minimizeWindow}
      onHome={demoing || fixture?.onboarding ? undefined : onHome}
      {tour}
      account={accountButton}
      homeSong={homeSong !== null}
    />
    </div>
    {/if}
  {/if}
  <!-- Always here, and only its words change: a screen reader tells what comes into it, whichever screen shows it. -->
  <p class="unseen" role="status" data-lyrics-said>{lyricsSaid}</p>
  {#if ink !== null}
    <Ink
      windowSize={size}
      active={opened && !hidden}
      sooner={ink.sooner}
      waits={ink.sooner && lyricsPhase === "resolving"}
      given={fixture?.onboarding?.ink}
      onOpens={inkOpens}
      onGone={inkGone}
    />
  {/if}
  {#if sheetShown && signIn !== "closed"}
    <div class="over window-shape">
      <SignInSheet
        at={signIn}
        of={sheetOf}
        windowSize={size}
        offline={fixture !== null}
        onCancel={() => void (fixture || invoke("music_sign_in_cancel"))}
        onRetry={() => void (fixture || invoke("music_sign_in_again"))}
      />
    </div>
  {/if}
</main>

{#snippet places()}
  <Places {account} signIn={sheetOf === "account" ? signIn : "closed"} {offer} column={surface === "column"} still={fixture !== null} {onSignIn} onExtension={openExtension} onHome={demoGoesHome} />
{/snippet}

<style>
  .told {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  #linea {
    position: fixed;
    inset: 0;
    transition: opacity 120ms linear;
  }
  #linea.veiled {
    opacity: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    #linea {
      transition: none;
    }
  }
  .song,
  .under,
  .room {
    position: absolute;
    inset: 0;
  }
  .room {
    transform-origin: 0 0;
  }
  .song--leaves {
    z-index: 10;
    pointer-events: none;
  }
  .over {
    position: absolute;
    z-index: 40;
    inset: 0;
  }
</style>
