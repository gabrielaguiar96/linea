<script lang="ts">
  import type { Account, SignIn } from "../home/home";
  import { type StringKey, t } from "../lib/i18n";
  import { type Offer, type Place, placesFor, placeState } from "./onboarding";

  /**
   * Where the person listens, in the lyrics' place while the song goes on: what works already is ticked, and what needs
   * something has the one button for it. Nothing here has to be done.
   */
  let {
    account,
    signIn,
    offer,
    column,
    still = false,
    onSignIn,
    onExtension,
    onHome,
  }: {
    account: Account | null;
    signIn: SignIn;
    offer: Offer;
    /** In one column, over the cover: as wide as what is under it, and lower. */
    column: boolean;
    /** The gallery's: nothing moves. */
    still?: boolean;
    onSignIn: () => void;
    onExtension: () => void;
    /** On to Home, to pick a song. */
    onHome: () => void;
  } = $props();

  const NAMES: Record<Place, string> = { spotify: "Spotify", appleMusic: "Apple Music", ytmusic: "YouTube Music", youtube: "YouTube" };
  /** What there is to say of a place that has something to do. */
  const ABOUT: Partial<Record<Place, StringKey>> = { ytmusic: "placeHere", youtube: "placeOverVideo" };
  const DONE: Record<Place, StringKey> = { spotify: "placeWorks", appleMusic: "placeWorks", ytmusic: "placeSignedIn", youtube: "placeInstalled" };
</script>

<div class="places" class:column class:still data-places>
  <h1 data-contrast="current">{t("places")}</h1>
  <ul>
    {#each placesFor(offer) as place, nth (place)}
      {@const state = placeState(place, { account, signIn, offer })}
      {@const about = ABOUT[place]}
      <li style:--nth={nth} data-place={place} data-place-state={state}>
        <i class={place} aria-hidden="true">
          {#if place === "spotify"}
            <svg viewBox="0 0 24 24" stroke="#0b1a10"><path stroke-width="2.4" d="M5 8.6c5-1.5 10-1 14 1.2" /><path stroke-width="2" d="M6 12.4c4-1.1 8.3-.7 11.6 1.1" /><path stroke-width="1.7" d="M6.8 15.9c3.4-.8 6.6-.5 9.3 1" /></svg>
          {:else if place === "appleMusic"}
            <svg viewBox="0 0 24 24" stroke="#fff" stroke-width="1.9"><path d="M9 17V6.5l9-2V15" /><circle cx="6.8" cy="17" r="2.2" fill="#fff" /><circle cx="15.8" cy="15" r="2.2" fill="#fff" /></svg>
          {:else if place === "ytmusic"}
            <svg viewBox="0 0 24 24" stroke="#fff" stroke-width="1.6"><circle cx="12" cy="12" r="7.6" /><path d="M10.3 9.2 14.8 12l-4.5 2.8z" fill="#fff" /></svg>
          {:else}
            <svg viewBox="0 0 24 24"><rect x="2.5" y="5.5" width="19" height="13" rx="4" fill="#f03" /><path d="M10.2 9.2 15 12l-4.8 2.8z" fill="#fff" /></svg>
          {/if}
        </i>
        <div>
          <b data-contrast="meta">{NAMES[place]}</b>
          {#if about}<small data-contrast="meta">{t(about)}</small>{/if}
        </div>
        {#if state === "done"}
          <svg class="tick" viewBox="0 0 16 16" role="img" aria-label={t(DONE[place])}><path pathLength="1" d="M3 8.5 6.5 12 13 4.5" /></svg>
        {:else}
          <button class="pill" type="button" disabled={state === "busy"} aria-label="{NAMES[place]}: {t(place === 'ytmusic' ? 'placeSignIn' : 'placeInstall')}" data-action={place === "ytmusic" ? "onboardingSignIn" : "onboardingExtension"} onclick={place === "ytmusic" ? onSignIn : onExtension}>
            <span data-contrast="meta">{t(place === "ytmusic" ? "placeSignIn" : "placeInstall")}</span>
          </button>
        {/if}
      </li>
    {/each}
  </ul>
  <button class="go" type="button" data-action="onboardingHome" onclick={onHome}>{t("onboardingHome")}</button>
</div>

<style>
  .places {
    display: flex;
    flex-direction: column;
    justify-content: safe center;
    box-sizing: border-box;
    width: 100%;
    height: 100%;
    padding: 4px 24px 20px 4px;
    overflow: hidden auto;
    scrollbar-width: none;
    animation: comes 500ms 300ms backwards;
  }
  h1 {
    flex: none;
    margin: 0 0 12px;
    font-size: 28px;
    font-weight: 750;
    letter-spacing: -0.02em;
    line-height: 1.18;
  }
  ul {
    flex: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    align-items: center;
    gap: 13px;
    height: 60px;
    animation: rises 700ms calc(350ms + var(--nth) * 90ms) cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
  }
  li + li {
    box-shadow: 0 -1px rgba(255, 255, 255, 0.1);
  }
  i {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 9px;
  }
  i svg {
    width: 23px;
    height: 23px;
    fill: none;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .spotify {
    background: #1ed760;
  }
  .appleMusic {
    background: linear-gradient(#fb5c74, #fa233b);
  }
  .ytmusic {
    background: #f03;
  }
  .youtube {
    background: #fff;
  }
  li div {
    flex: 1;
    min-width: 0;
  }
  b,
  small {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  b {
    font-size: 15px;
    font-weight: 650;
    line-height: 19px;
  }
  small {
    color: rgba(255, 255, 255, 0.75);
    font-size: 12.5px;
    line-height: 17px;
  }
  .tick {
    flex: none;
    width: 18px;
    height: 18px;
    margin-right: 12px;
    fill: none;
    stroke: #fff;
    stroke-width: 1.9;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .tick path {
    stroke-dasharray: 1;
    animation: ticks 400ms calc(750ms + var(--nth) * 140ms) ease-out backwards;
  }
  button {
    flex: none;
    border: 0;
    border-radius: 99px;
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
    transition: transform 150ms;
  }
  button:active {
    transform: scale(0.96);
  }
  button:focus-visible {
    outline: 2px solid #fff;
    outline-offset: 2px;
  }
  .pill {
    height: 32px;
    padding: 0 15px;
    color: #fff;
    background: rgba(255, 255, 255, 0.18);
    font-size: 13.5px;
    font-weight: 600;
  }
  .pill:hover {
    background: rgba(255, 255, 255, 0.26);
  }
  .pill:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .go {
    align-self: flex-start;
    height: 42px;
    margin-top: 20px;
    padding: 0 24px;
    color: #111;
    background: #fff;
    font-size: 15px;
    font-weight: 650;
    animation: rises 700ms 800ms cubic-bezier(0.2, 0.8, 0.2, 1) backwards;
  }
  .column {
    padding: 0 20px 16px;
    text-shadow: 0 1px 10px rgba(0, 0, 0, 0.45);
  }
  .column h1 {
    margin-bottom: 4px;
    font-size: 24px;
  }
  .column li {
    height: 51px;
  }
  .column .go {
    margin-top: 12px;
    text-shadow: none;
  }
  @keyframes comes {
    from {
      opacity: 0;
    }
  }
  @keyframes rises {
    from {
      opacity: 0;
      transform: translateY(14px);
    }
  }
  @keyframes ticks {
    from {
      stroke-dashoffset: 1;
    }
  }
  .still,
  .still *,
  .still .tick path {
    animation: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .places,
    .places *,
    .places .tick path {
      animation: none;
      transition: none;
    }
  }
</style>
