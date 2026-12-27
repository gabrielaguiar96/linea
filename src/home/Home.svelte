<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, onMount, type Snippet, untrack } from "svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { t } from "../lib/i18n";
  import { ENDS, TOP_BAR, TRANSPORT } from "../lib/look";
  import { pillOver, transportWidth } from "../lib/places";
  import ProgressBar from "../lib/ProgressBar.svelte";
  import StateMessage from "../lib/StateMessage.svelte";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import Transport from "../lib/Transport.svelte";
  import Volume, { type VolumeFace } from "../lib/Volume.svelte";
  import type { SearchResult, WirePlayer } from "../lib/state";
  import { createSearchSession, type SearchView } from "../player/search";
  import { VIDEO_RADIUS } from "../player/layout";
  import { PagePlace } from "../player/pagePlace.svelte";
  import { pictureAt } from "../player/thumb";
  import SearchResults from "../player/SearchResults.svelte";
  import Card from "./Card.svelte";
  import HomeBackdrop from "./HomeBackdrop.svelte";
  import Invite from "./Invite.svelte";
  import SearchField from "./SearchField.svelte";
  import { type Account, accountOf, adBox, arrowTo, coverSide, coversIn, HOME, type HomeItem, type HomeState, homeShows, invitation, isSearch, keyOf, retryAfterMs, rowsOf, type UpdateNotice } from "./home";

  /**
   * Linea's Home: shelves of covers, as YouTube Music gives them (`ytmusic/home.rs`), under the window's bar. Pressing one
   * plays it (`onPlayed`, once it does). The last run's are there at once, and stay: new ones take their place the next
   * time the screen opens, or now if those are too old and nobody did anything to them (`outdated`); the next ones are
   * asked for near the end. The search in the bar has their place until it is cleared.
   * With a song on (`song`), it stays at hand in a bar at the bottom,
   * and an ad before it is over the shelves, in the corner above that bar. The window's queue (`panel`) has the shelves'
   * place while it is open, and the search's: both are there again as they were once it closes.
   */
  let {
    width,
    height,
    ad = false,
    covered = false,
    given = null,
    panel = undefined,
    song,
    volume = null,
    onPlayed,
    onSong,
    onAccount,
    onSignOut,
    onPlayPause,
    onPrevious,
    onNext,
    onSeek,
  }: {
    width: number;
    height: number;
    /** Linea's player says an ad plays. */
    ad?: boolean;
    /** Google's sheet is over it: the page would be over that. */
    covered?: boolean;
    /** The gallery's, which asks for nothing. */
    given?: (HomeState & { search?: Partial<SearchView>; failed?: HomeItem; update?: UpdateNotice }) | null;
    /** The window's open panel, drawn in the shelves' place. */
    panel?: Snippet;
    /** What plays, or waits, in any player. `coverComes`: its cover is not here yet. */
    song: { title: string; artist: string; cover: string | null; coverComes: boolean; isPlaying: boolean; positionMs: number; durationMs: number } | null;
    /** Its player's volume, before the transport as in the bar; the queue's button is the window's bar's here. */
    volume?: VolumeFace | null;
    /** The song that plays now, or is about to. */
    onPlayed: (videoId: string | null) => void;
    /** Back to the song's own screen. */
    onSong: () => void;
    /** Whose Home it is, whenever that changes: the way in or out is in the window's bar. */
    onAccount: (account: Account) => void;
    onSignOut: () => void;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
    onSeek?: (fraction: number) => void;
  } = $props();

  const offline = untrack(() => given !== null);
  /** The song's bar, across: the volume opens over the title, never over the cover. */
  const BAR = { left: 12, cover: 44, gap: 16, right: 20 } as const;
  const TAKEN = transportWidth(TRANSPORT.compact.play, TRANSPORT.compact.skip, TRANSPORT.compact.gap);
  const pill = $derived(pillOver(width - BAR.right - TAKEN - BAR.gap, BAR.left + BAR.cover + 11));
  let volumeOpen = $state(false);
  const textLeaves = $derived(pill.text && volume !== null && (volumeOpen || (volume.held ?? false)));
  let home = $state<HomeState | null>(untrack(() => given));
  const page = new PagePlace(() => ad, offline);
  const adAt = $derived(adBox({ width, height }));
  $effect(() => page.keep(covered ? null : adAt, false));
  onDestroy(() => page.destroy());
  /** What is said at the bottom is above the song's bar, and above an ad. */
  const above = $derived((song ? HOME.bar : 0) + 16 + (page.ad && song ? adAt.height + HOME.ad.margin : 0));
  /** A list, the search's or the queue, ends above the ad: its rows have buttons as far as the edge. */
  const listBottom = $derived((song ? HOME.bar : 0) + (page.ad && song ? adAt.height + 2 * HOME.ad.margin : 0));
  const shows = $derived.by(() => (homeShows(home) === "failed" && again ? "loading" : homeShows(home)));
  const covers = $derived(coversIn(width));
  const rows = $derived(home ? rowsOf(home.shelves.map((shelf) => shelf.items.length), home.parts, covers) : []);
  /** How many cards the first `shelves` of a row have. */
  const cards = (row: number[], shelves = row.length) => row.slice(0, shelves).reduce((sum, shelf) => sum + home!.shelves[shelf].items.length, 0);
  /** With no song, the background is the first cover the screen shows: this one, for as long as it is where it was, and until another has come. */
  let first = $state.raw<{ url: string; shelf: number; item: number; cover: string } | null>(null);
  $effect(() => {
    if (!home || (first && home.shelves[first.shelf]?.items[first.item]?.thumbnailUrl === first.url)) return;
    const shelf = untrack(() => rows[0]?.[0] ?? 0);
    const items = home.shelves[shelf]?.items ?? [];
    // Signed out, the Home is empty until another comes: nothing of the account's stays behind it.
    if (items.length === 0) first = null;
    let cancelled = false;
    void (async () => {
      for (const [item, { thumbnailUrl: url }] of items.entries()) {
        const cover = url && (await artworkDataUrl(pictureAt(url, coverSide(untrack(() => width)))));
        if (cancelled) return;
        if (url && cover) return void (first = { url, shelf, item, cover });
      }
      first = null;
    })();
    return () => {
      cancelled = true;
    };
  });
  /** The list whose songs are on their way, and the one that did not open. */
  let opening = $state<string | null>(null);
  let failed = $state<HomeItem | null>(untrack(() => given?.failed ?? null));
  let presses = 0;

  /** The person asked again: it is being looked for, until there is an answer. */
  let again = $state(false);
  /** `opens`: with the newest there is, whatever showed. */
  async function ask(opens = false) {
    if (!offline) home = await invoke<HomeState>("music_home", { opens }).catch(() => home);
  }
  const askAgain = () => void ask();

  /** The person moved the pointer, scrolled or pressed something: what is there is theirs, and stays. */
  let touched = $state(offline);
  const touch = () => (touched = true);
  const calm = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  /** Half of the way from one Home to another, as the styles have it. */
  const FADE_MS = 140;
  let leaving = $state(false);
  $effect(() => {
    if (!home?.outdated || touched) return;
    leaving = true;
    const timer = setTimeout(() => void ask(true).finally(() => (leaving = false)), calm() ? 0 : FADE_MS);
    return () => {
      clearTimeout(timer);
      leaving = false;
    };
  });
  /** How many asks failed in a row, with the screen here: each says how it went once (`heard`, below). */
  let failures = $state(0);
  // It goes on trying by itself, less and less often; at once when the system says there is a network again.
  $effect(() => {
    if (failures === 0) return;
    const timer = setTimeout(askAgain, retryAfterMs(failures));
    window.addEventListener("online", askAgain);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("online", askAgain);
    };
  });
  onMount(() => {
    if (offline) return;
    // Listening first: what comes meanwhile is not lost.
    const heard = listen<HomeState>("linea://music-home", ({ payload }) => {
      home = payload;
      again = false;
      failures = payload.error ? failures + 1 : 0;
    });
    let gone = false;
    void heard.then(() => (gone ? undefined : ask(true)));
    return () => {
      gone = true;
      void heard.then((unlisten) => unlisten());
    };
  });

  let scroller = $state<HTMLElement | null>(null);
  function nearEnd() {
    if (!offline && home?.more && scroller && scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < HOME.near) void invoke("music_home_more");
  }
  // Shelves that do not fill the window, or no longer do, leave nothing to scroll.
  $effect(() => {
    void [home, width, height];
    nearEnd();
  });

  async function play(item: HomeItem) {
    if (offline) return;
    const key = keyOf(item);
    if (opening === key) return; // its songs are on their way
    const press = ++presses;
    failed = null;
    opening = key;
    // `null`: something else was asked for while its songs came, and that plays.
    const player = await invoke<WirePlayer | null>("music_open", { item }).catch(() => "failed" as const);
    if (press !== presses) return; // another one was pressed since
    opening = null;
    if (player === "failed") failed = item;
    else if (player !== null) onPlayed(player.queue[player.current ?? -1]?.videoId ?? null);
  }

  const session = untrack(() => createSearchSession(offline ? null : (query) => invoke<SearchResult[]>("player_search", { query }), given?.search));
  let search = $state<SearchView>(session.get());
  $effect(() => session.subscribe((view) => (search = view)));
  const searched = $derived(isSearch(search));
  /** A result is about to play: another press waits. */
  let choosing = false;
  async function choose(result: SearchResult) {
    if (offline || choosing) return;
    choosing = true;
    const player = await invoke<WirePlayer>("player_choose", { result }).catch(() => null);
    choosing = false;
    if (player !== null) onPlayed(result.videoId);
  }
  const add = (result: SearchResult): Promise<unknown> => (offline ? Promise.resolve() : invoke("player_add", { result, next: false, play: false }));

  let update = $state<UpdateNotice | null>(untrack(() => given?.update ?? null));
  onMount(() => {
    if (offline) return;
    const look = async () => (update = await invoke<UpdateNotice | null>("update_notice").catch(() => null));
    const heard = listen("linea://update", look);
    void heard.then(look);
    return () => void heard.then((unlisten) => unlisten());
  });
  const invites = $derived(invitation(home, update, failed !== null || page.ad || searched || panel !== undefined));

  $effect(() => {
    if (home) onAccount(accountOf(home));
  });

  function onKey(event: KeyboardEvent) {
    const at = (event.target as HTMLElement).closest<HTMLElement>("[data-at]")?.dataset.at?.split(",").map(Number);
    const to = at && home && arrowTo({ shelf: at[0], item: at[1] }, event.key, rows.map((row) => cards(row)));
    if (!to) return;
    event.preventDefault();
    scroller?.querySelector<HTMLElement>(`[data-at="${to.shelf},${to.item}"] button`)?.focus();
  }

  const turn = (event: MouseEvent, by: number) => {
    const row = (event.currentTarget as HTMLElement).closest("section")?.querySelector(".shelf");
    row?.scrollBy({ left: by * (row.clientWidth + HOME.gap), behavior: calm() ? "auto" : "smooth" });
  };
</script>

<svelte:window onpointermove={(event) => (event.movementX !== 0 || event.movementY !== 0) && touch()} onpointerdown={touch} onwheel={touch} onkeydown={touch} />

{#if !panel}<SearchField {width} query={search.query} onQuery={session.setQuery} onRun={() => void session.run()} onClear={session.clear} />{/if}
<HomeBackdrop src={song ? song.cover : (first?.cover ?? null)} waits={song?.coverComes} />
{#if panel}
  <div class="panel" style:top="{TOP_BAR.height}px" style:bottom="{listBottom}px" data-regular-panel>{@render panel()}</div>
{:else if searched}
  <div class="found" style:top="{TOP_BAR.height}px" style:bottom="{listBottom}px" data-home-found><SearchResults view={search} onPlay={(result) => void choose(result)} onAdd={add} /></div>
{/if}
<!-- Under a list, the shelves stay where they were. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="home"
  class:covered={searched || panel !== undefined}
  class:leaving
  style:top="{TOP_BAR.height}px"
  style:bottom="{song ? HOME.bar : 0}px"
  style:padding="{HOME.top}px 0 {HOME.sideX}px"
  style:--side="{HOME.sideX}px"
  style:--gap="{HOME.gap}px"
  style:--covers={covers}
  bind:this={scroller}
  onscroll={nearEnd}
  onkeydown={onKey}
  role="region"
  aria-label={t("home")}
  data-home={shows}
  data-tauri-drag-region
>
  {#if shows === "failed"}
    <div class="failed"><StateMessage title={t("homeFailed")} action={{ label: t("retry"), onClick: () => ((again = true), void ask()), name: "retryHome" }} size="lyric" /></div>
  {:else if shows === "loading"}
    <div class="wait" role="status" aria-label={t("homeLoading")}>
      {#each [0, 1] as shelf (shelf)}
        <section class="row">
          <header><b class="ghost" style:width="140px"></b></header>
          <div class="shelf">
            {#each Array(covers) as _, at (at)}<div><i class="ghost ghost--cover"></i><b class="ghost" style:width="80%"></b><b class="ghost" style:width="55%"></b></div>{/each}
          </div>
        </section>
      {/each}
    </div>
  {:else if home}
    {#each rows as row, rowAt (rowAt)}
      <div class="row" class:row--whole={cards(row) <= covers}>
        {#each row as shelfAt, nth (shelfAt)}
          {@const shelf = home.shelves[shelfAt]}
          <section style:--cards={shelf.items.length}>
            <header>
              <h2 style:font-size="{HOME.shelfPx}px" data-contrast="meta">{shelf.title}</h2>
              {#if shelf.items.length > covers}
                <!-- The arrow keys go everywhere: these are the mouse's. -->
                <button class="turn" type="button" tabindex="-1" aria-label={t("showPrevious")} title={t("showPrevious")} onclick={(event) => turn(event, -1)}><StrokeIcon name="previousPage" contrast="control" /></button>
                <button class="turn" type="button" tabindex="-1" aria-label={t("showNext")} title={t("showNext")} onclick={(event) => turn(event, 1)}><StrokeIcon name="nextPage" contrast="control" /></button>
              {/if}
            </header>
            <div class="shelf">
              {#each shelf.items as item, at (`${at}:${keyOf(item)}`)}
                <div data-at="{rowAt},{cards(row, nth) + at}">
                  <Card {item} side={coverSide(width)} opening={opening === keyOf(item)} onPlay={() => void play(item)} />
                </div>
              {/each}
            </div>
          </section>
        {/each}
      </div>
    {/each}
  {/if}
</div>

{#if invites === "available"}
  <Invite bottom={above} name="update" text={t("updateAvailable").replace("{version}", update!.version)} button={t("updateNews")} action="updateNews" onPress={() => void (offline || invoke("update_open_release"))} />
{:else if invites === "ready"}
  <Invite bottom={above} name="update" text={t("updateReady").replace("{version}", update!.version)} button={t("updateRestart")} action="updateRestart" onPress={() => void (offline || invoke("update_restart"))} />
{/if}

{#if home?.stillIn && !failed && !panel}
  <div class="notice" role="alert" style:bottom="{above}px">
    <span data-contrast="meta">{t("signOutFailed")}</span>
    <button type="button" data-action="retrySignOut" onclick={onSignOut}>{t("retry")}</button>
  </div>
{/if}

{#if failed && !panel}
  <div class="notice" role="alert" style:bottom="{above}px">
    <span data-contrast="meta">{t("listFailed")}</span>
    <button type="button" data-action="retryList" onclick={() => failed && void play(failed)}>{t("retry")}</button>
  </div>
{/if}

{#if page.ad && song && !covered}
  <div class="ad" style="left:{adAt.x}px;top:{adAt.y}px;width:{adAt.width}px;height:{adAt.height}px;border-radius:{VIDEO_RADIUS}px" data-ad-place></div>
{/if}

{#if song}
  <div class="song" style:height="{HOME.bar}px" style:--gap="{BAR.gap}px" style:--left="{BAR.left}px" style:--right="{BAR.right}px" data-home-song>
    <div class="song__progress"><ProgressBar song={`${song.title}\n${song.artist}`} positionMs={song.positionMs} durationMs={song.durationMs} {onSeek} showTimes={false} /></div>
    <button class="song__back" type="button" aria-label="{t('backToSong')}: {song.title}" title={t("backToSong")} data-action="backToSong" onclick={onSong}>
      <span class="song__cover">{#if song.cover}<img src={song.cover} alt="" />{:else}<StrokeIcon name="note" size={20} />{/if}</span>
      <span class="song__text" class:leaves={textLeaves}><b data-contrast={textLeaves ? undefined : "meta"}>{song.title}</b><span data-contrast={textLeaves ? undefined : "meta"}>{song.artist}</span></span>
    </button>
    {#if volume}<div class="song__volume" style:width="{ENDS.ink * ENDS.row}px"><Volume {volume} size={ENDS.row} width={pill.width} bind:open={volumeOpen} /></div>{/if}
    <Transport isPlaying={song.isPlaying} size="compact" {onPrevious} {onPlayPause} {onNext} />
  </div>
{/if}

<style>
  .ad {
    position: absolute;
    background: #000;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.5);
  }
  .home {
    position: absolute;
    right: 0;
    left: 0;
    overflow: hidden auto;
    box-sizing: border-box;
    color: #fff;
    scrollbar-width: none;
    -webkit-mask: linear-gradient(transparent, #000 6px, #000 calc(100% - 12px), transparent);
    mask: linear-gradient(transparent, #000 6px, #000 calc(100% - 12px), transparent);
    transition: opacity 140ms ease-out;
  }
  .home.leaving {
    opacity: 0;
  }
  .home.covered {
    visibility: hidden;
  }
  /* The rows' own 10 inside: the thumbnails are the shelves' 24 in. */
  .found {
    position: absolute;
    right: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    padding: 4px 14px 14px;
    color: #fff;
  }
  .panel {
    position: absolute;
    right: 0;
    left: 0;
    display: flex;
    flex-direction: column;
    color: #fff;
  }
  .panel > :global(*) {
    flex: 1;
    min-height: 0;
  }
  .home::-webkit-scrollbar,
  .shelf::-webkit-scrollbar {
    display: none;
  }
  h2 {
    margin: 0;
  }
  .row + .row {
    margin-top: 20px;
  }
  /* What fits the width, one shelf or short ones side by side, goes from margin to margin; a shelf that scrolls shows
     the edge of its next cover. */
  .row--whole {
    display: grid;
    grid-template-columns: repeat(var(--covers), minmax(0, 1fr));
    gap: var(--gap);
    padding: 0 var(--side);
  }
  .row--whole section {
    grid-column: span var(--cards);
    min-width: 0;
  }
  .row--whole header {
    padding: 0;
  }
  .row--whole .shelf {
    grid-auto-columns: minmax(0, 1fr);
    overflow: visible;
    padding: 8px 0 4px;
  }
  header {
    display: flex;
    align-items: center;
    height: 24px;
    padding: 0 var(--side);
  }
  h2 {
    flex: 1;
    overflow: hidden;
    font-weight: 650;
    line-height: 20px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .turn {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    color: rgba(255, 255, 255, 0.75);
    background: none;
    cursor: pointer;
  }
  .turn:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.16);
  }
  /* The room above is the cover's under the pointer, which grows; below, its shadow's. */
  .shelf {
    display: grid;
    grid-auto-columns: calc((100% - 2 * var(--side) - (var(--covers) - 1) * var(--gap)) / var(--covers));
    grid-auto-flow: column;
    gap: var(--gap);
    overflow: auto hidden;
    box-sizing: border-box;
    padding: 8px var(--side) 4px;
    scroll-padding: 0 var(--side);
    scroll-snap-type: x proximity;
    scrollbar-width: none;
  }
  .shelf > div {
    min-width: 0;
    scroll-snap-align: start;
  }
  .ghost {
    display: block;
    height: 11px;
    margin-top: 9px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.1);
    animation: breathe 1.6s ease-in-out infinite alternate;
  }
  .ghost--cover {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
    margin-top: 0;
    border-radius: 9px;
  }
  header .ghost {
    margin-top: 0;
  }
  @keyframes breathe {
    to {
      opacity: 0.5;
    }
  }
  .failed {
    display: grid;
    place-items: center;
    height: 100%;
  }
  .notice {
    position: absolute;
    left: 50%;
    display: flex;
    align-items: center;
    gap: 16px;
    box-sizing: border-box;
    width: max-content;
    max-width: calc(100% - 32px);
    min-height: 48px;
    padding: 7px 8px 7px 18px;
    border-radius: 24px;
    color: #fff;
    background: #3a3540;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.4);
    font-size: 13.5px;
    font-weight: 550;
    line-height: 17px;
    transform: translateX(-50%);
  }
  .notice button {
    flex: none;
    height: 32px;
    padding: 0 15px;
    border: 0;
    border-radius: 16px;
    color: #111;
    background: #fff;
    font: inherit;
    font-weight: 650;
    cursor: pointer;
  }
  .song {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    display: flex;
    align-items: center;
    gap: var(--gap);
    box-sizing: border-box;
    padding: 4px var(--right) 0 var(--left);
    color: #fff;
    background: rgba(0, 0, 0, 0.28);
  }
  .song__progress {
    position: absolute;
    top: 0;
    right: 0;
    left: 0;
  }
  .song__back {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 11px;
    min-width: 0;
    padding: 0;
    border: 0;
    color: inherit;
    background: none;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }
  .song__volume {
    position: relative;
    flex: none;
    height: 0;
  }
  .song__cover {
    display: grid;
    flex: none;
    place-items: center;
    overflow: hidden;
    width: 44px;
    height: 44px;
    border-radius: 7px;
    background: rgba(255, 255, 255, 0.1);
  }
  .song__cover img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .song__text {
    display: grid;
    min-width: 0;
    transition: opacity 0.16s ease;
  }
  .song__text.leaves {
    opacity: 0;
  }
  .song__text > * {
    overflow: hidden;
    font-size: 13.5px;
    font-weight: 600;
    line-height: 18px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .song__text > span {
    color: rgba(255, 255, 255, 0.68);
    font-size: 12.5px;
    font-weight: 400;
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .song__text,
    .home {
      transition: none;
    }
    .ghost {
      animation: none;
    }
  }
</style>
