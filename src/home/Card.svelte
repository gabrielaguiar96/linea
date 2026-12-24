<script lang="ts">
  import { artworkDataUrl } from "../lib/artwork";
  import { t } from "../lib/i18n";
  import { EMPTY_COVER } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { HOME, type HomeItem } from "./home";

  /**
   * One cover of the Home, with its title and its second line: pressing it plays it. While a list's songs are on their
   * way, the cover says so (`opening`). Its picture is asked for as it comes near the view, and with none it is the
   * empty cover's note.
   */
  let { item, opening, onPlay, onLit }: { item: HomeItem; opening: boolean; onPlay: () => void; onLit: (cover: string | null) => void } = $props();

  let cover = $state<string | null>(null);
  let near = $state(false);
  let button: HTMLButtonElement;
  $effect(() => {
    const watch = new IntersectionObserver((seen) => seen.some((one) => one.isIntersecting) && ((near = true), watch.disconnect()), { rootMargin: "300px" });
    watch.observe(button);
    return () => watch.disconnect();
  });
  $effect(() => {
    if (!near) return;
    let cancelled = false;
    void artworkDataUrl(item.thumbnailUrl).then((dataUrl) => {
      if (!cancelled) cover = dataUrl;
    });
    return () => {
      cancelled = true;
    };
  });
  const label = $derived(t(item.detail ? "playCardBy" : "playCard").replace("{title}", item.title).replace("{detail}", item.detail));
</script>

<button
  class="card"
  type="button"
  bind:this={button}
  aria-label={label}
  aria-busy={opening}
  title={[item.title, item.detail].filter(Boolean).join(" · ")}
  data-action="homePlay"
  onclick={onPlay}
  onpointerenter={() => onLit(cover)}
  onfocus={() => onLit(cover)}
>
  <span class="card__cover" class:is-opening={opening} style:border-radius="{HOME.coverRadius}px" style:background={EMPTY_COVER.fill} style:color={EMPTY_COVER.note} data-cover={cover !== null}>
    {#if cover}<img src={cover} alt="" draggable="false" />{:else}<StrokeIcon name="note" size={32} strokePx={EMPTY_COVER.strokePx} />{/if}
    {#if opening}<i class="card__wait"></i>{/if}
  </span>
  <span class="card__title" data-contrast="meta">{item.title}</span>
  {#if item.detail}<span class="card__detail" data-contrast="meta">{item.detail}</span>{/if}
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
    scroll-snap-align: start;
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
  .card__title,
  .card__detail {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .card__title {
    margin-top: 9px;
    font-size: 13.5px;
    font-weight: 600;
    line-height: 18px;
  }
  .card__detail {
    color: rgba(255, 255, 255, 0.68);
    font-size: 12.5px;
    line-height: 17px;
  }
  @media (prefers-reduced-motion: reduce) {
    .card__cover {
      transition: none;
    }
    .card__wait {
      animation-duration: 2.4s;
    }
  }
</style>
