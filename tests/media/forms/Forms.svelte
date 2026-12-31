<!-- The playing screen alone, going from form to form as the app takes it there (`App.svelte`'s `change`), with lyrics
     no source gives the app yet: word by word, and with other lines under each. `?fixture=<name>` picks them, and
     `forms.browser.test.ts` drives it. -->
<script lang="ts">
  import { flushSync } from "svelte";
  import { nextLyricLine } from "../../../src/lib/dock";
  import { fixtureFor } from "../../../src/lib/fixtures";
  import { instrumentalDisplayLines, instrumentalEndsAtMs } from "../../../src/lib/instrumental";
  import type { PlayingSurface } from "../../../src/lib/places";
  import Playing from "../../../src/lib/Playing.svelte";
  import { currentWordIndex } from "../../../src/lib/wordHighlight";
  import { PANEL_RADIUS } from "../../../src/player/layers";
  import { Panels } from "../../../src/player/panels.svelte";
  import { createSearchSession } from "../../../src/player/search";

  const fixture = fixtureFor(new URLSearchParams(location.search).get("fixture") ?? "", "dark")!;
  const lines = instrumentalDisplayLines(fixture.lines, { synced: true, approximateTiming: false, durationMs: fixture.durationMs });
  const index = lines.findIndex((line) => line.id === fixture.currentLineId);

  let surface = $state<PlayingSurface>("column");
  let size = $state({ width: 600, height: 600 });
  let still = $state(true);
  let screen = $state<ReturnType<typeof Playing> | null>(null);
  const panels = new Panels(createSearchSession(null, null));
  const noop = () => {};

  (window as unknown as { go: unknown }).go = async (to: PlayingSurface, width: number, height: number) => {
    still = false;
    screen!.depart();
    [surface, size] = [to, { width, height }];
    flushSync();
    await screen!.arrive({ from: [0, 0], by: [0, 0], framed: false }, () => (still = true));
  };
</script>

<!-- As the window has it on the way: room for every form. -->
<div style="position:fixed;inset:0 auto auto 0;width:{still ? size.width : 1200}px;height:{still ? size.height : 760}px">
  <Playing
    bind:this={screen}
    {surface}
    {size}
    {still}
    title={fixture.title}
    detail={fixture.artist}
    hasTrack
    cover={fixture.cover}
    isPlaying
    positionMs={fixture.positionMs}
    durationMs={fixture.durationMs}
    offsetMs={0}
    {lines}
    synced
    currentLineId={fixture.currentLineId}
    currentIndex={index}
    nextLine={nextLyricLine(lines, index)}
    lineEndsAtMs={instrumentalEndsAtMs(lines, index)}
    wordIndex={surface === "bar" || surface === "immersive" ? currentWordIndex(lines, fixture.currentLineId, fixture.positionMs) : null}
    pill={null}
    adRoom={null}
    ratio={16 / 9}
    lyricsOnVideo={surface !== "clipColumn"}
    panelRadius={PANEL_RADIUS}
    aux={fixture.aux ?? null}
    phase="found"
    cause="track"
    player={null}
    fixture
    forms={null}
    rating={{ at: "liked", locked: false, leaving: false, onPress: noop }}
    expandTo="oneColumn"
    {panels}
    onPlayPause={noop}
    onPlay={noop}
    onPrevious={noop}
    onNext={noop}
    onQueue={noop}
    onAutoplay={noop}
    onChoose={noop}
    onPlayResult={noop}
    onAddResult={() => Promise.resolve()}
    onRetry={noop}
    onExpand={noop}
    onHide={noop}
    onMinimize={noop}
    onLyricsOnVideo={noop}
  />
</div>
