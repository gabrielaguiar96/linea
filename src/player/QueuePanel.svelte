<!-- Origem: lyric-overlay-plus 88cc64d6:src/lib/QueueBody.svelte (o cabeçalho "A SEGUIR · N" e a lista; a fila local inteira, com o item atual marcado, em vez do "a seguir" sem o atual; sem as fases da ponte do YouTube Music; as linhas ficam soltas, em seções) -->
<script lang="ts">
  import { formatTime } from "../lib/design";
  import { t } from "../lib/i18n";
  import { LIST, STATE_MESSAGE } from "../lib/look";
  import StateMessage from "../lib/StateMessage.svelte";
  import type { QueueItem, QueueOp } from "../lib/state";
  import { listFade } from "./listFade";
  import { type Radio, UNPLAYABLE_REASONS, queueSections, radioNote } from "./queue";
  import { type Kept, queueFollow } from "./queueFollow";
  import QueueRow from "./QueueRow.svelte";

  /**
   * Linea's local queue, in loose rows on the window's background, in sections: "Played" (dimmed),
   * "Now playing", "Up next · N", the ones the person chose, and "Autoplay", the similar songs that go on after them,
   * with its switch (`radio`). Each row has its picture, square for a song and 16:9 for a
   * video (`thumb.ts`). The current item is lit; why an
   * item cannot play is said under it. Play, move up, move down and remove on every item. An item with
   * no title (one an older build found with the removed Data API search, whose metadata left the disk
   * when the queue was read) shows "YouTube video", its id and no thumbnail.
   *
   * "Played" and "Now playing" show only when they hold an item; "Up next · N" shows with any queue,
   * even at N = 0. It opens at "Now playing", the played ones above, and goes with the music until the
   * person scrolls it (`queueFollow`). Every row keeps its index in the whole queue, the one the queue commands take.
   *
   * `intro` makes it the list in the lyrics' place when there are none (spec 10.2): "Up next · N" alone, with all that
   * comes next, chosen or not, under that text, with the same rows and actions.
   *
   * `kept` keeps where the person left it, for the screen that shows it next (`Panels`).
   *
   * `lead` is the room above the first heading, outside the scroller (`queueLead`: below the video, as drawn).
   */
  let {
    queue,
    current,
    lead = 0,
    intro = null,
    kept,
    radio = null,
    onAutoplay,
    onOp,
  }: {
    queue: QueueItem[];
    current: number | null;
    lead?: number;
    intro?: string | null;
    kept?: Kept;
    radio?: Radio | null;
    onAutoplay?: (on: boolean) => void;
    onOp: (op: QueueOp) => void;
  } = $props();

  const sections = $derived(queueSections(queue, current, intro === null ? radio?.automatic : 0));
  const note = $derived(radio && radioNote(radio));

  /** An item with no title has only its id to say; otherwise the channel, and the length kept apart. */
  function detail(item: QueueItem): string {
    return item.title == null ? item.videoId : (item.channel ?? "");
  }
  function length(item: QueueItem): string | null {
    return item.title == null || item.durationMs == null ? null : formatTime(item.durationMs);
  }
</script>

{#snippet heading(text: string, header = false)}
  <h3
    class="queue__title"
    style:font-size="{LIST.sectionPx}px"
    style:line-height="{LIST.sectionLine}px"
    style:padding="{LIST.sectionPadTop}px 10px {LIST.sectionPadBottom}px"
    style:font-weight={LIST.sectionWeight}
    style:letter-spacing={LIST.sectionTracking}
    style:color="rgba(255,255,255,{LIST.sectionAlpha})"
    data-contrast="meta"
    data-queue-header={header ? "" : undefined}
  >
    {text}
  </h3>
{/snippet}

{#snippet rows(indexes: number[], played: boolean)}
  <ol class="queue__rows">
    {#each indexes as index (`${index}:${queue[index].videoId}`)}
      {@const item = queue[index]}
      <li
        data-queue-index={index}
        data-queue-current={index === current ? "true" : undefined}
        data-unplayable={item.unplayable ?? undefined}
        aria-current={index === current ? "true" : undefined}
      >
        <QueueRow
          title={item.title ?? t("youtubeVideo")}
          detail={detail(item)}
          length={length(item)}
          reason={item.unplayable ? t(UNPLAYABLE_REASONS[item.unplayable]) : null}
          thumbnailUrl={item.thumbnailUrl ?? null}
          isCurrent={index === current}
          isPlayed={played}
          unplayable={item.unplayable != null}
          canMoveUp={index > 0}
          canMoveDown={index < queue.length - 1}
          onPlay={() => onOp({ op: "play", index })}
          onMove={(up) => onOp({ op: "move", from: index, to: up ? index - 1 : index + 1 })}
          onRemove={() => onOp({ op: "remove", index })}
        />
      </li>
    {/each}
  </ol>
{/snippet}

{#if queue.length === 0}
  <StateMessage size="panel" title={t("queueEmpty")} />
{:else}
  <div class="queue" style:margin-top="{lead}px" use:queueFollow={kept} use:listFade>
    {#if intro !== null}
      <p
        class="queue__intro"
        style:font-size="{STATE_MESSAGE.panel.titlePx}px"
        style:font-weight={STATE_MESSAGE.panel.titleWeight}
        data-contrast="meta"
        data-queue-intro
      >
        {intro}
      </p>
    {/if}
    {#if intro === null && sections.played.length > 0}
      <section data-queue-section="played">
        {@render heading(t("playedSection"))}
        {@render rows(sections.played, true)}
      </section>
    {/if}
    {#if intro === null && sections.now !== null}
      <section data-queue-section="now">
        {@render heading(t("nowPlayingSection"))}
        {@render rows([sections.now], false)}
      </section>
    {/if}
    <section data-queue-section="next">
      {@render heading(`${t("upNext")} · ${sections.next.length}`, true)}
      {@render rows(sections.next, false)}
    </section>
    {#if intro === null && radio !== null}
      <section data-queue-section="automatic">
        <div class="queue__auto">
          {@render heading(t("autoplaySection"))}
          <button class="switch" type="button" role="switch" aria-checked={radio.autoplay} aria-label={t("autoplaySection")} title={t("autoplaySection")} data-action="autoplay" onclick={() => onAutoplay?.(!radio.autoplay)}><i></i></button>
        </div>
        {#if note !== null}
          <p class="queue__note" style:font-size="{LIST.detailPx}px" style:line-height="{LIST.detailLine}px" style:color="rgba(255,255,255,{LIST.detailAlpha})" role="status" data-contrast="meta" data-queue-note>{t(note)}</p>
        {/if}
        {@render rows(sections.automatic, false)}
      </section>
    {/if}
  </div>
{/if}

<style>
  /* One scroller for the three sections, whose ends melt where rows go on past them (`listFade`). */
  .queue {
    position: relative; /* its sections' offset parent, for `queueFollow` */
    box-sizing: border-box;
    height: 100%;
    min-height: 0;
    padding: 0 12px;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .queue::-webkit-scrollbar {
    display: none;
  }
  /* On the heading's own edge (its 10 px side padding), the caps where the lyrics' first line would be. */
  .queue__intro {
    margin: 0;
    padding: 8px 10px 6px;
    color: #fff;
    line-height: 1.35;
  }
  .queue__title {
    margin: 0;
    text-transform: uppercase;
  }
  .queue__auto {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  /* Its right edge is the rows' own controls'; its middle, the heading's capitals', which are under the middle of their box. */
  .switch {
    position: relative;
    top: 3px;
    flex: none;
    height: 24px;
    margin-right: 10px;
    padding: 3px 0;
    border: 0;
    background: none;
    cursor: pointer;
  }
  .switch i {
    display: block;
    box-sizing: border-box;
    width: 32px;
    height: 18px;
    padding: 2px;
    border-radius: 9px;
    background: rgba(255, 255, 255, 0.28);
    transition: background 160ms;
  }
  .switch i::before {
    display: block;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #fff;
    transition:
      transform 160ms,
      background 160ms;
    content: "";
  }
  .switch[aria-checked="true"] i {
    background: #fff;
  }
  .switch[aria-checked="true"] i::before {
    background: #1b1a1e;
    transform: translateX(14px);
  }
  .switch:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 1px;
    border-radius: 12px;
  }
  .queue__note {
    margin: 0;
    padding: 6px 10px 10px;
  }
  @media (prefers-reduced-motion: reduce) {
    .switch i,
    .switch i::before {
      transition: none;
    }
  }
  .queue__rows {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .queue__rows > li {
    display: flex;
    flex-direction: column;
    flex: none;
  }
</style>
