<script lang="ts">
  import { WORDS, type WordsType } from "./home";
  import { measuresIn } from "./measure.svelte";
  import Names from "./Names.svelte";
  import { wordsIn } from "./words";

  /** The song in the Home's bar: its title and who sings it, in the three lines the bar has; smaller where that is what it takes.
   *  It `leaves` while the open volume has its place. */
  let { title, artist, family, leaves = false }: { title: string; artist: string; family: string; leaves?: boolean } = $props();

  let width = $state(0);
  const wordsAt = (type: WordsType) => wordsIn({ title, detail: artist }, width - 0.5, { most: 3, titles: 2 }, measuresIn(family, type));
  const regular = $derived(wordsAt("regular"));
  const type = $derived<WordsType>(regular.titleLines > 1 || regular.nameLines > 1 || regular.title !== title ? "small" : "regular");
  const words = $derived(type === "small" ? wordsAt("small") : regular);
</script>

<span class="words" class:leaves bind:clientWidth={width}>
  <b dir="auto" style="font-size:{WORDS[type].title.px}px;line-height:{WORDS[type].title.line}px;-webkit-line-clamp:{words.titleLines}" data-contrast={leaves ? undefined : "meta"}>{words.title}</b>
  {#if words.names.length > 0}
    <span style="font-size:{WORDS[type].detail.px}px;line-height:{WORDS[type].detail.line}px" data-contrast={leaves ? undefined : "meta"}><Names {words} /></span>
  {/if}
</span>

<style>
  .words {
    display: grid;
    flex: 1;
    min-width: 0;
    transition: opacity 0.16s ease;
  }
  .leaves {
    opacity: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .words {
      transition: none;
    }
  }
  b {
    display: -webkit-box;
    text-align: left;
    overflow: hidden;
    font-weight: 600;
    overflow-wrap: anywhere;
    -webkit-box-orient: vertical;
  }
  .words > span {
    display: block;
    min-width: 0;
    color: rgba(255, 255, 255, 0.68);
  }
</style>
