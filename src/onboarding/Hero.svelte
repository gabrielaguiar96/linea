<script lang="ts">
  import { locale } from "../lib/i18n";
  import type { Size } from "../player/fit";
  import Art from "./Art.svelte";
  import { DEMO, heroShape, LINE, type Shown, sungAt } from "./onboarding";

  /**
   * The line of the mark, which opens into Linea's window: one element that goes from shape to shape (`heroShape`), with the
   * demonstration's song in it. `ms`: where that song is. `shown: "line"`: the line itself, drawn as the mark comes.
   */
  let { shown, seen, ms, windowSize, straight }: { shown: Shown | "full" | "line"; seen: boolean; ms: number; windowSize: Size; straight: boolean } = $props();

  const demo = DEMO[locale()];
  const open = $derived(shown !== "line");
  /** The shape its content keeps while it is the line. */
  let last = $state<Shown | "full">("full");
  $effect.pre(() => {
    if (shown !== "line") last = shown;
  });
  const shape = $derived(heroShape(shown === "line" ? last : shown, windowSize));
  const box = $derived(open ? shape.box : LINE);
  const sung = $derived(sungAt(demo.lines, ms));
</script>

<div
  class="hero"
  class:open
  class:drawn={shown === "line" && seen}
  class:straight
  style:left="{box.x}px"
  style:top="{box.y}px"
  style:width="{box.width}px"
  style:height="{box.height}px"
  style:border-radius={open ? shape.radius : "3px"}
  style:opacity={seen ? 1 : 0}
  data-hero={shown}
  aria-hidden="true"
>
  <div class="in">
    <div class="ground"></div>
    <div class="cover" style:left="{shape.cover.x}px" style:top="{shape.cover.y}px" style:width="{shape.cover.side}px" style:height="{shape.cover.side}px" style:border-radius="{shape.cover.radius}px" style:opacity={shape.cover.shows ? 1 : 0}>
      <Art of="houses" />
    </div>
    <div class="title" style:left="{shape.title.x}px" style:top="{shape.title.y}px" style:opacity={shape.title.shows ? 1 : 0}><b>{demo.title}</b><span>Linea</span></div>
    <div class="lyrics" class:melts={shape.lyrics.melts} style:left="{shape.lyrics.x}px" style:top="{shape.lyrics.y}px" style:width="{shape.lyrics.width}px" style:height="{shape.lyrics.height}px">
      <div class="roll" style:transform="translateY({(shape.lyrics.at - sung.line) * shape.lyrics.row}px)">
        {#each demo.lines as line, at (at)}
          <p class:on={at === sung.line} class:past={at < sung.line - 1} style:font-size="{shape.lyrics.px}px" style:line-height="{shape.lyrics.row}px">
            {#each line.split(" ") as word, nth (nth)}
              {@const done = at === sung.line ? sung.words[nth] : at < sung.line ? 1 : 0}
              <span class="word" class:now={done > 0 && done < 1} style:background-position="{100 - done * 100}% 0">{word}</span>{" "}
            {/each}
          </p>
        {/each}
      </div>
    </div>
  </div>
</div>

<style>
  .hero {
    --way: 950ms cubic-bezier(0.65, 0, 0.15, 1);
    position: absolute;
    overflow: hidden;
    background: #fff;
    box-shadow:
      0 0 26px #7f9bff,
      0 0 70px rgba(91, 124, 250, 0.53);
    transition:
      left var(--way),
      top var(--way),
      width var(--way),
      height var(--way),
      border-radius var(--way),
      opacity 500ms,
      box-shadow 900ms;
  }
  .hero.open {
    background: #15131c;
    box-shadow:
      0 30px 80px rgba(0, 0, 0, 0.6),
      0 0 0 0.5px rgba(255, 255, 255, 0.22);
  }
  .drawn {
    animation: draw 1100ms 250ms cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }
  @keyframes draw {
    from {
      clip-path: inset(0 50%);
      opacity: 0;
    }
    to {
      clip-path: inset(-80px);
    }
  }
  .in {
    position: absolute;
    inset: 0;
    opacity: 0;
    transition: opacity 550ms;
  }
  .open .in {
    opacity: 1;
  }
  /* The cover's own light: gradients, not a blur, which some systems draw slowly. */
  .ground {
    position: absolute;
    inset: -25%;
    background:
      radial-gradient(38% 46% at 26% 30%, rgba(122, 44, 34, 0.95), transparent),
      radial-gradient(44% 50% at 78% 26%, rgba(92, 62, 30, 0.95), transparent),
      radial-gradient(46% 48% at 70% 78%, rgba(130, 52, 26, 0.95), transparent),
      radial-gradient(42% 50% at 18% 80%, rgba(74, 34, 48, 0.95), transparent),
      #4a2a22;
    animation: sway 15s ease-in-out infinite alternate;
  }
  @keyframes sway {
    to {
      transform: scale(1.2) rotate(6deg) translate(3%, -3%);
    }
  }
  .cover {
    position: absolute;
    overflow: hidden;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.45);
    transition: all var(--way);
  }
  .title {
    position: absolute;
    display: grid;
    font-size: 13px;
    line-height: 18px;
    white-space: nowrap;
    transition: all var(--way);
  }
  .title b {
    font-weight: 650;
  }
  .title span {
    color: rgba(255, 255, 255, 0.72);
    font-size: 12px;
  }
  .lyrics {
    position: absolute;
    overflow: hidden;
    transition: all var(--way);
  }
  .melts {
    -webkit-mask: linear-gradient(transparent, #000 22%, #000 70%, transparent);
    mask: linear-gradient(transparent, #000 22%, #000 70%, transparent);
  }
  .roll {
    transition: transform 700ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  p {
    margin: 0;
    font-weight: 760;
    letter-spacing: -0.022em;
    white-space: nowrap;
    opacity: 0.3;
    transform: scale(0.94);
    transform-origin: 0 50%;
    transition:
      opacity 500ms,
      transform 700ms cubic-bezier(0.22, 1, 0.36, 1),
      font-size var(--way),
      line-height var(--way);
  }
  p.on {
    opacity: 1;
    transform: none;
  }
  /* One line before it, as there is room for. */
  p.past {
    opacity: 0;
  }
  .word {
    display: inline-block;
    margin: -0.1em 0;
    padding: 0.1em 0;
    background-image: linear-gradient(90deg, #fff 45.4%, rgba(255, 255, 255, 0.35) 54.6%);
    background-size: 220% 100%;
    -webkit-background-clip: text;
    background-clip: text;
    -webkit-text-fill-color: transparent;
    transition: transform 500ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .now {
    transform: translateY(-2px);
  }
  .straight,
  .straight :global(*) {
    animation: none !important;
    transition: none !important;
  }
</style>
