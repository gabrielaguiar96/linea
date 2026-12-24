<script lang="ts">
  // The floating window: one state event in, one surface out (spec 4.1). The surfaces are the
  // ported ones; this file only derives their props and turns their gestures into `control_media`.
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
  import { flushSync, onMount, tick } from "svelte";
  import DockBar from "./lib/DockBar.svelte";
  import FloatingPanel from "./lib/FloatingPanel.svelte";
  import IdleScreen from "./lib/IdleScreen.svelte";
  import NoLyricsScreen from "./lib/NoLyricsScreen.svelte";
  import PlayingTwoCol from "./lib/PlayingTwoCol.svelte";
  import { activeLineId } from "./lib/activeLine";
  import { artworkDataUrl } from "./lib/artwork";
  import { COMPACT_DEBOUNCE_MS, compactSize, restoreStillValid } from "./lib/autoCompact";
  import { DOCK_DEFAULT_HEIGHT, nextLyricLine } from "./lib/dock";
  import { fixtureFor } from "./lib/fixtures";
  import { FIRST_SETTINGS, type Form, type FormButton, type FormButtons, type TallForm, type TwoColumns, type WindowSettings, formOf, hasClip, kept, press, sizeOf, twoColumnsOf } from "./lib/forms";
  import { IDLE } from "./lib/look";
  import { t } from "./lib/i18n";
  import { type Hold, armHold, consumeHold, seekArrived } from "./lib/hold";
  import { retryLyrics, retryShown } from "./lib/retry";
  import { instrumentalDisplayLines, instrumentalEndsAtMs, type LyricLine } from "./lib/instrumental";
  import type { Stage } from "./lib/lineStep";
  import { interpolatedPositionMs } from "./lib/playhead";
  import { type Stamp, stamped } from "./lib/stamp";
  import { applyState, clockInput, initialView, type QueueOp, type SearchResult, trackKey, transportPlaying, type WirePlayer, type WireState } from "./lib/state";
  import { createTicker } from "./lib/ticker";
  import {
    compactFor,
    fixWindowAt,
    lyricsPhaseFor,
    playerSizeToKeep,
    surfaceFor,
    WINDOW_MIN_SIZE,
  } from "./lib/surface";
  import { type SurfaceAction, toControl } from "./lib/surfaceAction";
  import { syncPillKind, syncPillLabel, syncPillPercent } from "./lib/syncPill";
  import { cuedSyncPill } from "./lib/syncPillCue.svelte";
  import { currentWordIndex } from "./lib/wordHighlight";
  import { near } from "./player/fit";
  import { playerMinSize } from "./player/layout";
  import { PAGE_FAILURES, UNPLAYABLE_REASONS } from "./player/queue";
  import { LOOK_AGAIN_MS, type WindowNow, looked, placeOf } from "./player/modeWindow";
  import RegularWindow from "./player/RegularWindow.svelte";
  import YouTubeSurface from "./player/YouTubeSurface.svelte";

  type Size = { width: number; height: number };
  type Settings = WindowSettings;

  /** `?fixture=<name>&tone=<dark|light|white|thumbnail>` renders a fixed surface (the snapshot rig); it changes nothing else. */
  const fixture = (() => {
    const query = new URLSearchParams(location.search);
    const tone = query.get("tone");
    return fixtureFor(query.get("fixture") ?? "", tone === "light" || tone === "white" || tone === "thumbnail" ? tone : "dark");
  })();

  let view = $state(initialView);
  /** The cover as loaded, stamped with its URL: shown only while that URL is the track's. */
  let coverLoad = $state<Stamp<string>>(null);
  let now = $state(Date.now());
  let size = $state<Size>({ width: window.innerWidth, height: window.innerHeight });
  let settings = $state<Settings>(FIRST_SETTINGS);
  /** The saved settings and the first state have arrived (`openFirst`): before that a locked bar reads as unlocked
   *  and a track as none, so nothing is drawn and the mini-player's rule decides nothing (`compactFor`). */
  let settingsLoaded = $state(false);
  /** The window is on screen, with its first screen at its size: only `openFirst` sizes it before that. */
  let opened = $state(false);
  /** The last state that came while it opens: `openFirst` takes it when it can still size the window for it. */
  let held: WireState | null = null;
  /** Nobody can see the window. */
  let hidden = $state(document.hidden);
  /** After a seek, show the target until the player reports it (or a few reports pass). */
  let seekHold = $state<Hold<number> | null>(null);
  /** After play/pause, show the asked state until the player reports it: the state arrives at 4 Hz,
   *  and a second click before it would otherwise send the same action again. */
  let playHold = $state<Hold<boolean> | null>(null);
  let seekShownAt = $state<{ positionMs: number; atMs: number } | null>(null);

  const hasTrack = $derived(fixture ? (fixture.hasTrack ?? true) : view.title !== null);
  const lyrics = $derived(fixture ? { phase: fixture.lyricsPhase ?? "found", cause: fixture.noLyricsCause ?? "track" } : lyricsPhaseFor(view.status));
  // Strings, so they only notify when they change: `lyrics` is a new object at every state tick
  // (4 Hz), and an effect keyed on it would restart before its debounce ever fired.
  const lyricsPhase = $derived(lyrics.phase);
  /** Linea's YouTube player: the fixture's queue in the rig, the state's otherwise. */
  const player = $derived<WirePlayer | null>(
    fixture?.youtube
      ? {
          queue: fixture.youtube.queue,
          current: fixture.youtube.current,
          status: fixture.youtube.status,
          shown: true,
          visible: true,
          frameReady: true,
          session: 0,
          loadingPlays: fixture.youtube.status.status === "loading" && fixture.isPlaying,
          autoplay: true,
          automatic: 0,
          radio: "idle",
          ad: false,
        }
      : view.player,
  );
  /** The item of Linea's player that is the window's track; `null` when the track is another player's. */
  const playerItem = $derived(player === null || player.current === null || (!fixture && view.videoId === null) ? null : (player.queue[player.current] ?? null));
  /** What two columns show of this track, by the person's choice (`forms.ts`). */
  const two = $derived<TwoColumns>(twoColumnsOf(playerItem, settings.playerView));
  /** What they show now: `two`, once the window has its size (`settleTwo`). */
  let twoShown = $state<TwoColumns>("cover");
  /** The window is on its way to this one's size: they change together. */
  let twoComing: TwoColumns | null = null;
  const surface = $derived(
    fixture?.youtube
      ? "youtube"
      : fixture?.surface === "idle"
      ? "idle"
      : fixture?.surface === "dock"
      ? "bar"
      : fixture?.surface === "twoColumn"
        ? "wide"
        : surfaceFor({ width: size.width, height: size.height, hasTrack, phase: lyricsPhase, dockLocked: settings.dockLocked, clip: twoShown === "clip" }),
  );
  /** The top bar's width: the whole window's, on every surface that has it. */
  const chromeWidth = $derived(size.width);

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
  const currentLineId = $derived(fixture ? (synced ? fixture.currentLineId : null) : activeLineId(displayLines, positionMs, offsetMs, synced));
  // The pill over the lyrics: one rule (`syncPill`, its cue) and one owner, for both surfaces. The
  // gallery holds an ended sync's cue, so its shot never depends on the clock.
  const pill = cuedSyncPill(() => ({ lines, synced, sync }), { hold: fixture !== null });
  const pillShown = $derived(
    pill.text === null ? null : { text: pill.text, kind: syncPillKind(synced, sync), label: syncPillLabel(synced, sync), percent: syncPillPercent(sync) },
  );
  const currentIndex = $derived(displayLines.findIndex((line) => line.id === currentLineId));
  const currentLine = $derived(currentIndex >= 0 ? displayLines[currentIndex] : null);

  const coverUrl = $derived(view.artwork.status === "found" ? view.artwork.url : null);
  const cover = $derived(stamped(coverLoad, coverUrl));

  const shown = $derived({
    title: fixture?.title ?? view.title ?? "",
    artist: fixture?.artist ?? view.artist ?? "",
    cover: fixture?.cover ?? cover,
    // Every fixture cover is an image (a JPEG the gallery serves): the same path as a real cover, tint included.
    coverIsCss: false,
  });
  /** The lines' auxiliary lines (the romanization and the translation, plan 6): only the gallery's for now. */
  const aux = $derived(fixture?.aux ?? null);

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
   *  a drag from before it is forgotten. Answers with the size it really has then. */
  const resize = (next: Size) => invoke<Size>("resize_window", { width: next.width, height: next.height });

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

  function saveSettings(next: Settings) {
    settings = next;
    void invoke("set_settings", { settings: next });
  }

  /** The form of the window at `size`: the one the person had, under a mini-player. */
  const formAt = (size: Size): Form => compactForm ?? formOf(size, settings.dockLocked);

  /** A form's button, or the choice between the cover and the clip (`press`'s table). None of them touches the player. */
  function pressed(button: FormButton) {
    if (fixture) return;
    if (button === "music" || button === "video") {
      if (settings.playerView !== button) saveSettings({ ...settings, playerView: button });
      if (button === "music") return; // the window stays in its form (`settleTwo`)
    }
    inWindow(async () => {
      const now = await windowNow();
      const at = placeOf(now);
      const from = formAt(at);
      const { form } = press(button, { form: from, view: settings.playerView, twoColumns: settings.twoColumns });
      if (form === from) return;
      const fixed = compactForm !== null;
      // Under a mini-player the form's size was kept when it came.
      const next = fixed ? settings : kept(settings, at, twoShown);
      if (from !== "two" && hasTrack) twoShown = two;
      if (form === "bar") {
        const { width } = fixed ? sizeOf(from as TallForm, twoShown, settings, now.room) : at;
        await release();
        // Shrink first, then lock: a resize event on the way would otherwise read a tall locked bar.
        await resize({ width, height: DOCK_DEFAULT_HEIGHT });
        return saveSettings({ ...next, dockLocked: true });
      }
      saveSettings({ ...next, dockLocked: false, twoColumns: form === "two" });
      await release();
      await take(form, now.room);
    });
  }

  /** The window in a tall form: at the person's size there, or the mini-player's when that is all its screen has. */
  async function take(form: TallForm, room: Size) {
    const fixed = !hasTrack || (lyricsPhase === "none" && !(form === "two" && twoShown === "clip"));
    if (!fixed) return resize(sizeOf(form, twoShown, settings, room));
    compactForm = form;
    compactApplied = compactTarget();
    compactScreen = hasTrack ? "nolyrics" : "idle";
    await fixCompact(null, compactApplied);
  }

  /** The mini-player's fixed size let go of. */
  async function release() {
    if (compactApplied === null) return;
    compactApplied = null;
    compactForm = null;
    await unfix();
  }

  /** The cover and the clip change places in two columns, each with its window: by the person's choice, or because
   *  the track changed to one without a clip, or to another player's. Between two tracks nothing changes. */
  async function settleTwo() {
    if (!hasTrack || two === twoShown) return;
    const next = two;
    const now = await windowNow();
    const at = placeOf(now);
    if (compactForm !== null || formAt(at) !== "two") {
      twoShown = next; // out of sight
      return;
    }
    saveSettings(kept(settings, at, twoShown));
    if (next === "cover" && lyricsPhase === "none") {
      twoShown = next;
      return take("two", now.room);
    }
    twoComing = next;
    try {
      await resize(sizeOf("two", next, settings, now.room));
    } finally {
      twoShown = next;
      twoComing = null;
    }
  }
  $effect(() => {
    void [two, hasTrack];
    if (!fixture && opened) inWindow(settleTwo);
  });

  /** The gallery's buttons: drawn, nothing resizes. */
  const noop = () => {};

  // No lyrics or nothing playing: the window becomes the fixed mini-player, at the size of what it shows
  // (`compactSize`); lyrics back: the size the owner had.
  let compactApplied: Size | null = null;
  /** The form the window goes back to from the mini-player. */
  let compactForm = $state<TallForm | null>(null);
  /** The regular window's search or queue is open. */
  let panelOpen = $state(false);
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

  /** The window made the mini-player of `screen`, `height` tall, or given back the size from before it. */
  async function settleCompact(compact: boolean, screen: string, height: number) {
    if (compact) {
      // The clip took the window while this waited its turn: it is not the mini-player's.
      if (surface === "youtube") return;
      const from = compactApplied;
      const to = { ...compactTarget(), height };
      compactScreen = screen;
      if (from !== null && from.width === to.width && from.height === to.height) return;
      // The size to give back is the one before the mini-player, never one of its own.
      if (from === null) {
        const at = placeOf(await windowNow());
        saveSettings(kept(settings, at, twoShown));
        compactForm = settings.twoColumns ? "two" : "one";
      }
      compactApplied = to;
      await fixCompact(from, to);
    } else if (compactApplied !== null) {
      const now = await windowNow();
      const back = compactForm !== null && restoreStillValid(placeOf(now), compactApplied) && !settings.dockLocked ? compactForm : null;
      await release();
      if (back) await resize(sizeOf(back, twoShown, settings, now.room));
    }
  }

  $effect(() => {
    if (fixture || !opened) return;
    // The clip has a screen without lyrics too: back in two columns, it waits for none.
    const compact = compactForm === "two" && hasTrack && twoShown === "clip" ? false : compactFor(surface, lyricsPhase, settingsLoaded);
    if (compact === null) return;
    const height = compactHeight;
    const screen = surface;
    const timer = setTimeout(() => inWindow(() => settleCompact(compact, screen, height)), compact && compactApplied !== null && compactScreen === screen ? 0 : COMPACT_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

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
        invoke<WireState>("first_state").catch(() => null),
      ]);
      // The size as the window has it: a page never shown may have none.
      const now = await windowNow();
      const tall = placeOf(now);
      settings = { ...FIRST_SETTINGS, ...saved };
      size = tall;
      held = first;
      settingsLoaded = true;
      // Closed as a bar: open as a bar. In a tall form: at its size.
      if (settings.dockLocked) await resize({ width: tall.width, height: DOCK_DEFAULT_HEIGHT });
      else {
        const last = sizeOf(settings.twoColumns ? "two" : "one", twoShown, settings, now.room);
        if (!near(last, tall, 1)) await resize(last);
      }
      for (let sized = ""; ; ) {
        takeHeld();
        const compact = compactFor(surface, lyricsPhase, settingsLoaded) === true;
        const asked = [two, compact, compact && compactHeight].join();
        if (asked === sized) break;
        sized = asked;
        await settleTwo();
        await settleCompact(compact, surface, compactHeight);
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

  let lookAgain: ReturnType<typeof setTimeout> | undefined;
  /** The person may have dragged the border: `looked` says what that asks for (spec 10.1). */
  async function look() {
    clearTimeout(lookAgain);
    lookAgain = undefined;
    // The window keeps its drag until another size: a reading that failed is only asked again.
    const now = await windowNow().catch(() => null);
    const asked = now && looked(surface === "youtube" ? "mode" : settings.dockLocked ? "bar" : "free", now);
    if (now === null || asked === "again") lookAgain = setTimeout(() => inWindow(look), LOOK_AGAIN_MS);
    else if (asked === "unlock") saveSettings({ ...settings, dockLocked: false });
    else if (asked !== null) {
      // Left meanwhile, the window goes back instead. The size to remember is the one it really has.
      const size = asked.fit !== null && surface === "youtube" ? await resize(asked.fit).catch(() => now.size) : now.size;
      saveSettings({ ...settings, twoColumns: true, lastPlayerSize: playerSizeToKeep(size, playerMinSize(now.follows)) });
    }
  }

  function queueOp(op: QueueOp) {
    if (!fixture) void invoke<WirePlayer>("player_queue", { op }).catch(() => {});
  }

  /** A search result into the queue: "Play" puts it next and plays it, "Add" (the ＋ of both windows)
   *  appends it and plays nothing, with the mode open or closed. One call each: Rust adds and plays in
   *  one step, and builds the queue item from the result. Resolves once the queue has it. */
  function addResult(result: SearchResult, play: boolean): Promise<unknown> {
    if (fixture) return Promise.resolve();
    return invoke<WirePlayer>("player_add", { result, next: play, play });
  }

  let regular = $state<ReturnType<typeof RegularWindow> | null>(null);
  /** Linea's player takes over: with the song where it was left or, with none, the search for one. */
  function openPlayer() {
    if (fixture) return;
    void invoke("player_mode", { open: true });
    if ((player?.queue.length ?? 0) === 0) regular?.openSearch();
  }

  /** What Linea's player has to say of its song, where the artist goes: it failed, or this one cannot play. */
  const playerNote = $derived.by(() => {
    if (playerItem === null) return null;
    if (player?.status.status === "failed") return t(PAGE_FAILURES[player.status.reason] ?? "playerFailed");
    return playerItem.unplayable ? t(UNPLAYABLE_REASONS[playerItem.unplayable]) : null;
  });

  /** The forms' buttons in the top bar: none with nothing playing, and without lyrics only the screens there are. */
  const forms = $derived.by((): FormButtons | null => {
    if (surface === "idle" || surface === "bar") return null;
    const at = surface === "youtube" || surface === "wide" ? "two" : "one";
    return { at, shown: surface === "nolyrics" ? ["bar"] : ["one", "two", "bar"], view: hasClip(playerItem) ? (surface === "youtube" ? "video" : "music") : null, onPress: pressed };
  });

  // The cover follows the track: a load lands stamped with its URL, so a late answer for a
  // previous track never shows (the `cover` above checks the stamp).
  $effect(() => {
    const url = coverUrl;
    if (url === null) return;
    void artworkDataUrl(url).then((dataUrl) => {
      if (dataUrl) coverLoad = { key: url, value: dataUrl };
    });
  });

  function onState(next: WireState) {
    const before = trackKey(view);
    view = applyState(view, next);
    // A pending play/pause or seek belongs to the track it was asked on.
    if (trackKey(view) !== before) clearHolds();
    if (playHold !== null) playHold = consumeHold(playHold, transportPlaying(view)).hold;
    if (seekHold !== null) {
      const polled = view.clock ? interpolatedPositionMs(clockInput(view.clock), Date.now()) : 0;
      const target = seekShownAt ? seekShownAt.positionMs + (clockMoves ? (Date.now() - seekShownAt.atMs) * (view.clock?.rate ?? 1) : 0) : seekHold.target;
      const { hold, apply } = consumeHold({ ...seekHold, target }, polled, seekArrived);
      seekHold = hold;
      if (apply) seekShownAt = null;
    }
  }

  // The playhead's frame loop: only while visible and playing. Hidden or paused, nothing moves;
  // back, it is on the right spot at once (`onVisibility`).
  const ticker = createTicker({
    request: (frame) => requestAnimationFrame(frame),
    cancel: (handle) => cancelAnimationFrame(handle as number),
    onFrame: () => (now = Date.now()),
  });
  $effect(() => ticker.setActive(fixture === null && !hidden && clockMoves));

  onMount(() => {
    if (!fixture) {
      // Nothing sizes the window, nor saves over the settings, before this.
      inWindow(openFirst);
    }
    const stop = fixture ? Promise.resolve(() => {}) : listen<WireState>("linea://state", (event) => {
          // Before the first one worth deciding from (`first_state`, `settingsLoaded`), "no track" may only mean that it is
          // not known yet.
          if (opened) onState(event.payload);
          else if (settingsLoaded) held = event.payload;
        });
    const onResize = () => {
      size = { width: window.innerWidth, height: window.innerHeight };
      if (twoComing !== null) [twoShown, twoComing] = [twoComing, null];
      // Nothing to learn in the free regular window; during a drag it is looked at again already.
      if (!fixture && lookAgain === undefined && (surface === "youtube" || settings.dockLocked)) inWindow(look);
    };
    const onVisibility = () => {
      // Back: what went by out of sight is caught up with before anyone sees it, still as hidden.
      if (hidden && !document.hidden) {
        now = Date.now();
        flushSync();
      }
      hidden = document.hidden;
    };
    window.addEventListener("resize", onResize);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      ticker.setActive(false);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("resize", onResize);
      void stop.then((unlisten) => unlisten());
    };
  });
</script>

<main
  id="linea"
  data-surface={surface}
  data-lyrics-state={fixture ? "found" : view.status}
>
  {#if !fixture && !settingsLoaded}
    <!-- Nothing yet: the window is hidden. -->
  {:else if surface === "youtube"}
    <YouTubeSurface
      {player}
      windowSize={size}
      fallbackTitle={shown.title}
      fallbackDetail={shown.artist}
      lyrics={{
        lines: displayLines,
        synced,
        currentLineId,
        positionMs,
        calibrationOffsetMs: offsetMs,
        phase: lyrics.phase,
        cause: lyrics.cause,
        pill: pillShown,
        stage,
      }}
      {durationMs}
      isPlaying={fixture?.youtube ? transportPlaying({ videoId: "", player, clock: null }) : playing}
      onRetry={fixture ? noop : retryNow}
      {retrying}
      fixture={fixture?.youtube ? { tab: fixture.youtube.tab, query: fixture.youtube.query, results: fixture.youtube.results, searching: fixture.youtube.searching, error: fixture.youtube.error } : null}
      onQueue={queueOp}
      onPlayResult={(result) => void addResult(result, true).catch(() => {})}
      onAddResult={(result) => addResult(result, false)}
      onPlayPause={() => act({ kind: "playPause" })}
      onPlay={() => act({ kind: "play" })}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      {forms}
      onHide={() => {
        if (!fixture) void invoke("hide_main");
      }}
      onMinimize={() => {
        // The music goes on minimized (only closing stops it).
        if (!fixture) void getCurrentWindow().minimize();
      }}
    />
  {:else if surface === "bar"}
    <DockBar
      title={shown.title}
      {hasTrack}
      cover={shown.cover}
      currentLine={playerNote ?? currentLine?.text ?? null}
      currentLineData={playerNote ? null : currentLine}
      nextLine={playerNote ? null : nextLyricLine(displayLines, currentIndex)}
      currentLineEndsAtMs={currentIndex >= 0 ? instrumentalEndsAtMs(displayLines, currentIndex) : null}
      currentWordIndex={currentWordIndex(displayLines, currentLineId, positionMs - offsetMs)}
      isPlaying={playing}
      {positionMs}
      {durationMs}
      calibrationOffsetMs={offsetMs}
      onPlayPause={() => act({ kind: "playPause" })}
      onPrevious={() => act({ kind: "previous" })}
      onNext={() => act({ kind: "next" })}
      expandDestination={settings.twoColumns ? "twoColumn" : "oneColumn"}
      onExpand={() => pressed("expand")}
    />
  {:else}
    <FloatingPanel background={surface === "idle" ? IDLE.background : undefined}>
      <!-- The bar and its search (`RegularWindow`); the surface under it, given the search to show in
           the lyrics' place. -->
      <RegularWindow
        bind:this={regular}
        playing={view.videoId}
        initial={fixture?.regular ?? null}
        offline={fixture !== null}
        width={chromeWidth}
        idle={surface === "idle"}
        onHide={() => {
          if (!fixture) void invoke("hide_main");
        }}
        onMinimize={() => {
          if (!fixture) void getCurrentWindow().minimize();
        }}
        {forms}
        onAddResult={(result) => addResult(result, false)}
        queue={fixture?.regular?.queue?.items ?? player?.queue ?? []}
        current={fixture?.regular?.queue ? fixture.regular.queue.current : (player?.current ?? null)}
        onQueue={queueOp}
        opening={fixture?.regular?.panel}
        onPanelOpen={(open) => (panelOpen = open)}
      >
        {#snippet content(panel)}
          {#if surface === "idle"}
            <IdleScreen onOpenPlayer={openPlayer} />
          {:else if surface === "nolyrics"}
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
              {panel}
            />
          {:else}
            <PlayingTwoCol
              {stage}
              title={shown.title}
              artist={playerNote ?? shown.artist}
              {hasTrack}
              isPlaying={playing}
              {positionMs}
              {durationMs}
              calibrationOffsetMs={offsetMs}
              cover={shown.cover}
              {lines}
              lyricsSynced={synced}
              pill={pillShown}
              reserveBand={lines.length > 0}
              {aux}
              layout={surface === "wide" ? "wide" : "column"}
              {currentLineId}
              lyricsPhase={lyrics.phase}
              onPlayPause={() => act({ kind: "playPause" })}
              onPrevious={() => act({ kind: "previous" })}
              onNext={() => act({ kind: "next" })}
              onSeek={fixture ? undefined : seekToFraction}
              {panel}
            />
          {/if}
        {/snippet}
      </RegularWindow>
    </FloatingPanel>
  {/if}
</main>

<style>
  #linea {
    position: fixed;
    inset: 0;
  }
</style>
