<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { letGoOnLeaving } from "../lib/animations";
  import { biggestThatFits } from "../lib/attached";
  import { wordMark } from "../lib/look";
  import InstrumentalDots from "../lib/InstrumentalDots.svelte";
  import type { LyricLine } from "../lib/instrumental";
  import { isJoined, whiteInk } from "../lib/joined";
  import { lineLanguage } from "../lib/lyricLanguage";
  import { WORD_TONE_ALPHAS, wordPieces } from "../lib/wordHighlight";
  import { CAPTION } from "./caption";

  /**
   * The lyrics on the clip: the line that is sung, on two rows at the most and as big as fits in them, and the next one under
   * it, on one. As the song goes from one to the other, the next one rises and grows into the place of the one that leaves.
   * Behind them only their own halo, soft and as dark as a white clip asks for: no card, no blur of the video.
   *
   * It is put by the end of the current line (`bottom`), and drawn `scale` times as big on its way from another form.
   */
  let {
    line,
    next,
    language,
    wordIndex,
    positionMs,
    endsAtMs,
    x,
    width,
    bottom,
    scale,
    stretch,
    shift,
    nextAlpha,
    onTheWay,
    height = $bindable(0),
    wide = $bindable(0),
  }: {
    line: LyricLine | null;
    next: LyricLine | null;
    /** The lyrics', when it is known. */
    language: string | null;
    wordIndex: number | null;
    /** The lyrics' own clock. */
    positionMs: number;
    endsAtMs: number | null;
    x: number;
    /** The text's room, as laid out. */
    width: number;
    bottom: number;
    scale: number;
    /** How much wider than that, as it turns into the bar's line (`Playing`). */
    stretch: number;
    /** How far the whole of it is from the middle of its room. */
    shift: number;
    nextAlpha: number;
    /** To or from another form, whose own line is drawn in the same place: one that begins then is there at once. */
    onTheWay: boolean;
    /** The current line's own size, as laid out: 0 with none. */
    height?: number;
    wide?: number;
  } = $props();

  const ROW = CAPTION.sizes[0] * CAPTION.line;
  const NEXT_ROW = CAPTION.nextPx * CAPTION.nextLine;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  let fontsReady = $state(false);
  void document.fonts.ready.then(() => (fontsReady = true));

  /** The next line becomes the current one. */
  function rises(node: Element) {
    if (onTheWay) return { duration: 0 };
    if (calm.matches) return { duration: 160, css: (t: number) => `opacity:${t}` };
    const from = CAPTION.nextPx / CAPTION.sizes[0];
    // On two rows it is not the same drawing: it comes out of less.
    const one = (node as HTMLElement).offsetHeight < 1.5 * ROW;
    return {
      duration: 340,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `transform:translateY(${u * (NEXT_ROW + CAPTION.gap)}px) scale(${from + (1 - from) * t});opacity:${one ? CAPTION.nextAlpha + (1 - CAPTION.nextAlpha) * t : Math.min(1, 0.2 + 1.6 * t)}`,
    };
  }
  /** On the way the other form's own list or line goes on under it: one that ends is gone at once, or it would be over the next. */
  const leaves = (_: Element) => ({ duration: onTheWay ? 0 : 100, css: (t: number, u: number) => `opacity:${t};transform:translateY(${calm.matches ? 0 : -8 * u}px)` });
  const comes = (_: Element) => ({ duration: 240, delay: 110, css: (t: number) => `opacity:${t}` });

  const seenOf = (alpha: number) => (alpha < 1 ? alpha : undefined);

  type Room = { text: string; width: number; ready: boolean };
  const room = $derived<Room>({ text: line?.text ?? "", width, ready: fontsReady });

  /** The biggest size that fits in two rows. `tells`: the line that is read, whose size the way from another form goes by. */
  function fits(node: HTMLElement, { tells }: { tells: boolean; room: Room }) {
    const fit = () => {
      const at = biggestThatFits(CAPTION.sizes, (px) => {
        node.style.fontSize = `${px}px`;
        return node.offsetHeight <= CAPTION.rows * CAPTION.line * px + 1;
      });
      node.style.fontSize = `${at}px`;
      if (!tells) return;
      const text = document.createRange();
      text.selectNodeContents(node);
      const drawn = node.getBoundingClientRect().width / Math.max(1, node.offsetWidth) || 1;
      height = node.offsetHeight;
      wide = text.getBoundingClientRect().width / drawn;
    };
    fit();
    return { update: fit };
  }

  /** On one row, its end cut in the text itself: `text-overflow` would leave the halo of what is not there. */
  function cuts(node: HTMLElement, given: { text: string; room: Room }) {
    const cut = ({ text }: { text: string }) => {
      node.textContent = text;
      const letters = [...text];
      while (node.scrollWidth > node.clientWidth + 1 && letters.length > 1) {
        letters.pop();
        node.textContent = `${letters.join("").trimEnd()}…`;
      }
    };
    cut(given);
    return { update: cut };
  }

  $effect.pre(() => {
    if (line === null) [height, wide] = [0, 0];
  });
</script>

{#snippet lyrics(ink: boolean)}
  {#if line}
    {#key line.id}
      <div class="line" in:rises out:leaves {@attach letGoOnLeaving}>
        {#if line.isInstrumental}
          <div class="dots" use:fits={{ tells: ink, room }} style:height="{ROW}px">
            {#if ink}
              <InstrumentalDots startMs={line.timestampMs ?? 0} {endsAtMs} {positionMs} size={CAPTION.dot} gap={CAPTION.dotGap} track={0.45} drag={false} />
            {:else}
              <i></i>
            {/if}
          </div>
        {:else}
          {@const words = ink ? (line.words ?? []) : []}
          <!-- One line, with no space of its own at its ends: the text is measured. -->
          <p dir="auto" lang={lineLanguage(language, line.text)} use:fits={{ tells: ink, room }} style:line-height={CAPTION.line} style:font-weight={CAPTION.weight} data-caption={ink ? "current" : undefined} data-content={ink ? "" : undefined} data-contrast={ink && words.length === 0 ? "current" : undefined} data-stained
            >{#if words.length > 0}{#each wordPieces(words, wordIndex, "current") as piece, i (i)}<span style={whiteInk(piece.text, piece.tone === "upcoming" ? CAPTION.upcoming : WORD_TONE_ALPHAS.active)} data-contrast={wordMark("current", piece.tone)} data-stained>{piece.text}</span>{/each}{:else}{line.text}{/if}</p
          >
        {/if}
      </div>
    {/key}
  {/if}
  {#if next}
    {#key next.id}
      <!-- What is seen of it is its own element's to say: its coming would say another over it. -->
      <div class="after" style:opacity={seenOf(ink && isJoined(next.text) ? CAPTION.nextAlpha * nextAlpha : nextAlpha)}>
        <p
          class="next"
          dir="auto"
          lang={lineLanguage(language, next.text)}
          in:comes {@attach letGoOnLeaving}
          use:cuts={{ text: next.text, room }}
          style:top="{CAPTION.gap}px"
          style:font-size="{CAPTION.nextPx}px"
          style:line-height={CAPTION.nextLine}
          style:font-weight={CAPTION.nextWeight}
          style:color={ink && !isJoined(next.text) ? `rgba(255,255,255,${CAPTION.nextAlpha})` : undefined}
          data-caption={ink ? "next" : undefined}
          data-contrast={ink ? "inactive" : undefined}
          data-stained
          data-content={ink ? "" : undefined}
        ></p>
      </div>
    {/key}
  {/if}
{/snippet}

<!-- Three times: thick, black and blurred, both lines in one stain; tight around each stroke; and the ink. -->
<div class="caption" class:moving={onTheWay} style="left:{x}px;top:{bottom}px;width:{width}px;transform:translateX({shift}px) scale({scale * stretch},{scale})">
  <div class="halo" style="-webkit-text-stroke-width:{CAPTION.halo}px;filter:blur({CAPTION.soft}px);opacity:{CAPTION.dark}" aria-hidden="true">{@render lyrics(false)}</div>
  <div class="edge" style:text-shadow={CAPTION.edge} aria-hidden="true">{@render lyrics(false)}</div>
  {@render lyrics(true)}
</div>

<style>
  .caption {
    position: absolute;
    height: 0;
    color: #fff;
    letter-spacing: -0.01em;
    text-align: center;
    transform-origin: 0 0;
    pointer-events: none;
  }
  .halo,
  .edge {
    position: absolute;
    right: 0;
    left: 0;
    height: 0;
  }
  .halo {
    color: #000;
    -webkit-text-stroke-color: #000;
    stroke-linejoin: round;
  }
  .edge {
    color: transparent;
  }
  .line {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    transform-origin: 50% 100%;
  }
  /* A line that began just before the way is there at once too, and the one before it gone: over what their transitions still say. */
  .moving .line {
    transform: none !important;
    opacity: 1 !important;
  }
  .moving .line:global([inert]) {
    opacity: 0 !important;
  }
  p {
    margin: 0;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  span {
    transition: color 120ms linear, opacity 120ms linear;
  }
  .next {
    position: absolute;
    right: 0;
    left: 0;
    white-space: nowrap;
  }
  .dots {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .dots > :global(.instr) {
    margin: 0;
  }
  .dots i {
    width: 62px;
    height: 26px;
    border-radius: 13px;
  }
  .halo i {
    background: #000;
  }
  @media (prefers-reduced-motion: reduce) {
    span {
      transition: none;
    }
  }
</style>
