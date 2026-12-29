<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { TOP_BAR } from "../lib/look";
  import StrokeIcon from "../lib/StrokeIcon.svelte";
  import { FIELD, fieldAt } from "./home";

  /** The Home's search, in the middle of the window's bar. It runs on Enter or the magnifier; the ✕, Esc and an empty field clear it. */
  let { width, query, onQuery, onRun, onClear }: { width: number; query: string; onQuery: (query: string) => void; onRun: () => void; onClear: () => void } = $props();

  /** The bar's own spacer (`PlayerChrome`): its buttons come and go with the song. */
  let room = $state<{ left: number; right: number } | null>(null);
  onMount(() => {
    // This window's: on the way here the song's screen has its own bar, over this one, which is drawn smaller.
    const spacer = form.closest(".window-shape")?.querySelector<HTMLElement>("[data-optic=top-bar] > .spacer");
    if (!spacer) return;
    const read = () => (room = { left: spacer.offsetLeft, right: spacer.offsetLeft + spacer.offsetWidth });
    read();
    const watch = new ResizeObserver(read);
    watch.observe(spacer);
    return () => watch.disconnect();
  });
  const at = $derived(room && fieldAt(width, room));
  let form: HTMLFormElement;
  let input: HTMLInputElement;
  function clear() {
    onClear();
    input.focus();
  }
</script>

<form
  bind:this={form}
  style:top="{(TOP_BAR.height - FIELD.height) / 2}px"
  style:left="{at?.left ?? 0}px"
  style:width="{at?.width ?? 0}px"
  style:visibility={at ? undefined : "hidden"}
  style:height="{FIELD.height}px"
  style:border-radius="{FIELD.height / 2}px"
  style:background={FIELD.fill}
  role="search"
  data-in-bar
  onsubmit={(event) => {
    event.preventDefault();
    onRun();
  }}
>
  <button type="submit" style:color={TOP_BAR.color} aria-label={t("searchButton")} title={t("searchButton")} data-action="homeSearch"><StrokeIcon name="search" size={14} contrast="control" /></button>
  <input
    bind:this={input}
    type="text"
    enterkeyhint="search"
    placeholder={t((at?.width ?? 0) < FIELD.short ? "searchButton" : "homeSearch")}
    aria-label={t("homeSearch")}
    value={query}
    oninput={({ currentTarget: { value } }) => (value === "" ? onClear() : onQuery(value))}
    onkeydown={(event) => {
      if (event.key === "Escape" && query !== "") clear();
    }}
    data-contrast="meta"
    data-home-search
  />
  {#if query !== ""}
    <button type="button" style:color={TOP_BAR.color} aria-label={t("clearSearch")} title={t("clearSearch")} data-action="clearHomeSearch" onclick={clear}><StrokeIcon name="close" size={12} contrast="control" /></button>
  {/if}
</form>

<style>
  /* Over the bar, which is over everything else of the window (`RegularWindow`). */
  form {
    position: absolute;
    z-index: 21;
    display: flex;
    align-items: center;
    overflow: hidden;
  }
  form:focus-within {
    outline: 2px solid rgba(255, 255, 255, 0.5);
  }
  button {
    display: grid;
    flex: none;
    place-items: center;
    width: 34px;
    height: 100%;
    padding: 0;
    border: 0;
    border-radius: inherit;
    background: none;
    cursor: pointer;
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: -2px;
  }
  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 8px 0 0;
    border: 0;
    outline: none;
    color: #fff;
    background: none;
    font-family: inherit;
    font-size: 13px;
    font-weight: 500;
    text-overflow: ellipsis;
  }
  input::placeholder {
    color: rgba(255, 255, 255, 0.66);
  }
</style>
