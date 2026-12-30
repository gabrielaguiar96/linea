<!-- Origem: lyric-overlay-plus 346c2e17:src/lib/AttachedStrip.svelte -->
<script lang="ts">
  import { STRIP, STRIP_ROWS, biggestThatFits, stripShows } from "./attached";
  import Backdrop from "./Backdrop.svelte";
  import InstrumentalDots from "./InstrumentalDots.svelte";
  import type { LyricLine } from "./instrumental";
  import { whiteInk } from "./joined";
  import { wordMark } from "./look";
  import { lineLanguage } from "./lyricLanguage";
  import type { LyricsPhase } from "./lyricsPhase";
  import { t } from "./i18n";
  import { WORD_TONE_ALPHAS, wordPieces } from "./wordHighlight";

  /** The whole window while it is on the browser's video: the line sung now over the cover, blurred. No press lands on it, so
   *  it has no button, and there is one line alone (no next one, no auxiliary one), as big as fits whole. */
  let {
    title,
    cover = null,
    phase,
    line = null,
    language = null,
    lineEndsAtMs = null,
    wordIndex = null,
    positionMs = 0,
  }: {
    title: string;
    cover?: string | null;
    phase: LyricsPhase;
    line?: LyricLine | null;
    /** The lyrics' language, when it is known. */
    language?: string | null;
    lineEndsAtMs?: number | null;
    wordIndex?: number | null;
    /** The lyrics' own clock. */
    positionMs?: number;
  } = $props();

  let width = $state(0);
  let height = $state(0);
  let box = $state<HTMLElement | null>(null);
  let fontsReady = $state(false);
  void document.fonts.ready.then(() => (fontsReady = true));

  /** The screen's scale may make the strip bigger than the page's 72 px. */
  const scale = $derived(height > 0 ? height / STRIP.height : 1);
  const shows = $derived(stripShows(phase, line));
  const text = $derived(shows === "line" ? line!.text : title);
  const words = $derived(shows === "line" ? (line?.words ?? []) : []);

  $effect(() => {
    void [text, words.length, width, fontsReady];
    const el = box;
    if (el === null) return;
    const room = height - 2 * STRIP.padY * scale;
    const at = biggestThatFits(STRIP.sizes, (size) => {
      el.style.fontSize = `${size * scale}px`;
      return el.scrollHeight <= Math.max(room, 0) + 1 && el.scrollWidth <= el.clientWidth;
    });
    el.style.fontSize = `${at * scale}px`;
  });
</script>

<div class="strip window-shape" data-floors="blurred" bind:clientWidth={width} bind:clientHeight={height} style:padding="0 {STRIP.padX * scale}px">
  <Backdrop src={cover} aspect="square" look="blurred" />
  {#if shows === "loading"}
    <div class="loading" role="img" aria-label={t("loadingLyrics")} style:gap="{STRIP.dotGap * scale}px" style:--dot="{STRIP.dot * scale}px">
      <span></span><span></span><span></span>
    </div>
  {:else if shows === "dots"}
    <div class="dots">
      <InstrumentalDots startMs={line?.timestampMs ?? 0} endsAtMs={lineEndsAtMs} {positionMs} size={STRIP.dot * scale} gap={STRIP.dotGap * scale} />
    </div>
  {:else}
    <div class="text" dir="auto" lang={shows === "line" ? lineLanguage(language, text) : undefined} style:font-weight={STRIP.weight} style:line-height={STRIP.line} style:-webkit-line-clamp={STRIP_ROWS} bind:this={box} data-contrast={words.length > 0 ? undefined : "current"} data-content>
      {#if words.length > 0}
        {#each wordPieces(words, wordIndex, "current") as piece, i (i)}<span style={whiteInk(piece.text, WORD_TONE_ALPHAS[piece.tone])} data-contrast={wordMark("current", piece.tone)}>{piece.text}</span>{/each}
      {:else}{text}{/if}
    </div>
  {/if}
</div>

<style>
  .strip {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
  }
  .text {
    position: relative;
    width: 100%;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    overflow: hidden;
    color: #fff;
    letter-spacing: -0.01em;
    text-align: center;
    text-wrap: balance;
    overflow-wrap: anywhere;
  }
  .dots,
  .loading {
    position: relative;
    display: flex;
  }
  .loading span {
    width: var(--dot);
    height: var(--dot);
    border-radius: 50%;
    background: #fff;
    animation: waits 1.2s ease-in-out infinite;
  }
  .loading span:nth-child(2) {
    animation-delay: 0.18s;
  }
  .loading span:nth-child(3) {
    animation-delay: 0.36s;
  }
  @keyframes waits {
    0%,
    100% {
      opacity: 0.35;
    }
    40% {
      opacity: 0.9;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .loading span {
      animation: none;
      opacity: 0.6;
    }
  }
</style>
