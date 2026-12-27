<script lang="ts">
  import { artworkFor } from "../lib/artwork";
  import { t } from "../lib/i18n";
  import { EMPTY_COVER } from "../lib/look";
  import { nearView } from "../lib/nearView";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { pictureAt } from "../player/thumb";
  import { type Grid, HOME, type HomeItem, SHELF, WORDS } from "./home";
  import { measuresIn } from "./measure.svelte";
  import Names from "./Names.svelte";
  import { wordsIn } from "./words";

  /**
   * One cover of the Home, with its title and its second line: pressing it plays it. While a list's songs are on their
   * way, the cover says so (`opening`). Its picture is asked for as it comes near the view, for the widest `side` it was drawn at, and with none it is the
   * empty cover's note. The words, if it has any, are whole in the lines there are (`wordsIn`); all of them are in its label.
   */
  let { item, side, family, type, opening, onPlay }: { item: HomeItem; side: number; family: string; type: Grid["words"]; opening: boolean; onPlay: () => void } = $props();

  /** `undefined`: its picture has not come yet, and its place is empty. */
  let cover = $state<string | null | undefined>(undefined);
  /** One that took a while comes in; one that was there, as when Home opens again, is there at once. */
  let comes = $state(false);
  const AT_ONCE_MS = 50;
  let near = $state(false);
  /** The widest it was drawn: a cover made smaller, as when a song's bar takes some room, keeps the picture it has. */
  let widest = 0;
  const picture = $derived(pictureAt(item.thumbnailUrl, (widest = Math.max(widest, side))));
  $effect(() => {
    if (!near) return;
    const asked = performance.now();
    return artworkFor(picture, (dataUrl) => {
      // A sharper one, for a window made bigger, takes the place of the one that is there.
      comes = !cover && performance.now() - asked > AT_ONCE_MS;
      cover = dataUrl;
    });
  });
  const words = $derived(wordsIn(item, side - 0.5, { most: SHELF.lines, titles: 3 }, measuresIn(family, type === "none" ? "small" : type)));
  const label = $derived(t(item.detail ? "playCardBy" : "playCard").replace("{title}", item.title).replace("{detail}", item.detail));
</script>

<button
  class="card"
  type="button"
  use:nearView={() => (near = true)}
  aria-label={label}
  aria-busy={opening}
  title={[item.title, item.detail].filter(Boolean).join(" · ")}
  data-action="homePlay"
  onclick={onPlay}
>
  <span class="card__cover" class:is-opening={opening} style:border-radius="{HOME.coverRadius}px" style:background={EMPTY_COVER.fill} style:color={EMPTY_COVER.note} data-cover={!!cover}>
    {#if cover}<img class:comes src={cover} alt="" draggable="false" />{:else if cover === null}<StrokeIcon name="note" size={32} strokePx={EMPTY_COVER.strokePx} />{/if}
    {#if opening}<i class="card__wait"></i>{/if}
  </span>
  {#if type !== "none"}
    <span class="card__title" dir="auto" style="font-size:{WORDS[type].title.px}px;line-height:{WORDS[type].title.line}px;margin-top:{SHELF.under}px;-webkit-line-clamp:{words.titleLines}" data-contrast="meta">{words.title}</span>
    {#if words.names.length > 0}
      <span class="card__detail" style="font-size:{WORDS[type].detail.px}px;line-height:{WORDS[type].detail.line}px" data-contrast="meta"><Names {words} /></span>
    {/if}
  {/if}
</button>

<style>
  .card {
    display: block;
    width: 100%;
    padding: 0;
    border: 0;
    color: #fff;
    background: none;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
  .card__cover {
    position: relative;
    display: grid;
    place-items: center;
    overflow: hidden;
    width: 100%;
    aspect-ratio: 1;
    box-shadow: 0 8px 22px rgba(0, 0, 0, 0.32);
    transition: transform 450ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .card:hover .card__cover {
    transform: scale(1.035);
  }
  .card:active .card__cover {
    transform: scale(0.98);
  }
  .card:focus-visible {
    outline: none;
  }
  .card:focus-visible .card__cover {
    outline: 2px solid #fff;
    outline-offset: 3px;
  }
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .comes {
    animation: comes 180ms ease-out;
  }
  @keyframes comes {
    from {
      opacity: 0;
    }
  }
  .is-opening img {
    filter: brightness(0.5);
  }
  .card__wait {
    position: absolute;
    width: 28px;
    height: 28px;
    border: 3px solid rgba(255, 255, 255, 0.3);
    border-top-color: #fff;
    border-radius: 50%;
    animation: turn 800ms linear infinite;
  }
  @keyframes turn {
    to {
      transform: rotate(1turn);
    }
  }
  .card__title {
    display: -webkit-box;
    text-align: left;
    overflow: hidden;
    font-weight: 600;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
  }
  .card__detail {
    display: block;
    color: rgba(255, 255, 255, 0.68);
  }
  @media (prefers-reduced-motion: reduce) {
    .card__cover {
      transition: none;
    }
    .card__wait,
    .comes {
      animation: none;
    }
  }
</style>
