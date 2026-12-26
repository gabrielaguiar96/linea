<script lang="ts">
  import type { Account, SignIn } from "../home/home";
  import { artworkDataUrl } from "../lib/artwork";
  import { locale, type StringKey, t } from "../lib/i18n";
  import { pictureAt } from "../player/thumb";
  import Art from "./Art.svelte";
  import { DEMO, type Offer, type Place, placesFor, placeState } from "./onboarding";

  /**
   * Where the person listens, a card for each place: its picture, its name, and the one thing to do there, if any. The
   * covers are YouTube Music's own suggestions as soon as there are any: signed in, the person's.
   */
  let {
    seen,
    account,
    signIn,
    offer,
    covers,
    straight,
    onSignIn,
    onExtension,
  }: {
    seen: boolean;
    account: Account | null;
    signIn: SignIn;
    offer: Offer;
    covers: readonly string[];
    straight: boolean;
    onSignIn: () => void;
    onExtension: () => void;
  } = $props();

  const NAMES: Record<Place, StringKey> = { ytmusic: "placeYtmusic", browser: "placeBrowser", players: "placePlayers" };
  const ASKS: Record<Place, StringKey> = { ytmusic: "placeSignIn", browser: "placeInstall", players: "placeWorks" };
  const DONE: Record<Place, StringKey> = { ytmusic: "placeSignedIn", browser: "placeInstalled", players: "placeWorks" };
  const ART = ["houses", "sea", "dusk"] as const;

  let pictures = $state.raw<(string | null)[]>([]);
  $effect(() => {
    const urls = covers.slice(0, ART.length);
    let over = false;
    void Promise.all(urls.map((url) => artworkDataUrl(pictureAt(url, 70)).catch(() => null))).then((loaded) => {
      if (!over) pictures = loaded.length === ART.length && loaded.every((one) => one !== null) ? loaded : [];
    });
    return () => {
      over = true;
    };
  });
</script>

<div class="places" class:seen class:straight inert={!seen}>
  {#each placesFor(offer) as place, nth (place)}
    {@const state = placeState(place, { account, signIn, offer })}
    <section class:done={state === "done"} style:--nth={nth} data-place={place} data-place-state={state}>
      <div class="art" aria-hidden="true">
        {#if place === "ytmusic"}
          {#each ART as own, at (own)}
            <i class="cover">{#if pictures[at]}<img src={pictures[at]} alt="" />{:else}<Art of={own} />{/if}</i>
          {/each}
        {:else if place === "browser"}
          <i class="video"><Art of="dusk" /><em>{DEMO[locale()].lines[3]}</em></i>
        {:else}
          <i class="app" style:background="#1ed760"><svg viewBox="0 0 24 24" stroke="#0b1a10"><path stroke-width="2.4" d="M5 8.6c5-1.5 10-1 14 1.2" /><path stroke-width="2" d="M6 12.4c4-1.1 8.3-.7 11.6 1.1" /><path stroke-width="1.7" d="M6.8 15.9c3.4-.8 6.6-.5 9.3 1" /></svg></i>
          <i class="app" style:background="linear-gradient(#fb5c74, #fa233b)"><svg viewBox="0 0 24 24" stroke="#fff" stroke-width="1.9"><path d="M9 17V6.5l9-2V15" /><circle cx="6.8" cy="17" r="2.2" fill="#fff" /><circle cx="15.8" cy="15" r="2.2" fill="#fff" /></svg></i>
          <i class="app" style:background="#565b6e"><svg viewBox="0 0 24 24" fill="#fff" stroke="none"><circle cx="6" cy="12" r="1.9" /><circle cx="12" cy="12" r="1.9" /><circle cx="18" cy="12" r="1.9" /></svg></i>
        {/if}
      </div>
      <h2 data-contrast="meta">{t(NAMES[place])}</h2>
      {#if state === "done"}
        <p data-contrast="meta" role="status">
          <svg class="tick" viewBox="0 0 16 16" aria-hidden="true"><path d="M3 8.5 6.5 12 13 4.5" /></svg>{t(DONE[place])}
        </p>
      {:else}
        <button type="button" class:busy={state === "busy"} disabled={state === "busy"} data-action={place === "ytmusic" ? "onboardingSignIn" : "onboardingExtension"} onclick={place === "ytmusic" ? onSignIn : onExtension}>
          {t(ASKS[place])}
        </button>
      {/if}
    </section>
  {/each}
</div>

<style>
  .places {
    position: absolute;
    top: 136px;
    right: 0;
    left: 0;
    display: flex;
    justify-content: center;
    gap: 16px;
    visibility: hidden;
    transition: visibility 0s 500ms;
  }
  .seen {
    visibility: visible;
    transition: none;
  }
  section {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    box-sizing: border-box;
    width: 196px;
    height: 216px;
    border-radius: 18px;
    background: rgba(255, 255, 255, 0.07);
    box-shadow: inset 0 0 0 0.5px rgba(255, 255, 255, 0.18);
    opacity: 0;
    transform: translateY(60px) scale(0.94);
    transition:
      opacity 400ms,
      transform 500ms,
      background-color 300ms,
      box-shadow 500ms;
  }
  .seen section {
    opacity: 1;
    transform: none;
    transition:
      opacity 800ms calc(400ms + var(--nth) * 110ms),
      transform 1100ms calc(400ms + var(--nth) * 110ms) cubic-bezier(0.22, 1, 0.36, 1),
      background-color 300ms,
      box-shadow 500ms;
  }
  section.done {
    background: rgba(255, 255, 255, 0.11);
    box-shadow:
      inset 0 0 0 1px rgba(143, 240, 176, 0.4),
      0 12px 50px rgba(69, 214, 131, 0.13);
  }
  .art {
    position: relative;
    width: 100%;
    height: 116px;
  }
  i {
    display: block;
    overflow: hidden;
    font-style: normal;
  }
  .cover {
    position: absolute;
    top: 26px;
    left: 50%;
    width: 70px;
    height: 70px;
    margin-left: -35px;
    border-radius: 10px;
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.45);
    transition: transform 800ms cubic-bezier(0.22, 1, 0.36, 1);
  }
  .cover img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .cover:nth-child(1) {
    z-index: 1;
  }
  .cover:nth-child(2) {
    transform: translateX(-38px) rotate(-9deg) scale(0.86);
  }
  .cover:nth-child(3) {
    transform: translateX(38px) rotate(9deg) scale(0.86);
  }
  section:hover .cover:nth-child(1) {
    transform: translateY(-5px) scale(1.05);
  }
  section:hover .cover:nth-child(2) {
    transform: translateX(-52px) rotate(-14deg) scale(0.9);
  }
  section:hover .cover:nth-child(3) {
    transform: translateX(52px) rotate(14deg) scale(0.9);
  }
  .video {
    position: absolute;
    top: 26px;
    right: 34px;
    left: 34px;
    height: 74px;
    border-radius: 9px;
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);
  }
  /* The strip on it. */
  .video em {
    position: absolute;
    bottom: 0;
    left: 0;
    padding: 5px 9px;
    border-radius: 0 8px 0 0;
    color: #fff;
    background: #3a201b;
    font-size: 9px;
    font-style: normal;
    font-weight: 700;
    line-height: 11px;
    white-space: nowrap;
  }
  .art:has(.app) {
    display: flex;
    justify-content: center;
    gap: 9px;
    padding-top: 40px;
    box-sizing: border-box;
  }
  .app {
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border-radius: 11px;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.4);
    animation: bob 3.2s ease-in-out infinite;
  }
  .app:nth-child(2) {
    animation-delay: -0.8s;
  }
  .app:nth-child(3) {
    animation-delay: -1.6s;
  }
  @keyframes bob {
    50% {
      transform: translateY(-7px);
    }
  }
  .app svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .app:nth-child(3) svg {
    fill: #fff;
  }
  h2 {
    margin: 4px 0 0;
    font-size: 15px;
    font-weight: 680;
    letter-spacing: -0.01em;
    line-height: 20px;
    white-space: nowrap;
  }
  button,
  p {
    position: absolute;
    bottom: 20px;
    height: 36px;
    margin: 0;
    font: inherit;
    font-size: 13.5px;
    font-weight: 650;
  }
  button {
    min-width: 92px;
    padding: 0 20px;
    border: 0;
    border-radius: 18px;
    color: #111;
    background: #fff;
    cursor: pointer;
    transition:
      transform 250ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 300ms;
  }
  button:hover {
    transform: scale(1.05);
  }
  button:active {
    transform: scale(0.96);
  }
  button.busy {
    opacity: 0.45;
    cursor: default;
    transform: none;
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 3px;
  }
  p {
    display: flex;
    align-items: center;
    gap: 7px;
    color: #9df3b9;
  }
  .tick {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .tick path {
    stroke-dasharray: 20;
  }
  .seen .tick path {
    animation: tick 600ms 100ms cubic-bezier(0.22, 1, 0.36, 1) backwards;
  }
  .seen section[data-place="players"] .tick path {
    animation-delay: 1500ms;
  }
  @keyframes tick {
    from {
      stroke-dashoffset: 20;
    }
  }
  .straight,
  .straight :global(*) {
    animation: none !important;
    transition: none !important;
  }
</style>
