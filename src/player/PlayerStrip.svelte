<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/PlayingTwoCol.svelte (o "cantinho": título, artista e anterior · tocar · próxima, com as medidas do `.ptc__chrome`; aqui numa faixa própria sob o vídeo, nunca sobre ele, e o artista vira o canal ou o recado do player) -->
<script lang="ts">
  import Icon from "../lib/Icon.svelte";
  import { TRANSPORT_CLUSTER_WIDTH } from "../lib/design";
  import { t } from "../lib/i18n";

  /**
   * The title and the transport of Linea's own player, in the strip right under the video
   * (`playerLayout().strip`): the old corner of the playing screen, which sat over the cover, moved
   * under the video because nothing may sit over it. The title starts at the video's left edge and
   * the transport ends at its right edge.
   *
   * The transport drives Linea's player through the commands the lyrics' transport already uses
   * (`control_media`: the router acts on the source that owns the clock); the button shows what
   * `transportPlaying` says. The strip is a drag area; its buttons are not.
   */
  let {
    title,
    detail,
    note = null,
    isPlaying,
    onPlayPause,
    onPrevious,
    onNext,
  }: {
    title: string;
    /** The channel. */
    detail: string | null;
    /** The player's status when it says something (loading, failed): it takes the channel's line. */
    note?: string | null;
    isPlaying: boolean;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
  } = $props();
</script>

<div class="strip" data-tauri-drag-region>
  <div class="strip__meta" data-tauri-drag-region>
    <span class="strip__title" data-tauri-drag-region>{title}</span>
    {#if note}
      <span class="strip__detail strip__detail--note" data-tauri-drag-region data-player-note>{note}</span>
    {:else if detail}
      <span class="strip__detail" data-tauri-drag-region>{detail}</span>
    {/if}
  </div>
  <div class="strip__transport" style:width="{TRANSPORT_CLUSTER_WIDTH}px">
    <button class="strip__skip" type="button" onclick={onPrevious} aria-label={t("previous")} data-action="previous">
      <Icon name="previous" size={14} />
    </button>
    <button class="strip__play" type="button" onclick={onPlayPause} aria-label={isPlaying ? t("pause") : t("play")} data-action="playPause" data-playing={isPlaying ? "true" : "false"}>
      <Icon name={isPlaying ? "pause" : "play"} size={18} />
    </button>
    <button class="strip__skip" type="button" onclick={onNext} aria-label={t("next")} data-action="next">
      <Icon name="next" size={14} />
    </button>
  </div>
</div>

<style>
  /* `.ptc__chrome` in two columns: 16 at the sides (the corner's padding once the morph starts), and
     the 18 px bottom breathing room spread as 8 above and below the 50 px play. */
  .strip {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    padding: 0 8px 0 16px;
  }
  .strip__meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .strip__title,
  .strip__detail {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .strip__title {
    font-size: 16px;
    font-weight: 600;
    color: #fff;
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.45);
  }
  .strip__detail {
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.72);
    text-shadow: 0 1px 10px rgba(0, 0, 0, 0.35);
  }
  .strip__detail--note {
    color: rgba(255, 255, 255, 0.86);
  }
  .strip__transport {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 8px;
  }
  .strip__skip {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 0;
    color: rgba(255, 255, 255, 0.92);
    background: none;
    filter: drop-shadow(0 1px 4px rgba(0, 0, 0, 0.4));
    cursor: pointer;
  }
  .strip__play {
    display: grid;
    flex: none;
    place-items: center;
    width: 50px;
    height: 50px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    /* `Color(red: 0.09, green: 0.07, blue: 0.06)` on the white disc. */
    color: #17120f;
    background: rgba(255, 255, 255, 0.94);
    box-shadow: 0 2px 16px rgba(0, 0, 0, 0.35);
    cursor: pointer;
  }
  .strip__skip:active,
  .strip__play:active {
    transform: scale(0.94);
  }
  @media (prefers-reduced-motion: reduce) {
    .strip__skip:active,
    .strip__play:active {
      transform: none;
    }
  }
</style>
