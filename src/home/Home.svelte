<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy, onMount, type Snippet, untrack } from "svelte";
  import { artworkDataUrl } from "../lib/artwork";
  import { t } from "../lib/i18n";
  import { ENDS, TOP_BAR, TRANSPORT } from "../lib/look";
  import { newest } from "../lib/newest";
  import { pillOver, transportWidth } from "../lib/places";
  import ProgressBar from "../lib/ProgressBar.svelte";
  import StateMessage from "../lib/StateMessage.svelte";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import Transport from "../lib/Transport.svelte";
  import Volume, { type VolumeFace } from "../lib/Volume.svelte";
  import type { SearchResult, WirePlayer } from "../lib/state";
  import { createSearchSession, type SearchSession, type SearchView } from "../player/search";
  import { VIDEO_RADIUS } from "../player/layout";
  import { PagePlace } from "../player/pagePlace.svelte";
  import { pictureAt } from "../player/thumb";
  import SearchResults from "../player/SearchResults.svelte";
  import Card from "./Card.svelte";
  import HomeBackdrop from "./HomeBackdrop.svelte";
  import Invite from "./Invite.svelte";
  import SearchField from "./SearchField.svelte";
  import { type Account, accountOf, adBox, arrowTo, footOf, type Grid, gridOf, HEAD, HOME, type HomeItem, type HomeState, homeShows, invitation, isSearch, keyOf, retryAfterMs, rowsOf, rowsOver, SHELF, SONG, songBar, spanOf, type UpdateNotice, WORDS } from "./home";
  import { measureIn } from "./measure.svelte";
  import { firstFor, rests } from "./rest";
  import SongWords from "./SongWords.svelte";
  import { linesOf } from "./words";

  /**
   * Linea's Home: shelves of covers, as YouTube Music gives them (`ytmusic/home.rs`), under the window's bar: whole ones, as
   * many as the window has room for, and it scrolls from one to the next (`gridOf`, `rests`). Pressing a cover plays it
   * (`onPlayed`, once it does). The last run's are there at once, and stay: new ones take their place the next time the
   * screen opens, or now if those are too old and nobody did anything to them (`outdated`); the next ones are asked for near
   * the end. The search in the bar has their place until it is cleared.
   * With a song on (`song`), it stays at hand in a bar at the bottom,
   * and an ad before it is over the shelves, in the corner above that bar. The window's queue (`panel`) has the shelves'
   * place while it is open, and the search's: both are there again as they were once it closes.
   */
  let {
    width,
    height,
    ad = false,
    covered = false,
    passing = false,
    fill = undefined,
    given = null,
    panel = undefined,
    song,
    volume = null,
    onPlayed,
    onSong,
    onSearch,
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
    /** Google's sheet, or the account's menu, is over it: the page would be over that. */
    covered?: boolean;
    /** The window is on its way here, or back to the song's screen: the song's bar is drawn by what goes there (`Playing`). */
    passing?: boolean;
    /** The background's `transform` there (`homeWay` in `App.svelte`): the shelves may be drawn smaller, and it fills the window. */
    fill?: string;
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
    /** The search of its field, which Esc clears from anywhere in the window. */
    onSearch: (session: SearchSession) => void;
    /** Whose Home it is, whenever that changes: the way in or out is in the window's bar. */
    onAccount: (account: Account) => void;
    onSignOut: () => void;
    onPlayPause: () => void;
    onPrevious: () => void;
    onNext: () => void;
    onSeek?: (fraction: number) => void;
  } = $props();

  const offline = untrack(() => given !== null);
  const bar = $derived(songBar(width));
  /** The volume opens over the title, never over the cover. */
  const pill = $derived(pillOver(width - bar.right - transportWidth(TRANSPORT.compact.play, TRANSPORT.compact.skip, bar.between) - bar.gap, bar.left + SONG.cover + SONG.apart));
  let volumeOpen = $state(false);
  const textLeaves = $derived(pill.text && volume !== null && (volumeOpen || (volume.held ?? false)));
  let home = $state<HomeState | null>(untrack(() => given));
  const page = new PagePlace(() => ad, offline);
  onDestroy(() => page.destroy());
  const shows = $derived.by(() => (homeShows(home) === "failed" && again ? "loading" : homeShows(home)));
  let scroller = $state<HTMLElement | null>(null);
  let update = $state<UpdateNotice | null>(untrack(() => given?.update ?? null));
  /** The list that did not open. */
  let failed = $state<HomeItem | null>(untrack(() => given?.failed ?? null));
  const session = untrack(() => createSearchSession(offline ? null : (query) => invoke<SearchResult[]>("player_search", { query }), given?.search));
  untrack(() => onSearch(session));
  let search = $state<SearchView>(session.get());
  $effect(() => session.subscribe((view) => (search = view)));
  const searched = $derived(isSearch(search));
  const invites = $derived(invitation(home, update, failed !== null || searched || panel !== undefined));
  /** What is said at the bottom has its own room there, as the song's bar has, and the shelves have the rest: also under a
   *  list, which it may not be said over, so that they are where they were once it closes. */
  const keeps = $derived(failed !== null || home?.stillIn === true || invitation(home, update, false) !== null);
  const foot = $derived(footOf(song !== null, keeps));
  const grid = $derived(gridOf({ width, height }, foot));
  /** It is there to be read: a list ends above it, and an ad is over it. */
  const said = $derived(panel === undefined && (failed !== null || home?.stillIn === true || invites !== null));
  const saidAt = $derived(footOf(song !== null, false) + 16);
  const adAt = $derived(adBox({ width, height }, footOf(true, said)));
  $effect(() => page.keep(covered || passing ? null : adAt, false));
  /** A list, the search's or the queue, ends above the ad: its rows have buttons as far as the edge. */
  const listBottom = $derived(footOf(song !== null, said) + (page.ad && song ? adAt.height + 2 * HOME.ad.margin : 0));
  const step = $derived(grid.side + grid.gap);
  const family = $derived(scroller ? getComputedStyle(scroller).fontFamily : "sans-serif");
  const headMeasure = $derived(measureIn(family, HEAD.one));
  const longMeasure = $derived(measureIn(family, HEAD.two));
  /** The two arrows beside a title. */
  const TURNS = 2 * 28;
  /** A shelf's title is in one line, or in two smaller ones. */
  const headFits = (title: string, room: number) => headMeasure(title) <= room;
  /** How many covers wide each shelf is: its own, and as many more as its title asks for. */
  const sizesIn = (grid: Grid) =>
    (home?.shelves ?? []).map(({ title, items }) => {
      let size = items.length;
      while (size < grid.covers && !headFits(title, spanOf(grid, size)) && linesOf(title, spanOf(grid, size), longMeasure) > 2) size += 1;
      return size;
    });
  const sizes = $derived(sizesIn(grid));
  /** The window's own, with nothing under its shelves: it gives their order, which a song or a notice that comes does not change. */
  const whole = $derived(gridOf({ width, height }));
  const rows = $derived(home ? rowsOver(rowsOf(sizesIn(whole), home.parts, whole.covers), sizes, grid.covers) : []);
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
        const cover = url && (await artworkDataUrl(pictureAt(url, untrack(() => grid.side))));
        if (cancelled) return;
        if (url && cover) return void (first = { url, shelf, item, cover });
      }
      first = null;
    })();
    return () => {
      cancelled = true;
    };
  });
  /** The list whose songs are on their way. */
  let opening = $state<string | null>(null);
  let presses = 0;

  /** The person asked again: it is being looked for, until there is an answer. */
  let again = $state(false);
  const latest = newest<HomeState>((now) => (home = now));
  /** `opens`: with the newest there is, whatever showed. `pressed`: by the person, who is then asked YouTube's question. */
  async function ask(opens = false, pressed = false) {
    if (!offline) await latest.asked(invoke<HomeState>("music_home", { opens, pressed }));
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
      latest.told(payload);
      again = false;
      // YouTube's question waits for the person, not for another try.
      failures = payload.error && payload.error !== "consent" ? failures + 1 : 0;
    });
    let gone = false;
    void heard.then(() => (gone ? undefined : ask(true)));
    return () => {
      gone = true;
      void heard.then((unlisten) => unlisten());
    };
  });

  function nearEnd() {
    if (!offline && home?.more && scroller && scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < HOME.near) void invoke("music_home_more");
  }
  // Shelves that do not fill the window, or no longer do, leave nothing to scroll.
  $effect(() => {
    void [home, width, height];
    nearEnd();
  });

  async function play(item: HomeItem) {
    const key = keyOf(item);
    if (opening === key) return; // its songs are on their way
    // Asked for again, it is said until there is an answer: the shelves do not take its room only to give it back.
    if (offline || (failed && keyOf(failed) !== key)) failed = null;
    if (offline) return;
    const press = ++presses;
    opening = key;
    // `null`: something else was asked for while its songs came, and that plays.
    const player = await invoke<WirePlayer | null>("music_open", { item }).catch(() => "failed" as const);
    if (press !== presses) return; // another one was pressed since
    opening = null;
    failed = player === "failed" ? item : null;
    if (player !== "failed" && player !== null) onPlayed(player.queue[player.current ?? -1]?.videoId ?? null);
  }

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

  onMount(() => {
    if (offline) return;
    const look = async () => (update = await invoke<UpdateNotice | null>("update_notice").catch(() => null));
    const heard = listen("linea://update", look);
    void heard.then(look);
    return () => void heard.then((unlisten) => unlisten());
  });

  $effect(() => {
    if (home) onAccount(accountOf(home));
  });

  function onKey(event: KeyboardEvent) {
    const at = (event.target as HTMLElement).closest<HTMLElement>("[data-at]")?.dataset.at?.split(",").map(Number);
    const to = at && home && arrowTo({ shelf: at[0], item: at[1] }, event.key, rows.map((row) => cards(row)));
    if (!to) return;
    event.preventDefault();
    scroller?.querySelector<HTMLElement>(`[data-at="${to.shelf},${to.item}"] button`)?.focus({ preventScroll: true });
  }
  /** What the keys reach, an arrow or Tab, is brought in whole: the page leaves one half under the edge where it is. */
  function onFocus({ target }: FocusEvent) {
    const card = (target as HTMLElement).closest<HTMLElement>("[data-at]");
    const shelf = card?.parentElement;
    if (!card || !shelf || !scroller) return;
    const behavior = calm() ? "instant" : "smooth";
    const across = firstFor([...shelf.children].indexOf(card), Math.round(shelf.scrollLeft / step), grid.covers) * step;
    if (Math.abs(across - shelf.scrollLeft) > 1) shelf.scrollTo({ left: across, behavior });
    const down = firstFor(Number(card.dataset.at!.split(",")[0]), Math.round(scroller.scrollTop / grid.pitch), grid.shelves) * grid.pitch;
    if (Math.abs(down - scroller.scrollTop) > 1) scroller.scrollTo({ top: down, behavior });
  }

  const turn = (event: MouseEvent, by: number) => {
    const row = (event.currentTarget as HTMLElement).closest("section")?.querySelector(".shelf");
    row?.scrollBy({ left: by * grid.covers * step, behavior: calm() ? "auto" : "smooth" });
  };
</script>

<svelte:window onpointermove={(event) => (event.movementX !== 0 || event.movementY !== 0) && touch()} onpointerdown={touch} onwheel={touch} onkeydown={touch} />

{#if !panel}<SearchField {width} query={search.query} onQuery={session.setQuery} onRun={() => void session.run()} onClear={session.clear} />{/if}
<HomeBackdrop src={song ? song.cover : (first?.cover ?? null)} waits={song?.coverComes} {fill} />
{#if panel}
  <div class="panel" style:top="{TOP_BAR.height}px" style:bottom="{listBottom}px" data-regular-panel>{@render panel()}</div>
{:else if searched}
  <div class="found" style:top="{TOP_BAR.height}px" style:bottom="{listBottom}px" data-home-found><SearchResults view={search} onRetry={() => void session.retry()} onPlay={(result) => void choose(result)} onAdd={add} /></div>
{/if}
<!-- Under a list, the shelves stay where they were. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="home"
  class:covered={searched || panel !== undefined}
  class:leaving
  style:top="{TOP_BAR.height}px"
  style:bottom="{foot}px"
  style:padding-bottom="{grid.left}px"
  style:--side="{HOME.sideX}px"
  style:--gap="{grid.gap}px"
  style:--cover="{grid.side}px"
  style:--pitch="{grid.pitch}px"
  style:--above="{grid.above}px"
  style:--head="{SHELF.head}px"
  style:--lift="{SHELF.lift}px"
  use:rests={{ axis: "y", step: grid.pitch, rows, calm }}
  bind:this={scroller}
  onscroll={nearEnd}
  onkeydown={onKey}
  onfocusin={onFocus}
  role="region"
  aria-label={t("home")}
  data-home={shows}
  data-tauri-drag-region
>
  {#if shows === "failed"}
    {@const asked = home?.error === "consent"}
    <div class="failed"><StateMessage title={t(asked ? "consentAsked" : home?.error === "network" ? "ytmusicOffline" : "homeFailed")} action={{ label: t(asked ? "consentAnswer" : "retry"), onClick: () => ((again = true), void ask(false, true)), name: "retryHome" }} size="lyric" /></div>
  {:else if shows === "loading"}
    <!-- The shelves' own boxes, with nothing in them yet: what comes takes their place and moves nothing. -->
    <div class="wait" role="status" aria-label={t("homeLoading")}>
      {#each Array(grid.shelves) as _, shelf (shelf)}
        <div class="row">
          <section style:width="100%">
            <header><b class="ghost" style:width="140px"></b></header>
            <div class="shelf">
              {#each Array(grid.covers) as _, at (at)}
                <div>
                  <i class="ghost ghost--cover" style:border-radius="{HOME.coverRadius}px"></i>
                  {#if grid.words !== "none"}
                    <span class="ghost__line" style:height="{WORDS[grid.words].title.line}px" style:margin-top="{SHELF.under}px"><b class="ghost" style:width="80%"></b></span>
                    <span class="ghost__line" style:height="{WORDS[grid.words].detail.line}px"><b class="ghost" style:width="55%"></b></span>
                  {/if}
                </div>
              {/each}
            </div>
          </section>
        </div>
      {/each}
    </div>
  {:else if home}
    {#each rows as row, rowAt (rowAt)}
      <div class="row">
        {#each row as shelfAt, nth (shelfAt)}
          {@const shelf = home.shelves[shelfAt]}
          {@const turns = shelf.items.length > grid.covers}
          {@const span = spanOf(grid, Math.min(sizes[shelfAt], grid.covers))}
          {@const long = !headFits(shelf.title, span - (turns ? TURNS : 0))}
          <section class:whole={!turns} style:width={turns ? "100%" : `${span}px`}>
            <header>
              <h2 class:long dir="auto" style="font-size:{HEAD[long ? 'two' : 'one'].px}px;line-height:{HEAD[long ? 'two' : 'one'].line}px" title={shelf.title} data-contrast="meta">{shelf.title}</h2>
              {#if turns}
                <!-- The arrow keys go everywhere: these are the mouse's. -->
                <button class="turn" type="button" tabindex="-1" aria-label={t("showPrevious")} title={t("showPrevious")} onclick={(event) => turn(event, -1)}><StrokeIcon name="previousPage" contrast="control" /></button>
                <button class="turn" type="button" tabindex="-1" aria-label={t("showNext")} title={t("showNext")} onclick={(event) => turn(event, 1)}><StrokeIcon name="nextPage" contrast="control" /></button>
              {/if}
            </header>
            <div class="shelf" use:rests={{ axis: "x", step, calm }}>
              {#each shelf.items as item, at (`${at}:${keyOf(item)}`)}
                <div data-at="{rowAt},{cards(row, nth) + at}">
                  <Card {item} side={grid.side} type={grid.words} {family} opening={opening === keyOf(item)} onPlay={() => void play(item)} />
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
  <Invite bottom={saidAt} name="update" text={t("updateAvailable").replace("{version}", update!.version)} button={t("updateNews")} action="updateNews" onPress={() => void (offline || invoke("update_open_release"))} />
{:else if invites === "ready"}
  <Invite bottom={saidAt} name="update" text={t("updateReady").replace("{version}", update!.version)} button={t("updateRestart")} action="updateRestart" onPress={() => void (offline || invoke("update_restart"))} />
{/if}

{#if home?.stillIn && !failed && !panel}
  <div class="notice" role="alert" data-home-said style:bottom="{saidAt}px">
    <span data-contrast="meta">{t("signOutFailed")}</span>
    <button type="button" data-action="retrySignOut" onclick={onSignOut}>{t("retry")}</button>
  </div>
{/if}

{#if failed && !panel}
  <div class="notice" role="alert" data-home-said style:bottom="{saidAt}px">
    <span data-contrast="meta">{t("listFailed")}</span>
    <button type="button" data-action="retryList" aria-busy={opening === keyOf(failed)} onclick={() => failed && void play(failed)}>{t("retry")}</button>
  </div>
{/if}

{#if page.ad && song && !covered && !passing}
  <div class="ad" style="left:{adAt.x}px;top:{adAt.y}px;width:{adAt.width}px;height:{adAt.height}px;border-radius:{VIDEO_RADIUS}px" data-ad-place></div>
{/if}

{#if song}
  <div class="song" style:visibility={passing ? "hidden" : undefined} style:background={SONG.fill} style:height="{HOME.bar}px" style:padding-top="{SONG.inset}px" style:--gap="{bar.gap}px" style:--left="{bar.left}px" style:--right="{bar.right}px" data-home-song>
    <div class="song__progress"><ProgressBar song={`${song.title}\n${song.artist}`} positionMs={song.positionMs} durationMs={song.durationMs} {onSeek} showTimes={false} /></div>
    <button class="song__back" type="button" aria-label="{t('backToSong')}: {song.title}" title={[song.title, song.artist].filter(Boolean).join(" · ")} data-action="backToSong" onclick={onSong}>
      <span class="song__cover">{#if song.cover}<img src={song.cover} alt="" />{:else}<StrokeIcon name="note" size={20} />{/if}</span>
      <SongWords title={song.title} artist={song.artist} leaves={textLeaves} {family} />
    </button>
    {#if volume}<div class="song__volume" style:width="{ENDS.ink * ENDS.row}px"><Volume {volume} size={ENDS.row} width={pill.width} bind:open={volumeOpen} /></div>{/if}
    <Transport isPlaying={song.isPlaying} size="compact" glyphs={{ ...TRANSPORT.compact, gap: bar.between }} {onPrevious} {onPlayPause} {onNext} />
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
    -webkit-mask: linear-gradient(transparent, #000 3px, #000 calc(100% - 4px), transparent);
    mask: linear-gradient(transparent, #000 3px, #000 calc(100% - 4px), transparent);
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
  /* Shelves of one height, the window's own share of it: whatever their words, they come one after another at one pace. */
  .row {
    display: flex;
    gap: var(--gap);
    box-sizing: border-box;
    height: var(--pitch);
    padding-top: var(--above);
  }
  .row:has(> .whole) {
    padding-inline: var(--side);
  }
  section {
    flex: none;
    min-width: 0;
  }
  header {
    display: flex;
    align-items: center;
    height: var(--head);
    padding: 0 var(--side);
  }
  .whole header {
    padding: 0;
  }
  h2 {
    flex: 1;
    overflow: hidden;
    min-width: 0;
    margin: 0;
    font-weight: 650;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .long {
    display: -webkit-box;
    white-space: normal;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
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
  /* Its glyph, not its button, ends at the margin. */
  .turn:last-child {
    margin-inline-end: -8px;
  }
  .turn:hover {
    color: #fff;
    background: rgba(255, 255, 255, 0.16);
  }
  /* The room above is the cover's under the pointer, which grows. The next cover is whole or not there: what the margin
     would show of it, or of the one before, is masked. */
  .shelf {
    display: grid;
    grid-auto-columns: var(--cover);
    grid-auto-flow: column;
    justify-content: start;
    gap: var(--gap);
    overflow: auto hidden;
    box-sizing: border-box;
    height: calc(var(--pitch) - var(--above) - var(--head));
    padding: var(--lift) var(--side) 0;
    scrollbar-width: none;
    --seen: max(0px, var(--side) - var(--gap));
    -webkit-mask: linear-gradient(90deg, transparent var(--seen), #000 calc(var(--side) - 5px), #000 calc(100% - var(--side) + 5px), transparent calc(100% - var(--seen)));
    mask: linear-gradient(90deg, transparent var(--seen), #000 calc(var(--side) - 5px), #000 calc(100% - var(--side) + 5px), transparent calc(100% - var(--seen)));
  }
  .whole .shelf {
    overflow: visible;
    padding-inline: 0;
    -webkit-mask: none;
    mask: none;
  }
  .shelf > div {
    min-width: 0;
  }
  /* Nothing to scroll, so nothing for the Tab key to stop at. */
  .wait .shelf {
    overflow: hidden;
  }
  .ghost__line {
    display: flex;
    align-items: center;
  }
  .ghost {
    display: block;
    height: 11px;
    border-radius: 6px;
    background: rgba(255, 255, 255, 0.1);
    animation: breathe 1.6s ease-in-out infinite alternate;
  }
  .ghost--cover {
    width: 100%;
    height: auto;
    aspect-ratio: 1;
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
  .notice button[aria-busy="true"] {
    opacity: 0.5;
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
    padding: 0 var(--right) 0 var(--left);
    color: #fff;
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
  @media (prefers-reduced-motion: reduce) {
    .home {
      transition: none;
    }
    .ghost {
      animation: none;
    }
  }
</style>
